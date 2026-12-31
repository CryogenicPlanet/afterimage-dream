//! Carved and turned joinery. Every piece is a real profile in a unit box, so
//! one mesh serves any length and lamps draw a line along each bead.
use crate::geometry::{Mesh, Vertex, radial};
use glam::{Vec2, Vec3, vec2, vec3};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_2, PI, TAU},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Moulding {
    /// Plinth board with a torus and a cove above it.
    Skirting,
    /// The rail that keeps chairs off the silk.
    Rail,
    /// Bolection stick with mitred ends. +Y is the outer edge.
    Frame,
    /// Cove and corona. The top is at +Y.
    Cornice,
    /// A row of small blocks, twelve to the unit.
    Dentils,
    /// Attic base, tapered shaft and leaf capital of a column.
    Base,
    Shaft,
    Capital,
    /// Acanthus boss for the middle of a coffer, facing +Z.
    Rosette,
}

/// Sides of a column. Its outline strays two millimetres from the circle.
const AROUND: u32 = 32;

/// Build one curve of a profile out of short chords, so many to a radian.
fn arc(out: &mut Vec<Vec2>, fine: f32, centre: Vec2, reach: Vec2, from: f32, to: f32) {
    let chords = (1. + fine * (to - from).abs()).round();
    out.extend((0..=chords as u32).map(|i| {
        let (s, c) = (from + (to - from) * i as f32 / chords).sin_cos();
        centre + reach * vec2(c, s)
    }));
}

impl Moulding {
    /// Height against projection, from the bottom up. Y is -0.5..0.5 and Z 0..1.
    fn section(self) -> Vec<Vec2> {
        let mut p = vec![];
        let q = FRAC_PI_2;
        // Chords share their normals, so a stick shows them only where it is cut.
        let curve = |p: &mut _, centre, reach, from, to| arc(p, 1., centre, reach, from, to);
        match self {
            Self::Skirting => {
                p.extend([vec2(-0.5, 0.), vec2(-0.5, 0.72), vec2(0.14, 0.70)]);
                p.push(vec2(0.15, 0.58));
                curve(&mut p, vec2(0.22, 0.58), vec2(0.07, 0.24), PI, 0.);
                // A cove runs back to the fillet at the wall.
                p.push(vec2(0.31, 0.56));
                curve(&mut p, vec2(0.46, 0.56), vec2(0.15, 0.36), PI, PI + q);
                p.extend([vec2(0.5, 0.20), vec2(0.5, 0.)]);
            }
            Self::Rail => {
                p.extend([vec2(-0.5, 0.), vec2(-0.5, 0.26)]);
                curve(&mut p, vec2(-0.5, 0.62), vec2(0.26, 0.36), -q, 0.);
                p.extend([vec2(-0.22, 0.66), vec2(-0.22, 0.74)]);
                curve(&mut p, vec2(0.02, 0.74), vec2(0.22, 0.26), PI, 0.);
                p.extend([vec2(0.25, 0.66), vec2(0.30, 0.66)]);
                curve(&mut p, vec2(0.38, 0.52), vec2(0.08, 0.20), PI, 0.);
                p.extend([vec2(0.5, 0.40), vec2(0.5, 0.)]);
            }
            Self::Frame => {
                p.extend([vec2(-0.5, 0.), vec2(-0.5, 0.16)]);
                curve(&mut p, vec2(-0.39, 0.18), vec2(0.10, 0.24), PI, 0.);
                p.push(vec2(-0.27, 0.16));
                curve(&mut p, vec2(-0.27, 0.62), vec2(0.28, 0.44), -q, -0.12);
                curve(&mut p, vec2(0.19, 0.60), vec2(0.17, 0.40), PI, 0.);
                p.extend([vec2(0.38, 0.40), vec2(0.42, 0.36)]);
                p.extend([vec2(0.5, 0.34), vec2(0.5, 0.)]);
            }
            Self::Cornice => {
                p.extend([vec2(-0.5, 0.), vec2(-0.5, 0.10), vec2(-0.44, 0.10)]);
                curve(&mut p, vec2(-0.38, 0.10), vec2(0.06, 0.09), PI, 0.);
                p.push(vec2(-0.30, 0.11));
                // The great cove, lit from below by the sconces.
                curve(&mut p, vec2(-0.30, 0.62), vec2(0.42, 0.50), -q, 0.);
                p.extend([vec2(0.13, 0.62), vec2(0.13, 0.78), vec2(0.26, 0.78)]);
                curve(&mut p, vec2(0.26, 0.90), vec2(0.16, 0.12), -q, 0.);
                p.extend([vec2(0.42, 1.), vec2(0.5, 1.), vec2(0.5, 0.)]);
            }
            _ => unreachable!("not a run of moulding"),
        }
        p
    }
    /// Half extent of a turned piece, from the bottom up.
    fn turning(self) -> Vec<Vec2> {
        let mut p = vec![];
        let q = FRAC_PI_2;
        // A turned piece shows its outline all the way round.
        let curve = |p: &mut _, centre, reach, from, to| arc(p, 2., centre, reach, from, to);
        match self {
            Self::Base => {
                p.push(vec2(-0.5, 0.90));
                curve(&mut p, vec2(-0.30, 0.90), vec2(0.17, 0.10), PI, 0.);
                p.extend([vec2(-0.10, 0.90), vec2(-0.10, 0.86)]);
                curve(&mut p, vec2(0.05, 0.86), vec2(0.13, -0.08), PI, 0.);
                p.push(vec2(0.20, 0.85));
                curve(&mut p, vec2(0.32, 0.83), vec2(0.11, 0.07), PI, 0.);
                p.extend([vec2(0.45, 0.80), vec2(0.5, 0.79), vec2(0.5, 0.70)]);
            }
            Self::Shaft => {
                // Straight for a third, then drawn in along a slow curve.
                p.extend((0..=8).map(|i| {
                    let t = i as f32 / 8.;
                    let k = ((t - 0.33) / 0.67).max(0.);
                    vec2(t - 0.5, 1. - 0.13 * k * k)
                }));
            }
            Self::Capital => {
                p.push(vec2(-0.5, 0.60));
                curve(&mut p, vec2(-0.45, 0.60), vec2(0.045, 0.05), PI, 0.);
                p.push(vec2(-0.40, 0.57));
                curve(&mut p, vec2(-0.38, 0.86), vec2(0.74, 0.28), -q, 0.);
            }
            _ => unreachable!("not a turned piece"),
        }
        p
    }

    pub fn mesh(self) -> Mesh {
        let mut mesh = Mesh::default();
        match self {
            Self::Skirting | Self::Rail | Self::Frame | Self::Cornice => {
                let p = self.section();
                for (a, b, na, nb, da, db) in folds(&p) {
                    strip(&mut mesh, 1, |u| {
                        let x = u - 0.5;
                        [
                            (vec3(x, a.x, a.y), vec3(0., na.x, na.y), da),
                            (vec3(x, b.x, b.y), vec3(0., nb.x, nb.y), db),
                        ]
                    });
                }
            }
            Self::Dentils => {
                for i in 0..12 {
                    let x = (i as f32 + 0.5) / 12. - 0.5;
                    let half = 0.028;
                    // Front, underside and both cheeks. The rest is buried.
                    for (n, u, v) in [
                        (Vec3::Z, Vec3::X, Vec3::Y),
                        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
                        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
                        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
                    ] {
                        let size = vec3(half, 0.5, 0.5);
                        strip(&mut mesh, 1, |t| {
                            [-1., 1.].map(|k| {
                                let p = (n + u * (2. * t - 1.) + v * k) * size;
                                let deep = if p.z > 0. { 0.1 } else { 0.9 };
                                (p + vec3(x, 0., 0.5), n, deep)
                            })
                        });
                    }
                }
            }
            Self::Base | Self::Shaft | Self::Capital => {
                let p = self.turning();
                for (a, b, na, nb, da, db) in folds(&p) {
                    strip(&mut mesh, AROUND, |u| {
                        let d = radial(u * TAU);
                        let at = |p: Vec2| d * p.y + Vec3::Y * p.x;
                        [(at(a), at(na), da), (at(b), at(nb), db)]
                    });
                }
                if self == Self::Capital {
                    capital(&mut mesh);
                }
            }
            Self::Rosette => {
                for (ring, count, long) in [(0., 8, 0.5), (0.5, 8, 0.33)] {
                    for i in 0..count {
                        let a = (i as f32 + ring) * TAU / count as f32;
                        let out = vec3(a.cos(), a.sin(), 0.);
                        let lift = 0.10 + 0.24 * ring;
                        leaf(&mut mesh, out, Vec3::Z, |t| {
                            let bow = (t * PI * 0.86).sin();
                            (
                                out * (long * t) + Vec3::Z * (lift + 0.30 * bow),
                                0.30 * long,
                            )
                        });
                    }
                }
                let start = mesh.vertices.len();
                mesh.patch(16, 6, |u, v| {
                    let (s, c) = (v * FRAC_PI_2).sin_cos();
                    let d = vec3((u * TAU).cos(), (u * TAU).sin(), 0.);
                    let n = d * c + Vec3::Z * s;
                    (n * vec3(0.11, 0.11, 0.20) + Vec3::Z * 0.36, n)
                });
                for v in &mut mesh.vertices[start..] {
                    v.uv[1] = 0.12;
                }
            }
        }
        for v in &mut mesh.vertices {
            // building() reads the mitre and the construction from here.
            v.params = [0.6, f32::from(self == Self::Frame), -2., 0.];
        }
        weld(&mut mesh);
        mesh
    }
}

/// Chords that share a normal share the vertices between them too, which
/// spares every pass about half of the work.
fn weld(mesh: &mut Mesh) {
    let mut kept: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut vertices = vec![];
    for i in &mut mesh.indices {
        let v = mesh.vertices[*i as usize];
        *i = *kept
            .entry(bytemuck::bytes_of(&v).to_vec())
            .or_insert_with(|| {
                vertices.push(v);
                vertices.len() as u32 - 1
            });
    }
    mesh.vertices = vertices;
}

/// Chords of a profile with their normals, and how sheltered each end is from
/// dusters and hands. Neighbours that nearly line up share a normal.
fn folds(p: &[Vec2]) -> Vec<(Vec2, Vec2, Vec2, Vec2, f32, f32)> {
    let p: Vec<_> = p
        .iter()
        .enumerate()
        .filter(|&(i, v)| i == 0 || v.distance(p[i - 1]) > 1e-4)
        .map(|(_, v)| *v)
        .collect();
    // Y runs up the profile, so the outside lies to its right.
    let normal = |i: usize| {
        let d = (p[i + 1] - p[i]).normalize();
        vec2(-d.y, d.x)
    };
    let last = p.len() - 2;
    (0..=last)
        .map(|i| {
            let n = normal(i);
            let join = |j: Option<usize>| match j.map(normal) {
                Some(m) if m.dot(n) > 0.55 => (m + n).normalize(),
                _ => n,
            };
            let before = i.checked_sub(1);
            let after = (i < last).then_some(i + 1);
            let hollow = |a: Option<usize>, b: Option<usize>| match (a, b) {
                (Some(a), Some(b)) => {
                    let turn = normal(a)
                        .perp_dot(normal(b))
                        .atan2(normal(a).dot(normal(b)));
                    (0.5 + turn * 0.9).clamp(0., 1.)
                }
                _ => 0.5,
            };
            (
                p[i],
                p[i + 1],
                join(before),
                join(after),
                hollow(before, Some(i)),
                hollow(Some(i), after),
            )
        })
        .collect()
}

fn strip(mesh: &mut Mesh, count: u32, f: impl Fn(f32) -> [(Vec3, Vec3, f32); 2]) {
    let start = mesh.vertices.len() as u32;
    for i in 0..=count {
        let u = i as f32 / count as f32;
        for (p, n, deep) in f(u) {
            mesh.vertices.push(Vertex {
                position: p.to_array(),
                normal: n.normalize_or(Vec3::Y).to_array(),
                uv: [u, deep],
                tint: [1.; 4],
                params: [0.; 4],
            });
        }
        if i < count {
            let a = start + i * 2;
            mesh.indices
                .extend_from_slice(&[a, a + 2, a + 1, a + 2, a + 3, a + 1]);
        }
    }
}

/// A lobed leaf along a path, raised into a rib and cupped at its sides. It
/// starts out `along` one way, `seen` from the other, and may roll over.
fn leaf(mesh: &mut Mesh, along: Vec3, seen: Vec3, path: impl Fn(f32) -> (Vec3, f32)) {
    let side = along.cross(seen).normalize();
    let at = |u: f32, v: f32| {
        // Rows crowd towards the tip, which is round and curls.
        let t = (v * FRAC_PI_2).sin();
        let (p, wide) = path(t);
        let s = 2. * u - 1.;
        // A row falls on every lobe and every notch.
        let lobes = 0.82 + 0.18 * (v * 3. * PI).cos().abs();
        let shape = (PI * (0.12 + 0.88 * t)).sin().max(0.).sqrt() * lobes;
        let (ahead, _) = path(t + 0.01);
        let face = side.cross(ahead - p).normalize_or(seen);
        let rise = wide * (0.30 * (1. - s.abs()) - 0.22 * s * s);
        (p + side * (s * wide * shape) + face * rise, face)
    };
    let start = mesh.vertices.len();
    mesh.patch(4, 6, |u, v| {
        // At the very tip the sides meet and no longer span a plane.
        let near = v.min(0.96);
        let (p, face) = at(u, near);
        let n = (at(u, near + 0.01).0 - p).cross(at(u + 0.01, near).0 - p);
        let n = n.normalize_or(face);
        (at(u, v).0, if n.dot(face) < 0. { -n } else { n })
    });
    for v in &mut mesh.vertices[start..] {
        // Gold rubs off the rib and the lip and stays dirty at the root.
        let [u, t] = v.uv;
        v.uv[1] = (0.85 - 0.75 * t - 0.25 * (1. - (2. * u - 1.).abs())).clamp(0., 1.);
    }
}

fn capital(mesh: &mut Mesh) {
    for (tier, rise, reach) in [(0., 0.44, 0.27), (0.5, 0.74, 0.34)] {
        for i in 0..8 {
            let out = radial((i as f32 + tier) * TAU / 8.);
            leaf(mesh, Vec3::Y, out, |t| {
                // Climb the bell, then roll over at the tip.
                let roll = ((t - 0.62) / 0.38).max(0.);
                let y = -0.40 + rise * (t - 0.42 * roll * roll);
                let r = 0.60 + 0.10 * t + reach * (0.35 * t * t + 0.62 * roll);
                (out * r + Vec3::Y * y, 0.225)
            });
        }
    }
    // The abacus is a square with hollowed sides and clipped horns.
    let rim = |u: f32| {
        let a = u * TAU;
        let k = (2. * (a - PI / 4.)).cos().abs();
        radial(a) * (1.02 + 0.22 * (1. - k).powi(2) - 0.10 * k)
    };
    for (y0, y1, r0, r1, n) in [
        (0.36, 0.36, 0.6, 1., Vec3::NEG_Y),
        (0.36, 0.42, 1., 1., Vec3::ZERO),
        (0.42, 0.5, 1.05, 1.05, Vec3::ZERO),
        (0.42, 0.42, 1., 1.05, Vec3::NEG_Y),
        (0.5, 0.5, 1.05, 0., Vec3::Y),
    ] {
        strip(mesh, AROUND, |u| {
            let d = rim(u);
            let n = if n == Vec3::ZERO { d } else { n };
            [
                (d * r0 + Vec3::Y * y0, n, 0.3),
                (d * r1 + Vec3::Y * y1, n, 0.2),
            ]
        });
    }
}

#[test]
fn every_profile_closes_on_the_wall_and_faces_the_room() {
    for part in [
        Moulding::Skirting,
        Moulding::Rail,
        Moulding::Frame,
        Moulding::Cornice,
    ] {
        let p = part.section();
        assert_eq!((p[0].y, p.last().unwrap().y), (0., 0.), "{part:?}");
        for v in part.mesh().vertices {
            let [x, y, z] = v.position;
            assert!(x.abs() <= 0.501 && y.abs() <= 0.501, "{part:?} {y}");
            assert!((-0.001..=1.001).contains(&z), "{part:?} {z}");
            assert!((Vec3::from(v.normal).length() - 1.).abs() < 1e-3);
        }
        // Only a crease needs two vertices at each end of a stick.
        let creases = folds(&p)
            .windows(2)
            .filter(|pair| pair[0].3 != pair[1].2)
            .count();
        assert_eq!(
            part.mesh().vertices.len(),
            2 * (folds(&p).len() + 1 + creases),
            "{part:?}"
        );
        // More of the face looks into the room than back into the wall.
        let facing: f32 = folds(&p)
            .iter()
            .map(|(a, b, n, ..)| n.y * a.distance(*b))
            .sum();
        assert!(facing > 0.5, "{part:?} {facing}");
    }
}
