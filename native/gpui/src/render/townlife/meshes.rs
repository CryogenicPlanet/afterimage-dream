//! Low-poly procedural meshes for the living town below the terrace.
//! Every mesh uses the shared `geometry::Vertex` layout with `params` carrying
//! `[roughness, metal, part_id, anim_weight]` so one instanced draw call per
//! category can articulate limbs, wheels, wings and glowing lamps in WGSL.
use crate::geometry::{Vertex, rgb};
use glam::{Quat, Vec2, Vec3, vec2, vec3};
use std::f32::consts::TAU;

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    fn new() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        }
    }

    fn push_vert(&mut self, p: Vec3, n: Vec3, uv: Vec2, color: u32, params: [f32; 4]) -> u32 {
        let id = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            position: p.to_array(),
            normal: n.normalize_or_zero().to_array(),
            uv: uv.to_array(),
            tint: rgb(color),
            params,
        });
        id
    }

    fn quad(&mut self, corners: [Vec3; 4], n: Vec3, uvs: [Vec2; 4], color: u32, params: [f32; 4]) {
        let base = self.vertices.len() as u32;
        for (p, uv) in corners.into_iter().zip(uvs) {
            self.push_vert(p, n, uv, color, params);
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn box_part(
        &mut self,
        center: Vec3,
        half: Vec3,
        rot: Quat,
        color: u32,
        uv_zone: f32,
        params: [f32; 4],
    ) {
        let faces = [
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
            (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::NEG_Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
        ];
        for (n, u, v) in faces {
            let wn = rot * n;
            let c = center + rot * (n * half);
            let wu = rot * (u * half);
            let wv = rot * (v * half);
            self.quad(
                [c - wu - wv, c + wu - wv, c + wu + wv, c - wu + wv],
                wn,
                [
                    vec2(uv_zone, 0.),
                    vec2(uv_zone, 0.),
                    vec2(uv_zone, 1.),
                    vec2(uv_zone, 1.),
                ],
                color,
                params,
            );
        }
    }

    /// Smooth loft of elliptical rings along Y. Each ring is `(y, rx, rz, z_offset, weight)`.
    #[allow(clippy::too_many_arguments)]
    fn loft_y(
        &mut self,
        origin: Vec3,
        rings: &[(f32, f32, f32, f32, f32)],
        sides: usize,
        color: u32,
        uv_zone: f32,
        rough: f32,
        metal: f32,
        part_id: f32,
        cap_ends: bool,
    ) {
        let base = self.vertices.len() as u32;
        let stride = sides as u32;
        let last = rings.len() - 1;
        for (r_idx, &(y, rx, rz, z_off, w)) in rings.iter().enumerate() {
            let v_coord = r_idx as f32 / last.max(1) as f32;
            let dy_slope = if r_idx == 0 {
                rings[1].1 - rx
            } else if r_idx == last {
                rx - rings[last - 1].1
            } else {
                (rings[r_idx + 1].1 - rings[r_idx - 1].1) * 0.5
            };
            let dy_span = if r_idx == 0 {
                (rings[1].0 - y).abs().max(0.01)
            } else if r_idx == last {
                (y - rings[last - 1].0).abs().max(0.01)
            } else {
                (rings[r_idx + 1].0 - rings[r_idx - 1].0).abs().max(0.02)
            };
            let ny = -dy_slope / dy_span;
            for i in 0..sides {
                let a = i as f32 * TAU / sides as f32;
                let (s, c) = a.sin_cos();
                let p = origin + vec3(s * rx, y, c * rz + z_off);
                let n = vec3(s / rx.max(0.005), ny, c / rz.max(0.005)).normalize_or_zero();
                self.push_vert(
                    p,
                    n,
                    vec2(uv_zone, v_coord),
                    color,
                    [rough, metal, part_id, w],
                );
            }
        }
        for r in 0..last as u32 {
            for i in 0..stride {
                let next = (i + 1) % stride;
                let a = base + r * stride + i;
                let b = base + r * stride + next;
                let c = base + (r + 1) * stride + next;
                let d = base + (r + 1) * stride + i;
                self.indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
        if cap_ends {
            let &(y0, _, _, z0, w0) = rings.first().unwrap();
            let bot = self.push_vert(
                origin + vec3(0., y0, z0),
                Vec3::NEG_Y,
                vec2(uv_zone, 0.),
                color,
                [rough, metal, part_id, w0],
            );
            for i in 0..stride {
                let next = (i + 1) % stride;
                self.indices
                    .extend_from_slice(&[bot, base + next, base + i]);
            }
            let &(y1, _, _, z1, w1) = rings.last().unwrap();
            let top = self.push_vert(
                origin + vec3(0., y1, z1),
                Vec3::Y,
                vec2(uv_zone, 1.),
                color,
                [rough, metal, part_id, w1],
            );
            let ring_top = base + last as u32 * stride;
            for i in 0..stride {
                let next = (i + 1) % stride;
                self.indices
                    .extend_from_slice(&[top, ring_top + i, ring_top + next]);
            }
        }
    }

    /// Tapered tube between `a` and `b`, useful for limbs, bike frames, masts, and handles.
    #[allow(clippy::too_many_arguments)]
    fn tube(
        &mut self,
        a: Vec3,
        b: Vec3,
        r0: f32,
        r1: f32,
        sides: usize,
        color: u32,
        uv_zone: f32,
        params0: [f32; 4],
        params1: [f32; 4],
    ) {
        let axis = b - a;
        let len = axis.length();
        if len < 1e-5 {
            return;
        }
        let dir = axis / len;
        let ref_v = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let u = dir.cross(ref_v).normalize();
        let v = dir.cross(u);
        let base = self.vertices.len() as u32;
        let stride = sides as u32;
        for (end_idx, (p0, r, prm)) in [(a, r0, params0), (b, r1, params1)].into_iter().enumerate()
        {
            for i in 0..sides {
                let ang = i as f32 * TAU / sides as f32;
                let (s, c) = ang.sin_cos();
                let rad = u * c + v * s;
                self.push_vert(p0 + rad * r, rad, vec2(uv_zone, end_idx as f32), color, prm);
            }
        }
        for i in 0..stride {
            let next = (i + 1) % stride;
            let i0 = base + i;
            let i1 = base + next;
            let j0 = base + stride + i;
            let j1 = base + stride + next;
            self.indices.extend_from_slice(&[i0, i1, j1, i0, j1, j0]);
        }
    }

    /// Wheel along X axis (normal ±X), centered at `center`, with tyre, rim, and hub.
    #[allow(clippy::too_many_arguments)]
    fn wheel_x(
        &mut self,
        center: Vec3,
        radius: f32,
        half_width: f32,
        sides: usize,
        tyre_color: u32,
        rim_color: u32,
        part_id: f32,
    ) {
        let base = self.vertices.len() as u32;
        let stride = sides as u32;
        // Tread ring (left & right edges)
        for (side_idx, sx) in [-1.0_f32, 1.0].into_iter().enumerate() {
            for i in 0..sides {
                let a = i as f32 * TAU / sides as f32;
                let (s, c) = a.sin_cos();
                let n = vec3(sx * 0.2, s, c).normalize();
                let p = center + vec3(sx * half_width, s * radius, c * radius);
                self.push_vert(
                    p,
                    n,
                    vec2(0.0, side_idx as f32),
                    tyre_color,
                    [0.82, 0.02, part_id, 0.],
                );
            }
        }
        for i in 0..stride {
            let next = (i + 1) % stride;
            let a = base + i;
            let b = base + next;
            let c = base + stride + next;
            let d = base + stride + i;
            self.indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
        // Sidewalls + vintage painted steel rim with subtle chrome hubcap
        for sx in [-1.0_f32, 1.0] {
            let nx = vec3(sx, 0., 0.);
            let hub_r = radius * 0.36;
            let hub_c = self.push_vert(
                center + vec3(sx * (half_width + 0.014), 0., 0.),
                nx,
                vec2(0.1, 0.5),
                rim_color,
                [0.26, 0.72, part_id, 0.],
            );
            let ring_inner = self.vertices.len() as u32;
            for i in 0..sides {
                let a = i as f32 * TAU / sides as f32;
                let (s, c) = a.sin_cos();
                self.push_vert(
                    center + vec3(sx * half_width, s * hub_r, c * hub_r),
                    nx,
                    vec2(0.1, 0.5),
                    rim_color,
                    [0.42, 0.38, part_id, 0.],
                );
            }
            let ring_outer = self.vertices.len() as u32;
            for i in 0..sides {
                let a = i as f32 * TAU / sides as f32;
                let (s, c) = a.sin_cos();
                self.push_vert(
                    center + vec3(sx * half_width, s * radius, c * radius),
                    nx,
                    vec2(0.0, 0.5),
                    tyre_color,
                    [0.88, 0.02, part_id, 0.],
                );
            }
            for i in 0..stride {
                let next = (i + 1) % stride;
                if sx > 0. {
                    self.indices.extend_from_slice(&[
                        hub_c,
                        ring_inner + i,
                        ring_inner + next,
                        ring_inner + i,
                        ring_outer + i,
                        ring_outer + next,
                        ring_inner + i,
                        ring_outer + next,
                        ring_inner + next,
                    ]);
                } else {
                    self.indices.extend_from_slice(&[
                        hub_c,
                        ring_inner + next,
                        ring_inner + i,
                        ring_inner + i,
                        ring_outer + next,
                        ring_outer + i,
                        ring_inner + i,
                        ring_inner + next,
                        ring_outer + next,
                    ]);
                }
            }
        }
    }
}

/// 1.70 m tailored overcoat townsperson with articulated legs, arms, swinging
/// coat skirt, scarf, head/hat, and optional 8-ribbed umbrella (part 7).
/// uv.x zones: 0.1 = coat (tinted by instance), 0.35 = dark trousers/shoes,
/// 0.60 = warm skin, 0.80 = hair/hat, 0.95 = scarf/umbrella accent.
pub fn person_mesh() -> MeshData {
    let mut m = MeshData::new();

    // Part 0: Upper overcoat torso (y = 0.84 .. 1.42) + tailored shoulders & collar
    m.loft_y(
        Vec3::ZERO,
        &[
            (0.84, 0.158, 0.110, 0.0, 0.0),
            (0.98, 0.146, 0.104, 0.005, 0.25),
            (1.16, 0.184, 0.120, 0.008, 0.6),
            (1.34, 0.214, 0.120, 0.002, 0.9),
            (1.40, 0.144, 0.094, 0.0, 1.0),
            (1.43, 0.072, 0.072, 0.0, 1.0),
        ],
        10,
        0xffffff,
        0.10,
        0.84,
        0.02,
        0.0,
        true,
    );
    // Warm scarf / coat collar band + draped front tail catching lamp light
    m.loft_y(
        Vec3::ZERO,
        &[
            (1.365, 0.120, 0.104, 0.018, 1.0),
            (1.425, 0.106, 0.096, 0.014, 1.0),
            (1.460, 0.078, 0.078, 0.005, 1.0),
        ],
        10,
        0xffffff,
        0.95,
        0.88,
        0.0,
        0.0,
        false,
    );
    m.box_part(
        vec3(0.03, 1.24, 0.118),
        vec3(0.055, 0.13, 0.018),
        Quat::IDENTITY,
        0xffffff,
        0.95,
        [0.88, 0.0, 0.0, 0.8],
    );

    // Part 4: Tailored knee-length coat skirt (y = 0.48 .. 0.88), leaving striding legs visible
    m.loft_y(
        Vec3::ZERO,
        &[
            (0.48, 0.218, 0.156, -0.008, 1.0),
            (0.62, 0.196, 0.140, -0.004, 0.65),
            (0.76, 0.175, 0.122, 0.0, 0.30),
            (0.88, 0.158, 0.110, 0.0, 0.0),
        ],
        10,
        0xffffff,
        0.10,
        0.84,
        0.02,
        4.0,
        false,
    );

    // Part 1: Neck, sculpted head, hair & subtle hat crown (pivot at y = 1.44)
    m.loft_y(
        Vec3::ZERO,
        &[
            (1.42, 0.056, 0.056, 0.005, 0.0),
            (1.47, 0.054, 0.056, 0.010, 0.2),
            (1.50, 0.082, 0.096, 0.022, 0.5),
            (1.57, 0.090, 0.104, 0.018, 0.8),
            (1.63, 0.084, 0.096, 0.008, 1.0),
            (1.665, 0.056, 0.064, 0.0, 1.0),
        ],
        10,
        0xd8a88a,
        0.60,
        0.62,
        0.0,
        1.0,
        true,
    );
    // Hair / evening hat cap sitting on top-back of head
    m.loft_y(
        Vec3::ZERO,
        &[
            (1.56, 0.094, 0.102, -0.014, 0.8),
            (1.62, 0.096, 0.104, -0.006, 1.0),
            (1.675, 0.080, 0.088, -0.002, 1.0),
            (1.705, 0.036, 0.042, 0.0, 1.0),
        ],
        10,
        0x221d20,
        0.80,
        0.78,
        0.02,
        1.0,
        true,
    );

    // Parts 2 & 3: Left (-X) and Right (+X) articulated legs & leather shoes
    for (sign, part_id) in [(-1.0_f32, 2.0_f32), (1.0, 3.0)] {
        let hx = sign * 0.092;
        m.loft_y(
            vec3(hx, 0.0, 0.0),
            &[
                (0.08, 0.046, 0.050, 0.0, 0.92),
                (0.26, 0.054, 0.058, -0.005, 0.72),
                (0.45, 0.062, 0.066, 0.006, 0.50),
                (0.66, 0.074, 0.078, 0.002, 0.24),
                (0.86, 0.078, 0.082, 0.0, 0.0),
            ],
            8,
            0x26242a,
            0.35,
            0.84,
            0.02,
            part_id,
            false,
        );
        // Leather shoe at bottom of leg (y = 0.0 .. 0.09, extending forward +Z)
        m.box_part(
            vec3(hx, 0.045, 0.052),
            vec3(0.048, 0.045, 0.118),
            Quat::IDENTITY,
            0x181518,
            0.35,
            [0.36, 0.06, part_id, 1.0],
        );
    }

    // Parts 5 & 6: Left (-X) and Right (+X) coat sleeves + hands
    for (sign, part_id) in [(-1.0_f32, 5.0_f32), (1.0, 6.0)] {
        let sx = sign * 0.208;
        m.loft_y(
            vec3(sx, 0.0, 0.0),
            &[
                (0.82, 0.044, 0.046, 0.02, 0.90),
                (1.04, 0.052, 0.054, 0.008, 0.52),
                (1.26, 0.062, 0.064, 0.0, 0.14),
                (1.37, 0.058, 0.060, 0.0, 0.0),
            ],
            7,
            0xffffff,
            0.10,
            0.84,
            0.02,
            part_id,
            true,
        );
        // Hand
        m.loft_y(
            vec3(sx, 0.0, 0.024),
            &[
                (0.73, 0.028, 0.032, 0.0, 1.0),
                (0.78, 0.036, 0.040, 0.0, 0.96),
                (0.83, 0.032, 0.034, 0.0, 0.90),
            ],
            6,
            0xd8a88a,
            0.60,
            0.62,
            0.0,
            part_id,
            true,
        );
    }

    // Part 7: 8-panel domed rain umbrella + curved shaft held cleanly above shoulder
    let umb_base = vec3(0.20, 1.24, 0.24);
    let umb_tip = vec3(0.10, 2.15, 0.12);
    m.tube(
        umb_base,
        umb_tip,
        0.011,
        0.009,
        6,
        0x221b18,
        0.35,
        [0.45, 0.2, 7.0, 0.0],
        [0.45, 0.2, 7.0, 1.0],
    );
    // Curved canopy dome (two-sided via outer and thin inner shell)
    let center = vec3(0.11, 2.04, 0.13);
    let rings_u = [
        (0.08, 0.01),
        (0.065, 0.18),
        (0.01, 0.38),
        (-0.10, 0.54),
        (-0.18, 0.59),
    ];
    let sides_u = 8usize;
    let base_v = m.vertices.len() as u32;
    for (r_idx, &(dy, rad)) in rings_u.iter().enumerate() {
        for i in 0..sides_u {
            let a = i as f32 * TAU / sides_u as f32;
            let (s, c) = a.sin_cos();
            let scallop = if r_idx == rings_u.len() - 1 {
                -0.025
            } else {
                0.0
            };
            let p = center + vec3(s * rad, dy + scallop, c * rad);
            let n = vec3(s * 0.65, 0.76, c * 0.65).normalize();
            m.push_vert(
                p,
                n,
                vec2(0.95, r_idx as f32 / (rings_u.len() - 1) as f32),
                0xffffff,
                [0.26, 0.06, 7.0, 1.0],
            );
        }
    }
    for r in 0..(rings_u.len() - 1) as u32 {
        for i in 0..sides_u as u32 {
            let next = (i + 1) % sides_u as u32;
            let a = base_v + r * sides_u as u32 + i;
            let b = base_v + r * sides_u as u32 + next;
            let c = base_v + (r + 1) * sides_u as u32 + next;
            let d = base_v + (r + 1) * sides_u as u32 + i;
            // Pipeline has cull_mode: None, so single-sided indices render from both sides.
            m.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    m
}

/// 1950s European saloon/coupe (4.05 m long, 1.56 m wide, 1.40 m high).
/// `part_id`: 0 = painted enamel body, 1 = chrome/dark trim, 2 = front wheels,
/// 3 = rear wheels, 5 = warm headlamps, 6 = ruby taillamps, 7 = reflective cabin glass.
pub fn car_mesh() -> MeshData {
    let mut m = MeshData::new();

    // Smooth lofted lower body profile along Z (from rear -2.02 to nose +2.02)
    // Cross-section width & deck height contour gives classic vintage curved fenders and bonnet.
    let z_stations: &[(f32, f32, f32, f32)] = &[
        // (z, half_width, bottom_y, top_y)
        (-2.02, 0.64, 0.30, 0.72),
        (-1.82, 0.74, 0.24, 0.84),
        (-1.32, 0.78, 0.22, 0.89),
        (-0.50, 0.77, 0.22, 0.90),
        (0.55, 0.78, 0.22, 0.91),
        (1.25, 0.78, 0.23, 0.87),
        (1.78, 0.73, 0.26, 0.79),
        (2.02, 0.62, 0.32, 0.66),
    ];
    // Loft closed rounded-rectangle rings along Z
    let prof = 12usize;
    let base = m.vertices.len() as u32;
    for &(z, hw, y0, y1) in z_stations {
        let mid_y = (y0 + y1) * 0.5;
        let hy = (y1 - y0) * 0.5;
        for i in 0..prof {
            let a = i as f32 * TAU / prof as f32;
            let (s, c) = a.sin_cos();
            let rx = s.signum() * s.abs().powf(0.55) * hw;
            let ry = c.signum() * c.abs().powf(0.55) * hy;
            // Slight crown on bonnet and boot
            let crown = if c > 0. { (1. - s * s) * 0.04 } else { 0. };
            let p = vec3(rx, mid_y + ry + crown, z);
            let n = vec3(s / hw, c / hy, 0.0).normalize();
            m.push_vert(
                p,
                n,
                vec2(0.1, (z + 2.02) / 4.04),
                0xffffff,
                [0.18, 0.42, 0.0, 0.0],
            );
        }
    }
    let stride = prof as u32;
    for s_idx in 0..(z_stations.len() - 1) as u32 {
        for i in 0..stride {
            let next = (i + 1) % stride;
            let a = base + s_idx * stride + i;
            let b = base + s_idx * stride + next;
            let c = base + (s_idx + 1) * stride + next;
            let d = base + (s_idx + 1) * stride + i;
            m.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    // Cap nose and tail
    for (ring_idx, z, nz) in [
        (0u32, -2.02, -1.0),
        (z_stations.len() as u32 - 1, 2.02, 1.0),
    ] {
        let (_, _, y0, y1) = z_stations[ring_idx as usize];
        let ctr = m.push_vert(
            vec3(0., (y0 + y1) * 0.5, z),
            vec3(0., 0., nz),
            vec2(0.1, 0.5),
            0xffffff,
            [0.18, 0.42, 0.0, 0.0],
        );
        let r0 = base + ring_idx * stride;
        for i in 0..stride {
            let next = (i + 1) % stride;
            if nz > 0. {
                m.indices.extend_from_slice(&[ctr, r0 + i, r0 + next]);
            } else {
                m.indices.extend_from_slice(&[ctr, r0 + next, r0 + i]);
            }
        }
    }

    // Greenhouse cabin (dark reflective glass core + painted roof cap + pillars)
    let cab_z: &[(f32, f32, f32)] = &[
        (-1.32, 0.65, 0.88),
        (-0.98, 0.61, 1.33),
        (0.28, 0.61, 1.36),
        (0.66, 0.66, 0.89),
    ];
    // Glass band around cabin
    for (s_idx, pair) in cab_z.windows(2).enumerate() {
        let (z0, w0, y0) = pair[0];
        let (z1, w1, y1) = pair[1];
        let is_roof = s_idx == 1;
        let part = if is_roof { 0.0 } else { 7.0 };
        let col = if is_roof { 0xffffff } else { 0x1a2634 };
        let rough = if is_roof { 0.18 } else { 0.08 };
        let metal = if is_roof { 0.42 } else { 0.20 };
        let n = vec3(0., z1 - z0, -(y1 - y0)).normalize();
        m.quad(
            [
                vec3(-w0, y0, z0),
                vec3(w0, y0, z0),
                vec3(w1, y1, z1),
                vec3(-w1, y1, z1),
            ],
            n,
            [vec2(0., 0.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.)],
            col,
            [rough, metal, part, 0.],
        );
    }
    // Side cabin windows (sloped inward)
    for sx in [-1.0_f32, 1.0] {
        let n = vec3(sx * 0.96, 0.28, 0.).normalize();
        let a = vec3(sx * 0.65, 0.88, -1.28);
        let b = vec3(sx * 0.66, 0.89, 0.62);
        let c = vec3(sx * 0.60, 1.35, 0.26);
        let d = vec3(sx * 0.60, 1.32, -0.96);
        let corners = if sx > 0. { [b, a, d, c] } else { [a, b, c, d] };
        m.quad(
            corners,
            n,
            [vec2(0., 0.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.)],
            0x182330,
            [0.08, 0.20, 7.0, 0.],
        );
        // Painted roof rail & B-pillar
        m.box_part(
            vec3(sx * 0.605, 1.345, -0.35),
            vec3(0.035, 0.035, 0.66),
            Quat::IDENTITY,
            0xffffff,
            0.1,
            [0.18, 0.42, 0.0, 0.],
        );
        m.box_part(
            vec3(sx * 0.635, 1.12, -0.34),
            vec3(0.025, 0.24, 0.045),
            Quat::IDENTITY,
            0xffffff,
            0.1,
            [0.18, 0.42, 0.0, 0.],
        );
    }

    // Chrome front grille, front & rear bumpers
    m.box_part(
        vec3(0., 0.54, 2.025),
        vec3(0.32, 0.14, 0.04),
        Quat::IDENTITY,
        0xcdd6dc,
        0.0,
        [0.20, 0.88, 1.0, 0.],
    );
    for z in [-2.07, 2.07] {
        m.box_part(
            vec3(0., 0.34, z),
            vec3(0.72, 0.055, 0.065),
            Quat::IDENTITY,
            0xd5dde3,
            0.0,
            [0.18, 0.90, 1.0, 0.],
        );
    }
    // Dark chassis floor pan
    m.box_part(
        vec3(0., 0.21, 0.0),
        vec3(0.68, 0.04, 1.75),
        Quat::IDENTITY,
        0x141418,
        0.0,
        [0.85, 0.05, 1.0, 0.],
    );

    // 4 spinning wheels (front axle part 2 at z=+1.26, rear axle part 3 at z=-1.26)
    for (axle_z, part_id) in [(1.26_f32, 2.0_f32), (-1.26, 3.0)] {
        for sx in [-1.0_f32, 1.0] {
            m.wheel_x(
                vec3(sx * 0.71, 0.30, axle_z),
                0.30,
                0.095,
                12,
                0x111216,
                0x464b54,
                part_id,
            );
        }
    }

    // Part 5: Twin round warm headlamps (+Z nose) with chrome bezel
    for sx in [-1.0_f32, 1.0] {
        let hp = vec3(sx * 0.54, 0.64, 1.97);
        m.box_part(
            hp,
            vec3(0.115, 0.115, 0.075),
            Quat::IDENTITY,
            0xd6dde4,
            0.0,
            [0.20, 0.90, 1.0, 0.],
        );
        m.box_part(
            hp + vec3(0., 0., 0.065),
            vec3(0.095, 0.095, 0.032),
            Quat::IDENTITY,
            0xffdfa8,
            0.0,
            [0.10, 0.0, 5.0, 1.0],
        );
        // Part 6: Twin ruby-crimson tail lamps (-Z rear)
        let tp = vec3(sx * 0.57, 0.63, -2.01);
        m.box_part(
            tp,
            vec3(0.088, 0.065, 0.042),
            Quat::IDENTITY,
            0xff221c,
            0.0,
            [0.12, 0.0, 6.0, 1.0],
        );
    }

    m
}

/// Vintage European bicycle + dark-coated cyclist leaning gently over the handlebars.
/// `part_id`: 0 = bicycle frame, 1 = front wheel (+0.54), 2 = rear wheel (-0.54),
/// 3 = rider torso/head/arms, 4 = left pedaling leg, 5 = right pedaling leg,
/// 6 = front dynamo lamp, 7 = rear red lamp.
pub fn cyclist_mesh() -> MeshData {
    let mut m = MeshData::new();

    // Spinning front and rear wheels (radius 0.33 m)
    m.wheel_x(
        vec3(0., 0.33, 0.54),
        0.33,
        0.022,
        12,
        0x19191e,
        0x7c8288,
        1.0,
    );
    m.wheel_x(
        vec3(0., 0.33, -0.54),
        0.33,
        0.022,
        12,
        0x19191e,
        0x7c8288,
        2.0,
    );

    // Classic steel diamond frame
    let bb = vec3(0., 0.30, -0.06);
    let seat_top = vec3(0., 0.84, -0.22);
    let head_top = vec3(0., 0.88, 0.38);
    let head_bot = vec3(0., 0.72, 0.42);
    let front_axle = vec3(0., 0.33, 0.54);
    let rear_axle = vec3(0., 0.33, -0.54);
    let frame_p = [0.40, 0.60, 0.0, 0.0];
    for (a, b, r) in [
        (bb, seat_top, 0.017),
        (bb, head_bot, 0.017),
        (seat_top, head_top, 0.016),
        (head_bot, head_top, 0.019),
        (head_bot, front_axle, 0.014),
        (bb, rear_axle, 0.013),
        (seat_top, rear_axle, 0.012),
        (head_top, vec3(0., 0.99, 0.34), 0.015),
    ] {
        m.tube(a, b, r, r, 6, 0x263238, 0.0, frame_p, frame_p);
    }
    // Swept handlebars
    for sx in [-1.0_f32, 1.0] {
        m.tube(
            vec3(0., 0.99, 0.34),
            vec3(sx * 0.24, 0.98, 0.26),
            0.012,
            0.012,
            6,
            0xbec6cc,
            0.0,
            [0.24, 0.85, 0.0, 0.],
            [0.24, 0.85, 0.0, 0.],
        );
    }
    // Leather saddle
    m.box_part(
        vec3(0., 0.89, -0.24),
        vec3(0.085, 0.032, 0.13),
        Quat::IDENTITY,
        0x3a241b,
        0.0,
        [0.65, 0.05, 0.0, 0.],
    );

    // Front dynamo headlamp (part 6) & rear red tail lamp (part 7)
    m.box_part(
        vec3(0., 0.72, 0.48),
        vec3(0.042, 0.042, 0.048),
        Quat::IDENTITY,
        0xffdfa8,
        0.0,
        [0.10, 0.0, 6.0, 1.0],
    );
    m.box_part(
        vec3(0., 0.65, -0.68),
        vec3(0.028, 0.032, 0.030),
        Quat::IDENTITY,
        0xff2620,
        0.0,
        [0.12, 0.0, 7.0, 1.0],
    );

    // Part 3: Rider torso (leaning forward), head, cap, and arms reaching to handlebars
    m.tube(
        vec3(0., 0.92, -0.22),
        vec3(0., 1.44, 0.04),
        0.155,
        0.175,
        8,
        0xffffff,
        0.10,
        [0.84, 0.02, 3.0, 0.2],
        [0.84, 0.02, 3.0, 0.8],
    );
    // Head + dark cap
    m.loft_y(
        vec3(0., 0., 0.08),
        &[
            (1.44, 0.055, 0.055, 0.0, 0.9),
            (1.52, 0.085, 0.095, 0.02, 1.0),
            (1.61, 0.084, 0.094, 0.01, 1.0),
            (1.66, 0.055, 0.062, 0.0, 1.0),
        ],
        8,
        0xd4a488,
        0.60,
        0.62,
        0.0,
        3.0,
        true,
    );
    m.loft_y(
        vec3(0., 0., 0.07),
        &[
            (1.57, 0.090, 0.100, 0.0, 1.0),
            (1.64, 0.086, 0.096, 0.0, 1.0),
            (1.68, 0.042, 0.050, 0.0, 1.0),
        ],
        8,
        0x222026,
        0.80,
        0.78,
        0.02,
        3.0,
        true,
    );
    // Arms reaching forward to grips
    for sx in [-1.0_f32, 1.0] {
        m.tube(
            vec3(sx * 0.18, 1.38, 0.02),
            vec3(sx * 0.23, 0.99, 0.26),
            0.054,
            0.040,
            6,
            0xffffff,
            0.10,
            [0.84, 0.02, 3.0, 0.6],
            [0.84, 0.02, 3.0, 0.2],
        );
    }

    // Parts 4 & 5: Pedaling legs (left & right). `weight` = 0 at hip, 1 at pedal foot.
    for (sx, part_id) in [(-1.0_f32, 4.0_f32), (1.0, 5.0)] {
        let hip = vec3(sx * 0.11, 0.92, -0.22);
        let knee = vec3(sx * 0.13, 0.62, 0.02);
        let foot = vec3(sx * 0.12, 0.30, -0.06);
        m.tube(
            hip,
            knee,
            0.068,
            0.056,
            6,
            0x26242a,
            0.35,
            [0.84, 0.02, part_id, 0.0],
            [0.84, 0.02, part_id, 0.5],
        );
        m.tube(
            knee,
            foot,
            0.054,
            0.042,
            6,
            0x26242a,
            0.35,
            [0.84, 0.02, part_id, 0.5],
            [0.84, 0.02, part_id, 1.0],
        );
    }

    m
}

/// Classic European wooden river launch (7.2 m long, 2.0 m beam, 1.42 m max height
/// so it glides safely beneath the 1.78 m stone bridge arch clearance).
/// `part_id`: 0 = painted hull, 1 = teak/cream/brass trim, 2 = warm lit cabin glass,
/// 3 = warm golden bow & stern lanterns, 4 = port/starboard nav lamps.
pub fn boat_mesh() -> MeshData {
    let mut m = MeshData::new();

    // Pointed hull stations along Z (-3.50 stern to +3.60 bow)
    // (z, half_beam_top, half_beam_chine, sheer_y, keel_y)
    let stations: &[(f32, f32, f32, f32, f32)] = &[
        (-3.45, 0.72, 0.56, 0.44, -0.24),
        (-2.50, 0.90, 0.72, 0.42, -0.32),
        (-1.00, 1.00, 0.80, 0.44, -0.36),
        (0.80, 0.98, 0.76, 0.48, -0.35),
        (2.15, 0.72, 0.50, 0.56, -0.28),
        (3.10, 0.34, 0.18, 0.65, -0.18),
        (3.60, 0.04, 0.02, 0.72, -0.05),
    ];
    let prof_pts = |st: (f32, f32, f32, f32, f32)| -> [Vec3; 6] {
        let (z, wt, wc, ys, yk) = st;
        let ym = (ys + yk) * 0.45;
        [
            vec3(-wt, ys, z),
            vec3(-wc, ym, z),
            vec3(0., yk, z),
            vec3(wc, ym, z),
            vec3(wt, ys, z),
            vec3(0., ys + 0.03, z), // deck centerline
        ]
    };
    // Hull outer skin (part 0, tinted by instance)
    for pair in stations.windows(2) {
        let a = prof_pts(pair[0]);
        let b = prof_pts(pair[1]);
        for k in 0..4 {
            let p0 = a[k];
            let p1 = a[k + 1];
            let p2 = b[k + 1];
            let p3 = b[k];
            let n = (p1 - p0).cross(p3 - p0).normalize_or_zero();
            m.quad(
                [p0, p1, p2, p3],
                n,
                [vec2(0.1, 0.), vec2(0.1, 0.5), vec2(0.1, 1.), vec2(0.1, 0.5)],
                0xffffff,
                [0.28, 0.12, 0.0, 0.0],
            );
        }
        // Teak foredeck & side decks (part 1)
        for (l, r) in [(0usize, 5usize), (5usize, 4usize)] {
            let p0 = a[l];
            let p1 = a[r];
            let p2 = b[r];
            let p3 = b[l];
            m.quad(
                [p0, p3, p2, p1],
                Vec3::Y,
                [vec2(0., 0.), vec2(0., 1.), vec2(1., 1.), vec2(1., 0.)],
                0x6e4228,
                [0.52, 0.06, 1.0, 0.0],
            );
        }
    }
    // Transom stern cap
    {
        let a = prof_pts(stations[0]);
        m.quad(
            [a[0], a[1], a[3], a[4]],
            Vec3::NEG_Z,
            [vec2(0.1, 0.), vec2(0.1, 0.), vec2(0.1, 1.), vec2(0.1, 1.)],
            0xffffff,
            [0.28, 0.12, 0.0, 0.0],
        );
    }

    // Brass rub rail along gunwale
    for sx in [-1.0_f32, 1.0] {
        for pair in stations.windows(2) {
            let a = vec3(sx * (pair[0].1 + 0.02), pair[0].3, pair[0].0);
            let b = vec3(sx * (pair[1].1 + 0.02), pair[1].3, pair[1].0);
            m.tube(
                a,
                b,
                0.025,
                0.025,
                5,
                0xc89550,
                0.0,
                [0.24, 0.85, 1.0, 0.],
                [0.24, 0.85, 1.0, 0.],
            );
        }
    }

    // Low wooden passenger cabin (y = 0.44 .. 1.24, z = -1.75 .. +1.25)
    // Lower cabin coaming (varnished mahogany)
    m.box_part(
        vec3(0., 0.62, -0.25),
        vec3(0.76, 0.18, 1.48),
        Quat::IDENTITY,
        0x522a1b,
        0.0,
        [0.36, 0.08, 1.0, 0.],
    );
    // Warmly lit cabin window band (part 2, emissive warm amber cabin interior!)
    m.box_part(
        vec3(0., 0.96, -0.25),
        vec3(0.72, 0.18, 1.38),
        Quat::IDENTITY,
        0xffc472,
        0.0,
        [0.18, 0.0, 2.0, 1.0],
    );
    // Window mullions around the lit cabin glass so it reads as paned windows
    for mz in [-1.25, -0.58, 0.08, 0.74] {
        m.box_part(
            vec3(0., 0.96, mz),
            vec3(0.745, 0.19, 0.045),
            Quat::IDENTITY,
            0x3c2118,
            0.0,
            [0.44, 0.06, 1.0, 0.],
        );
    }
    // Curved barrel-vaulted wooden cabin roof (y = 1.13 .. 1.31) with overhanging mahogany eaves,
    // roof skylight hatch, and brass grab rails so the launch reads richly even close-up in 10-street.
    let roof_prof: &[(f32, f32)] = &[
        (-0.84, 1.13),
        (-0.62, 1.22),
        (-0.32, 1.275),
        (0.0, 1.295),
        (0.32, 1.275),
        (0.62, 1.22),
        (0.84, 1.13),
    ];
    let roof_z0 = -1.86_f32;
    let roof_z1 = 1.36_f32;
    let roof_base = m.vertices.len() as u32;
    let r_n = roof_prof.len() as u32;
    for (z_idx, &rz) in [roof_z0, roof_z1].iter().enumerate() {
        for &(rx, ry) in roof_prof {
            let nx = rx * 0.42;
            let n = vec3(nx, 1.0, 0.).normalize();
            m.push_vert(
                vec3(rx, ry, rz),
                n,
                vec2(0.0, z_idx as f32),
                0x5a3422,
                [0.42, 0.08, 1.0, 0.],
            );
        }
    }
    for i in 0..(r_n - 1) {
        let a = roof_base + i;
        let b = roof_base + i + 1;
        let c = roof_base + r_n + i + 1;
        let d = roof_base + r_n + i;
        m.indices.extend_from_slice(&[a, d, c, a, c, b]);
    }
    // Fore & aft curved roof gable fascia + mahogany eaves rails
    for &rz in &[roof_z0, roof_z1] {
        m.box_part(
            vec3(0., 1.18, rz),
            vec3(0.81, 0.055, 0.03),
            Quat::IDENTITY,
            0x3c2116,
            0.0,
            [0.44, 0.08, 1.0, 0.],
        );
    }
    for sx in [-1.0_f32, 1.0] {
        m.tube(
            vec3(sx * 0.84, 1.13, roof_z0),
            vec3(sx * 0.84, 1.13, roof_z1),
            0.028,
            0.028,
            5,
            0x341c13,
            0.0,
            [0.44, 0.08, 1.0, 0.],
            [0.44, 0.08, 1.0, 0.],
        );
        // Brass roof handrails
        m.tube(
            vec3(sx * 0.56, 1.27, -1.55),
            vec3(sx * 0.56, 1.27, 1.05),
            0.015,
            0.015,
            5,
            0xc89550,
            0.0,
            [0.24, 0.85, 1.0, 0.],
            [0.24, 0.85, 1.0, 0.],
        );
    }
    // Raised cabin roof skylight hatch & wooden aft cockpit bench
    m.box_part(
        vec3(0., 1.32, -0.30),
        vec3(0.32, 0.042, 0.52),
        Quat::IDENTITY,
        0x3b2217,
        0.0,
        [0.42, 0.08, 1.0, 0.],
    );
    m.box_part(
        vec3(0., 0.52, -2.55),
        vec3(0.62, 0.08, 0.28),
        Quat::IDENTITY,
        0x5a3422,
        0.0,
        [0.48, 0.06, 1.0, 0.],
    );

    // Brass bow lantern stanchion & warm amber bow lantern (y = 0.96)
    m.tube(
        vec3(0., 0.68, 3.25),
        vec3(0., 1.06, 3.25),
        0.022,
        0.018,
        6,
        0xb88642,
        0.0,
        [0.24, 0.85, 1.0, 0.],
        [0.24, 0.85, 1.0, 0.],
    );
    m.box_part(
        vec3(0., 1.04, 3.25),
        vec3(0.085, 0.115, 0.085),
        Quat::IDENTITY,
        0xffcb78,
        0.0,
        [0.12, 0.0, 3.0, 1.0],
    );

    // Brass stern lantern mast & warm aft lantern (y = 1.40, safely under 1.78 m bridge!)
    m.tube(
        vec3(0., 0.44, -3.15),
        vec3(0., 1.42, -3.15),
        0.024,
        0.018,
        6,
        0xb88642,
        0.0,
        [0.24, 0.85, 1.0, 0.],
        [0.24, 0.85, 1.0, 0.],
    );
    m.box_part(
        vec3(0., 1.38, -3.15),
        vec3(0.095, 0.125, 0.095),
        Quat::IDENTITY,
        0xffbd64,
        0.0,
        [0.12, 0.0, 3.0, 1.0],
    );

    // Port (left, red) and Starboard (right, emerald) side running lamps on cabin roof edges
    m.box_part(
        vec3(-0.77, 1.12, 0.85),
        vec3(0.045, 0.045, 0.055),
        Quat::IDENTITY,
        0xff2a22,
        0.0,
        [0.14, 0.0, 4.0, 1.0],
    );
    m.box_part(
        vec3(0.77, 1.12, 0.85),
        vec3(0.045, 0.045, 0.055),
        Quat::IDENTITY,
        0x2ee888,
        0.0,
        [0.14, 0.0, 4.0, 1.0],
    );

    m
}

/// Articulated nocturnal bird (0.90 m wingspan) with 2-segment wings so WGSL
/// drives realistic wing-flap bursts and banked soaring glides.
/// `part_id`: 0 = body/tail, 1 = left inner wing, 2 = left outer wingtip,
/// 3 = right inner wing, 4 = right outer wingtip.
pub fn bird_mesh() -> MeshData {
    let mut m = MeshData::new();
    let dark = 0x101016;
    // Sleek body + fanned tail (double-sided)
    let body_tris: &[[Vec3; 3]] = &[
        [
            vec3(0., 0.02, 0.24),
            vec3(-0.045, 0., 0.02),
            vec3(0.045, 0., 0.02),
        ],
        [
            vec3(-0.045, 0., 0.02),
            vec3(0., 0., -0.16),
            vec3(0.045, 0., 0.02),
        ],
        [
            vec3(0., 0., -0.12),
            vec3(-0.075, 0.01, -0.27),
            vec3(0.075, 0.01, -0.27),
        ],
    ];
    for &[a, b, c] in body_tris {
        let base = m.vertices.len() as u32;
        for p in [a, b, c] {
            m.push_vert(p, Vec3::Y, vec2(0., 0.), dark, [0.85, 0.02, 0.0, 0.0]);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    // Left (-X, parts 1 & 2) and Right (+X, parts 3 & 4) two-segment wings
    for (sx, inner_p, outer_p) in [(-1.0_f32, 1.0_f32, 2.0_f32), (1.0, 3.0, 4.0)] {
        let root_f = vec3(sx * 0.035, 0.01, 0.09);
        let root_b = vec3(sx * 0.035, 0.0, -0.07);
        let mid_f = vec3(sx * 0.23, 0.025, 0.07);
        let mid_b = vec3(sx * 0.23, 0.015, -0.06);
        let tip = vec3(sx * 0.46, 0.01, -0.02);
        // Inner wing quad (single-sided; pipeline uses cull_mode: None)
        let b0 = m.vertices.len() as u32;
        for (p, w) in [(root_f, 0.0), (root_b, 0.0), (mid_b, 1.0), (mid_f, 1.0)] {
            m.push_vert(p, Vec3::Y, vec2(w, 0.5), dark, [0.85, 0.02, inner_p, w]);
        }
        m.indices
            .extend_from_slice(&[b0, b0 + 1, b0 + 2, b0, b0 + 2, b0 + 3]);
        // Outer tapered primary wingtip triangle
        let b1 = m.vertices.len() as u32;
        for (p, w) in [(mid_f, 0.0), (mid_b, 0.0), (tip, 1.0)] {
            m.push_vert(p, Vec3::Y, vec2(1.0, w), dark, [0.85, 0.02, outer_p, w]);
        }
        m.indices.extend_from_slice(&[b1, b1 + 1, b1 + 2]);
    }
    m
}

/// Distant valley express carriage / locomotive (14.4 m long, 2.85 m wide, 3.65 m high).
/// `part_id`: 0 = dark steel body, 1 = roof & underframe, 2 = warmly lit windows,
/// 3 = locomotive front headlamp (hidden on coaches), 4 = tail coach red lamps.
pub fn train_car_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Underframe & bogies
    m.box_part(
        vec3(0., 0.52, 0.),
        vec3(1.32, 0.42, 6.85),
        Quat::IDENTITY,
        0x16171d,
        0.0,
        [0.75, 0.35, 1.0, 0.],
    );
    // Main carriage body
    m.box_part(
        vec3(0., 2.12, 0.),
        vec3(1.42, 1.20, 7.05),
        Quat::IDENTITY,
        0x1d2330,
        0.1,
        [0.42, 0.25, 0.0, 0.],
    );
    // Arched clerestory roof
    m.box_part(
        vec3(0., 3.45, 0.),
        vec3(1.34, 0.18, 7.12),
        Quat::IDENTITY,
        0x262932,
        0.0,
        [0.58, 0.15, 1.0, 0.],
    );
    // 8 warmly lit passenger windows along each flank
    for sx in [-1.0_f32, 1.0] {
        for i in 0..8 {
            let z = (i as f32 - 3.5) * 1.56;
            let x = sx * 1.445;
            let n = vec3(sx, 0., 0.);
            let corners = if sx > 0. {
                [
                    vec3(x, 1.72, z + 0.52),
                    vec3(x, 1.72, z - 0.52),
                    vec3(x, 2.74, z - 0.52),
                    vec3(x, 2.74, z + 0.52),
                ]
            } else {
                [
                    vec3(x, 1.72, z - 0.52),
                    vec3(x, 1.72, z + 0.52),
                    vec3(x, 2.74, z + 0.52),
                    vec3(x, 2.74, z - 0.52),
                ]
            };
            m.quad(
                corners,
                n,
                [
                    vec2(i as f32 / 8.0, 0.),
                    vec2((i + 1) as f32 / 8.0, 0.),
                    vec2((i + 1) as f32 / 8.0, 1.),
                    vec2(i as f32 / 8.0, 1.),
                ],
                0xffc470,
                [0.10, 0.0, 2.0, i as f32 / 8.0],
            );
        }
    }
    // Locomotive headlamp at +Z nose (part 3)
    m.box_part(
        vec3(0., 2.25, 7.12),
        vec3(0.42, 0.42, 0.14),
        Quat::IDENTITY,
        0xffe7b8,
        0.0,
        [0.08, 0.0, 3.0, 1.0],
    );
    // Tail coach twin ruby tail lamps at -Z end (part 4)
    for sx in [-1.0_f32, 1.0] {
        m.box_part(
            vec3(sx * 0.92, 1.80, -7.12),
            vec3(0.24, 0.24, 0.12),
            Quat::IDENTITY,
            0xff221c,
            0.0,
            [0.10, 0.0, 4.0, 1.0],
        );
    }
    m
}

/// Unit quad in XZ (`[-1..1] × [-1..1]`) for shadows, wet-road headlight/taillight streaks,
/// and camera-facing chimney smoke puffs.
pub fn fx_quad_mesh() -> MeshData {
    let mut m = MeshData::new();
    let corners = [
        (vec3(-1., 0., -1.), vec2(0., 0.)),
        (vec3(1., 0., -1.), vec2(1., 0.)),
        (vec3(1., 0., 1.), vec2(1., 1.)),
        (vec3(-1., 0., 1.), vec2(0., 1.)),
    ];
    for (p, uv) in corners {
        m.push_vert(p, Vec3::Y, uv, 0xffffff, [0., 0., 0., 0.]);
    }
    // Single-sided quad (pipeline uses cull_mode: None, avoiding 2x FX overdraw).
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    m
}

/// Subdivided water-hugging ribbon (`[-1..1]` across × `[0..1]` aft) so boat wakes
/// follow the curved river path and ride the swell cleanly without clipping waves.
pub fn wake_ribbon_mesh() -> MeshData {
    let mut m = MeshData::new();
    let cols = 4u32;
    let rows = 14u32;
    for j in 0..=rows {
        let v = j as f32 / rows as f32;
        for i in 0..=cols {
            let u = i as f32 / cols as f32;
            let x = u * 2.0 - 1.0;
            m.push_vert(
                vec3(x, 0., v),
                Vec3::Y,
                vec2(u, v),
                0xffffff,
                [0., 0., 1., v],
            );
        }
    }
    let stride = cols + 1;
    for j in 0..rows {
        for i in 0..cols {
            let a = j * stride + i;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            m.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    m
}
