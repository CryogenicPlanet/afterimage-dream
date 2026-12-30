//! Load each material map once, with smooth mip transitions at reception distance.
use crate::{
    data::Resources,
    geometry::{Paint, rgb},
    wardrobe::{Part, Wardrobe},
};
use anyhow::{Context, Result};
use image::imageops::{self, FilterType};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use wgpu::{self as gpu, util::DeviceExt};

pub type Maps = BTreeMap<String, gpu::TextureView>;

fn load(d: &gpu::Device, q: &gpu::Queue, path: &Path, normal: bool) -> Result<gpu::TextureView> {
    let image = image::open(path).with_context(|| format!("reading {}", path.display()))?;
    let limit = if path.to_string_lossy().contains("skins-") {
        1536
    } else {
        1024
    };
    let mut pixels = if image.width().max(image.height()) > limit {
        image.thumbnail(limit, limit).to_rgba8()
    } else {
        image.to_rgba8()
    };
    let (w, h) = pixels.dimensions();
    let mut bytes = Vec::with_capacity(w as usize * h as usize * 6);
    let mut levels = 0;
    loop {
        bytes.extend_from_slice(pixels.as_raw());
        levels += 1;
        let (w, h) = pixels.dimensions();
        if w == 1 && h == 1 {
            break;
        }
        pixels = imageops::resize(
            &pixels,
            (w / 2).max(1),
            (h / 2).max(1),
            FilterType::Triangle,
        );
    }
    Ok(upload(
        d,
        q,
        path.to_str().unwrap_or("texture"),
        [w, h],
        levels,
        normal,
        &bytes,
    ))
}
fn upload(
    d: &gpu::Device,
    q: &gpu::Queue,
    name: &str,
    [w, h]: [u32; 2],
    levels: u32,
    normal: bool,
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
            format: if normal {
                gpu::TextureFormat::Rgba8Unorm
            } else {
                gpu::TextureFormat::Rgba8UnormSrgb
            },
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
    let sheet = image::load_from_memory(include_bytes!("album.png"))?.to_rgba8();
    Ok(upload(
        d,
        q,
        "Silver gelatin",
        [sheet.width(), sheet.height()],
        1,
        false,
        sheet.as_raw(),
    ))
}

pub fn maps(d: &gpu::Device, q: &gpu::Queue, res: &Resources, wardrobe: &Wardrobe) -> Result<Maps> {
    let mut list = BTreeSet::new();
    for a in wardrobe.actors() {
        for p in &a.parts {
            if !p.albedo.is_empty() {
                list.insert((p.albedo.clone(), false, false));
            }
            if let Some(n) = &p.normal {
                list.insert((n.clone(), true, false));
            }
        }
    }
    for name in [
        "maker_marble_albedo.png",
        "maker_marble_normal.png",
        "maker_stone_wall_albedo.png",
        "maker_stone_wall_normal.png",
        "deck_diff.jpg",
        "deck_nor_gl.jpg",
    ] {
        list.insert((name.to_owned(), name.contains("_nor"), true));
    }
    let mut maps: Maps = list
        .into_par_iter()
        .map(|(name, normal, room)| {
            let dir = if room { &res.materials } else { &res.wardrobe };
            let view = load(d, q, &dir.join(&name), normal)?;
            Ok((name, view))
        })
        .collect::<Result<_>>()?;
    maps.insert(
        String::new(),
        upload(d, q, "white", [1, 1], 1, false, &[255; 4]),
    );
    maps.insert(
        "flat".into(),
        upload(d, q, "flat", [1, 1], 1, true, &[128, 128, 255, 255]),
    );
    Ok(maps)
}

pub fn fabric(p: &Part, id: usize) -> Paint {
    let shade = match p.kind.as_str() {
        "hair" => [
            0x522a16, 0x51322a, 0x2c1a21, 0x2c2022, 0x9c552f, 0x241920, 0x462d29, 0x3a272b,
            0x342326, 0xa99d8c, 0x2f1e22, 0x211a22, 0x9e663e, 0x271924, 0x76512f, 0x653d2b,
        ][id],
        "bridal" => 0xf2e5d2,
        "dress" if id >= 8 => {
            if p.albedo.starts_with("1730") {
                0xc2c2c2
            } else {
                0xffffff
            }
        }
        "dress" => [0xb47184, 0x5facab, 0x846699, 0xd09759, 0x7d96c5][id / 2 % 5],
        "suit" => match id {
            2 => 0x73988a,
            11 => 0xc7796d,
            15 => 0x78a781,
            _ => 0xffffff,
        },
        _ => 0xffffff,
    };
    let mut tint = rgb(shade);
    if p.kind == "hair" {
        for c in &mut tint[..3] {
            *c = *c * 0.76 + 0.24;
        }
    }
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
    let mut rgba = vec![0; W * H * labels.len() * 4];
    for (k, word) in labels.iter().enumerate() {
        for i in 0..W * H {
            let (x, y) = (i % W, i / W);
            let edge = x.min(W - 1 - x).min(y.min(H - 1 - y));
            let base = if (6..9).contains(&edge) {
                [166, 122, 73, 255]
            } else {
                [13, 24, 43, 255]
            };
            let start = (k * W * H + i) * 4;
            rgba[start..start + 4].copy_from_slice(&base);
        }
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
                let start = ((k * H + y) * W + x) * 4;
                for (j, c) in [255., 229., 195.].into_iter().enumerate() {
                    let old = rgba[start + j] as f32;
                    rgba[start + j] = (old + (c - old) * px as f32 / 255.) as u8;
                }
            }
            u += m.advance_width as usize + 17;
        }
    }
    Ok(upload(
        d,
        q,
        "Plaques",
        [W as u32, (H * labels.len()) as u32],
        1,
        false,
        &rgba,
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
        assert_eq!(mira.0, rgb(0xf2e5d2));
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
        assert_eq!(bg_suit.0, rgb(0xc7796d));
        assert_eq!(bg_suit.1, [0.59, 0., 0., 25.]);

        let skin = fabric(&part("skin", "skins-young_asian_female.jpg"), 8);
        assert_eq!(skin.0, rgb(0xffffff));
        assert_eq!(skin.1, [0.58, 0., 0., 20.]);

        let hair = fabric(&part("hair", "hair-ponytail01.png"), 8);
        let expected_hair = rgb(0x342326);
        for c in 0..3 {
            assert!((hair.0[c] - (expected_hair[c] * 0.76 + 0.24)).abs() < 1e-6);
        }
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
}
