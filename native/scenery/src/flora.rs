//! Cut flowers and foliage for garlands, planters, bouquets and table bowls.
//! One petal and one blade generator shape every kind. Flowers open along +Y
//! from a stem at the origin and reach about one unit from it. Leaves grow
//! along +Z with their upper face toward +Y.
//!
//! On a petal V runs from the sheltered heart (0) to the lit lip (1), so a
//! host can shade the depth of a flower without a separate occlusion channel.
//! U crosses the petal. Its whole part numbers the petal, so that a host can
//! tell neighbours apart.
use crate::{Asset, model::*, ribbon, tabletop::CONTACT};

const PETAL: Finish = surface("petal", 0xffffff, 56, 0);
const LEAF: Finish = surface("leaf", 0xffffff, 57, 0);
const GRASS: Finish = surface("blade", 0xffffff, 58, 0);
const LAVENDER: Finish = surface("petal", 0x7d6cb4, 58, 0);
const GREY_LEAF: Finish = surface("leaf", 0x6f8468, 57, 0);
const STAMEN: Finish = surface("pollen", 0xffffff, 63, 0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Flora {
    /// From a bud (0) to a blown flower showing its stamens (3).
    Rose(u8),
    /// From a tight globe (0) to a full bowl (2).
    Peony(u8),
    Ranunculus(u8),
    /// A loose sprig of five-petalled filler.
    Waxflower,
    Stamens,
    /// Sepals and hip, seen when a flower turns away.
    Calyx,
    RoseLeaf,
    Eucalyptus,
    Fern,
    Ivy,
    /// A tuft on the plane Y=0: lawn (0), arching sedge (1), in seed (2).
    Grass(u8),
    /// A clump of flower spikes on the plane Y=0.
    Lavender,
    /// A flower cluster hanging one unit down from the origin.
    Wisteria,
    /// One petal that has dropped. Rests on the plane Y=0.
    Fallen(u8),
    /// The shade under one dropped petal, on the plane Y=0.
    Shade,
    /// A curled dead leaf. Rests on the plane Y=0.
    DryLeaf(u8),
    /// The bound stems of a bouquet, with a bow. See `ribbon.rs`.
    Handle,
    /// One of the ribbon's ends, hanging down from the origin.
    Tail(u8),
}

/// The meridian of a petal, in radius and height about the flower's axis.
/// The lip beyond it rolls back by `roll` radians.
struct Petal {
    id: usize,
    turn: f32,
    rise: [(f32, f32); 4],
    roll: f32,
    width: f32,
    /// Transverse radius of a petal that stands free of its neighbours.
    cup: f32,
    /// How closely it hugs the flower's axis instead. Petals that share an
    /// axis lie over each other without crossing.
    wrap: f32,
    ruffle: f32,
    /// How far each side of the lip turns back beyond the middle.
    fold: f32,
    /// Share of its length the outline loses toward the sides.
    round: f32,
    notch: f32,
    /// One shoulder of the lip stands higher than the other.
    tilt: f32,
    phase: f32,
    /// How much of the petal its neighbours hide, from the base up.
    hidden: f32,
}

/// Position across a petal, -1 to 1, with columns gathered at the margins.
fn across(u: f32) -> f32 {
    let s = 2. * u - 1.;
    mix(s, (s * PI / 2.).sin(), 0.75)
}

/// Pull the rows of a petal back to a round outline with a soft centre.
fn lip(s: f32, t: f32, round: f32, notch: f32) -> f32 {
    let side = 1. - (1. - s.abs().min(1.).powf(2.3)).powf(1. / 2.3);
    t * (1. - round * side - notch * (-(s * 3.2).powi(2)).exp())
}

fn chart(id: usize, s: f32, v: f32) -> [f32; 2] {
    [id as f32 + 0.5 + 0.48 * s, v]
}

const RIB: usize = 24;
/// Radius, height and lean from vertical.
type Rib = [(f32, f32, f32); RIB + 1];

impl Petal {
    // Follow the authored curve for most of the length, then carry on from
    // its last direction so that the lip can turn right over.
    fn rib(&self) -> Rib {
        let body = 17;
        let p = self.rise.map(|(r, y)| v(r, y, 0.));
        let mut out = [(0., 0., 0.); RIB + 1];
        let at = |i: usize| bezier(p, i as f32 / body as f32);
        for (i, row) in out.iter_mut().enumerate().take(body + 1) {
            let d = at((i + 1).min(body)) - at(i.saturating_sub(1));
            *row = (at(i).x, at(i).y, d.x.atan2(d.y));
        }
        let step = (at(body) - at(body - 1)).length() * 1.15;
        for i in body + 1..=RIB {
            let (r, y, lean) = out[i - 1];
            let turn = (i - body) as f32 / (RIB - body) as f32;
            let lean = lean + self.roll * (0.35 + 1.3 * turn) / (RIB - body) as f32;
            out[i] = (r + lean.sin() * step, y + lean.cos() * step, lean);
        }
        out
    }

    fn point(&self, rib: &Rib, u: f32, t: f32) -> (V, [f32; 2]) {
        let s = across(u);
        let side = s.abs();
        // No lip is cut clean. It wanders by a hundredth or two of the length.
        let nibble = 1.5 + (6.1 * s + 2.3 * self.phase).sin() + 0.5 * (11.3 * s - self.phase).sin();
        let t2 = lip(s, t, self.round, self.notch)
            * (1. - self.tilt.abs() + self.tilt * s)
            * (1. - 0.011 * nibble);
        let at = t2 * RIB as f32;
        let i = (at as usize).min(RIB - 1);
        let f = at - i as f32;
        let (a, b) = (rib[i], rib[i + 1]);
        let (r, y, lean) = (mix(a.0, b.0, f), mix(a.1, b.1, f), mix(a.2, b.2, f));
        let w = self.width * (0.2 + 0.8 * (t2 * 1.32).min(1.) * (2. - (t2 * 1.32).min(1.)));
        let bend = mix(self.cup, r.max(0.07), self.wrap);
        let x = s * w;
        let arc = (x / bend).clamp(-2.5, 2.5);
        let lip = ((t2 - 0.45) / 0.55).clamp(0., 1.);
        // The sides that turn back leave the soft point of a garden rose. The
        // margin itself is too thin for a bead: it only relaxes outward.
        let edge = ((side - 0.45) / 0.55).max(0.);
        let wave = self.ruffle
            * lip
            * ((5.3 * s + self.phase).sin() + 0.6 * (11.7 * s - 2.1 * self.phase).sin());
        let hug = bend * (1. - arc.cos());
        let rim = ((t.max(side) - 0.7) / 0.3).max(0.);
        let curl = wave * w - (self.fold * edge * edge * w + 0.013 * rim * rim) * lip;
        let d = radial(self.turn);
        let (sin, cos) = lean.sin_cos();
        let p = V::Y.cross(d) * (bend * arc.sin())
            + d * (r - hug * mix(cos, 1., self.wrap) - cos * curl)
            + V::Y * (y + sin * (hug * (1. - 0.8 * self.wrap) + curl));
        let shown = ((t - self.hidden) / (1. - self.hidden)).max(0.);
        (p, chart(self.id, s, 0.12 * t + 0.88 * shown))
    }

    fn draw(&self, m: &mut Model, w: usize, h: usize) {
        let rib = self.rib();
        m.mapped(PETAL, w, h, false, |u, t| {
            // Spend the rows on the lip, where the outline is.
            self.point(&rib, u, 1. - (1. - t).powf(1.6))
        });
    }
}

fn curve(a: f32, b: f32, k: f32) -> f32 {
    mix(a, b, k * k * (3. - 2. * k))
}

fn rose(m: &mut Model, stage: u8, level: usize) {
    let open = [0.12, 0.52, 0.8, 1.][stage as usize % 4];
    let mut rng = Random::new(stage as u32 * 71 + 9);
    let count = [18, 28, 32, 30][stage as usize % 4];
    for i in 0..count {
        let k = i as f32 / (count - 1) as f32;
        let jitter = |rng: &mut Random, a: f32| rng.span(-a, a);
        // The outermost five sit in one whorl over the sepals.
        let turn = i as f32 * 2.39996 + jitter(&mut rng, 0.13);
        // A blown flower opens from the heart, a bud only at its guard petals.
        let spread =
            (k.powf(1.5 - 0.6 * open) * open).min(1.) + 0.05 * jitter(&mut rng, 1.) * k * k;
        let spread = spread.clamp(0., 1.);
        let lip = mix(0.045 + 0.3 * k.powf(0.8), 0.98, spread) * mix(0.9, 1., open);
        let top = mix(0.83 - 0.06 * k, 0.36, spread.powf(1.25)) + jitter(&mut rng, 0.012);
        let belly = mix(0.13 + 0.3 * k, 0.72, spread);
        let roll =
            curve(0.15, 2.3, (0.35 * k + 0.75 * spread).min(1.)) + jitter(&mut rng, 0.35) * k;
        let petal = Petal {
            id: i,
            turn,
            rise: [
                (0.03 + 0.09 * k, 0.03 * (1. - k)),
                (mix(0.13, 0.33, k) + 0.12 * spread, 0.13 - 0.12 * spread),
                (belly, mix(0.5, 0.3, spread)),
                (lip, top),
            ],
            roll,
            width: mix(0.19, 0.62, k.powf(0.7)) * rng.span(0.9, 1.1),
            cup: rng.span(0.78, 1.15),
            wrap: 1. - 0.28 * spread,
            ruffle: 0.008 + 0.03 * spread * k * rng.span(0.5, 1.4),
            fold: 0.3 * roll * spread * k,
            round: mix(0.3, 0.46, spread),
            notch: 0.03 * spread * rng.unit(),
            tilt: rng.span(-0.05, 0.05),
            phase: rng.span(0., TAU),
            hidden: mix(0.62, 0.2, k),
        };
        let (w, h) = match level {
            0 => (10 + (k * 9.) as usize, 6 + (k * 2.) as usize),
            // Inner petals show only their lips from a distance.
            1 if i % 2 == 0 || k > 0.7 => (5, 4),
            2 if k > 0.72 || i % 5 == 0 => (2, 2),
            _ => continue,
        };
        petal.draw(m, w, h);
    }
}

fn peony(m: &mut Model, stage: u8, level: usize) {
    let open = [0.25, 0.65, 1.][stage as usize % 3];
    let mut rng = Random::new(stage as u32 * 131 + 40);
    // A crowded dome of narrow, torn petals inside ten broad guards.
    let inner = 40;
    for i in 0..inner {
        let k = (i as f32 + 0.5) / inner as f32;
        let reach = k.sqrt();
        let lean = reach * mix(0.5, 1.02, open) + rng.span(-0.05, 0.05);
        let length = mix(0.62, 0.78, reach) * rng.span(0.86, 1.08);
        let (s, c) = lean.sin_cos();
        let foot = 0.26 * reach;
        let roll = rng.span(-0.5, 0.9);
        let petal = Petal {
            id: i,
            turn: i as f32 * 2.39996 + rng.span(-0.15, 0.15),
            rise: [
                (foot, 0.05),
                (foot + 0.12 * s * length, 0.05 + 0.36 * length),
                (foot + 0.5 * s * length, 0.05 + 0.75 * c.max(0.3) * length),
                (foot + s * length, 0.05 + c * length),
            ],
            roll,
            width: mix(0.21, 0.37, reach) * rng.span(0.85, 1.2),
            cup: rng.span(0.3, 0.6),
            wrap: 0.6,
            ruffle: rng.span(0.03, 0.08),
            fold: 0.12 * roll,
            round: 0.46,
            notch: rng.span(-0.03, 0.05).max(0.),
            tilt: rng.span(-0.08, 0.08),
            phase: rng.span(0., TAU),
            hidden: 0.55,
        };
        let (w, h) = match level {
            0 => (11, 6),
            1 if i % 2 == 0 => (4, 3),
            2 if i % 6 == 0 => (2, 1),
            _ => continue,
        };
        petal.draw(m, w, h);
    }
    for i in 0..10 {
        let outer = i as f32 / 9.;
        let spread = mix(0.35, 1., open) * mix(0.78, 1., outer);
        let roll = mix(-0.9, 0.5, spread) + rng.span(-0.4, 0.4);
        let high = rng.span(-0.12, 0.08);
        let petal = Petal {
            id: inner + i,
            turn: i as f32 * 2.39996 + 0.4 + rng.span(-0.1, 0.1),
            rise: [
                (0.09, 0.),
                (0.42 + 0.1 * spread, -0.04),
                (0.74 + 0.1 * spread, mix(0.34, 0.12, spread)),
                (mix(0.66, 0.96, spread), mix(0.72, 0.42, spread) + high),
            ],
            roll,
            width: rng.span(0.52, 0.66),
            cup: rng.span(0.6, 0.85),
            wrap: 0.6,
            ruffle: rng.span(0.02, 0.05),
            fold: 0.2 * roll,
            round: 0.4,
            notch: rng.span(0., 0.05),
            tilt: rng.span(-0.05, 0.05),
            phase: rng.span(0., TAU),
            hidden: 0.16,
        };
        let (w, h) = [(16, 8), (6, 4), (2, 2)][level.min(2)];
        petal.draw(m, w, h);
    }
}

// Tissue-thin petals in close, almost concentric turns around a sunken eye.
fn ranunculus(m: &mut Model, stage: u8, level: usize) {
    let mut rng = Random::new(stage as u32 * 37 + 5);
    let count = 50;
    for i in 0..count {
        let k = i as f32 / (count - 1) as f32;
        // They hood the eye, and open by degrees toward the outside.
        let flare = ((k - 0.5) / 0.5).max(0.).powf(1.5);
        let lip = 0.05 + 0.75 * k.powf(0.82) + 0.13 * flare + rng.span(-0.006, 0.006);
        let top = 0.70 + 0.06 * (k * 2.6).min(1.).powf(0.7) - 0.2 * k.powi(3);
        let petal = Petal {
            id: i,
            turn: i as f32 * 2.39996 + rng.span(-0.2, 0.2),
            rise: [
                (0.03 + 0.05 * k, 0.),
                (mix(0.12, 0.52, k), 0.02),
                (lip + 0.05 + 0.03 * k, mix(0.3, 0.2, k)),
                (lip, top),
            ],
            roll: mix(-0.5, 0.8, flare),
            width: mix(0.15, 0.76, k.powf(0.7)),
            cup: 0.9,
            wrap: 1. - 0.15 * flare,
            ruffle: 0.004 + 0.021 * flare,
            fold: 0.1 * flare,
            // Level lips, or the far wall of the eye turns into a comb.
            round: mix(0.012, 0.3, flare),
            notch: 0.,
            tilt: rng.span(-0.04, 0.04) * (0.2 + 0.8 * flare),
            phase: rng.span(0., TAU),
            hidden: 0.74 - 0.3 * flare,
        };
        let (w, h) = match level {
            0 => (9 + (k * 6.) as usize, 5),
            1 if i % 2 == 0 || k > 0.8 => (5, 3),
            2 if i % 6 == 0 || k > 0.88 => (2, 1),
            _ => continue,
        };
        petal.draw(m, w, h);
    }
}

/// A leaf blade. `outline` gives the half-width in units of `half` at each
/// station, and odd rows are drawn in by `teeth` to serrate the margin.
struct Blade {
    finish: Finish,
    base: V,
    along: V,
    up: V,
    length: f32,
    half: f32,
    /// Slope of each half above the midrib.
    fold: f32,
    /// Radians the blade turns down by its tip.
    droop: f32,
    twist: f32,
    teeth: f32,
    phase: f32,
}
impl Blade {
    fn draw(&self, m: &mut Model, w: usize, h: usize, outline: impl Fn(f32) -> f32) {
        // Upper face in front, as everywhere: +u cross +v.
        let side = self.along.cross(self.up).normalize();
        let bend = if self.droop.abs() < 0.01 {
            0.01
        } else {
            self.droop
        };
        m.grid(self.finish, w, h, false, |u, t| {
            let s = 2. * u - 1.;
            let row = (t * h as f32).round() as usize;
            // Smooth outlines turn hardest at both ends.
            let t = if self.teeth > 0. {
                t
            } else {
                0.5 - 0.5 * (PI * t).cos()
            };
            let nick = if row % 2 == 1 && s.abs() > 0.99 {
                self.teeth
            } else {
                0.
            };
            let reach = self.half * outline(t).max(0.) * (1. - nick) * s;
            let a = bend * t;
            let (sin, cos) = a.sin_cos();
            let spine = (self.along * sin - self.up * (1. - cos)) * (self.length / bend);
            let rise = self.up * cos + self.along * sin;
            let (ts, tc) = (self.twist * t).sin_cos();
            let across = side * tc + rise * ts;
            let face = rise * tc - side * ts;
            let ripple = 0.13 * s * s * (t * 13. + self.phase + 1.4 * s).sin();
            self.base + spine + across * reach + face * (reach.abs() * (self.fold + ripple))
        });
    }
}

fn stem(m: &mut Model, sides: usize, steps: usize, path: impl Fn(f32) -> V, r: f32, end: f32) {
    m.tube(LEAF, sides, steps, |t| (path(t), mix(r, end, t)));
}

fn ovate(t: f32) -> f32 {
    (PI * t.powf(0.72)).sin().max(0.).powf(0.82)
}

fn rose_leaf(m: &mut Model, level: usize) {
    let spine = |t: f32| v(0.05 * (t * 3.).sin(), -0.14 * t * t, 1.08 * t);
    stem(m, [5, 3, 3][level], [6, 2, 1][level], spine, 0.014, 0.007);
    let mut rng = Random::new(3);
    for (i, (t, side)) in [(1., 0.), (0.72, 1.), (0.68, -1.), (0.37, 1.), (0.33, -1.)]
        .into_iter()
        .enumerate()
    {
        if level == 2 && i > 2 {
            break;
        }
        let along = v(
            side * 1.25,
            rng.span(-0.05, 0.25),
            if side == 0. { 1. } else { 0.62 },
        );
        Blade {
            finish: LEAF,
            base: spine(t),
            along: along.normalize(),
            up: V::Y,
            length: if side == 0. {
                0.66
            } else {
                rng.span(0.46, 0.56)
            },
            half: if side == 0. { 0.23 } else { 0.185 },
            fold: rng.span(0.2, 0.42),
            droop: rng.span(0.35, 0.95),
            twist: rng.span(-0.4, 0.4),
            teeth: if level == 0 { 0.13 } else { 0. },
            phase: rng.span(0., TAU),
        }
        .draw(m, [4, 2, 2][level], [15, 4, 2][level], ovate);
    }
}

// Coin-shaped juvenile leaves in opposite pairs, each pair turned across the
// one before it.
fn eucalyptus(m: &mut Model, level: usize) {
    let spine = |t: f32| v(0.12 * (t * 4.1).sin(), 0.16 * t - 0.42 * t * t, 1.7 * t);
    stem(m, [5, 3, 3][level], [9, 3, 1][level], spine, 0.017, 0.006);
    let mut rng = Random::new(11);
    let pairs = 8;
    for i in 0..pairs {
        if level == 2 && i % 2 == 0 {
            continue;
        }
        let t = 0.12 + 0.88 * i as f32 / (pairs - 1) as f32;
        let size = 0.27 * (1. - 0.6 * t) + 0.03;
        for side in [-1., 1.] {
            let turn = i as f32 * 1.35 + rng.span(-0.2, 0.2);
            let across = v(turn.cos(), turn.sin(), 0.) * side;
            Blade {
                finish: LEAF,
                base: spine(t),
                along: (across + V::Z * rng.span(0.3, 0.8)).normalize(),
                up: v(-turn.sin(), turn.cos(), 0.3).normalize(),
                length: size * 1.9,
                half: size,
                fold: rng.span(-0.02, 0.2),
                droop: rng.span(-0.3, 0.5),
                twist: rng.span(-0.3, 0.3),
                teeth: 0.,
                phase: rng.span(0., TAU),
            }
            .draw(m, [4, 2, 1][level], [10, 4, 2][level], |t| {
                (1. - (2. * t - 1.).powi(2)).max(0.).sqrt() * (1. - 0.12 * t)
            });
        }
    }
}

fn fern(m: &mut Model, level: usize) {
    let spine = |t: f32| v(0.07 * (t * 5.).sin(), 0.5 * t - 0.82 * t * t, 1.75 * t);
    stem(m, [4, 3, 3][level], [10, 3, 1][level], spine, 0.013, 0.003);
    let mut rng = Random::new(29);
    let pairs = [19, 10, 5][level];
    for i in 0..pairs {
        let t = 0.07 + 0.91 * i as f32 / (pairs - 1) as f32;
        let taper = (1. - t).powf(0.75) * (0.55 + 1.6 * t).min(1.);
        for side in [-1., 1.] {
            Blade {
                finish: LEAF,
                base: spine(t),
                along: v(side, rng.span(0., 0.2), 0.38 + 0.4 * t).normalize(),
                up: V::Y,
                length: 0.56 * taper + 0.03,
                half: (0.052 + 0.03 * taper) * [1., 1.7, 2.6][level],
                fold: 0.25,
                droop: rng.span(0.3, 0.9),
                twist: rng.span(-0.25, 0.25),
                teeth: if level == 0 { 0.34 } else { 0. },
                phase: rng.span(0., TAU),
            }
            .draw(m, 2, [9, 2, 1][level], |t| {
                (1. - t).powf(0.55) * (t * 9.).min(1.)
            });
        }
    }
}

// Five shallow lobes on a wiry runner. The blade is widest near its base.
fn ivy(m: &mut Model, level: usize) {
    let spine = |t: f32| v(0.17 * (t * 5.3).sin(), -0.95 * t * t - 0.05 * t, 1.25 * t);
    stem(m, [4, 3, 3][level], [10, 3, 1][level], spine, 0.012, 0.005);
    let mut rng = Random::new(17);
    let count = [11, 9, 6][level];
    for i in 0..count {
        let t = 0.06 + 0.94 * i as f32 / (count - 1) as f32;
        let side = if i % 2 == 0 { 1. } else { -1. };
        let size = mix(0.3, 0.15, t) * rng.span(0.8, 1.2);
        let base = spine(t) + v(side * 0.09, 0.05, 0.05);
        if level == 0 {
            m.rod(LEAF, spine(t), base, 0.006, 0.006, 3);
        }
        Blade {
            finish: LEAF,
            base,
            along: v(side * rng.span(0.5, 1.2), rng.span(-0.7, 0.1), 0.7).normalize(),
            up: v(side * 0.2, 1., rng.span(-0.1, 0.5)).normalize(),
            length: size * 1.35,
            half: size * 0.72,
            fold: rng.span(0.08, 0.26),
            droop: rng.span(0.2, 0.9),
            twist: rng.span(-0.4, 0.4),
            teeth: 0.,
            phase: rng.span(0., TAU),
        }
        .draw(m, [4, 2, 2][level], [9, 4, 2][level], |t| {
            let lobe = 0.55 + 0.45 * (t * TAU * 1.5 - 0.9).sin().max(-0.4);
            lobe * (1. - t).powf(0.5) * (t * 14.).min(1.) * 1.35
        });
    }
}

fn waxflower(m: &mut Model, level: usize) {
    let mut rng = Random::new(83);
    for i in 0..9 {
        let a = i as f32 * 2.39996;
        let k = (i as f32 + 0.4) / 9.;
        let axis = (radial(a) * (k * 1.1) + V::Y * rng.span(0.8, 1.2)).normalize();
        let head = axis * rng.span(0.66, 1.);
        let fork = V::Y * (0.12 + 0.2 * k);
        if level < 2 {
            m.rod(LEAF, fork, head, 0.012, 0.009, 3);
        }
        if level == 2 && i % 2 == 1 {
            continue;
        }
        let size = rng.span(0.18, 0.25);
        let turn = Quat::from_rotation_arc(V::Y, axis) * Quat::from_rotation_y(rng.span(0., TAU));
        m.apply(head, turn, |m| {
            for j in 0..5 {
                let d = radial(j as f32 * TAU / 5.);
                let across_petal = V::Y.cross(d);
                let tilt = rng.span(0.18, 0.5);
                let (w, h) = [(6, 5), (2, 2), (1, 1)][level];
                m.mapped(PETAL, w, h, false, |u, t| {
                    let s = across(u);
                    let reach = lip(s, t, 0.44, 0.);
                    let x = s * (0.12 + 0.42 * (reach * 1.9).min(1.).powf(0.8));
                    let r = 0.06 + 0.94 * reach;
                    let p = d * r + across_petal * x + V::Y * (tilt * r * r + 0.55 * x * x);
                    (p * size, chart(j, s, 0.3 + 0.7 * t))
                });
            }
        });
    }
}

fn stamens(m: &mut Model, level: usize) {
    let count = [34, 12, 5][level];
    let mut rng = Random::new(61);
    for i in 0..count {
        let k = (i as f32 + 0.5) / count as f32;
        let d = radial(i as f32 * 2.39996);
        let tip = d * (0.2 * k.sqrt() + rng.span(-0.015, 0.02)) + V::Y * rng.span(0.44, 0.56);
        if level == 0 {
            m.rod(STAMEN, d * 0.05 + V::Y * 0.2, tip, 0.006, 0.005, 3);
        }
        let grow = [1., 1.8, 3.][level];
        m.oval(STAMEN, tip, v(0.017, 0.022, 0.017) * grow, 4);
    }
}

fn calyx(m: &mut Model, level: usize) {
    m.oval(LEAF, V::Y * -0.07, v(0.105, 0.12, 0.105), [9, 5, 4][level]);
    stem(
        m,
        [6, 4, 3][level],
        2,
        |t| V::Y * (-0.12 - 0.75 * t),
        0.034,
        0.03,
    );
    let mut rng = Random::new(7);
    for i in 0..5 {
        let d = radial(i as f32 * TAU / 5. + rng.span(-0.1, 0.1));
        Blade {
            finish: LEAF,
            base: d * 0.06 - V::Y * 0.01,
            along: (d + V::Y * rng.span(-0.35, 0.12)).normalize(),
            up: V::Y,
            length: rng.span(0.55, 0.72),
            half: 0.12,
            fold: 0.22,
            droop: rng.span(0.4, 1.5),
            twist: rng.span(-0.5, 0.5),
            teeth: if level == 0 { 0.2 } else { 0. },
            phase: i as f32,
        }
        .draw(m, 2, [9, 3, 1][level], |t| {
            (1. - t).powf(0.7) * (0.6 + 2. * t).min(1.)
        });
    }
}

fn grass(m: &mut Model, seed: u8, level: usize) {
    let mut rng = Random::new(seed as u32 * 43 + 8);
    let (count, tall, arch) = [(30, 0.62, 0.8), (22, 1., 1.75), (20, 0.8, 1.)][seed as usize % 3];
    for i in 0..count {
        let a = i as f32 * 2.39996 + rng.span(-0.4, 0.4);
        let reach = (i as f32 / count as f32).sqrt();
        let foot = radial(a) * (0.2 * reach + rng.span(0., 0.03));
        let out = radial(a + rng.span(-0.7, 0.7));
        let side = V::Y.cross(out);
        let h = tall * rng.span(0.55, 1.1) * (1. - 0.3 * reach);
        let bend = arch * rng.span(0.35, 1.) * (0.35 + 0.65 * reach);
        let wide = rng.span(0.013, 0.024) * [1., 1.7, 3.2][level];
        let twist = rng.span(-0.5, 0.5);
        if (level == 1 && i % 2 == 1) || (level == 2 && i % 3 != 0) {
            continue;
        }
        // An arc of constant length, so a long blade falls instead of growing.
        let spine = |t: f32| {
            let b = bend * t;
            let k = h / bend;
            foot + out * (k * (1. - b.cos())) + V::Y * (k * b.sin())
        };
        let (w, rows) = [(2, 6), (1, 3), (1, 1)][level];
        m.grid(GRASS, w, rows, false, |u, t| {
            let s = 2. * u - 1.;
            let across = side * (twist * t).cos() + out * (twist * t).sin();
            let width = wide * (1. - t * t * 0.96) * (0.6 + 1.6 * t).min(1.);
            spine(t) + across * (s * width) - out * (0.5 * width * (1. - s.abs()))
        });
        if seed % 3 == 2 && i % 4 == 0 && level < 2 {
            let tip = spine(1.);
            m.rod(GRASS, tip, tip + V::Y * 0.2, 0.004, 0.003, 3);
            m.oval(STAMEN, tip + V::Y * 0.22, v(0.011, 0.07, 0.011), 4);
        }
    }
}

fn lavender(m: &mut Model, level: usize) {
    let mut rng = Random::new(57);
    for i in 0..15 {
        let a = i as f32 * 2.39996;
        let k = ((i as f32 + 0.5) / 15.).sqrt();
        let out = radial(a);
        let h = rng.span(0.6, 1.) * (1. - 0.18 * k);
        let sway = rng.span(-0.1, 0.1);
        let side = V::Y.cross(out);
        let stalk =
            |t: f32| out * (0.09 * k + 0.4 * k * t * t) + side * (sway * t * t) + V::Y * (h * t);
        if level == 2 && i % 2 == 1 {
            continue;
        }
        m.tube(GREY_LEAF, [4, 3, 3][level], [4, 2, 1][level], |t| {
            (stalk(t), 0.007 - 0.003 * t)
        });
        if level > 0 {
            let whorls = [3, 1][level - 1];
            for j in 0..whorls {
                let t = mix(0.7, 1., (j as f32 + 0.5) / whorls as f32);
                m.oval(
                    LAVENDER,
                    stalk(t),
                    v(0.026, 0.15 * h / whorls as f32, 0.026),
                    4,
                );
            }
        } else {
            // Florets open unevenly up a tight spike, over dark sepals.
            m.oval(LAVENDER, stalk(0.85), v(0.013, 0.15 * h, 0.013), 5);
            for j in 0..26 {
                let u = (j as f32 + rng.unit()) / 26.;
                let t = 0.68 + 0.34 * u;
                let d = radial(j as f32 * 2.39996 + a);
                let r = 0.02 * (1.2 - 0.75 * u) * rng.span(0.75, 1.25);
                let lift = (d + V::Y * rng.span(0.3, 1.2)).normalize();
                m.oval(LAVENDER, stalk(t) + lift * r, v(0.0095, 0.014, 0.0095), 3);
            }
        }
        // Narrow grey leaves crowd the woody base.
        if level < 2 {
            for q in 0..3 {
                let d = radial(a + 2.1 * q as f32 + 0.6);
                Blade {
                    finish: GREY_LEAF,
                    base: stalk(0.08 + 0.1 * q as f32),
                    along: (d + V::Y * rng.span(0.6, 1.4)).normalize(),
                    up: (V::Y - d * 0.4).normalize(),
                    length: rng.span(0.2, 0.34),
                    half: 0.016,
                    fold: 0.3,
                    droop: rng.span(0.1, 0.8),
                    twist: 0.,
                    teeth: 0.,
                    phase: 0.,
                }
                .draw(m, 2, [4, 1][level], |t| (1. - t).sqrt() * (t * 8.).min(1.));
            }
        }
    }
}

// Pea flowers open from the top down, so the tip is still in tight bud.
fn wisteria(m: &mut Model, level: usize) {
    let mut rng = Random::new(101);
    let spine = |t: f32| v(0.05 * (t * 4.).sin(), -t, 0.03 * (t * 5.).cos() - 0.03);
    m.tube(LEAF, 3, [8, 3, 1][level], |t| (spine(t), 0.008 - 0.005 * t));
    let count = [84, 40, 14][level];
    for i in 0..count {
        let t = (i as f32 + 0.6) / count as f32;
        let open = (1.15 - t).min(1.);
        let d = radial(i as f32 * 2.39996 + rng.span(-0.3, 0.3));
        let reach = (0.05 + 0.12 * open) * rng.span(0.8, 1.15);
        let at = spine(t * 0.98) + d * reach - V::Y * 0.02;
        let size = (0.022 + 0.05 * open) * rng.span(0.85, 1.2) * [1., 1.35, 2.3][level];
        let side = V::Y.cross(d);
        if level == 0 && i % 2 == 0 {
            m.rod(LEAF, spine(t * 0.98), at, 0.003, 0.002, 3);
        }
        // The banner stands up behind a folded keel.
        let steps = [4, 2, 1][level];
        m.mapped(PETAL, steps, [3, 1, 1][level], false, |u, w| {
            let s = across(u);
            let y = lip(s, w, 0.44, 0.05);
            let back = d * (0.35 * y * y - 0.3 * s * s * y);
            let p = side * (s * (0.35 + 0.5 * y)) + V::Y * (y * 1.1 - 0.35) + back;
            (at + p * size, chart(i, s, 0.25 + 0.75 * w * open))
        });
        if level < 2 {
            m.mapped(PETAL, 2, [2, 1][level], false, |u, w| {
                let s = 2. * u - 1.;
                let p = d * (0.2 + 0.85 * w) + side * (s * 0.34 * (1. - 0.6 * w));
                let p = p + V::Y * (0.32 * s * s - 0.25 - 0.2 * w);
                (at + p * size, chart(i, s, 0.55 + 0.45 * w))
            });
        }
    }
}

/// Move a sheet down until it rests on its lowest points.
fn settle(
    m: &mut Model,
    finish: Finish,
    w: usize,
    h: usize,
    shape: impl Fn(f32, f32) -> (V, [f32; 2]),
) {
    let mut low = f32::INFINITY;
    for i in 0..=8 {
        for j in 0..=8 {
            low = low.min(shape(i as f32 / 8., j as f32 / 8.).0.y);
        }
    }
    m.mapped(finish, w, h, false, |u, t| {
        let (p, uv) = shape(u, t);
        (p - V::Y * low, uv)
    });
}

fn dry_leaf(m: &mut Model, seed: u8, level: usize) {
    let mut rng = Random::new(seed as u32 * 23 + 6);
    let (curl, fold) = (rng.span(0.7, 2.1), rng.span(0.3, 1.1));
    let (twist, phase) = (rng.span(-0.8, 0.8), rng.span(0., TAU));
    let (w, h) = [(6, 12), (4, 5), (2, 2)][level];
    settle(m, LEAF, w, h, |u, t| {
        let s = 2. * u - 1.;
        let a = curl * (t - 0.4);
        let x = s * 0.42 * ovate(t);
        let rise = x.abs() * fold + 0.05 * (t * 11. + phase + 3. * s).sin() * s * s;
        let (ts, tc) = (twist * (t - 0.4)).sin_cos();
        let p = V::X * (x * tc) + V::Y * (x * ts + rise);
        let spine = V::Z * (a.sin() / curl * 2.) + V::Y * ((1. - a.cos()) / curl * 2.);
        (p + spine, [u, t])
    });
}

fn fallen(m: &mut Model, seed: u8, level: usize) {
    let mut rng = Random::new(seed as u32 * 19 + 2);
    let (curl, cup) = (rng.span(0.5, 1.4), rng.span(0.25, 0.6));
    let (ruffle, phase, notch) = (rng.span(0.02, 0.06), rng.span(0., TAU), rng.span(0., 0.12));
    let shape = |u: f32, t: f32| {
        let s = across(u);
        let t2 = lip(s, t, 0.44, notch);
        let w = 0.78 * (0.16 + 0.84 * (t2 * 1.32).min(1.) * (2. - (t2 * 1.32).min(1.)));
        let z = 2. * t2 - 1.;
        let wave = ruffle * t2 * (6. * s + phase).sin();
        v(
            s * w,
            cup * s * s * w + 0.3 * curl * z * z * z * z + wave,
            z,
        )
    };
    // Seen turning in the air too, where a coarse outline shows its corners.
    let (w, h) = [(8, 8), (6, 6), (4, 3)][level];
    settle(m, PETAL, w, h, |u, t| {
        (
            shape(u, t),
            chart(seed as usize, across(u), 0.35 + 0.65 * t),
        )
    });
}

impl Flora {
    /// Coarser meshes for smaller projections, from 0 at arm's length.
    pub const LEVELS: usize = 3;

    pub fn mesh(self, level: usize) -> Asset {
        let mut m = Model::default();
        let level = level.min(Self::LEVELS - 1);
        self.draw(&mut m, level);
        m.finish()
    }

    pub(crate) fn draw(self, m: &mut Model, level: usize) {
        match self {
            Self::Rose(stage) => rose(m, stage, level),
            Self::Peony(stage) => peony(m, stage, level),
            Self::Ranunculus(stage) => ranunculus(m, stage, level),
            Self::Waxflower => waxflower(m, level),
            Self::Stamens => stamens(m, level),
            Self::Calyx => calyx(m, level),
            Self::RoseLeaf => rose_leaf(m, level),
            Self::Eucalyptus => eucalyptus(m, level),
            Self::Fern => fern(m, level),
            Self::Ivy => ivy(m, level),
            Self::Grass(seed) => grass(m, seed, level),
            Self::Lavender => lavender(m, level),
            Self::Wisteria => wisteria(m, level),
            Self::Fallen(seed) => fallen(m, seed, level),
            Self::Shade => m.mapped(CONTACT, [14, 10, 6][level], 1, true, |u, t| {
                (radial(u * TAU) * t, [0., 1. - t])
            }),
            Self::DryLeaf(seed) => dry_leaf(m, seed, level),
            Self::Handle => ribbon::handle(m, level),
            Self::Tail(seed) => ribbon::tail(m, seed, level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_is_whole_lighter_and_stays_near_the_stem() {
        let mut kinds = vec![
            Flora::Waxflower,
            Flora::Stamens,
            Flora::Calyx,
            Flora::RoseLeaf,
            Flora::Eucalyptus,
            Flora::Fern,
            Flora::Ivy,
            Flora::Lavender,
            Flora::Wisteria,
            Flora::Handle,
            Flora::Shade,
        ];
        kinds.extend((0..2).map(Flora::Tail));
        kinds.extend((0..3).map(Flora::Grass));
        kinds.extend((0..4).map(Flora::DryLeaf));
        kinds.extend((0..4).map(Flora::Rose));
        kinds.extend((0..3).map(Flora::Peony));
        kinds.extend((0..2).map(Flora::Ranunculus));
        kinds.extend((0..5).map(Flora::Fallen));
        for kind in kinds {
            let mut last = usize::MAX;
            for level in 0..Flora::LEVELS {
                let asset = kind.mesh(level);
                let count: usize = asset.parts.iter().map(|p| p.indices.len() / 3).sum();
                assert!(count > 0 && count < last, "{kind:?} level {level}: {count}");
                assert!(count < 9_000, "{kind:?} level {level}: {count}");
                last = count;
                for v in asset.parts.iter().flat_map(|p| &p.vertices) {
                    let [p, n] = [v.position, v.normal].map(V::from_array);
                    assert!(p.is_finite() && p.length() < 2.1, "{kind:?}: {p}");
                    assert!((n.length() - 1.).abs() < 1e-3, "{kind:?}: {n}");
                    if matches!(kind, Flora::Fallen(_) | Flora::DryLeaf(_)) {
                        assert!(p.y > -0.02, "a dropped {kind:?} lies on its surface");
                    }
                }
            }
        }
    }
}
