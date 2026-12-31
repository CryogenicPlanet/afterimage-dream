//! Load each material map once, with smooth mip transitions at reception distance.
use super::slabs;
use crate::{
    data::Resources,
    geometry::{Paint, rgb},
    wardrobe::{Part, Wardrobe},
};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::OnceLock,
};
use wgpu::{self as gpu, util::DeviceExt};

pub type Maps = BTreeMap<String, gpu::TextureView>;

fn srgb_to_lin_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let s = i as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

fn lin_to_srgb_lut() -> &'static [u8; 4096] {
    static LUT: OnceLock<[u8; 4096]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let l = i as f32 / 4095.0;
            let s = if l <= 0.0031308 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
        })
    })
}

/// Downsample a 2D RGBA8 mip level by 2x in linear light (for sRGB color maps)
/// or with unit-length vector re-normalization (for tangent-space normal maps).
fn downsample_mip(src: &[u8], w: u32, h: u32, normal: bool) -> (Vec<u8>, u32, u32) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![0u8; (nw * nh * 4) as usize];
    let s2l = srgb_to_lin_lut();
    let l2s = lin_to_srgb_lut();
    for y in 0..nh {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (y * 2 + 1).min(h - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (x * 2 + 1).min(w - 1);
            let idx = [
                ((sy0 * w + sx0) * 4) as usize,
                ((sy0 * w + sx1) * 4) as usize,
                ((sy1 * w + sx0) * 4) as usize,
                ((sy1 * w + sx1) * 4) as usize,
            ];
            let out = ((y * nw + x) * 4) as usize;
            if normal {
                let mut nx = 0.0f32;
                let mut ny = 0.0f32;
                let mut nz = 0.0f32;
                for i in idx {
                    let vx = src[i] as f32 * (2.0 / 255.0) - 1.0;
                    let vy = src[i + 1] as f32 * (2.0 / 255.0) - 1.0;
                    let vz = (1.0 - vx * vx - vy * vy).max(0.0).sqrt();
                    nx += vx;
                    ny += vy;
                    nz += vz;
                }
                let inv = 1.0 / (nx * nx + ny * ny + nz * nz).max(1e-12).sqrt();
                dst[out] = ((nx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                dst[out + 1] = ((ny * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                dst[out + 2] = ((nz * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                dst[out + 3] = 255;
            } else {
                let mut r = 0.0f32;
                let mut g = 0.0f32;
                let mut b = 0.0f32;
                let mut a = 0u32;
                for i in idx {
                    r += s2l[src[i] as usize];
                    g += s2l[src[i + 1] as usize];
                    b += s2l[src[i + 2] as usize];
                    a += src[i + 3] as u32;
                }
                dst[out] = l2s[((r * 0.25).clamp(0.0, 1.0) * 4095.0 + 0.5) as usize];
                dst[out + 1] = l2s[((g * 0.25).clamp(0.0, 1.0) * 4095.0 + 0.5) as usize];
                dst[out + 2] = l2s[((b * 0.25).clamp(0.0, 1.0) * 4095.0 + 0.5) as usize];
                dst[out + 3] = ((a + 2) >> 2) as u8;
            }
        }
    }
    (dst, nw, nh)
}

#[inline]
fn encode_bc4_block(vals: &[u8; 16]) -> [u8; 8] {
    let mut lo = 255u8;
    let mut hi = 0u8;
    for &v in vals {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if hi == lo {
        return [hi, lo, 0, 0, 0, 0, 0, 0];
    }
    let span = (hi - lo) as f32;
    let inv = 7.0 / span;
    let mut bits: u64 = (hi as u64) | ((lo as u64) << 8);
    // BC4 8-value palette: 0=hi, 1=lo, 2..7 interpolate from hi toward lo.
    const MAP: [u64; 8] = [0, 2, 3, 4, 5, 6, 7, 1];
    for (i, &v) in vals.iter().enumerate() {
        let step = (((hi - v) as f32 * inv) + 0.5) as usize;
        bits |= MAP[step.min(7)] << (16 + i * 3);
    }
    bits.to_le_bytes()
}

fn encode_bc5_mip(rgba: &[u8], w: u32, h: u32, out: &mut Vec<u8>) {
    let bw = w.div_ceil(4);
    let bh = h.div_ceil(4);
    for by in 0..bh {
        for bx in 0..bw {
            let mut rx = [128u8; 16];
            let mut gy = [128u8; 16];
            for py in 0..4 {
                let y = (by * 4 + py).min(h - 1);
                for px in 0..4 {
                    let x = (bx * 4 + px).min(w - 1);
                    let src = ((y * w + x) * 4) as usize;
                    let k = (py * 4 + px) as usize;
                    rx[k] = rgba[src];
                    gy[k] = rgba[src + 1];
                }
            }
            out.extend_from_slice(&encode_bc4_block(&rx));
            out.extend_from_slice(&encode_bc4_block(&gy));
        }
    }
}

/// Fast Khronos BC7 Mode 6 encoder (1 partition, 7-7-7-7 endpoints + unique
/// P-bits = 8-bit RGBA endpoints, 4-bit indices). Handles both opaque and
/// alpha-blended maps cleanly at 1 Bpp (4x VRAM reduction).
#[inline]
fn encode_bc7_mode6_block(px: &[[u8; 4]; 16]) -> [u8; 16] {
    let mut mn = [255.0f32; 4];
    let mut mx = [0.0f32; 4];
    let mut mean = [0.0f32; 4];
    for p in px {
        for c in 0..4 {
            let v = p[c] as f32;
            mn[c] = mn[c].min(v);
            mx[c] = mx[c].max(v);
            mean[c] += v;
        }
    }
    for value in &mut mean {
        *value *= 1.0 / 16.0;
    }
    // Refine principal axis with 2 covariance power-iteration steps from bbox diagonal.
    let mut axis = [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2], mx[3] - mn[3]];
    let mut cov = [[0.0f32; 4]; 4];
    for p in px {
        let d = [
            p[0] as f32 - mean[0],
            p[1] as f32 - mean[1],
            p[2] as f32 - mean[2],
            p[3] as f32 - mean[3],
        ];
        for r in 0..4 {
            for c in 0..4 {
                cov[r][c] += d[r] * d[c];
            }
        }
    }
    for _ in 0..2 {
        let mut next = [0.0f32; 4];
        for r in 0..4 {
            next[r] = cov[r][0] * axis[0]
                + cov[r][1] * axis[1]
                + cov[r][2] * axis[2]
                + cov[r][3] * axis[3];
        }
        let n2 = next[0] * next[0] + next[1] * next[1] + next[2] * next[2] + next[3] * next[3];
        if n2 > 1e-6 {
            let inv = n2.sqrt().recip();
            for c in 0..4 {
                axis[c] = next[c] * inv;
            }
        }
    }
    // Find min/max projections along principal axis.
    let mut t_min = f32::INFINITY;
    let mut t_max = f32::NEG_INFINITY;
    let mut i_min = 0usize;
    let mut i_max = 0usize;
    for (i, p) in px.iter().enumerate() {
        let t = (p[0] as f32 - mean[0]) * axis[0]
            + (p[1] as f32 - mean[1]) * axis[1]
            + (p[2] as f32 - mean[2]) * axis[2]
            + (p[3] as f32 - mean[3]) * axis[3];
        if t < t_min {
            t_min = t;
            i_min = i;
        }
        if t > t_max {
            t_max = t;
            i_max = i;
        }
    }
    let e0 = px[i_min];
    let e1 = px[i_max];

    let pbit = |e: [u8; 4]| -> u8 {
        if e[3] == 255 {
            1
        } else if e[3] == 0 {
            0
        } else {
            u8::from((e[0] & 1) + (e[1] & 1) + (e[2] & 1) + (e[3] & 1) >= 2)
        }
    };
    let mut p0 = pbit(e0);
    let mut p1 = pbit(e1);
    // Round ties in opposite directions. With identical endpoints this
    // lets interpolation reproduce even RGB values despite odd opaque P-bits.
    let mut q0 = e0.map(|c| c.saturating_sub(p0) >> 1);
    let mut q1 = e1.map(|c| c.saturating_add(1 - p1) >> 1);
    if mn[3] == 255.0 {
        // A pixel at either extreme can be off-axis in colour. Project
        // the endpoints onto the fitted line, leaving alpha exactly 255.
        for c in 0..3 {
            let low = mean[c] + t_min * axis[c];
            let high = mean[c] + t_max * axis[c];
            q0[c] = ((low * 0.5).ceil() - 1.0).clamp(0.0, 127.0) as u8;
            q1[c] = (high * 0.5).clamp(0.0, 127.0) as u8;
        }
    }
    let recon = |q: [u8; 4], p: u8| -> [f32; 4] {
        [
            ((q[0] << 1) | p) as f32,
            ((q[1] << 1) | p) as f32,
            ((q[2] << 1) | p) as f32,
            ((q[3] << 1) | p) as f32,
        ]
    };
    let r0 = recon(q0, p0);
    let r1 = recon(q1, p1);
    let dir = [r1[0] - r0[0], r1[1] - r0[1], r1[2] - r0[2], r1[3] - r0[3]];
    let denom = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2] + dir[3] * dir[3];

    let mut idx = [0u8; 16];
    if denom > 1e-4 {
        let scale = 15.0 / denom;
        for (i, p) in px.iter().enumerate() {
            let num = (p[0] as f32 - r0[0]) * dir[0]
                + (p[1] as f32 - r0[1]) * dir[1]
                + (p[2] as f32 - r0[2]) * dir[2]
                + (p[3] as f32 - r0[3]) * dir[3];
            idx[i] = (num * scale).round().clamp(0.0, 15.0) as u8;
        }
    }
    // Anchor pixel 0 uses 3 bits (MSB=0), so swap endpoints if idx[0] >= 8.
    if idx[0] >= 8 {
        std::mem::swap(&mut q0, &mut q1);
        std::mem::swap(&mut p0, &mut p1);
        for v in &mut idx {
            *v = 15 - *v;
        }
    }
    let mut bits: u128 = 1u128 << 6; // Mode 6 header: 0000001
    let mut pos = 7u32;
    for c in 0..4 {
        bits |= (q0[c] as u128) << pos;
        pos += 7;
        bits |= (q1[c] as u128) << pos;
        pos += 7;
    }
    bits |= (p0 as u128) << pos;
    pos += 1;
    bits |= (p1 as u128) << pos;
    pos += 1;
    bits |= (idx[0] as u128 & 7) << pos;
    pos += 3;
    for &i in &idx[1..] {
        bits |= (i as u128 & 15) << pos;
        pos += 4;
    }
    debug_assert_eq!(pos, 128);
    bits.to_le_bytes()
}

fn encode_bc7_mip(rgba: &[u8], w: u32, h: u32, out: &mut Vec<u8>) {
    let bw = w.div_ceil(4);
    let bh = h.div_ceil(4);
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0u8; 4]; 16];
            for py in 0..4 {
                let y = (by * 4 + py).min(h - 1);
                for px in 0..4 {
                    let x = (bx * 4 + px).min(w - 1);
                    let src = ((y * w + x) * 4) as usize;
                    block[(py * 4 + px) as usize] =
                        [rgba[src], rgba[src + 1], rgba[src + 2], rgba[src + 3]];
                }
            }
            out.extend_from_slice(&encode_bc7_mode6_block(&block));
        }
    }
}

fn load(
    d: &gpu::Device,
    q: &gpu::Queue,
    path: &Path,
    normal: bool,
    room: bool,
) -> Result<gpu::TextureView> {
    let image = image::open(path).with_context(|| format!("reading {}", path.display()))?;
    let limit = if path.to_string_lossy().contains("skins-") {
        1536
    } else {
        1024
    };
    let pixels = if image.width().max(image.height()) > limit {
        image.thumbnail(limit, limit).to_rgba8()
    } else {
        image.to_rgba8()
    };
    let size = [pixels.width(), pixels.height()];
    let filter = match (normal, room) {
        (true, _) => Filter::Normal,
        (_, true) => Filter::Colour,
        _ => Filter::Portrait,
    };
    let name = path.to_str().unwrap_or("texture");
    Ok(publish(d, q, name, size, pixels.into_raw(), filter))
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    Normal,
    Colour,
    Portrait,
    /// Four unrelated measurements, which block compression would mix up.
    Data,
}

/// Build the whole mip chain on the CPU for one layer.
fn pack_mips(
    d: &gpu::Device,
    [base_w, base_h]: [u32; 2],
    mut raw: Vec<u8>,
    filter: Filter,
) -> (u32, gpu::TextureFormat, Vec<u8>) {
    let normal = filter == Filter::Normal;
    let use_bc = d.features().contains(gpu::Features::TEXTURE_COMPRESSION_BC)
        && filter != Filter::Data
        && base_w >= 4
        && base_h >= 4
        && base_w.is_multiple_of(4)
        && base_h.is_multiple_of(4);
    let format = match filter {
        Filter::Normal if use_bc => gpu::TextureFormat::Bc5RgUnorm,
        Filter::Normal => gpu::TextureFormat::Rg8Unorm,
        Filter::Data => gpu::TextureFormat::Rgba8Unorm,
        _ if use_bc => gpu::TextureFormat::Bc7RgbaUnormSrgb,
        _ => gpu::TextureFormat::Rgba8UnormSrgb,
    };
    let bpp = if use_bc {
        1
    } else if normal {
        2
    } else {
        4
    };
    let mut bytes = Vec::with_capacity((base_w as usize * base_h as usize * bpp * 4) / 3 + 64);
    let mut levels = 0u32;
    let (mut w, mut h) = (base_w, base_h);
    loop {
        if use_bc {
            if normal {
                encode_bc5_mip(&raw, w, h, &mut bytes);
            } else {
                encode_bc7_mip(&raw, w, h, &mut bytes);
            }
        } else if normal {
            for px in raw.as_chunks::<4>().0 {
                bytes.push(px[0]);
                bytes.push(px[1]);
            }
        } else {
            bytes.extend_from_slice(&raw);
        }
        levels += 1;
        if w == 1 && h == 1 {
            break;
        }
        // Keep the original portrait filter on skin, hair and clothing.
        // Tiny shifts in minified colour can light an extra star in a
        // frozen afterimage. Surface maps retain linear-light filtering.
        let (next, nw, nh) = if matches!(filter, Filter::Portrait | Filter::Data) {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let source = image::RgbaImage::from_raw(w, h, raw).expect("complete RGBA mip");
            let pixels =
                image::imageops::resize(&source, nw, nh, image::imageops::FilterType::Triangle);
            (pixels.into_raw(), nw, nh)
        } else {
            downsample_mip(&raw, w, h, normal)
        };
        raw = next;
        w = nw;
        h = nh;
    }
    (levels, format, bytes)
}

/// Build the whole mip chain on the CPU, then upload it once.
fn publish(
    d: &gpu::Device,
    q: &gpu::Queue,
    name: &str,
    size: [u32; 2],
    raw: Vec<u8>,
    filter: Filter,
) -> gpu::TextureView {
    let (levels, format, bytes) = pack_mips(d, size, raw, filter);
    upload_format(d, q, name, size, levels, format, &bytes)
}

/// Pack two matching maps into a 2-layer 2D array texture so the stage fits
/// inside the default 16-texture fragment limit.
fn publish_layers(
    d: &gpu::Device,
    q: &gpu::Queue,
    name: &str,
    [w, h]: [u32; 2],
    [first, second]: [Vec<u8>; 2],
    filter: Filter,
) -> gpu::TextureView {
    let ((levels, format, mut bytes), (levels_b, format_b, bytes_b)) = rayon::join(
        || pack_mips(d, [w, h], first, filter),
        || pack_mips(d, [w, h], second, filter),
    );
    debug_assert_eq!(levels, levels_b);
    debug_assert_eq!(format, format_b);
    bytes.extend_from_slice(&bytes_b);
    let tex = d.create_texture_with_data(
        q,
        &gpu::TextureDescriptor {
            label: Some(name),
            dimension: gpu::TextureDimension::D2,
            size: gpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 2,
            },
            mip_level_count: levels,
            sample_count: 1,
            format,
            usage: gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        gpu::util::TextureDataOrder::LayerMajor,
        &bytes,
    );
    tex.create_view(&gpu::TextureViewDescriptor {
        dimension: Some(gpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// The hotel's own stone, cloth and wear.
fn drawn(d: &gpu::Device, q: &gpu::Queue) -> [(String, gpu::TextureView); 2] {
    let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let size = [slabs::SIDE as u32; 2];
    let ((marble, loom), (cleft, scratches)) = rayon::join(
        || {
            rayon::join(
                || slabs::draw(slabs::marble, byte),
                || slabs::draw(slabs::loom, byte),
            )
        },
        || {
            rayon::join(
                || {
                    let height = slabs::draw(|u, v| [slabs::cleft(u, v)], |h| h);
                    slabs::slopes(&height, slabs::SIDE as f32 * 0.012)
                },
                || slabs::slopes(&slabs::scratches(), 1.2),
            )
        },
    );
    [
        (
            "surfaces".to_owned(),
            publish_layers(d, q, "surfaces", size, [marble, loom], Filter::Data),
        ),
        (
            "reliefs".to_owned(),
            publish_layers(d, q, "reliefs", size, [cleft, scratches], Filter::Normal),
        ),
    ]
}

fn upload_format(
    d: &gpu::Device,
    q: &gpu::Queue,
    name: &str,
    [w, h]: [u32; 2],
    levels: u32,
    format: gpu::TextureFormat,
    bytes: &[u8],
) -> gpu::TextureView {
    let tex = d.create_texture_with_data(
        q,
        &gpu::TextureDescriptor {
            label: Some(name),
            dimension: gpu::TextureDimension::D2,
            size: gpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            format,
            usage: gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        gpu::util::TextureDataOrder::LayerMajor,
        bytes,
    );
    tex.create_view(&Default::default())
}

pub fn album(d: &gpu::Device, q: &gpu::Queue) -> Result<gpu::TextureView> {
    // Pack the 960x960 darkroom print sheet in the upper half (0..1024) and the
    // two 504x704 painted portrait canvases in the lower half (1152..1856) with
    // edge-replicated mip gutters, reusing binding 13 with zero new texture slots.
    const W: usize = 1024;
    const H: usize = 2048;
    const PORT_Y: usize = 1152;
    let sheet = image::load_from_memory(include_bytes!("album.png"))?.to_rgba8();
    let portraits = image::load_from_memory(include_bytes!("portraits.jpg"))?.to_rgba8();
    let (sw, sh) = (sheet.width() as usize, sheet.height() as usize);
    let (pw, ph) = (portraits.width() as usize, portraits.height() as usize);
    let sraw = sheet.as_raw();
    let praw = portraits.as_raw();

    let mut rgba = vec![0u8; W * H * 4];
    for y in 0..1024 {
        let sy = y.min(sh - 1);
        for x in 0..W {
            let sx = x.min(sw - 1);
            let src = (sy * sw + sx) * 4;
            let dst = (y * W + x) * 4;
            let g = sraw[src];
            rgba[dst..dst + 4].copy_from_slice(&[g, g, g, 255]);
        }
    }
    for y in 1024..H {
        let py = y.saturating_sub(PORT_Y).min(ph - 1);
        let src_row = py * pw * 4;
        let dst_row = y * W * 4;
        let copy_w = pw.min(W);
        rgba[dst_row..dst_row + copy_w * 4].copy_from_slice(&praw[src_row..src_row + copy_w * 4]);
    }
    Ok(publish(
        d,
        q,
        "Silver gelatin",
        [W as u32, H as u32],
        rgba,
        Filter::Colour,
    ))
}

pub fn maps(d: &gpu::Device, q: &gpu::Queue, res: &Resources, wardrobe: &Wardrobe) -> Result<Maps> {
    let mut list = BTreeSet::new();
    for a in wardrobe.actors() {
        for p in &a.parts {
            // Hair is grown at load, from one sheet of strands.
            if !p.albedo.is_empty() && p.kind != "hair" {
                list.insert((p.albedo.clone(), false, false));
            }
            if let Some(n) = &p.normal {
                list.insert((n.clone(), true, false));
            }
        }
    }
    for name in ["deck_diff.jpg", "deck_nor_gl.jpg"] {
        list.insert((name.to_owned(), name.contains("_nor"), true));
    }
    // Stride through the sorted names so large portraits are shared
    // across workers. Bound decoded images without a barrier per batch.
    const STREAMS: usize = 8;
    let items: Vec<_> = list.into_iter().collect();
    let (file_maps, (drawn_maps, strands_entry)) = rayon::join(
        || {
            (0..STREAMS)
                .into_par_iter()
                .flat_map_iter(|i| items.iter().skip(i).step_by(STREAMS).enumerate())
                .map(|(n, (name, normal, room))| {
                    let dir = if *room { &res.materials } else { &res.wardrobe };
                    let view = load(d, q, &dir.join(name), *normal, *room)?;
                    // Release staging memory during loading, before allocating
                    // shadow maps and frame targets. Queue writes stay ordered.
                    if (n + 1).is_multiple_of(2) {
                        q.submit([]);
                    }
                    Ok((name.clone(), view))
                })
                .collect::<Result<Maps>>()
        },
        || {
            rayon::join(
                || drawn(d, q),
                || {
                    let (size, levels, strands) = crate::wardrobe::hair::sheet();
                    upload_format(
                        d,
                        q,
                        "Strands",
                        size,
                        levels,
                        gpu::TextureFormat::Rgba8Unorm,
                        &strands,
                    )
                },
            )
        },
    );
    let mut maps = file_maps?;
    maps.extend(drawn_maps);
    maps.insert("strands".into(), strands_entry);
    maps.insert(
        String::new(),
        upload_format(
            d,
            q,
            "white",
            [1, 1],
            1,
            gpu::TextureFormat::Rgba8UnormSrgb,
            &[255; 4],
        ),
    );
    maps.insert(
        "flat".into(),
        upload_format(
            d,
            q,
            "flat",
            [1, 1],
            1,
            gpu::TextureFormat::Rg8Unorm,
            &[128, 128],
        ),
    );
    q.submit([]);
    Ok(maps)
}

/// What a hair fibre lets through, in linear light: black, dark brown,
/// chestnut, auburn, fair and grey.
pub fn hair_tint(id: usize) -> [f32; 4] {
    const BLACK: [f32; 3] = [0.021, 0.016, 0.014];
    const DARK: [f32; 3] = [0.060, 0.034, 0.021];
    const CHESTNUT: [f32; 3] = [0.118, 0.056, 0.029];
    const AUBURN: [f32; 3] = [0.270, 0.088, 0.032];
    const FAIR: [f32; 3] = [0.420, 0.262, 0.132];
    const GREY: [f32; 3] = [0.215, 0.180, 0.146];
    let [r, g, b] = [
        CHESTNUT, DARK, BLACK, BLACK, AUBURN, BLACK, DARK, GREY, BLACK, GREY, BLACK, BLACK, FAIR,
        BLACK, CHESTNUT, DARK,
    ][id];
    [r, g, b, 1.]
}

pub fn fabric(p: &Part, id: usize) -> Paint {
    let shade = match p.kind.as_str() {
        "bridal" => 0xf6f0e6,
        "shoe" if id == 0 => 0xeae2d4,
        "dress" if id >= 8 => {
            if p.albedo.starts_with("1730") {
                0xc2c2c2
            } else {
                0xffffff
            }
        }
        "dress" => [0xb47184, 0x5facab, 0x846699, 0xd09759, 0x7d96c5][id / 2 % 5],
        "suit" if id == 2 => 0x73988a,
        _ => 0xffffff,
    };
    let tint = if p.kind == "hair" {
        hair_tint(id)
    } else {
        rgb(shade)
    };
    let (kind, rough) = match p.kind.as_str() {
        "skin" => (20., 0.58),
        "eye" => (21., 0.26),
        "hair" => (22., 0.55),
        "brow" => (26., 0.68),
        "lash" => (27., 0.58),
        "suit" if id == 2 => (29., 0.52),
        "bridal" => (23., 0.29),
        "dress" => (23., 0.44),
        "shoe" => (24., 0.31),
        _ => (25., 0.59),
    };
    Paint(tint, [rough, 0., 0., kind])
}

pub fn signs(d: &gpu::Device, q: &gpu::Queue) -> Result<gpu::TextureView> {
    use crate::{data::NAMES, hotel::SIGNS};
    let labels: Vec<_> = SIGNS.iter().chain(NAMES.iter()).copied().collect();
    const W: usize = 768;
    const H: usize = 128;
    let fonts = [
        "/System/Library/Fonts/Supplemental/Baskerville.ttc",
        "/System/Library/Fonts/Supplemental/Georgia.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSerif-Regular.ttf",
        "C:/Windows/Fonts/georgia.ttf",
    ];
    let font = fonts.iter().find_map(|p| {
        fontdue::Font::from_bytes(std::fs::read(p).ok()?, fontdue::FontSettings::default()).ok()
    });
    // Store only glyph coverage in R8Unorm (4x less VRAM); hotel.wgsl shades
    // the navy plaque, ivory lettering and crisp gold border analytically.
    let mut mask = vec![0u8; W * H * labels.len()];
    for (k, word) in labels.iter().enumerate() {
        let Some(f) = font.as_ref() else { continue };
        let letters = word
            .chars()
            .map(|c| f.rasterize(c, 70.))
            .collect::<Vec<_>>();
        let width = letters
            .iter()
            .map(|(m, _)| m.advance_width as usize + 17)
            .sum::<usize>();
        let mut u = (W - width) / 2 + 8;
        for (m, pixels) in letters {
            for (i, &px) in pixels.iter().enumerate() {
                if px == 0 {
                    continue;
                }
                let x = (u as i32 + m.xmin) as usize + i % m.width;
                let y = (89 - m.ymin - m.height as i32) as usize + i / m.width;
                let dst = (k * H + y) * W + x;
                mask[dst] = mask[dst].max(px);
            }
            u += m.advance_width as usize + 17;
        }
    }
    Ok(upload_format(
        d,
        q,
        "Plaques",
        [W as u32, (H * labels.len()) as u32],
        1,
        gpu::TextureFormat::R8Unorm,
        &mask,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &str, albedo: &str) -> Part {
        Part {
            kind: kind.into(),
            albedo: albedo.into(),
            normal: None,
            indices: 0,
        }
    }

    #[test]
    fn named_characters_and_non_dress_materials_keep_original_fabric_paint() {
        let mira = fabric(&part("bridal", ""), 0);
        assert_eq!(mira.0, rgb(0xf6f0e6));
        assert_eq!(mira.1, [0.29, 0., 0., 23.]);

        let tess = fabric(&part("dress", "1730-diffuse.jpg"), 4);
        assert_eq!(tess.0, rgb(0x846699));
        assert_eq!(tess.1, [0.44, 0., 0., 23.]);

        let inez = fabric(&part("dress", "1613-diffuse.jpg"), 6);
        assert_eq!(inez.0, rgb(0xd09759));
        assert_eq!(inez.1, [0.44, 0., 0., 23.]);

        let ada = fabric(&part("suit", "1739-diffuse.jpg"), 2);
        assert_eq!(ada.0, rgb(0x73988a));
        assert_eq!(ada.1, [0.52, 0., 0., 29.]);

        let bg_suit = fabric(&part("suit", "1317-diffuse.jpg"), 11);
        assert_eq!(bg_suit.0, rgb(0xffffff));
        assert_eq!(bg_suit.1, [0.59, 0., 0., 25.]);

        let skin = fabric(&part("skin", "skins-young_asian_female.jpg"), 8);
        assert_eq!(skin.0, rgb(0xffffff));
        assert_eq!(skin.1, [0.58, 0., 0., 20.]);

        let hair = fabric(&part("hair", "strands"), 8);
        assert_eq!(hair.0, hair_tint(8));
        assert_eq!(hair.1, [0.55, 0., 0., 22.]);
    }

    #[test]
    fn background_dresses_use_neutral_base_tint_for_single_pass_dyebath() {
        for (id, albedo, expected) in [
            (8, "1854-diffuse.jpg", 0xffffff),
            (10, "1730-diffuse.jpg", 0xc2c2c2),
            (12, "1613-diffuse.jpg", 0xffffff),
            (14, "1854-diffuse.jpg", 0xffffff),
        ] {
            let Paint(tint, params) = fabric(&part("dress", albedo), id);
            assert_eq!(tint, rgb(expected));
            assert_eq!(tint[0], tint[1]);
            assert_eq!(tint[1], tint[2]);
            assert_eq!(params, [0.44, 0., 0., 23.]);
        }
    }

    #[test]
    fn bc7_mode6_and_bc4_roundtrip_smooth_gradients_and_constants() {
        const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
        let decode_bc7_m6 = |bytes: [u8; 16]| -> [[u8; 4]; 16] {
            let bits = u128::from_le_bytes(bytes);
            assert_eq!(bits & 0x7f, 0x40, "expected mode 6");
            let mut pos = 7u32;
            let mut e0 = [0u32; 4];
            let mut e1 = [0u32; 4];
            for c in 0..4 {
                e0[c] = ((bits >> pos) & 0x7f) as u32;
                pos += 7;
                e1[c] = ((bits >> pos) & 0x7f) as u32;
                pos += 7;
            }
            let p0 = ((bits >> pos) & 1) as u32;
            pos += 1;
            let p1 = ((bits >> pos) & 1) as u32;
            pos += 1;
            for c in 0..4 {
                e0[c] = (e0[c] << 1) | p0;
                e1[c] = (e1[c] << 1) | p1;
            }
            let mut out = [[0u8; 4]; 16];
            for (k, px) in out.iter_mut().enumerate() {
                let nb = if k == 0 { 3 } else { 4 };
                let idx = ((bits >> pos) & ((1 << nb) - 1)) as usize;
                pos += nb;
                let w = W4[idx];
                for c in 0..4 {
                    px[c] = (((64 - w) * e0[c] + w * e1[c] + 32) >> 6) as u8;
                }
            }
            out
        };
        let opaque = [[100, 152, 204, 255]; 16];
        assert_eq!(decode_bc7_m6(encode_bc7_mode6_block(&opaque)), opaque);
        let grad: [[u8; 4]; 16] = std::array::from_fn(|i| {
            let t = i as u8;
            [40 + t * 12, 80 + t * 8, 220 - t * 6, 255 - t * 10]
        });
        let dec = decode_bc7_m6(encode_bc7_mode6_block(&grad));
        for (a, b) in grad.iter().zip(&dec) {
            for c in 0..4 {
                assert!((a[c] as i32 - b[c] as i32).abs() <= 4, "{a:?} vs {b:?}");
            }
        }
        let flat = [[123u8, 45, 200, 180]; 16];
        let dec_flat = decode_bc7_m6(encode_bc7_mode6_block(&flat));
        for (a, b) in flat.iter().zip(&dec_flat) {
            for c in 0..4 {
                assert!((a[c] as i32 - b[c] as i32).abs() <= 1, "{a:?} vs {b:?}");
            }
        }
        // Dark opaque gradient with all-even RGB must keep decoded alpha == 255
        // so clothDepth's alpha < 1.0 discard never loses opaque depth casters.
        let dark_opaque: [[u8; 4]; 16] = std::array::from_fn(|i| {
            let v = (i as u8) * 2;
            [v, v + 4, v + 8, 255]
        });
        let dec_opaque = decode_bc7_m6(encode_bc7_mode6_block(&dark_opaque));
        for px in &dec_opaque {
            assert_eq!(px[3], 255, "opaque texel lost alpha=255: {px:?}");
        }
        // Bright fully transparent block with all-odd RGB must keep alpha == 0.
        let clear_bright: [[u8; 4]; 16] = std::array::from_fn(|i| {
            let v = 255 - (i as u8) * 2;
            [v, v.saturating_sub(2), v.saturating_sub(4), 0]
        });
        let dec_clear = decode_bc7_m6(encode_bc7_mode6_block(&clear_bright));
        for px in &dec_clear {
            assert_eq!(px[3], 0, "transparent texel lost alpha=0: {px:?}");
        }
        // Linear mipmap must be brighter than naive gamma-space average on black/white check.
        let check = [
            0u8, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ];
        let (mip, nw, nh) = downsample_mip(&check, 2, 2, false);
        assert_eq!((nw, nh), (1, 1));
        assert!(
            (185..=190).contains(&mip[0]),
            "linear 0.5 in sRGB is ~188, got {}",
            mip[0]
        );
    }
}
