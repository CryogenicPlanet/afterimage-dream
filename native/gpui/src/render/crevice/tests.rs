use super::*;
use dream_scenery::{Asset, Part, Vertex};
use std::f32::consts::{PI, TAU};

fn solid_part(vertices: Vec<Vertex>, indices: Vec<u32>) -> Part {
    Part {
        material: "stone".into(),
        color: [0.8, 0.8, 0.8, 1.0],
        roughness: 0.5,
        metal: 0.0,
        emission: 0.0,
        vertices,
        indices,
    }
}

fn vtx(position: [f32; 3], normal: [f32; 3]) -> Vertex {
    Vertex {
        position,
        normal,
        uv: [0.0, 0.0],
    }
}

fn grid_plane(
    nx: usize,
    nz: usize,
    origin: [f32; 3],
    u_axis: [f32; 3],
    v_axis: [f32; 3],
    normal: [f32; 3],
) -> Part {
    let mut vertices = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut indices = Vec::with_capacity(nx * nz * 6);
    for j in 0..=nz {
        let v = j as f32 / nz as f32;
        for i in 0..=nx {
            let u = i as f32 / nx as f32;
            let p = [
                origin[0] + u_axis[0] * u + v_axis[0] * v,
                origin[1] + u_axis[1] * u + v_axis[1] * v,
                origin[2] + u_axis[2] * u + v_axis[2] * v,
            ];
            vertices.push(vtx(p, normal));
            if i < nx && j < nz {
                let a = (j * (nx + 1) + i) as u32;
                let b = a + (nx + 1) as u32;
                indices.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
    solid_part(vertices, indices)
}

fn uv_sphere(radius: f32, segs: usize, rings: usize) -> Part {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for j in 0..=rings {
        let t = (j as f32 / rings as f32 - 0.5) * PI;
        let (st, ct) = t.sin_cos();
        for i in 0..=segs {
            let a = i as f32 / segs as f32 * TAU;
            let (sa, ca) = a.sin_cos();
            let n = [sa * ct, st, ca * ct];
            let p = [n[0] * radius, n[1] * radius, n[2] * radius];
            vertices.push(vtx(p, n));
            if i < segs && j < rings {
                let k = (j * (segs + 1) + i) as u32;
                let m = k + (segs + 1) as u32;
                indices.extend_from_slice(&[k, k + 1, m, m, k + 1, m + 1]);
            }
        }
    }
    solid_part(vertices, indices)
}

#[test]
fn empty_and_malformed_assets_are_safe() {
    assert!(exposure(&Asset::default()).is_empty());

    let bad = Asset {
        parts: vec![
            solid_part(
                vec![
                    vtx([f32::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]),
                    vtx([0.0, f32::INFINITY, 0.0], [0.0, 0.0, 0.0]),
                    vtx([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
                ],
                vec![0, 1, 2, 99, 100, 101, 2],
            ),
            solid_part(vec![], vec![0, 1, 2]),
        ],
        boxes: vec![],
    };
    let out = exposure(&bad);
    assert_eq!(out.len(), 3);
    assert!(
        out.iter()
            .all(|&x| x.is_finite() && (0.0..=1.0).contains(&x))
    );
}

#[test]
fn smooth_convex_sphere_does_not_self_darken() {
    let asset = Asset {
        parts: vec![uv_sphere(0.4, 32, 16)],
        boxes: vec![],
    };
    let out = exposure(&asset);
    assert_eq!(out.len(), asset.parts[0].vertices.len());
    let min_v = out.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(min_v > 0.999, "convex sphere self-darkened: min={min_v}");
}

#[test]
fn l_join_darkens_crease_and_stays_open_away_from_wall() {
    let floor = grid_plane(
        20,
        10,
        [0.0, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    // 2-triangle wall verifies large-triangle subdivision.
    let wall = grid_plane(
        1,
        1,
        [0.0, 0.0, -0.5],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    );
    let asset = Asset {
        parts: vec![floor, wall],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let mid_row = 5 * 21;
    let at_crease = out[mid_row];
    let near_wall = out[mid_row + 1];
    let mid_range = out[mid_row + 2];
    let far_open = out[mid_row + 10];

    assert!(at_crease < 0.78, "crease not darkened enough: {at_crease}");
    assert!(at_crease > 0.25, "crease crushed too dark: {at_crease}");
    assert!(
        near_wall > at_crease && near_wall < 0.95,
        "near_wall={near_wall} crease={at_crease}"
    );
    assert!(
        mid_range > near_wall,
        "not monotonic: near={near_wall} mid={mid_range}"
    );
    assert!(far_open > 0.999, "open floor darkened: {far_open}");
}

#[test]
fn two_sided_sheet_does_not_self_darken_and_shades_surface_below() {
    let floor = grid_plane(
        10,
        10,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let sheet = grid_plane(
        4,
        4,
        [-0.2, 0.03, -0.2],
        [0.4, 0.0, 0.0],
        [0.0, 0.0, 0.4],
        [0.0, 1.0, 0.0],
    );
    let asset = Asset {
        parts: vec![floor, sheet],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let floor_center = out[5 * 11 + 5];
    let floor_corner = out[0];
    let sheet_start = asset.parts[0].vertices.len();
    let sheet_min = out[sheet_start..]
        .iter()
        .copied()
        .fold(f32::INFINITY, f32::min);

    assert!(
        floor_center < 0.70,
        "sheet did not shade floor below: {floor_center}"
    );
    assert!(
        floor_corner > 0.99,
        "open floor corner darkened: {floor_corner}"
    );
    assert!(
        sheet_min > 0.999,
        "top of hovering sheet self-darkened: {sheet_min}"
    );
}

#[test]
fn back_to_back_two_sided_sheet_does_not_self_darken() {
    let front = grid_plane(
        6,
        6,
        [-0.3, 0.0, -0.3],
        [0.6, 0.0, 0.0],
        [0.0, 0.0, 0.6],
        [0.0, 1.0, 0.0],
    );
    let back = grid_plane(
        6,
        6,
        [-0.3, 0.0, 0.3],
        [0.6, 0.0, 0.0],
        [0.0, 0.0, -0.6],
        [0.0, -1.0, 0.0],
    );
    let asset = Asset {
        parts: vec![front, back],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let min_v = out.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(
        min_v > 0.999,
        "back-to-back sheet self-darkened: min={min_v}"
    );
}

#[test]
fn emissive_or_transparent_parts_do_not_falsely_blacken_neighbors() {
    let floor = grid_plane(
        10,
        10,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let mut flame = grid_plane(
        2,
        2,
        [-0.1, 0.02, -0.1],
        [0.2, 0.0, 0.0],
        [0.0, 0.0, 0.2],
        [0.0, 1.0, 0.0],
    );
    flame.material = "flame".into();
    flame.emission = 3.5;
    let asset = Asset {
        parts: vec![floor, flame],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let floor_center = out[5 * 11 + 5];
    assert!(floor_center > 0.99, "flame darkened floor: {floor_center}");
}

fn bevel_box(size: [f32; 3], bevel: f32) -> Part {
    let segs = 24;
    let rings = 14;
    let p_exp = (size[0].min(size[1]).min(size[2]) / bevel.max(1e-3)).clamp(2.0, 12.0);
    let e = 2.0 / p_exp;
    let pows = |x: f32, k: f32| x.abs().powf(k).copysign(x);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for j in 0..=rings {
        let t = (j as f32 / rings as f32 - 0.5) * PI;
        let (st, ct) = t.sin_cos();
        for i in 0..=segs {
            let a = i as f32 / segs as f32 * TAU;
            let (sa, ca) = a.sin_cos();
            let sx = pows(ct, e) * pows(sa, e);
            let sy = pows(st, e);
            let sz = pows(ct, e) * pows(ca, e);
            let p = [sx * size[0] * 0.5, sy * size[1] * 0.5, sz * size[2] * 0.5];
            let nx = pows(ct, 2.0 - e) * pows(sa, 2.0 - e) / (size[0] * 0.5);
            let ny = pows(st, 2.0 - e) / (size[1] * 0.5);
            let nz = pows(ct, 2.0 - e) * pows(ca, 2.0 - e) / (size[2] * 0.5);
            let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-8);
            vertices.push(vtx(p, [nx / l, ny / l, nz / l]));
            if i < segs && j < rings {
                let k = (j * (segs + 1) + i) as u32;
                let m = k + (segs + 1) as u32;
                indices.extend_from_slice(&[k, k + 1, m, m, k + 1, m + 1]);
            }
        }
    }
    solid_part(vertices, indices)
}

#[test]
fn bevelled_convex_box_retains_bright_silhouette() {
    let asset = Asset {
        parts: vec![bevel_box([0.5, 0.4, 0.3], 0.04)],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let min_v = out.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(
        min_v > 0.995,
        "bevelled convex box self-darkened: min={min_v}"
    );
}

#[test]
fn zero_normals_recover_via_face_normals_and_order_matches_parts() {
    let mut floor = grid_plane(
        12,
        6,
        [0.0, 0.0, -0.3],
        [0.6, 0.0, 0.0],
        [0.0, 0.0, 0.6],
        [0.0, 0.0, 0.0], // intentionally zeroed
    );
    // Flip winding so CCW cross product points +Y.
    for tri in floor.indices.as_chunks_mut::<3>().0 {
        tri.swap(1, 2);
    }
    let mut wall = grid_plane(
        4,
        4,
        [0.0, 0.0, -0.3],
        [0.0, 0.6, 0.0],
        [0.0, 0.0, 0.6],
        [0.0, 0.0, 0.0], // intentionally zeroed
    );
    for tri in wall.indices.as_chunks_mut::<3>().0 {
        // +Y x +Z = +X already points toward the floor.
        let _ = tri;
    }
    let n_floor = floor.vertices.len();
    let n_wall = wall.vertices.len();
    let asset = Asset {
        parts: vec![floor, wall],
        boxes: vec![],
    };
    let out = exposure(&asset);
    assert_eq!(out.len(), n_floor + n_wall);
    let mid_row = 3 * 13;
    assert!(
        out[mid_row] < 0.80 && out[mid_row + 12] > 0.99,
        "fallback normals failed: crease={} far={}",
        out[mid_row],
        out[mid_row + 12]
    );
}

#[test]
fn respects_small_cm_scale_without_over_darkening() {
    // 8 cm L-join: contact radius should scale down (~1.8 cm), not stay 16 cm.
    let s = 0.08f32;
    let floor = grid_plane(
        16,
        6,
        [0.0, 0.0, -0.5 * s],
        [s, 0.0, 0.0],
        [0.0, 0.0, s],
        [0.0, 1.0, 0.0],
    );
    let wall = grid_plane(
        4,
        4,
        [0.0, 0.0, -0.5 * s],
        [0.0, s, 0.0],
        [0.0, 0.0, s],
        [1.0, 0.0, 0.0],
    );
    let asset = Asset {
        parts: vec![floor, wall],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let row = 3 * 17;
    assert!(out[row] < 0.80, "8cm crease not darkened: {}", out[row]);
    assert!(
        out[row + 16] > 0.999,
        "8cm far edge darkened (radius did not scale): {}",
        out[row + 16]
    );
}

#[test]
fn deterministic_output_across_calls() {
    let floor = grid_plane(
        12,
        12,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let ball = uv_sphere(0.18, 16, 10);
    let asset = Asset {
        parts: vec![floor, ball],
        boxes: vec![],
    };
    let a = exposure(&asset);
    let b = exposure(&asset);
    assert_eq!(a, b);
}

fn opaque_mesh_for(asset: &Asset) -> crate::geometry::Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for part in &asset.parts {
        if crate::geometry::translucent(part) {
            continue;
        }
        let base = vertices.len() as u32;
        for v in &part.vertices {
            vertices.push(crate::geometry::Vertex {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                tint: part.color,
                params: [part.roughness, part.metal, part.emission, 100.0],
            });
        }
        indices.extend(part.indices.iter().map(|i| i + base));
    }
    crate::geometry::Mesh {
        vertices,
        indices,
        ..Default::default()
    }
}

fn reset_thread_cache() {
    EXPOSURE_CACHE.with_borrow_mut(|c| {
        *c = ExposureCache::new(CACHE_MAX_ENTRIES, CACHE_MAX_BYTES);
    });
}

fn thread_cache_stats() -> (usize, usize, u64, u64) {
    EXPOSURE_CACHE.with_borrow(|c| (c.entries.len(), c.bytes, c.hits, c.misses))
}

#[test]
fn translucent_and_luminous_materials_attenuate_occlusion() {
    let floor = grid_plane(
        10,
        10,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let sheet_with = |material: &str, alpha: f32, emission: f32| {
        let mut p = grid_plane(
            4,
            4,
            [-0.2, 0.03, -0.2],
            [0.4, 0.0, 0.0],
            [0.0, 0.0, 0.4],
            [0.0, 1.0, 0.0],
        );
        p.material = material.into();
        p.color[3] = alpha;
        p.emission = emission;
        p
    };
    let center_of = |occluder: Part| {
        let asset = Asset {
            parts: vec![floor.clone(), occluder],
            boxes: vec![],
        };
        exposure(&asset)[5 * 11 + 5]
    };

    let stone = center_of(sheet_with("stone", 1.0, 0.0));
    let glass = center_of(sheet_with("blown glass", 0.43, 0.0));
    let fibre = center_of(sheet_with("light fibre", 0.72, 0.0));
    let prism = center_of(sheet_with("diffraction glass", 0.64, 0.0));
    let opal = center_of(sheet_with("fire opal", 0.69, 0.1));

    assert!(stone < 0.70, "stone baseline too bright: {stone}");
    assert!(
        glass > 0.88 && glass > stone + 0.25,
        "blown glass too dark: glass={glass} stone={stone}"
    );
    assert!(
        fibre > 0.90 && fibre > stone + 0.25,
        "light fibre too dark: fibre={fibre} stone={stone}"
    );
    assert!(
        prism > 0.84 && prism > stone + 0.20,
        "prism too dark: prism={prism} stone={stone}"
    );
    assert!(
        opal > 0.80 && opal > stone + 0.18,
        "fire opal too dark: opal={opal} stone={stone}"
    );
}

#[test]
fn pack_skips_translucent_receivers_and_preserves_opaque_order() {
    reset_thread_cache();
    let floor = grid_plane(
        12,
        12,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let mut glass = grid_plane(
        6,
        6,
        [-0.2, 0.05, -0.2],
        [0.4, 0.0, 0.0],
        [0.0, 0.0, 0.4],
        [0.0, 1.0, 0.0],
    );
    glass.material = "blown glass".into();
    glass.color[3] = 0.43;

    let wall = grid_plane(
        8,
        8,
        [0.0, 0.0, -0.4],
        [0.0, 0.8, 0.0],
        [0.0, 0.0, 0.8],
        [1.0, 0.0, 0.0],
    );
    let mut fibre = grid_plane(
        6,
        6,
        [-0.1, 0.12, -0.1],
        [0.2, 0.0, 0.0],
        [0.0, 0.0, 0.2],
        [0.0, 1.0, 0.0],
    );
    fibre.material = "light fibre".into();
    fibre.color[3] = 0.72;

    // Material-based translucency even with alpha == 1.0 (matches geometry::translucent).
    let mut flame = grid_plane(
        3,
        3,
        [0.1, 0.04, 0.1],
        [0.1, 0.0, 0.0],
        [0.0, 0.0, 0.1],
        [0.0, 1.0, 0.0],
    );
    flame.material = "flame".into();
    flame.color[3] = 1.0;

    let ledge = grid_plane(
        6,
        6,
        [0.02, 0.25, -0.2],
        [0.3, 0.0, 0.0],
        [0.0, 0.0, 0.4],
        [0.0, 1.0, 0.0],
    );

    let asset = Asset {
        parts: vec![floor, glass.clone(), wall, fibre, flame, ledge],
        boxes: vec![],
    };
    let full = exposure(&asset);
    let mut mesh = opaque_mesh_for(&asset);
    pack(&asset, &mut mesh);

    let mut expected = Vec::new();
    let mut offset = 0;
    for part in &asset.parts {
        let end = offset + part.vertices.len();
        if !crate::geometry::translucent(part) {
            expected.extend_from_slice(&full[offset..end]);
        }
        offset = end;
    }
    assert_eq!(mesh.vertices.len(), expected.len());
    for (i, (v, &light)) in mesh.vertices.iter().zip(expected.iter()).enumerate() {
        assert_eq!(
            v.tint[3],
            -1.0 - light,
            "mismatch at opaque vertex {i}: got {}, expected {}",
            v.tint[3],
            -1.0 - light
        );
    }

    // Pure translucent asset does no work and populates no cache entry.
    reset_thread_cache();
    let glass_only = Asset {
        parts: vec![glass],
        boxes: vec![],
    };
    let mut empty_mesh = opaque_mesh_for(&glass_only);
    assert!(empty_mesh.vertices.is_empty());
    pack(&glass_only, &mut empty_mesh);
    assert_eq!(thread_cache_stats(), (0, 0, 0, 0));
}

#[test]
fn cache_skips_tiny_assets_and_tracks_geometry_normals_parts_and_weights() {
    reset_thread_cache();
    // Tiny object (< 256 opaque verts and < 256 tris) bypasses cache entirely.
    let tiny = Asset {
        parts: vec![grid_plane(
            4,
            4,
            [-0.2, 0.0, -0.2],
            [0.4, 0.0, 0.0],
            [0.0, 0.0, 0.4],
            [0.0, 1.0, 0.0],
        )],
        boxes: vec![],
    };
    let mut tiny_mesh = opaque_mesh_for(&tiny);
    pack(&tiny, &mut tiny_mesh);
    assert_eq!(thread_cache_stats(), (0, 0, 0, 0));

    // Cache-eligible asset (>= 256 verts).
    let base_floor = grid_plane(
        18,
        18,
        [-0.5, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let base_wall = grid_plane(
        6,
        6,
        [0.0, 0.0, -0.3],
        [0.0, 0.5, 0.0],
        [0.0, 0.0, 0.6],
        [1.0, 0.0, 0.0],
    );
    let asset = Asset {
        parts: vec![base_floor.clone(), base_wall.clone()],
        boxes: vec![],
    };

    let mut mesh1 = opaque_mesh_for(&asset);
    pack(&asset, &mut mesh1);
    let (entries, bytes, hits, misses) = thread_cache_stats();
    assert_eq!((entries, hits, misses), (1, 0, 1));
    assert!(bytes > 0 && bytes <= CACHE_MAX_BYTES);

    // Identical repack hits cache and writes identical values.
    let mut mesh2 = opaque_mesh_for(&asset);
    pack(&asset, &mut mesh2);
    assert_eq!(thread_cache_stats().2, 1);
    for (a, b) in mesh1.vertices.iter().zip(mesh2.vertices.iter()) {
        assert_eq!(a.tint[3], b.tint[3]);
    }

    // Cosmetic-only change (RGB, roughness, metal, UV, boxes) still hits cache.
    let mut recolored = asset.clone();
    recolored.parts[0].color = [0.2, 0.4, 0.9, 1.0];
    recolored.parts[0].roughness = 0.9;
    recolored.parts[0].metal = 0.8;
    recolored.parts[0].vertices[0].uv = [0.5, 0.75];
    recolored.boxes.push([0.0; 6]);
    let mut mesh3 = opaque_mesh_for(&recolored);
    pack(&recolored, &mut mesh3);
    assert_eq!(thread_cache_stats().2, 2);

    // Vertex position change must miss.
    let mut moved = asset.clone();
    moved.parts[1].vertices[0].position[0] += 0.01;
    pack(&moved, &mut opaque_mesh_for(&moved));
    assert_eq!(thread_cache_stats().3, 2);

    // Vertex normal change must miss.
    let mut tilted = asset.clone();
    tilted.parts[0].vertices[0].normal = [0.0, 0.8, 0.6];
    pack(&tilted, &mut opaque_mesh_for(&tilted));
    assert_eq!(thread_cache_stats().3, 3);

    // Caster weight change (material/emission) must miss.
    let mut glowing = asset.clone();
    glowing.parts[1].emission = 2.0;
    pack(&glowing, &mut opaque_mesh_for(&glowing));
    assert_eq!(thread_cache_stats().3, 4);

    // Part structure change (splitting/reordering with same concatenated verts) must miss.
    let mut restructured = asset.clone();
    restructured.parts.push(solid_part(vec![], vec![]));
    pack(&restructured, &mut opaque_mesh_for(&restructured));
    assert_eq!(thread_cache_stats().3, 5);
}

#[test]
fn cache_enforces_entry_count_and_byte_limits_with_lru() {
    let key = |id: u64| CacheKey {
        h0: id,
        h1: id ^ 0x55aa,
        parts: 1,
        opaque_verts: 8,
        total_verts: 8,
        total_indices: 12,
    };

    // Count limit + LRU promotion.
    let mut by_count = ExposureCache::new(2, 1024 * 1024);
    by_count.insert(key(1), vec![0.1; 8].into_boxed_slice());
    by_count.insert(key(2), vec![0.2; 8].into_boxed_slice());
    assert!(by_count.get(key(1)).is_some()); // promote key(1), key(2) is LRU
    by_count.insert(key(3), vec![0.3; 8].into_boxed_slice());
    assert_eq!(by_count.entries.len(), 2);
    assert!(by_count.get(key(1)).is_some());
    assert!(by_count.get(key(2)).is_none());
    assert!(by_count.get(key(3)).is_some());

    // Byte limit + oversized entry refusal without wiping existing entries.
    let entry_size = std::mem::size_of::<CacheEntry>() + 32 * std::mem::size_of::<f32>();
    let mut by_bytes = ExposureCache::new(64, entry_size * 2 + 8);
    by_bytes.insert(key(10), vec![0.5; 32].into_boxed_slice());
    by_bytes.insert(key(11), vec![0.6; 32].into_boxed_slice());
    assert_eq!(by_bytes.entries.len(), 2);
    assert!(by_bytes.bytes <= by_bytes.max_bytes);
    // Inserting a 3rd evicts key(10) to stay within byte cap.
    by_bytes.insert(key(12), vec![0.7; 32].into_boxed_slice());
    assert_eq!(by_bytes.entries.len(), 2);
    assert!(by_bytes.bytes <= by_bytes.max_bytes);
    assert!(by_bytes.get(key(10)).is_none());
    // Oversized entry (> max_bytes) is ignored without evicting live entries.
    by_bytes.insert(key(99), vec![0.9; 256].into_boxed_slice());
    assert_eq!(by_bytes.entries.len(), 2);
    assert!(by_bytes.get(key(11)).is_some());
    assert!(by_bytes.get(key(12)).is_some());
}

#[test]
fn large_multipart_asset_does_not_drop_late_parts_on_surfel_overflow() {
    // 28 large subdivided floors stacked with vertical gaps produce > 6,000
    // fine surfel cells (exceeding MAX_SURFELS=5120) before the final L-join.
    let mut parts = Vec::new();
    for i in 0..28 {
        let y = 0.5 + i as f32 * 0.14;
        parts.push(grid_plane(
            20,
            20,
            [-2.0, y, -2.0],
            [4.0, 0.0, 0.0],
            [0.0, 0.0, 4.0],
            [0.0, 1.0, 0.0],
        ));
    }
    // Late L-join well separated from the stack above.
    let late_floor = grid_plane(
        16,
        8,
        [0.0, 0.0, -0.4],
        [0.8, 0.0, 0.0],
        [0.0, 0.0, 0.8],
        [0.0, 1.0, 0.0],
    );
    let late_wall = grid_plane(
        1,
        1,
        [0.0, 0.0, -0.4],
        [0.0, 0.4, 0.0],
        [0.0, 0.0, 0.8],
        [1.0, 0.0, 0.0],
    );
    let late_floor_offset: usize = parts.iter().map(|p| p.vertices.len()).sum();
    parts.push(late_floor);
    parts.push(late_wall);

    let asset = Asset {
        parts,
        boxes: vec![],
    };
    let out = exposure(&asset);
    let row = late_floor_offset + 4 * 17;
    let crease = out[row];
    let open = out[row + 16];
    assert!(
        crease < 0.82,
        "late part lost AO after surfel overflow: crease={crease} open={open}"
    );
    assert!(open > 0.96, "late part open floor darkened: open={open}");
}

#[test]
fn large_multipart_asset_preserves_subdivision_for_late_parts() {
    // 24 oversized 2-triangle panels would exhaust a naive global split budget
    // before reaching the late 2-triangle wall at the end.
    let mut parts = Vec::new();
    for i in 0..24 {
        let z = -3.0 + i as f32 * 0.25;
        parts.push(grid_plane(
            1,
            1,
            [-3.0, 1.0, z],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 1.0],
        ));
    }
    let late_floor = grid_plane(
        16,
        8,
        [1.0, 0.0, -0.5],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let late_wall = grid_plane(
        1,
        1,
        [1.0, 0.0, -0.5],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    );
    let late_floor_offset: usize = parts.iter().map(|p| p.vertices.len()).sum();
    parts.push(late_floor);
    parts.push(late_wall);

    let asset = Asset {
        parts,
        boxes: vec![],
    };
    let out = exposure(&asset);
    let row = late_floor_offset + 4 * 17;
    let crease = out[row];
    let near = out[row + 1];
    let open = out[row + 16];
    assert!(
        crease < 0.80,
        "late 2-tri wall starved of splits: crease={crease} near={near} open={open}"
    );
    assert!(open > 0.99, "late open floor darkened: open={open}");
}

#[test]
fn dense_mesh_vertex_cache_avoids_coarse_quantisation_steps() {
    // > 12,000 vertices triggers the internal spatial+normal vertex cache.
    // Verify fine spatial steps (no 2.5 cm flat plateaus) and fine normal
    // resolution (no 41-deg normal-bin discontinuity seams).
    let floor = grid_plane(
        120,
        105,
        [0.0, 0.0, -0.5],
        [0.6, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
    );
    let wall = grid_plane(
        2,
        2,
        [0.0, 0.0, -0.5],
        [0.0, 0.6, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    );
    assert!(floor.vertices.len() > VERTEX_CACHE_THRESHOLD);
    let asset = Asset {
        parts: vec![floor, wall],
        boxes: vec![],
    };
    let out = exposure(&asset);
    let row = 52 * 121;
    // Steps are 5 mm apart starting at 5 mm from the wall: all 5 consecutive
    // samples must strictly increase (a 2.5 cm voxel collapses 4-5 steps flat).
    let vals: Vec<f32> = (1..=6).map(|k| out[row + k]).collect();
    for w in vals.windows(2) {
        assert!(
            w[0] < w[1],
            "coarse spatial quantisation flattened gradient: {vals:?}"
        );
    }

    // Verify fine normal quantisation distinguishes small normal tilts (~6 deg)
    // across the old +/-0.35 dead zone where 3-bin quantisation collided.
    let n_a = [0.10f32, 0.994_987_4, 0.0];
    let n_b = [-0.10f32, 0.994_987_4, 0.0];
    let ka = vertex_cache_key([0.1, 0.1, 0.1], n_a, [0.0; 3], 250.0);
    let kb = vertex_cache_key([0.1, 0.1, 0.1], n_b, [0.0; 3], 250.0);
    assert_ne!(ka, 0);
    assert_ne!(ka, kb, "distinct normals within +/-0.35 collided in vcache");
}

#[test]
#[ignore]
fn bench_pack_hot_vs_uncached() {
    use std::time::Instant;

    // 1. Mixed opaque + translucent multi-part design (~18.3k total, ~11k opaque).
    let mut parts = Vec::new();
    for i in 0..8 {
        let a = i as f32 * 0.22;
        parts.push(grid_plane(
            36,
            36,
            [-0.8 + a * 0.1, 0.02 * i as f32, -0.8],
            [1.6, 0.0, 0.0],
            [0.0, 0.0, 1.6],
            [0.0, 1.0, 0.0],
        ));
    }
    for i in 0..6 {
        let mut g = uv_sphere(0.28, 48, 24);
        g.material = match i % 4 {
            0 => "blown glass",
            1 => "light fibre",
            2 => "diffraction glass",
            _ => "fire opal",
        }
        .into();
        g.color[3] = 0.55;
        parts.push(g);
    }
    let asset = Asset {
        parts,
        boxes: vec![],
    };
    let mut mesh = opaque_mesh_for(&asset);
    let total_verts: usize = asset.parts.iter().map(|p| p.vertices.len()).sum();
    let opaque_verts = mesh.vertices.len();

    let iters = 20;
    let t_cold = Instant::now();
    for _ in 0..iters {
        reset_thread_cache();
        pack(&asset, &mut mesh);
    }
    let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    reset_thread_cache();
    pack(&asset, &mut mesh); // warm cache
    let t_hot = Instant::now();
    for _ in 0..iters {
        pack(&asset, &mut mesh);
    }
    let hot_ms = t_hot.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let (_, bytes, hits, misses) = thread_cache_stats();
    println!(
        "mixed-design ({total_verts} total, {opaque_verts} opaque): cold={cold_ms:.3} ms, hot={hot_ms:.3} ms, speedup={:.1}x (bytes={bytes}, hits={hits}, misses={misses})",
        cold_ms / hot_ms.max(1e-6)
    );

    // 2. Tiny object fast path (bypasses cache hashing & eviction).
    let tiny = Asset {
        parts: vec![grid_plane(
            4,
            4,
            [-0.2, 0.0, -0.2],
            [0.4, 0.0, 0.0],
            [0.0, 0.0, 0.4],
            [0.0, 1.0, 0.0],
        )],
        boxes: vec![],
    };
    let mut tiny_mesh = opaque_mesh_for(&tiny);
    reset_thread_cache();
    let tiny_iters = 500;
    let t_tiny = Instant::now();
    for _ in 0..tiny_iters {
        pack(&tiny, &mut tiny_mesh);
    }
    let tiny_us = t_tiny.elapsed().as_secs_f64() * 1e6 / tiny_iters as f64;
    println!(
        "tiny-object ({} verts): {:.2} us/call (cache stats={:?})",
        tiny_mesh.vertices.len(),
        tiny_us,
        thread_cache_stats()
    );

    // 3. Real After the Vows designs (medusa + nautilus + afterlight).
    let mut g = crate::game::Game::new(613998).unwrap();
    g.start();
    g.rule(include_str!("../../studies/medusa.js"), 0).unwrap();
    g.rule(include_str!("../../studies/nautilus.js"), 0)
        .unwrap();
    g.rule(include_str!("../../studies/afterlight.js"), 0)
        .unwrap();
    let v = g.view();
    let mut designs = Vec::new();
    for batch in [&v.venue.room, &v.foreground] {
        for &key in &batch.designs {
            if let Some(src) = batch.source(key) {
                let m = crate::geometry::Mesh::make(key, batch);
                designs.push((src, m));
            }
        }
    }
    let d_total: usize = designs
        .iter()
        .map(|(a, _)| a.parts.iter().map(|p| p.vertices.len()).sum::<usize>())
        .sum();
    let d_opaque: usize = designs.iter().map(|(_, m)| m.vertices.len()).sum();

    let reps = 5;
    let t_all = Instant::now();
    for _ in 0..reps {
        for (src, _) in &designs {
            std::hint::black_box(exposure(src));
        }
    }
    let all_ms = t_all.elapsed().as_secs_f64() * 1000.0 / reps as f64;

    let t_scold = Instant::now();
    for _ in 0..reps {
        reset_thread_cache();
        for (src, m) in &mut designs {
            pack(src, m);
        }
    }
    let scold_ms = t_scold.elapsed().as_secs_f64() * 1000.0 / reps as f64;

    reset_thread_cache();
    for (src, m) in &mut designs {
        pack(src, m);
    }
    let t_shot = Instant::now();
    for _ in 0..reps {
        for (src, m) in &mut designs {
            pack(src, m);
        }
    }
    let shot_ms = t_shot.elapsed().as_secs_f64() * 1000.0 / reps as f64;
    let (entries, cbytes, chits, cmisses) = thread_cache_stats();
    println!(
        "real-studies ({} designs, {d_total} total verts, {d_opaque} opaque): all_verts={all_ms:.3} ms, cold_pack={scold_ms:.3} ms ({:.2}x vs all), hot_pack={shot_ms:.3} ms ({:.1}x vs cold, {:.1}x vs all) [entries={entries}, bytes={cbytes}, hits={chits}, misses={cmisses}]",
        designs.len(),
        all_ms / scold_ms.max(1e-6),
        scold_ms / shot_ms.max(1e-6),
        all_ms / shot_ms.max(1e-6),
    );
}

#[test]
fn bresenham_stride_and_parallel_paths_match_single_threaded_bits() {
    // 1. Verify Bresenham stride + skipped-part jump matches exact u128 formula.
    for (total, budget, skip_start, skip_len) in [
        (50_000usize, RAW_TRI_SOFT_CAP, 12_345usize, 777usize),
        (97_988, RAW_TRI_SOFT_CAP, 33_333, 5_432),
        (100_003, RAW_TRI_SOFT_CAP, 0, 1_000),
    ] {
        let mut acc = 0usize;
        let mut idx = 0usize;
        while idx < total {
            if idx == skip_start {
                acc = ((acc as u128 + skip_len as u128 * budget as u128) % total as u128) as usize;
                idx += skip_len;
                continue;
            }
            acc += budget;
            let got = if acc >= total {
                acc -= total;
                true
            } else {
                false
            };
            let want = ((idx as u128 + 1) * budget as u128) / total as u128
                > (idx as u128 * budget as u128) / total as u128;
            assert_eq!(got, want, "stride mismatch at idx={idx}/{total}");
            idx += 1;
        }
    }

    let one_thread = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let multi_thread = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let assert_bits = |label: &str, asset: &Asset, opaque_only: bool, want_par_path: u8| {
        let (par, par_stats) = multi_thread.install(|| {
            let out = compute_exposure(asset, opaque_only);
            (out, LAST_PASS4_STATS.get())
        });
        let (seq, seq_stats) = one_thread.install(|| {
            let out = compute_exposure(asset, opaque_only);
            (out, LAST_PASS4_STATS.get())
        });
        assert_eq!(
            par_stats.path, want_par_path,
            "{label}: unexpected parallel path {par_stats:?}"
        );
        assert_eq!(
            seq_stats.path, 0,
            "{label}: 1-thread run did not take sequential path {seq_stats:?}"
        );
        assert_eq!(par.len(), seq.len(), "{label}: len mismatch");
        for (i, (&a, &b)) in par.iter().zip(seq.iter()).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "{label}: bit mismatch at {i}");
        }
        par_stats
    };

    let xz =
        |nx, nz, o, sx, sz| grid_plane(nx, nz, o, [sx, 0.0, 0.0], [0.0, 0.0, sz], [0.0, 1.0, 0.0]);
    let yz =
        |ny, nz, o, sy, sz| grid_plane(ny, nz, o, [0.0, sy, 0.0], [0.0, 0.0, sz], [1.0, 0.0, 0.0]);

    // 2. Medium multi-part mesh (parallel non-vcache, fallback normal, NaN pos).
    let mut floor = xz(45, 45, [-0.8, 0.0, -0.8], 1.6, 1.6);
    floor.vertices[17].normal = [0.0, 0.0, 0.0];
    floor.vertices[29].position[0] = f32::NAN;
    let mut glass = uv_sphere(0.32, 32, 16);
    glass.material = "blown glass".into();
    glass.color[3] = 0.45;
    let wall = yz(24, 24, [-0.3, 0.0, -0.6], 0.9, 1.4);
    let medium = Asset {
        parts: vec![floor, glass, wall],
        boxes: vec![],
    };
    assert_bits("medium_opaque", &medium, true, 1);
    assert_bits("medium_all", &medium, false, 1);

    // 3. Dense >12k mesh (parallel batched vcache dedup + copy replay).
    let mut dense_a = xz(120, 105, [0.0, 0.0, -0.5], 0.6, 1.0);
    dense_a.vertices[5].normal = [0.0, 0.0, 0.0];
    dense_a.vertices[11].position[1] = f32::INFINITY;
    let seam_dups = xz(20, 20, [0.0, 0.0, -0.5], 0.6, 1.0);
    let dense_wall = yz(10, 10, [0.0, 0.0, -0.5], 0.6, 1.0);
    let dense = Asset {
        parts: vec![dense_a, seam_dups, dense_wall],
        boxes: vec![],
    };
    assert_bits("dense_vcache", &dense, true, 2);

    // 4. Shallow >12k mesh (thin strip yields <= 16 surfels / <= 4 leaf blocks,
    //    so count * leaf_factor < PAR_QUERY_MIN_WORK stays on sequential vcache).
    let flat_dense = Asset {
        parts: vec![xz(120, 105, [0.0, 0.0, 0.0], 0.01, 0.8)],
        boxes: vec![],
    };
    assert_bits("flat_dense_seq", &flat_dense, true, 0);

    // 5. >49,152-triangle mesh with mid-asset non-casting flame skip.
    let hi_a = xz(120, 110, [-0.5, 0.0, -0.5], 1.0, 1.0);
    let mut flame = xz(10, 10, [-0.2, 0.1, -0.2], 0.4, 0.4);
    flame.material = "flame".into();
    flame.emission = 4.0;
    let hi_b = yz(120, 110, [-0.5, 0.0, -0.5], 1.0, 1.0);
    let strided = Asset {
        parts: vec![hi_a, flame, hi_b],
        boxes: vec![],
    };
    assert!(
        strided
            .parts
            .iter()
            .map(|p| p.indices.len() / 3)
            .sum::<usize>()
            > RAW_TRI_SOFT_CAP
    );
    let strided_stats = assert_bits("strided_50k", &strided, true, 2);
    assert!(
        strided_stats.flushes >= 2,
        "expected multi-batch miss flush on >26k unique verts, got {strided_stats:?}"
    );
    assert!(
        strided_stats.max_miss_cap <= PAR_VCACHE_MISS_BATCH,
        "miss scratch exceeded cap: {strided_stats:?}"
    );
    assert!(
        strided_stats.max_copy_cap <= PAR_VCACHE_COPY_BATCH,
        "copy scratch exceeded cap: {strided_stats:?}"
    );

    // 6. High-hit >36k duplicate mesh: exercises copy-batch cap without
    //    over-reserving misses upfront, and matches sequential bit-for-bit.
    let base_sheet = xz(24, 24, [-0.5, 0.0, -0.5], 1.0, 1.0);
    let hit_wall = yz(12, 12, [-0.5, 0.0, -0.5], 0.6, 1.0);
    let mut dup_parts = Vec::with_capacity(64);
    dup_parts.push(hit_wall);
    for _ in 0..60 {
        dup_parts.push(base_sheet.clone());
    }
    let high_hit = Asset {
        parts: dup_parts,
        boxes: vec![],
    };
    let hit_stats = assert_bits("high_hit_copy_batch", &high_hit, true, 2);
    assert!(
        hit_stats.flushes >= 2,
        "expected multi-batch copy flush on >37k hits, got {hit_stats:?}"
    );
    assert!(
        hit_stats.max_miss_cap < PAR_VCACHE_MISS_BATCH,
        "high-hit mesh over-reserved miss scratch: {hit_stats:?}"
    );
    assert!(
        hit_stats.max_copy_cap <= PAR_VCACHE_COPY_BATCH,
        "copy scratch exceeded cap: {hit_stats:?}"
    );
}

#[test]
fn real_medusa_and_nautilus_cold_and_warm_pack_are_bit_deterministic() {
    let mut g = crate::game::Game::new(613998).unwrap();
    g.start();
    g.rule(include_str!("../../studies/medusa.js"), 0).unwrap();
    g.rule(include_str!("../../studies/nautilus.js"), 0)
        .unwrap();
    let v = g.view();
    let one_thread = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let (mut checked, mut had_vcache, mut had_par) = (0usize, false, false);
    for batch in [&v.venue.room, &v.foreground] {
        for &key in &batch.designs {
            let Some(src) = batch.source(key) else {
                continue;
            };
            let mut m1 = crate::geometry::Mesh::make(key, batch);
            let mut m2 = crate::geometry::Mesh::make(key, batch);
            let mut m3 = crate::geometry::Mesh::make(key, batch);
            had_vcache |= m1.vertices.len() > VERTEX_CACHE_THRESHOLD;
            had_par |= (PAR_QUERY_MIN_VERTS..=VERTEX_CACHE_THRESHOLD).contains(&m1.vertices.len());
            let asset: &Asset = &src;
            reset_thread_cache();
            pack(asset, &mut m1);
            pack(asset, &mut m3); // warm hit
            one_thread.install(|| {
                reset_thread_cache();
                pack(asset, &mut m2); // single-thread sequential cold run
            });
            for (i, ((a, b), c)) in m1
                .vertices
                .iter()
                .zip(&m2.vertices)
                .zip(&m3.vertices)
                .enumerate()
            {
                assert!(a.tint[3].is_finite() && (-2.0..=-1.0).contains(&a.tint[3]));
                assert_eq!(
                    a.tint[3].to_bits(),
                    b.tint[3].to_bits(),
                    "{key:?} v{i} par-vs-seq drift"
                );
                assert_eq!(
                    a.tint[3].to_bits(),
                    c.tint[3].to_bits(),
                    "{key:?} v{i} warm drift"
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 20 && had_vcache && had_par);
}

#[test]
fn canon_f32_and_unrolled_cache_key_handle_edge_cases() {
    assert_eq!(canon_f32(0.0), 0);
    assert_eq!(canon_f32(-0.0), 0);
    assert_eq!(canon_f32(f32::NAN), 0x7fc0_0000);
    assert_eq!(canon_f32(f32::from_bits(0x7fc0_1234)), 0x7fc0_0000);
    assert_eq!(canon_f32(f32::from_bits(0xffc0_0001)), 0x7fc0_0000);

    let base_part = solid_part(
        vec![
            vtx([0.0, 0.25, 0.0], [0.2, 0.9, 0.3]),
            vtx([1.0, 0.50, 0.0], [0.2, 0.9, 0.3]),
            vtx([0.0, 0.75, 1.0], [0.2, 0.9, 0.3]),
            vtx([1.0, 1.00, 1.0], [0.2, 0.9, 0.3]),
            vtx([0.5, 0.20, 0.5], [0.2, 0.9, 0.3]),
            vtx([0.2, 0.40, 0.8], [0.2, 0.9, 0.3]),
            vtx([0.8, 0.60, 0.2], [0.2, 0.9, 0.3]),
        ],
        vec![0, 1, 2, 1, 3, 2, 0, 1, 4, 1, 3, 4, 2, 5, 6],
    );
    let base = Asset {
        parts: vec![base_part],
        boxes: vec![],
    };
    let key0 = asset_cache_key(&base, 7, 7, 15);

    let mut neg_zero = base.clone();
    neg_zero.parts[0].vertices[0].position[0] = -0.0;
    assert!(asset_cache_key(&neg_zero, 7, 7, 15) == key0);

    for vi in 0..7 {
        let mut m = base.clone();
        m.parts[0].vertices[vi].position[1] += 1e-3;
        assert!(asset_cache_key(&m, 7, 7, 15) != key0, "vertex {vi} missed");
    }
    for ii in [0, 7, 8, 11, 12, 14] {
        let mut m = base.clone();
        m.parts[0].indices[ii] ^= 1;
        assert!(asset_cache_key(&m, 7, 7, 15) != key0, "index {ii} missed");
    }

    // Bit-63 cancellation regression: mirroring 4k-vertex parts across y=0
    // (negating position[1]) or flipping normal[0]/normal[2] signs on all
    // vertices flips bit 63 an even number of times per lane and must still
    // produce distinct 128-bit cache keys.
    for nverts in [4usize, 8, 16] {
        let verts: Vec<Vertex> = (0..nverts)
            .map(|i| {
                let t = (i + 1) as f32 * 0.125;
                vtx([t, t + 0.5, t * 0.5], [0.6, 0.0, 0.8])
            })
            .collect();
        let indices: Vec<u32> = (0..nverts as u32).collect();
        let orig = Asset {
            parts: vec![solid_part(verts, indices)],
            boxes: vec![],
        };
        let orig_key = asset_cache_key(&orig, nverts, nverts, nverts);

        let mut mirror_y = orig.clone();
        for v in &mut mirror_y.parts[0].vertices {
            v.position[1] = -v.position[1];
        }
        assert!(
            asset_cache_key(&mirror_y, nverts, nverts, nverts) != orig_key,
            "y-mirror bit-63 collision at nverts={nverts}"
        );

        let mut flip_nx = orig.clone();
        for v in &mut flip_nx.parts[0].vertices {
            v.normal[0] = -v.normal[0];
        }
        assert!(
            asset_cache_key(&flip_nx, nverts, nverts, nverts) != orig_key,
            "normal.x sign-flip bit-63 collision at nverts={nverts}"
        );

        let mut flip_nz = orig.clone();
        for v in &mut flip_nz.parts[0].vertices {
            v.normal[2] = -v.normal[2];
        }
        assert!(
            asset_cache_key(&flip_nz, nverts, nverts, nverts) != orig_key,
            "normal.z sign-flip bit-63 collision at nverts={nverts}"
        );
    }
}
