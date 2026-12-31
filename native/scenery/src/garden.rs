//! The potted tree, and the sizes of everything else that grows or stands in
//! the garden.
use crate::{Flora, blood, model::*, pottery};

const BARK: Finish = surface("bark", 0x6d5a4a, 90, 0);
const WIRE: Finish = surface("aged bronze", 0x37402f, 58, 24);
const POLLEN: Finish = surface("pollen", 0xe8b04f, 58, 0);
/// Withered leaves.
const DEAD: [u32; 3] = [0x6e4a26, 0x8a6632, 0x4c3322];

/// The size of pieces that have only one.
pub(crate) fn form(kind: &str) -> Option<Form> {
    use crate::ironwork::{PANEL, RAIL};
    let (width, height, depth) = match kind {
        "railing" => (PANEL, RAIL, 0.11),
        "lantern" => (0.18, 0.353, 0.18),
        "pergola" => (6.3, 5.1, 5.5),
        "tulle" => (0.76, 0.12, 1.2),
        "envelope" => (0.42, 0.02, 0.272),
        _ => return None,
    };
    Some(Form {
        width,
        height,
        depth,
        solid_height: height,
        variation: 0.,
        repeat: 0,
    })
}

fn twig(m: &mut Model, rng: &mut Random, curve: [V; 4], r: f32, end: f32, n: usize) {
    let steps = if n > 8 { 13 } else { 6 };
    let steps = if m.distant { steps / 2 } else { steps };
    let sides = if m.distant { (n / 2).max(3) } else { n };
    let rough = rng.span(0., TAU);
    m.tube(BARK, sides, steps, |t| {
        // Swellings mark where older shoots came off.
        let knot = 0.10 * (t * 17. + rough).sin() + 0.07 * (t * 41. - rough).sin();
        (bezier(curve, t), mix(r, end, t.powf(0.8)) * (1. + knot))
    });
}

/// What one kind of tree wears.
struct Crown {
    /// Dark inner leaves first, sunlit ones last.
    leaves: [u32; 8],
    /// Half width at the middle, in lengths.
    slim: f32,
    petals: Option<[u32; 3]>,
}
impl Crown {
    fn of(seed: u32) -> Self {
        let copper = seed.is_multiple_of(5);
        let hues = match seed % 5 {
            0 => [
                0x3a2a1c, 0x5b3420, 0x4d4a22, 0x8a3f22, 0x9b2f26, 0xb55f2a, 0xc98434, 0x7f7a2f,
            ],
            1 | 2 => [
                0x142a1c, 0x1c3a22, 0x274a2a, 0x33582c, 0x476b33, 0x5b7a3c, 0x7c9145, 0x2f5a44,
            ],
            _ => [
                0x132b26, 0x1b3c2c, 0x2a4d2b, 0x3c6231, 0x54763a, 0x6d8a3d, 0x93a04a, 0x3a5f4e,
            ],
        };
        let bloom = [
            [0xf6e2dc, 0xf0c3c4, 0xd98a98],
            [0xefb6bd, 0xe08c9c, 0xf7ddd8],
        ][seed as usize / 5 % 2];
        Self {
            leaves: hues,
            slim: if copper { 0.33 } else { 0.24 },
            petals: (!copper).then_some(bloom),
        }
    }

    /// One blade from a short stalk. `sun` runs from the shaded middle of the
    /// crown to its outside.
    fn leaf(&self, m: &mut Model, rng: &mut Random, start: V, out: V, sun: f32) {
        let old = rng.unit();
        let pick = (sun * 6.2 + rng.span(-1.7, 1.7)).clamp(0., 7.) as usize;
        let withered = old < 0.035;
        let hex = if withered {
            DEAD[(old * 85.) as usize % 3]
        } else {
            self.leaves[pick]
        };
        let finish = surface("leaf", hex, 57, 0);
        let length = rng.span(0.045, 0.098) * if withered { 0.8 } else { 1. };
        let half = length * self.slim * rng.span(0.8, 1.2);
        // Leaves turn their faces to the light and hang from their own weight.
        let droop = if withered { 1.9 } else { rng.span(0.2, 1.1) };
        let side = out.cross(V::Y).normalize_or(V::X);
        let roll = Quat::from_axis_angle(out, rng.span(-0.75, 0.75));
        let (side, up) = (roll * side, roll * side.cross(out));
        let fold = if withered { 0.9 } else { rng.span(0.12, 0.42) };
        let wave = rng.span(-0.16, 0.16);
        let spine = |t: f32| {
            let (s, c) = (droop * t).sin_cos();
            (out * s - up * (1. - c)) * (length / droop)
        };
        if m.distant {
            m.grid(finish, 1, 1, false, |u, t| {
                let s = 2. * u - 1.;
                start + spine(t) * 1.25 + side * (s * half * mix(1.7, 0.7, t))
            });
            return;
        }
        m.grid(finish, 2, 3, false, |u, t| {
            let s = 2. * u - 1.;
            let edge = (t.powf(0.72) * PI).sin().max(0.).powf(0.8) + 0.03;
            let lift = s.abs() * fold + wave * (t * 9. + s).sin();
            start + spine(t) + (side * s + up * lift) * (half * edge)
        });
    }

    fn blossom(&self, m: &mut Model, rng: &mut Random, at: V, out: V, colours: &[u32; 3]) {
        let turn = Quat::from_rotation_arc(V::Y, out);
        let r = rng.span(0.017, 0.030);
        let open = rng.span(0.25, 1.);
        let hex = colours[(rng.unit() * 3.) as usize % 3];
        let colour = surface("petal", hex, 58, 0);
        let whorls = if m.distant { 1 } else { 2 };
        for ring in 0..whorls {
            let inner = ring as f32;
            for k in 0..5 {
                let d = radial((k as f32 + 0.5 * inner) * TAU / 5. + rng.span(-0.12, 0.12));
                let side = d.cross(V::Y);
                let size = r * (1. - 0.3 * inner) * rng.span(0.88, 1.1);
                let rise = mix(1.05, 0.3, open) + 0.5 * inner;
                let (w, h) = if m.distant { (1, 1) } else { (2, 2) };
                m.mapped(colour, w, h, false, |u, t| {
                    let s = 2. * u - 1.;
                    let wide = 0.16 + 0.62 * (t * 2.2).min(1.) * (1. - 0.4 * t * t);
                    let long = t * (1. - 0.16 * s * s);
                    let cup = rise * long * (1.25 - 0.55 * long) + 0.24 * s * s * t;
                    let p = d * (long * (1. - 0.2 * rise)) + side * (s * wide) + V::Y * cup;
                    (
                        at + turn * p * size,
                        [k as f32 + 0.5 + 0.48 * s, 0.2 + 0.8 * t],
                    )
                });
            }
        }
        if !m.distant {
            m.oval(POLLEN, at + out * (r * 0.3), V::splat(r * 0.17), 5);
        }
    }

    /// A shoot with its leaves in a spiral, and flowers where they join.
    /// `tone` shifts the colour of a whole limb.
    fn shoot(&self, m: &mut Model, rng: &mut Random, [root, axis, middle]: [V; 3], tone: f32) {
        let length = rng.span(0.16, 0.40);
        let wander = v(
            rng.span(-0.4, 0.4),
            rng.span(-0.3, 0.3),
            rng.span(-0.4, 0.4),
        );
        let dir = (axis + wander).normalize_or(V::Y);
        let sag = rng.span(0.1, 0.55);
        let stem = |t: f32| root + (dir * t - V::Y * (t * t * sag)) * length;
        m.tube(BARK, 3, 3, |t| (stem(t), 0.0034 - 0.0024 * t));
        // Some shoots died back and never dropped their twig.
        let bare = rng.unit() < 0.07;
        let count = if bare { 2 } else { 9 + (length * 26.) as usize };
        let spin = rng.span(0., TAU);
        let tint = tone + rng.span(-0.12, 0.12);
        for j in 0..count {
            let t = 0.12 + 0.88 * (j as f32 + rng.unit() * 0.6) / count as f32;
            if m.distant && j % 2 == 1 {
                continue;
            }
            let p = stem(t);
            let ring = radial(j as f32 * 2.4 + spin);
            let out = (ring * mix(1., 0.45, t) + dir * mix(0.35, 0.9, t) + V::Y * 0.22)
                .normalize_or(V::Y);
            let far = (p - middle) * v(1., 0.8, 1.);
            let sun = (far.length() / 1.25).powf(1.6) + 0.22 * far.y + tint;
            self.leaf(m, rng, p + out * 0.006, out, sun.clamp(0., 1.));
        }
        if let Some(colours) = &self.petals
            && !bare
            && rng.unit() < 0.32
        {
            let n = 1 + (rng.unit() * 3.6) as usize;
            for j in 0..n {
                let t = mix(0.3, 1., (j as f32 + rng.unit()) / n as f32);
                let out = (radial(spin + j as f32 * 2.2) + V::Y * 0.8 + dir * 0.6).normalize();
                self.blossom(m, rng, stem(t) + out * 0.022, out, colours);
            }
        }
    }
}
pub(crate) fn tree(m: &mut Model, seed: u32, f: Form) {
    let mut rng = Random::new(seed);
    let crown = Crown::of(seed);
    m.solid(V::Y * 0.225, v(f.width, 0.45, f.depth));
    m.solid(V::Y * 1.46, v(0.46, 2.24, 0.46));
    let bed = pottery::vessel(m, seed, 0.62, 0.437);
    // Grass, fern and what the tree has dropped cover the soil.
    let cover = if m.distant { 9 } else { 26 };
    for i in 0..cover {
        let a = i as f32 * 2.39996 + rng.span(-0.3, 0.3);
        let reach = rng.span(0.34, 0.93);
        let p = radial(a) * (bed.r * reach) + V::Y * (bed.y + 0.02 * (1. - reach));
        let turn = Quat::from_rotation_y(a) * Quat::from_rotation_x(0.3 * reach);
        let (kind, hex, size) = match i % 6 {
            0 | 3 => (Flora::Grass(rng.span(0., 3.) as u8), 0x55702f, 0.17),
            1 => (Flora::Fern, 0x45632f, 0.21),
            2 => (Flora::Ivy, 0x35502c, 0.26),
            _ => (Flora::DryLeaf(i as u8 % 4), DEAD[i % 3], 0.05),
        };
        let level = if m.distant { 2 } else { 1 };
        let size = size * rng.span(0.75, 1.25);
        m.apply(p, turn, |m| m.dyed(size, hex, |m| kind.draw(m, level)));
    }
    // The rest of what it dropped lies on the floor, thickest at the pot.
    let fallen = if m.distant { 18 } else { 84 };
    for i in 0..fallen {
        let p = radial(rng.span(0., TAU)) * (0.68 + 0.95 * rng.unit().powf(1.5));
        let turn = Quat::from_rotation_y(rng.span(0., TAU));
        let (kind, hex, size) = match &crown.petals {
            Some(petals) if i % 3 > 0 => (Flora::Fallen(i % 5), petals[i as usize % 3], 0.013),
            _ if i % 2 == 0 => (Flora::DryLeaf(i % 4), DEAD[i as usize % 3], 0.042),
            _ => (
                Flora::DryLeaf(i % 4),
                crown.leaves[3 + i as usize % 5],
                0.044,
            ),
        };
        let size = size * rng.span(0.75, 1.3);
        let level = if m.distant { 2 } else { 1 };
        m.apply(p, turn, |m| m.dyed(size, hex, |m| kind.draw(m, level)));
    }
    let lean = radial(f.variation * TAU);
    let trunk = |y: f32| {
        let t = y / f.height;
        V::Y * y
            + lean * (0.31 * t * (1. + 0.46 * (8. * t + 1.7).sin()))
            + V::Z * 0.062 * (t * 12.).sin()
    };
    for j in 0..7 {
        let axis = radial(j as f32 * TAU / 7. + f.variation + rng.span(-0.25, 0.25));
        let reach = rng.span(0.3, 0.47);
        let root = [
            trunk(0.72),
            trunk(0.47),
            axis * (reach * 0.55) + V::Y * (bed.y + 0.05),
            axis * reach + V::Y * (bed.y - 0.02),
        ];
        twig(m, &mut rng, root, 0.10, 0.014, 10);
    }
    let (w, h) = if m.distant { (18, 16) } else { (52, 64) };
    m.mapped(BARK, w, h, true, |s, t| {
        let y = 0.357 + (f.height * 0.725 - 0.357) * t;
        let a = s * TAU + 0.7 * t;
        // Old wood spirals and stands in ridges that flatten higher up.
        let ridge = (5. * a + 3. * t).sin() * 0.55 + (11. * a - 7. * t).sin() * 0.3;
        let knots = 0.012 * (7.3 * a + 2.).sin() * (y * 9.1).sin();
        let r = mix(0.128, 0.021, t.powf(0.8)) + 0.085 * (-22. * t).exp();
        let r = r * (1. + 0.09 * ridge) + knots * (1. - t);
        (trunk(y) + radial(a) * r, [s, y])
    });
    let middle = trunk(f.height * 0.74);
    let branches = blood::boughs(&f, seed);
    // Storms and old age open the crown on one side.
    let gap = rng.span(0., TAU);
    for (j, b) in branches.iter().enumerate() {
        let ray = radial(b.azimuth);
        let side = V::Y.cross(ray);
        let root = trunk(b.base);
        let thin = (b.azimuth - gap).cos() > 0.72;
        // One limb turns before the next.
        let tone = rng.span(-0.24, 0.24);
        let reach = b.reach * if thin { 0.78 } else { rng.span(0.86, 1.14) };
        let tip = root + ray * reach + V::Y * b.rise + side * b.bend;
        let limb = [
            root,
            root + ray * reach * 0.42 + V::Y * 0.45,
            tip - ray * 0.46 + side * (b.bend * 0.48) - V::Y * 0.12,
            tip,
        ];
        twig(m, &mut rng, limb, 0.078 - j as f32 * 0.0036, 0.010, 11);
        for k in 0..7 {
            let t = 0.24 + 0.125 * k as f32 + rng.span(-0.03, 0.03);
            let start = bezier(limb, t);
            let turn = if k % 2 == 0 { 1. } else { -1. };
            let forward = radial(b.azimuth + rng.span(0.35, 1.45) * turn);
            let length = rng.span(0.22, 0.66);
            let end = start + forward * length + V::Y * rng.span(-0.03, 0.5);
            let sub = [
                start,
                start + V::Y * 0.12 + forward * 0.1,
                end - forward * (length * 0.4),
                end,
            ];
            twig(m, &mut rng, sub, 0.022 - 0.011 * t, 0.004, 6);
            let shoots = if thin {
                4
            } else {
                5 + (rng.unit() * 4.) as usize
            };
            for i in 0..shoots {
                let aim = Quat::from_rotation_y(rng.span(-1.3, 1.3)) * forward
                    + V::Y * rng.span(-0.3, 0.75);
                let at = mix(0.25, 1., (i as f32 + rng.unit()) / shoots as f32);
                crown.shoot(m, &mut rng, [bezier(sub, at), aim, middle], tone);
            }
        }
        // Lights strung along each main branch, in no great order.
        if j < 9 {
            let (a, b) = (bezier(limb, 0.34), bezier(limb, 0.96));
            let slack = rng.span(0.14, 0.34);
            let garland = |t: f32| a.lerp(b, t) - V::Y * (slack * 4. * t * (1. - t));
            m.tube(WIRE, 4, 12, |t| (garland(t), 0.0019));
            for k in 1..=8 {
                let q = garland((k as f32 + rng.span(-0.3, 0.3)) / 9.);
                let h = rng.span(0.02, 0.05);
                m.rod(WIRE, q, q - V::Y * h, 0.0036, 0.0046, 5);
                m.oval(LIGHT, q - V::Y * (h + 0.012), v(0.007, 0.015, 0.007), 7);
            }
        }
    }
}
