//! Who wears a rig is independent of which skeleton plays its clips. In a
//! personal memory only the dreamer is there in person. The other named
//! residents still need their dialogue slots but are projections.
use super::{Part, SkinVertex, smooth};
use crate::{data::NAMES, geometry::hash};
use dream_layers::Depth;
use glam::{FloatExt, Mat3, Vec3, vec3};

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

    /// Somebody in the street, as `body`. Numbered far above every guest, and
    /// one family after another, so neighbours never share a face.
    pub fn passerby(seed: u32, number: usize, body: usize) -> Self {
        Self {
            seed,
            scene: 0,
            slot: 1024 + 8 * number + body % 8,
        }
    }

    /// How a figure too far away to have a face shows the same person: linear
    /// skin and hair.
    pub fn colouring(self) -> (Vec3, Vec3) {
        let f = self.generate(28.);
        let skin = match f.skin {
            2 | 5 | 13 => vec3(0.120, 0.058, 0.036),
            6 | 8 | 11 => vec3(0.300, 0.155, 0.095),
            _ => vec3(0.520, 0.310, 0.215),
        };
        (skin, f.hair)
    }

    /// Personal rooms use slots 8 and 9 for watchers. Borrow the otherwise
    /// empty second row of guests for visitors of similar stature and gait.
    pub fn understudy(self) -> Option<usize> {
        const RIGS: [usize; NAMES.len()] = [14, 11, 8, 13, 12, 9, 10, 15];
        RIGS.get(self.slot).map(|rig| rig + 8)
    }

    fn generate(self, projection_mm: f32) -> Features {
        // Guests who share a cut walk an eight-place wheel. An odd stride
        // visits each place once, with independent wheels for shape and colour.
        let family = self.seed
            ^ self.scene.wrapping_mul(0x9e3779b9)
            ^ ((self.slot / 64) as u32).wrapping_mul(0x27d4eb2d)
            ^ (self.slot as u32 % 8).wrapping_mul(0x85ebca6b);
        let lane = self.slot / 8 % 8;
        let draw = |k: usize| hash((family as usize).wrapping_add(k));
        let stratum = |k: usize| {
            (lane * (1 + 2 * ((draw(k) * 4.) as usize % 4)) + (draw(k + 64) * 8.) as usize) % 8
        };
        let detail = |k: usize| 2. * draw(128 + lane * 64 + k) - 1.;
        let feminine = self.slot.is_multiple_of(2);
        let shape = Contour::fit(stratum(18), feminine, projection_mm, detail);
        // Keep the four consecutive guests of a given cut on different
        // scans. Tint, fine lines and pigmentation vary within a scan.
        let group = self.seed ^ self.scene.wrapping_mul(0x9e3779b9);
        let start = (hash(group as usize) * 8.) as usize;
        // Stagger the four costumes for each group so a single row
        // doesn't draw the same complexion for most of the room.
        let phase = (lane + start + (self.slot / 2) % 4 + usize::from(!feminine)) % 8;
        let skin = if feminine {
            [8, 2, 12, 6, 8, 2, 12, 14]
        } else {
            [11, 5, 15, 9, 11, 13, 15, 9]
        }[phase];
        let age = (0.41
            + 0.31 * detail(21)
            + if matches!(skin, 6 | 9 | 13 | 14) {
                0.26
            } else {
                0.
            })
        .min(1.);
        let pigment = hair_pigment(skin, age, stratum(26));
        // A tight coil or a close crop catches more exposed highlights.
        let pigment = match self.slot % 8 {
            2 | 5 => pigment.min(vec3(0.090, 0.059, 0.040)) * 0.80,
            // Keep the auburn bob distinct from Tess's signature copper.
            4 if skin == 12 => pigment.lerp(vec3(0.054, 0.035, 0.027), 0.62),
            1 | 3 => pigment * 0.75,
            _ => pigment,
        };
        let iris = if matches!(skin, 2 | 5 | 13) {
            1 // warm brown
        } else if matches!(skin, 6 | 8 | 11) {
            [1, 1, 1, 0, 1, 1, 1, 1][stratum(24)]
        } else {
            [1, 1, 0, 12, 1, 4, 1, 0][stratum(24)]
        };
        Features {
            shape,
            skin,
            age,
            warmth: 0.75 * detail(22),
            tone: 0.83 * detail(23),
            iris,
            // Soft arcs, straight tapers and fine arches. The denser
            // 009 and sharply hooked 003 and 011 overwhelm a relaxed pose.
            brow: if feminine {
                [0, 9, 0, 9, 0, 4, 9, 4][stratum(25)]
            } else {
                [1, 9, 9, 0, 1, 0, 1, 9][stratum(25)]
            },
            hair: pigment * (1. + 0.14 * detail(30)),
            sweep: 0.76 * detail(27),
            loft: 0.55 * detail(28),
            brow_density: (if feminine { 0.89 } else { 0.93 }) + 0.068 * detail(29),
        }
    }
}

// Linear reflectance under the same fibre shader as the principals. Keep
// short cuts, brows and the scalp on the same swatch even in bright light.
fn hair_pigment(skin: usize, age: f32, swatch: usize) -> Vec3 {
    const BLACK: Vec3 = vec3(0.021, 0.016, 0.014);
    const ESPRESSO: Vec3 = vec3(0.034, 0.021, 0.015);
    const UMBER: Vec3 = vec3(0.056, 0.032, 0.022);
    const CHESTNUT: Vec3 = vec3(0.085, 0.042, 0.026);
    const AUBURN: Vec3 = vec3(0.102, 0.044, 0.027);
    const ASH: Vec3 = vec3(0.147, 0.107, 0.071);
    const SILVER: Vec3 = vec3(0.126, 0.112, 0.098);
    let swatches = match skin {
        2 | 5 | 13 => [
            BLACK, ESPRESSO, BLACK, UMBER, ESPRESSO, BLACK, BLACK, ESPRESSO,
        ],
        6 | 8 | 11 => [
            BLACK, ESPRESSO, BLACK, CHESTNUT, ESPRESSO, UMBER, BLACK, UMBER,
        ],
        _ => [UMBER, CHESTNUT, ASH, ESPRESSO, AUBURN, UMBER, CHESTNUT, ASH],
    };
    if age > 0.62 && matches!(skin, 6 | 9 | 14) && swatch < 3 {
        SILVER
    } else {
        swatches[swatch]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Features {
    shape: Contour,
    pub skin: usize,
    pub age: f32,
    pub warmth: f32,
    pub tone: f32,
    pub iris: usize,
    pub brow: usize,
    pub hair: Vec3,
    pub sweep: f32,
    pub loft: f32,
    pub brow_density: f32,
}

/// Dimensions are millimetres or fractions of the local span. Each
/// underlying scan already supplies the large-scale anatomy.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Contour {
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
}

impl Contour {
    fn fit(
        index: usize,
        feminine: bool,
        projection_mm: f32,
        detail: impl Fn(usize) -> f32,
    ) -> Self {
        // Jaw, chin, cheek width and height, length, profile, eye spacing.
        // The same profile guides the bridge, tip and eye socket. A wider
        // lower face allows a wider smile. Roundness follows the cheek
        // and opposes length. Small residuals keep the families varied.
        #[rustfmt::skip]
        const FORMS: [[f32; 7]; 8] = [
            [-0.33,  0.16,  0.13,  0.28,  0.44,  0.32, -0.32], // oval
            [ 0.47, -0.38,  0.55, -0.36, -0.63, -0.42,  0.41], // round
            [ 0.76,  0.43,  0.24, -0.22, -0.34,  0.21,  0.14], // square
            [-0.67,  0.25,  0.40,  0.51, -0.30, -0.36,  0.29], // heart
            [-0.50,  0.35,  0.65,  0.69,  0.20,  0.24, -0.30], // diamond
            [-0.44,  0.47, -0.46,  0.04,  0.75,  0.49, -0.43], // oblong
            [ 0.55,  0.06, -0.32, -0.41,  0.37, -0.09, -0.35], // tapered temples
            [-0.14, -0.44, -0.20, -0.12, -0.53, -0.52,  0.19], // short oval
        ];
        let [jaw, chin, cheek, high, length, profile, spacing] = FORMS[index];
        let mut axes = [
            jaw,
            chin,
            cheek,
            high,
            length,
            0.52 * (cheek - length),
            profile,
            0.45 * (spacing - profile),
            0.78 * profile,
            -0.60 * profile,
            0.42 * profile,
            0.55 * high,
            spacing,
            -0.35 * profile,
            0.38 * high,
            0.30 * (cheek - chin),
            0.45 * jaw + 0.28 * spacing,
            0.,
        ];
        for (k, axis) in axes.iter_mut().enumerate() {
            *axis += 0.22 * detail(k);
        }
        // A long eye-to-lip projection already supplies a strong profile.
        // Use the same allowance to bring the sockets forward and soften
        // the upper lip. Include that adjustment in the combined limit.
        let relief = smooth(28., 34., projection_mm);
        axes[10] = axes[10].lerp(-1., 0.86 * relief);
        axes[13] = axes[13].lerp(0.92, 0.81 * relief);
        axes[15] = axes[15].lerp(-0.85, 0.74 * relief);
        // Cap the whole vector before applying the individual limits.
        let norm = axes.iter().map(|v| v * v).sum::<f32>().sqrt();
        let a = axes.map(|v| v.clamp(-1., 1.) * (1.85 / norm.max(1.85)));
        Self {
            jaw: a[0] * if feminine { 0.044 } else { 0.055 },
            chin: 2.2 * a[1],
            cheek: 0.045 * a[2],
            high: 1.65 * a[3],
            length: 3. * a[4],
            round: 1.4 * a[5],
            bridge: 1.5 * a[6],
            nose: 0.10 * a[7],
            tip: 1.8 * a[8],
            tilt: 1.4 * a[9],
            ridge: a[10] * if feminine { 0.4 } else { 1. },
            arch: 1.2 * a[11],
            spacing: 1.5 * a[12],
            depth: 1.2 * a[13],
            slant: 0.042 * a[14],
            lips: a[15],
            width: 0.09 * a[16],
            skew: 0.45 * a[17],
        }
    }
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
        // drop_unused packs each part in first-use order.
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

    // The same brow in a 17 mm tall patch would be twice as thick as
    // in an 8 mm one. Map the ink at a physical scale along a smoothed
    // centreline, independent of the patch's original arch and UVs.
    fn fit_brows(&self, vertices: &mut [SkinVertex], donor: usize) {
        // Centre rows in the two halves of each 256px atlas, position
        // of the arch, curvature and pixels/mm. Subtract most of the
        // painted arch because the wearer's brow already has its own.
        let (rows, apex, bend, density) = match donor {
            0 => ([90., 159.], 0.42, 92., 3.25), // 001
            1 => ([120., 186.], 0.34, 78., 4.5), // 008
            4 => ([101., 185.], 0.34, 36., 3.3), // 005
            9 => ([112., 198.], 0.46, 60., 3.7), // 004
            _ => unreachable!("no brow calibration"),
        };
        let patch = &self.vertices[self.brows.clone()];
        for hair in &mut vertices[self.brows.clone()] {
            let [x, y, _] = hair.pos;
            let mut sum = 0.;
            let mut mass = 0.;
            for v in patch {
                let d = (v.pos[0] - x) / 0.024;
                let w = (1. - d * d).max(0.).powi(2);
                sum += (v.pos[1] - y) * w;
                mass += w;
            }
            let t = ((x.abs() - 0.009) / 0.049).clamp(0.003, 0.997);
            let left = x < 0.;
            let row =
                rows[usize::from(left)] + (t - apex).powi(2) * bend + 1000. * density * sum / mass;
            let mid = (rows[0] + rows[1]) * 0.5;
            let row = if left { row.max(mid) } else { row.min(mid) };
            hair.uv = [if left { 1. - t } else { t }, row / 256.];
        }
    }

    pub fn sculpt(&self, key: Identity) -> (Features, Vec<SkinVertex>, [Vec3; 2]) {
        let origin = self.eyes[0].midpoint(self.eyes[1]);
        let mouth = (self.mouth - origin) * 1000.;
        let traits = key.generate(mouth.z);
        let contour = traits.shape;
        let shape = Shape {
            rotation: contour.slant.sin_cos(),
            traits: contour,
            eyes: self.eyes.map(|p| (p - origin) * 1000.),
            mouth,
        };
        let mut v = self.vertices.clone();
        self.fit_brows(&mut v, traits.brow);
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
            traits,
            v,
            std::array::from_fn(|i| self.eyes[i] + shape.offset(shape.eyes[i]) * 0.001),
        )
    }
}

struct Shape {
    rotation: (f32, f32),
    traits: Contour,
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
        // The two sides of the brow and cheeks converge smoothly at
        // the midline. Keep patches broad compared with their displacement.
        let across = (p.x * p.x + 25.).sqrt();
        let jaw = patch((across - 55.) / 57., (lip + 6.) / 56.);
        let chin = patch(x / 58., (lip + 32.) / 46.);
        let cheek = patch((across - 49.) / 57., (y + 30.) / 53.);
        let lower = smooth(-10., self.mouth.y - 31., y);
        let round = patch((across - 47.) / 54., (lip - 10.) / 59.);
        let bridge = patch(x / 25., (y + 13.) / 45.);
        let nose = patch(x / 34., (y - self.mouth.y * 0.56) / 31.);
        let tip = patch(x / 24., (y - self.mouth.y * 0.51) / 23.) * smooth(13., 35., p.z);
        let brow = patch((across - 32.) / 48., (y - 16.) / 35.);
        let mouth = patch(x / 58., lip / 32.) * smooth(-10., 13., p.z);
        let mut move_by = vec3(
            p.x * (f.jaw * jaw + f.cheek * cheek + f.nose * nose + f.width * mouth)
                + f.skew * (chin + 0.7 * tip + 0.6 * mouth),
            -f.length * lower
                + f.high * cheek
                + f.tilt * tip
                + f.arch * brow
                + 0.08 * f.lips * lip * mouth
                + side * f.skew * mouth * smooth(0., 21., x),
            f.chin * chin
                + f.round * round
                + f.bridge * bridge
                + f.tip * tip
                + f.ridge * brow
                + 0.8 * f.lips * mouth,
        );
        // Translate each globe rigidly with the socket. Rotate the canthi
        // around the viewing axis, so even a closed lid stays on the sphere.
        let eye = self.eyes[usize::from(p.x < 0.)];
        let d = p - eye;
        let orbit = smooth(36., 18., d.length()) * smooth(0., 11., x);
        let (sin, cos) = self.rotation;
        let sin = side * sin;
        let socket = vec3(
            side * f.spacing + (cos - 1.) * d.x - sin * d.y,
            side * f.skew + sin * d.x + (cos - 1.) * d.y,
            f.depth,
        );
        move_by *= front;
        let mut offset = move_by.lerp(socket, orbit);
        // Register the forward face plane of unusually deep scans. The
        // guest templates span 21–26 mm from the eyes to the lip seam,
        // with one outlier at 34 mm. Set back the whole plane together
        // (including teeth and brows) outside the rigid globe and lid.
        let excess = (self.mouth.z - 28.).clamp(0., 4.);
        if excess > 0. {
            let radius = vec3(across - eye.x.abs(), y, p.z).length();
            let plane = smooth(-14., 20., p.z) * smooth(73., 34., x);
            offset.z -= excess * front * plane * smooth(18., 47., radius);
        }
        offset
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
                let f = key.generate(26.);
                let c = f.shape;
                assert!(shapes.insert([c.jaw, c.nose, c.spacing, c.lips].map(f32::to_bits)));
                assert_eq!(f, key.generate(26.));
                assert_ne!(
                    f,
                    Identity {
                        seed: seed.wrapping_add(1),
                        ..key
                    }
                    .generate(26.)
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
    fn every_cut_has_a_varied_cast_with_bounded_contours_and_compatible_pigments() {
        for seed in 0..256 {
            for cut in 8..16 {
                let feminine = cut % 2 == 0;
                let mut skins = HashSet::new();
                for slot in (cut..CAST).step_by(8) {
                    let f = Identity::projection(seed, 0, slot)
                        .unwrap()
                        .generate(24. + (seed % 12) as f32);
                    assert!(skins.insert(f.skin));
                    assert!((0.78..=1.02).contains(&f.brow_density));
                    assert!(matches!(f.brow, 0 | 1 | 4 | 9));
                    if matches!(f.skin, 2 | 5 | 13) {
                        assert_eq!(f.iris, 1);
                        assert!(f.hair.max_element() < 0.1);
                    }
                    let c = f.shape;
                    let normalized = [
                        c.jaw / if feminine { 0.044 } else { 0.055 },
                        c.chin / 2.2,
                        c.cheek / 0.045,
                        c.high / 1.65,
                        c.length / 3.,
                        c.round / 1.4,
                        c.bridge / 1.5,
                        c.nose / 0.10,
                        c.tip / 1.8,
                        c.tilt / 1.4,
                        c.ridge / if feminine { 0.4 } else { 1. },
                        c.arch / 1.2,
                        c.spacing / 1.5,
                        c.depth / 1.2,
                        c.slant / 0.042,
                        c.lips,
                        c.width / 0.09,
                        c.skew / 0.45,
                    ];
                    assert!(normalized.iter().all(|v| v.abs() <= 1.));
                    assert!(normalized.iter().map(|v| v * v).sum::<f32>() <= 1.85 * 1.85 + 1e-5);
                }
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
                let key = Identity {
                    seed: 1737324 + k as u32,
                    scene,
                    slot,
                };
                let (f, v, eyes) = head.sculpt(key);
                if k == 0 {
                    let (features, again, gaze) = head.sculpt(key);
                    assert_eq!(f, features);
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
                for (index, (base, now)) in head.vertices.iter().zip(&v).enumerate() {
                    let p = Vec3::from(base.pos);
                    let q = Vec3::from(now.pos);
                    assert!(p.distance(q) < 0.006, "{rig}: {p:?} -> {q:?}");
                    if p.y < mouth.y - 0.057 || p.z < 0.06 || p.y > head.eyes[0].y + 0.050 {
                        assert_eq!(p, q);
                    }
                    if p.distance(q) > 0.00035 {
                        moved += 1;
                    }
                    assert_eq!(base.weights, now.weights);
                    assert_eq!(base.joints, now.joints);
                    if head.brows.contains(&index) {
                        assert!((0.0..=1.).contains(&now.uv[0]));
                        assert!((0.0..=1.).contains(&now.uv[1]));
                    } else {
                        assert_eq!(base.uv, now.uv);
                    }
                    if p != q {
                        assert!(Vec3::from(now.normal).is_normalized());
                    }
                    let joint = base.joints[0] as usize;
                    if joint >= EYES {
                        let eye = joint - EYES;
                        assert!((q.distance(eyes[eye]) - p.distance(head.eyes[eye])).abs() < 1e-6);
                    }
                }
                assert!(
                    moved > 150,
                    "rig {rig} lane {k} moved only {moved} vertices"
                );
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
                if rig >= NAMES.len() {
                    let projection = v[lip].pos[2] - eyes[0].midpoint(eyes[1]).z;
                    assert!((0.018..0.030).contains(&projection), "{rig}: {projection}");
                }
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
                            new + 1e-6 >= 0.72 * old && new <= old * 1.28 + 1e-6,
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
