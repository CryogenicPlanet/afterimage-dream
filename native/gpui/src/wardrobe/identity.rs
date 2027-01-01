//! Who wears a rig is independent of which skeleton plays its clips. In a
//! personal memory only the dreamer is there in person. The other named
//! residents still need their dialogue slots but are projections.
use super::{Part, SkinVertex, smooth};
use crate::{data::NAMES, geometry::hash};
use dream_layers::Depth;
use glam::{Mat3, Vec3, vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Identity {
    seed: u32,
    scene: u32,
    slot: usize,
}

impl Identity {
    /// None keeps the authored principal, including in the portrait contract.
    pub fn projection(seed: u32, scene: u32, slot: usize) -> Option<Self> {
        let memory = scene.checked_sub(Depth::Memory as u32);
        if slot < NAMES.len() && memory.is_none_or(|host| host as usize == slot) {
            return None;
        }
        Some(Self { seed, scene, slot })
    }

    /// Personal rooms use slots 8 and 9 for watchers. Borrow the otherwise
    /// empty second row of guests for visitors of similar stature and gait.
    pub fn understudy(self) -> Option<usize> {
        const RIGS: [usize; NAMES.len()] = [14, 11, 8, 13, 12, 9, 10, 15];
        RIGS.get(self.slot).map(|rig| rig + 8)
    }

    pub fn generate(self) -> Features {
        // Stratify the people wearing the same cut across eight intervals.
        // Odd strides permute the intervals independently for each feature.
        let family = self.seed
            ^ self.scene.wrapping_mul(0x9e3779b9)
            ^ ((self.slot / 64) as u32).wrapping_mul(0x27d4eb2d)
            ^ (self.slot as u32 % 8).wrapping_mul(0x85ebca6b);
        let lane = self.slot / 8 % 8;
        let draw = |k: usize| hash((family as usize).wrapping_add(k));
        let stratum = |k: usize| {
            (lane * (1 + 2 * ((draw(k) * 4.) as usize % 4)) + (draw(k + 64) * 8.) as usize) % 8
        };
        let feature =
            |k: usize| (stratum(k) as f32 + 0.15 + 0.70 * draw(128 + lane * 64 + k)) * 0.25 - 1.;
        // Each palette entry names a compatible map already in the wardrobe.
        let skins = if self.slot.is_multiple_of(2) {
            [8, 2, 12, 6, 14, 8, 2, 12]
        } else {
            [11, 5, 15, 9, 13, 11, 5, 15]
        };
        let skin = skins[stratum(20)];
        let age = (0.45
            + 0.40 * feature(21)
            + if matches!(skin, 6 | 9 | 13 | 14) {
                0.25
            } else {
                0.
            })
        .min(1.);
        Features {
            jaw: feature(0),
            chin: feature(1),
            cheek: feature(2),
            high: feature(3),
            length: feature(4),
            round: feature(5),
            bridge: feature(6),
            nose: feature(7),
            tip: feature(8),
            tilt: feature(9),
            ridge: feature(10),
            arch: feature(11),
            spacing: feature(12),
            depth: feature(13),
            slant: feature(14),
            lips: feature(15),
            width: feature(16),
            skew: feature(17),
            skin,
            age,
            warmth: feature(22),
            tone: feature(23),
            iris: [1, 3, 0, 5, 12, 4, 8, 15][stratum(24)],
            brow: if self.slot.is_multiple_of(2) {
                [0, 4, 7, 15, 4, 9, 15, 0][stratum(25)]
            } else {
                [1, 2, 3, 7, 9, 11, 13, 15][stratum(25)]
            },
            // Keep Tess's bright copper waves recognisable across the room.
            hair: if self.slot % 8 == 4 {
                [0, 1, 2, 1, 7, 12, 13, 15][stratum(26)]
            } else if matches!(skin, 2 | 5 | 13) {
                [2, 1, 0, 2, 1, 13, 7, 1][stratum(26)]
            } else {
                [0, 1, 2, 4, 7, 12, 13, 15][stratum(26)]
            },
            sweep: feature(27),
            loft: feature(28),
            thickness: feature(29),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Features {
    jaw: f32,
    chin: f32,
    cheek: f32,
    high: f32,
    length: f32,
    round: f32,
    bridge: f32,
    nose: f32,
    tip: f32,
    tilt: f32,
    ridge: f32,
    arch: f32,
    spacing: f32,
    depth: f32,
    slant: f32,
    lips: f32,
    width: f32,
    skew: f32,
    pub skin: usize,
    pub age: f32,
    pub warmth: f32,
    pub tone: f32,
    pub iris: usize,
    pub brow: usize,
    pub hair: usize,
    pub sweep: f32,
    pub loft: f32,
    pub thickness: f32,
}

/// In millimetres about the midpoint between the eyes. The lip line and
/// eyeball centres are measured on each actual scan, not estimated by height.
pub(crate) struct Head {
    vertices: Vec<SkinVertex>,
    brows: std::ops::Range<usize>,
    eyes: [Vec3; 2],
    mouth: Vec3,
}

impl Head {
    pub fn new(
        vertices: &[SkinVertex],
        indices: &[u16],
        parts: &[Part],
        eyes: [Vec3; 2],
        mouth: Vec3,
    ) -> Self {
        // drop_unused packs each part in first-use order. Brow patches have
        // identical topology, but each texture has its own atlas coordinates.
        let mut rest = indices;
        let brows = parts
            .iter()
            .find_map(|part| {
                let (own, next) = rest.split_at(part.indices);
                rest = next;
                (part.kind == "brow")
                    .then(|| own[0] as usize..*own.iter().max().unwrap() as usize + 1)
            })
            .expect("wardrobe brows");
        Self {
            vertices: vertices.to_vec(),
            brows,
            eyes,
            mouth,
        }
    }

    pub fn sculpt(&self, traits: Features, brow: &Head) -> (Vec<SkinVertex>, [Vec3; 2]) {
        let origin = self.eyes[0].midpoint(self.eyes[1]);
        let shape = Shape {
            rotation: (0.08 * traits.slant).sin_cos(),
            traits,
            eyes: self.eyes.map(|p| (p - origin) * 1000.),
            mouth: (self.mouth - origin) * 1000.,
        };
        let mut v = self.vertices.clone();
        let patch = &brow.vertices[brow.brows.clone()];
        assert_eq!(self.brows.len(), patch.len());
        for (hair, source) in v[self.brows.clone()].iter_mut().zip(patch) {
            hair.uv = source.uv;
        }
        for point in &mut v {
            let p = Vec3::from(point.pos);
            let q = (p - origin) * 1000.;
            if q.z <= -48. || q.y <= shape.mouth.y - 57. || q.y >= 49. {
                continue;
            }
            let delta = shape.offset(q);
            if delta == Vec3::ZERO {
                continue;
            }
            point.pos = (p + delta * 0.001).into();
            // Transport the authored smooth normal by the inverse transpose
            // of the local deformation. Identical positions on opposite sides
            // of a UV cut see the very same field and differential.
            let derivative =
                |d: Vec3| d + (shape.offset(q + d * 0.25) - shape.offset(q - d * 0.25)) * 2.;
            let [a, b, c] = [Vec3::X, Vec3::Y, Vec3::Z].map(derivative);
            let cofactor = Mat3::from_cols(b.cross(c), c.cross(a), a.cross(b));
            let n = Vec3::from(point.normal);
            let moved = (cofactor * n).normalize_or(n);
            point.normal = moved.into();
            // Keep the occluded share and hair-root density of the baked sky.
            let sky = Vec3::new(
                point.open[0] as f32,
                point.open[1] as f32,
                point.open[2] as f32,
            );
            let sky = (cofactor * sky).normalize_or_zero() * sky.length();
            for (k, x) in sky.to_array().into_iter().enumerate() {
                point.open[k] = x.round().clamp(-127., 127.) as i8;
            }
        }
        (
            v,
            std::array::from_fn(|i| self.eyes[i] + shape.offset(shape.eyes[i]) * 0.001),
        )
    }
}

struct Shape {
    rotation: (f32, f32),
    traits: Features,
    eyes: [Vec3; 2],
    mouth: Vec3,
}

impl Shape {
    fn offset(&self, p: Vec3) -> Vec3 {
        let f = &self.traits;
        let x = p.x.abs();
        let side = p.x.signum();
        let y = p.y;
        let lip = y - self.mouth.y;
        let front = smooth(-48., -4., p.z) * smooth(49., 23., y) * smooth(-57., -28., lip);
        if front == 0. {
            return Vec3::ZERO;
        }
        let patch = |dx: f32, dy: f32| (1. - dx * dx - dy * dy).max(0.).powi(2);
        let jaw = patch((x - 55.) / 51., (lip + 6.) / 49.);
        let chin = patch(x / 46., (lip + 32.) / 32.);
        let cheek = patch((x - 49.) / 39., (y + 30.) / 35.);
        let lower = smooth(-10., self.mouth.y - 31., y);
        let round = patch((x - 47.) / 42., (lip - 10.) / 52.);
        let bridge = patch(x / 18., (y + 13.) / 34.);
        let nose = patch(x / 30., (y - self.mouth.y * 0.56) / 24.);
        let tip = patch(x / 19., (y - self.mouth.y * 0.51) / 18.) * smooth(17., 35., p.z);
        let brow = patch((x - 32.) / 37., (y - 16.) / 19.);
        let mouth = patch(x / 46., lip / 22.) * smooth(-8., 13., p.z);
        let mut move_by = vec3(
            p.x * (0.095 * f.jaw * jaw
                + 0.077 * f.cheek * cheek
                + 0.048 * f.round * round
                + 0.19 * f.nose * nose
                + 0.21 * f.width * mouth)
                + f.skew * (1.35 * chin + 0.7 * tip + 0.6 * mouth),
            -6.8 * f.length * lower
                + 3.4 * f.high * cheek
                + 2.6 * f.tilt * tip
                + 2.9 * f.arch * brow
                + 0.24 * f.lips * lip * mouth
                + side * f.skew * mouth * smooth(0., 21., x),
            5. * f.chin * chin
                + 3. * f.cheek * cheek
                + 3.4 * f.round * round
                + 3.1 * f.bridge * bridge
                + 4.2 * f.tip * tip
                + 2.8 * f.ridge * brow
                + 2.2 * f.lips * mouth,
        );
        // Translate each globe rigidly with the socket. Rotate the canthi
        // around the viewing axis, so even a closed lid stays on the sphere.
        let eye = self.eyes[usize::from(p.x < 0.)];
        let d = p - eye;
        let orbit = smooth(36., 18., d.length()) * smooth(0., 11., x);
        let (sin, cos) = self.rotation;
        let sin = side * sin;
        let socket = vec3(
            side * 2.55 * f.spacing + (cos - 1.) * d.x - sin * d.y,
            0.6 * side * f.skew + sin * d.x + (cos - 1.) * d.y,
            2.35 * f.depth,
        );
        move_by *= front;
        move_by.lerp(socket, orbit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::Resources,
        memory::{WATCHERS, WORLDS},
        stage::VISITORS,
        wardrobe::{CAST, EYES, Motion, Wardrobe, hair, teeth},
    };
    use std::collections::{HashMap, HashSet};

    #[test]
    fn only_principals_and_the_dreamer_get_authored_faces() {
        for seed in [0, 1737324, u32::MAX] {
            let mut keys = HashSet::new();
            let mut shapes = HashSet::new();
            let mut check = |scene, slot| {
                let key =
                    Identity::projection(seed, scene, slot).expect("projection reused a principal");
                assert!(keys.insert(key));
                let f = key.generate();
                assert!(shapes.insert([f.jaw, f.nose, f.spacing, f.lips].map(f32::to_bits)));
                assert_eq!(f, key.generate());
                assert_ne!(
                    f,
                    Identity {
                        seed: seed.wrapping_add(1),
                        ..key
                    }
                    .generate()
                );
            };
            for scene in 0..Depth::Memory as u32 {
                for i in 0..NAMES.len() {
                    assert_eq!(Identity::projection(seed, scene, i), None);
                }
                for i in NAMES.len()..CAST + VISITORS {
                    check(scene, i);
                }
            }
            for w in WORLDS.iter() {
                let scene = Depth::Memory as u32 + w.owner as u32;
                for (i, name) in NAMES.iter().enumerate() {
                    if i == w.owner {
                        assert_eq!(Identity::projection(seed, scene, i), None);
                    } else if w.room.resident(name).is_some() {
                        let proxy = Identity::projection(seed, scene, i)
                            .and_then(Identity::understudy)
                            .unwrap();
                        assert!((NAMES.len() + WATCHERS.len()..CAST).contains(&proxy));
                        assert!(super::super::model_id(proxy) >= NAMES.len());
                        assert_eq!(proxy % 2, i % 2);
                        check(scene, proxy);
                    }
                }
                for i in 0..WATCHERS.len() {
                    check(scene, NAMES.len() + i);
                }
            }
            for i in CAST..CAST + VISITORS {
                check(0, i + CAST + VISITORS);
            }
        }
    }

    #[test]
    fn fitted_faces_keep_seams_globes_teeth_and_neck_together() {
        let dir = Resources::locate().unwrap().wardrobe;
        let rack = Wardrobe::load(&dir).unwrap();
        let mut total = 0;
        let mut brow_layout = None;
        for (rig, a) in rack.actors().iter().enumerate() {
            let (mut vertices, mut indices) = a.mesh(&dir).unwrap();
            let mut parts = a.parts.clone();
            let mouth = teeth::fit(&mut vertices, &mut indices, &mut parts);
            let end = hair::grow(&mut vertices, &mut indices, &mut parts, rig, a.height).unwrap();
            if rig >= 8 {
                total += end * size_of::<SkinVertex>() * 7;
            }
            let mut rest = indices.as_slice();
            for part in &parts {
                let (own, next) = rest.split_at(part.indices);
                rest = next;
                if part.kind == "brow" {
                    let layout = own.iter().map(|i| i - own[0]).collect::<Vec<_>>();
                    assert_eq!(&layout, brow_layout.get_or_insert_with(|| layout.clone()));
                }
                let facial = matches!(part.kind.as_str(), "skin" | "brow" | "lash" | "eye");
                assert!(own.iter().all(|&i| ((i as usize) < end) == facial));
            }
            let head = Head::new(&vertices[..end], &indices, &parts, rack.eyes(rig), mouth);

            let mut joined = HashMap::new();
            let mut pairs = vec![];
            for (i, v) in head.vertices.iter().enumerate() {
                if let Some(prev) = joined.insert(v.pos.map(f32::to_bits), i) {
                    pairs.push((prev, i));
                }
            }
            assert!(!pairs.is_empty());
            for k in 0..8 {
                let slot = if rig < 8 { rig } else { rig + 8 * k };
                let scene = Depth::Memory as u32 + ((rig + 1 + k) % 8) as u32;
                let f = Identity {
                    seed: 1737324 + k as u32,
                    scene,
                    slot,
                }
                .generate();
                let (v, eyes) = head.sculpt(f, &head);
                if k == 0 {
                    let (again, gaze) = head.sculpt(f, &head);
                    assert_eq!(eyes, gaze);
                    assert_eq!(
                        bytemuck::cast_slice::<_, u8>(&v),
                        bytemuck::cast_slice::<_, u8>(&again)
                    );
                }
                for &(a, b) in &pairs {
                    assert_eq!(v[a].pos, v[b].pos);
                }
                let mut moved = 0;
                for (base, now) in head.vertices.iter().zip(&v) {
                    let p = Vec3::from(base.pos);
                    let q = Vec3::from(now.pos);
                    assert!(p.distance(q) < 0.015, "{rig}: {p:?} -> {q:?}");
                    if p.y < mouth.y - 0.057 || p.z < 0.06 || p.y > head.eyes[0].y + 0.050 {
                        assert_eq!(p, q);
                    }
                    if p.distance(q) > 0.001 {
                        moved += 1;
                    }
                    assert_eq!(base.weights, now.weights);
                    assert_eq!(base.joints, now.joints);
                    assert_eq!(base.uv, now.uv);
                    if p != q {
                        assert!(Vec3::from(now.normal).is_normalized());
                    }
                    let joint = base.joints[0] as usize;
                    if joint >= EYES {
                        let eye = joint - EYES;
                        assert!((q.distance(eyes[eye]) - p.distance(head.eyes[eye])).abs() < 1e-6);
                    }
                }
                assert!(moved > 150);
                // Include the lip seam and both rows of enamel. The central
                // incisors should remain just behind the closed lip plane.
                let front = v
                    .iter()
                    .filter(|p| p.uv[0] < -0.5)
                    .map(|p| p.pos[2])
                    .fold(f32::NEG_INFINITY, f32::max);
                let lip = head
                    .vertices
                    .iter()
                    .position(|p| p.pos == mouth.to_array())
                    .unwrap();
                assert!((0.002..0.009).contains(&(v[lip].pos[2] - front)));
                // Bound stretch and compression over every skin edge.
                for tri in indices[..parts[0].indices].as_chunks::<3>().0 {
                    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                        let [a, b] = [tri[i] as usize, tri[j] as usize];
                        let dist = |verts: &[SkinVertex]| {
                            Vec3::from(verts[a].pos).distance(verts[b].pos.into())
                        };
                        let old = dist(&head.vertices);
                        let new = dist(&v);
                        assert!(
                            new + 1e-6 >= 0.33 * old && new <= old * 1.8 + 1e-6,
                            "rig {rig} lane {k} edge {old} -> {new}"
                        );
                    }
                }
                let pose = rack.sample_at(
                    slot,
                    &Motion {
                        attention: 1.,
                        look_at: vec3(0.3, 1.6, 2.),
                        ..Default::default()
                    },
                    1.,
                    Default::default(),
                    0.,
                    eyes,
                );
                for (j, center) in eyes.into_iter().enumerate() {
                    let p = pose.bones[EYES + j].transform_point3(center);
                    assert!(p.distance(pose.bones[26].transform_point3(center)) < 1e-5);
                }
            }
        }
        assert!(total < 40 * 1024 * 1024, "{total} bytes of faces");
        eprintln!("Full projection pool: {total} bytes of vertices");
    }
}
