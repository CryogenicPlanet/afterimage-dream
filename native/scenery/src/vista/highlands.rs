//! Hills use a single world-space field for every view, walker and prop.
//! A range is long in the direction of its strike. Valleys, saddles and
//! smaller ribs inherit that grain instead of displacing vertices at random.
use super::{Deserialize, Serialize, Vec2, blend, fade, noise, vec2};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Highlands {
    /// Reseed or translate only the relief. River and district addresses stay put.
    pub seed: Option<u32>,
    pub offset: [f32; 2],
    pub spacing: f32,
    /// Clockwise from north (-Z), or derive a bearing from the seed.
    pub bearing: Option<f32>,
    pub ruggedness: f32,
    pub ranges: Vec<Ridge>,
}
impl Default for Highlands {
    fn default() -> Self {
        Self {
            seed: None,
            offset: [0.; 2],
            spacing: 70.,
            bearing: None,
            ruggedness: 0.68,
            ranges: Vec::new(),
        }
    }
}

/// Additional mountain spines or valley cuts. Local coordinates keep the
/// small folds on a range fixed as it moves across other terrain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ridge {
    pub name: String,
    pub path: Vec<[f32; 2]>,
    pub width: f32,
    pub rise: f32,
    #[serde(default)]
    pub seed: u32,
}

impl Highlands {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        if !(24. ..=160.).contains(&self.spacing)
            || !(0. ..=1.).contains(&self.ruggedness)
            || self.bearing.is_some_and(|v| !(-360. ..=360.).contains(&v))
            || self.offset.iter().any(|v| !(-2048. ..=2048.).contains(v))
        {
            return Err(
                "Use mountain spacing 24–160 m, ruggedness 0–1, bearing ±360° and a two-axis offset within ±2048 m.",
            );
        }
        if self.ranges.len() > 8 {
            return Err("Use up to eight named mountain ranges.");
        }
        for (i, range) in self.ranges.iter().enumerate() {
            if range.name.is_empty()
                || range.name.trim() != range.name
                || range.name.len() > 48
                || range.name.chars().any(char::is_control)
                || self.ranges[..i]
                    .iter()
                    .any(|r| r.name.eq_ignore_ascii_case(&range.name))
            {
                return Err("Give each range a distinct name of 1–48 bytes.");
            }
            if !(2..=16).contains(&range.path.len())
                || range
                    .path
                    .iter()
                    .flatten()
                    .any(|v| !(-152. ..=152.).contains(v))
                || range
                    .path
                    .windows(2)
                    .any(|pair| Vec2::from(pair[0]).distance_squared(pair[1].into()) < 0.25)
                || !(4. ..=85.).contains(&range.width)
                || !(-48. ..=48.).contains(&range.rise)
                || range.rise.abs() < 0.1
            {
                return Err(
                    "Draw a range with 2–16 [x,z] points within ±152 m, points at least 0.5 m apart, half-width 4–85 m and nonzero rise within ±48 m.",
                );
            }
        }
        Ok(())
    }
}

// The gradient at a lattice corner is shared by all four cells. A quintic
// fade leaves both first and second derivatives continuous across seams.
#[inline]
fn perlin(p: Vec2, seed: u32) -> f32 {
    const C: f32 = 0.9238795;
    const S: f32 = 0.38268343;
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const DIRECTIONS: [Vec2; 16] = [
        vec2(1., 0.),
        vec2(C, S),
        vec2(D, D),
        vec2(S, C),
        vec2(0., 1.),
        vec2(-S, C),
        vec2(-D, D),
        vec2(-C, S),
        vec2(-1., 0.),
        vec2(-C, -S),
        vec2(-D, -D),
        vec2(-S, -C),
        vec2(0., -1.),
        vec2(S, -C),
        vec2(D, -D),
        vec2(C, -S),
    ];
    let floor = p.floor();
    let lattice = floor.as_ivec2();
    let r = p - floor;
    let w = r * r * r * (r * (r * 6. - 15.) + 10.);
    let x = (lattice.x as u32).wrapping_mul(0x27d4eb2d);
    let y = (lattice.y as u32).wrapping_mul(0x165667b1);
    let dot = |i, j, delta| {
        let h = x.wrapping_add(i) ^ y.wrapping_add(j) ^ seed;
        let h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
        let k = ((h ^ (h >> 13)) >> 28) as usize;
        DIRECTIONS[k].dot(r - delta)
    };
    let a = blend(dot(0, 0, Vec2::ZERO), dot(0x27d4eb2d, 0, Vec2::X), w.x);
    let b = blend(
        dot(0, 0x165667b1, Vec2::Y),
        dot(0x27d4eb2d, 0x165667b1, Vec2::ONE),
        w.x,
    );
    blend(a, b, w.y) * 1.56
}

fn ribs(q: Vec2, seed: u32) -> f32 {
    let a = perlin(q, seed);
    let b = perlin(
        vec2(1.57 * q.x + 1.11 * q.y, 1.57 * q.y - 1.11 * q.x),
        seed ^ 0x22fa35b9,
    );
    0.43 - (a * a + 0.012).sqrt() + 0.41 * (0.36 - (b * b + 0.006).sqrt())
}

/// Parallel gullies along `fall`, one wave per unit. Returns 1 on a rib and
/// -1 in a stream bed, with the gradient. Neighbouring cells keep their own
/// phase, so the beds fork and merge instead of running as stripes.
fn rills(p: Vec2, fall: Vec2, seed: u32) -> (f32, Vec2) {
    let across = fall.perp() * std::f32::consts::TAU;
    let home = p.floor();
    let mut wave = Vec2::ZERO;
    for j in -1..=2 {
        for i in -1..=2 {
            let cell = home + vec2(i as f32, j as f32);
            let id = seed
                .wrapping_add((cell.x as i32 as u32).wrapping_mul(0x27d4eb2d))
                .wrapping_add((cell.y as i32 as u32).wrapping_mul(0x165667b1));
            let jitter = vec2(noise(id), noise(id ^ 0x5bd1e995)) - 0.5;
            let away = p - cell - jitter * 0.8;
            let near = ((-2. * away.length_squared()).exp() - 0.011).max(0.);
            wave += Vec2::from(away.dot(across).sin_cos()) * near;
        }
    }
    let size = wave.length().max(1e-4);
    // Where neighbours disagree the pattern fades to a smooth slope.
    let crisp = fade(0., 0.45, size);
    let wave = wave / size * crisp;
    (wave.y, across * -wave.x)
}

#[derive(Clone, Copy)]
pub(super) struct Uplift {
    seed: u32,
    along: Vec2,
    phase: Vec2,
}

impl Uplift {
    pub(super) fn new(h: &Highlands, seed: u32) -> Self {
        let seed = h.seed.unwrap_or(seed);
        let angle = h.bearing.map(f32::to_radians).unwrap_or_else(|| {
            // Most ranges cross the valley obliquely. Keep mountain
            // direction independent of the compass-aligned street grid.
            let r = noise(seed ^ 0x1ef3456);
            (33. + 114. * r).to_radians()
        });
        let (s, c) = angle.sin_cos();
        Self {
            seed: seed.wrapping_mul(0x9e3779b1),
            along: vec2(s, -c),
            phase: vec2(noise(seed ^ 6871), noise(seed ^ 51833)) * 7.43,
        }
    }

    /// Distant headwaters. The grain follows the foothills, but each
    /// watershed is several times wider. Short ribs die out in the hollows.
    pub(super) fn massif(&self, h: &Highlands, p: Vec2) -> f32 {
        let period = 176. + h.spacing * 1.65;
        let p = (p - Vec2::from(h.offset)) / period;
        let s = self.seed;
        let q = vec2(self.along.dot(p), self.along.perp_dot(p)) + self.phase;
        let crumple = perlin(q * 1.42, s ^ 0x193d);
        let warp = perlin(q * 0.94, s ^ 0x267a);
        let u = q.x + 0.18 * warp + 0.06 * crumple;
        let v = q.y - 0.16 * crumple + 0.08 * warp;
        let mantle = fade(
            -0.61,
            0.88,
            perlin(vec2(0.87 * u, 1.36 * v), s ^ 0x1089) + 0.27 * warp,
        );
        let spine = perlin(vec2(1.18 * u, 2.21 * v), s ^ 0x85a7);
        let crest = (1.01 - (spine * spine + 0.006).sqrt()).max(0.);
        let shoulder = ribs(vec2(3.29 * u + 2.24 * v, 2.66 * v - 0.86 * u), s ^ 0x589b);
        let cuts = ribs(vec2(7.25 * u - 3.12 * v, 4.46 * v), s ^ 0xf827);
        let ravine = 0.39 * shoulder + 0.18 * cuts;
        let strata = blend(0.68, 0.32 + 0.87 * crest * crest + ravine, h.ruggedness);
        6. + (31. + 83. * mantle) * strata.max(0.08) + 6. * crumple
    }

    /// The same headwaters after a long time under running water. Gullies
    /// follow the fall line and join on their way down. Finer generations
    /// start from the slopes the wider ones leave.
    pub(super) fn drained(&self, h: &Highlands, p: Vec2) -> f32 {
        const STEP: f32 = 2.6;
        let mut height = self.massif(h, p);
        let mut fall = vec2(
            self.massif(h, p + Vec2::X * STEP) - height,
            self.massif(h, p + Vec2::Y * STEP) - height,
        ) / STEP;
        // The drawn cells grow with distance and lose the finest gullies.
        let near = 1. - fade(150., 230., p.length());
        for (i, (width, share)) in [(110_f32, 1.), (48., 1.), (21., near)]
            .into_iter()
            .enumerate()
        {
            let steep = fall.length();
            if steep < 1e-3 {
                break;
            }
            let seed = self.seed ^ (0x31c7 * i as u32 + 77);
            let (rib, turn) = rills(p / width, fall / steep, seed);
            let depth = share * width * 0.1 * h.ruggedness * fade(0.1, 0.8, steep);
            height += depth * (rib - 0.2);
            fall += turn * (depth / width);
        }
        self.benches(p, height)
    }

    /// Hard beds stand out of the slope as cliffs, with soft ground on the
    /// bench above each. They follow the folds of the range and die out
    /// sideways, so no band runs round the whole valley.
    fn benches(&self, p: Vec2, height: f32) -> f32 {
        const BED: f32 = 31.;
        let fold = 13. * perlin(p / 137., self.seed ^ 0x52c1);
        let t = (height + fold) / BED;
        let k = t.floor();
        let u = t - k;
        let hard = fade(
            -0.05,
            0.4,
            perlin(p / 93. + vec2(3.17, 1.83) * k, self.seed ^ 0x7e21),
        );
        let stepped = 0.5 * u + 0.5 * fade(0.52, 0.8, u);
        blend(height, (k + stepped) * BED - fold, hard)
    }

    pub(super) fn natural(&self, h: &Highlands, p: Vec2, margin: f32, town: f32) -> f32 {
        let p = (p - Vec2::from(h.offset)) / h.spacing;
        let s = self.seed;
        let grit = h.ruggedness;
        let q = vec2(self.along.dot(p), self.along.perp_dot(p)) + self.phase;
        // The long axis runs along the strike. Keep warping gentle enough
        // that opposite sides of a valley can share the same fold.
        let swell = perlin(q * vec2(0.73, 1.08), s ^ 0x7a89);
        let drift = perlin(q * vec2(0.83, 0.66), s ^ 0xee3c);
        let low = perlin(q * vec2(1.91, 2.02), s ^ 0x899a);
        let u = q.x + 0.16 * swell + 0.043 * low;
        let v = q.y + 0.18 * drift + 0.047 * low;
        // As in Tidefront, competing lowland and overlapping shoulders
        // decide the broad shape. Fold that mass at a shorter wavelength.
        // No nearest-peak selection, hard saddle or periodic ridge rows.
        let broad = perlin(vec2(0.64 * u, 1.21 * v), s ^ 0x8165);
        let mass = fade(-0.67, 0.81, broad + 0.31 * swell + 0.13 * low);
        let fold = perlin(vec2(1.08 * u, 1.98 * v), s ^ 0xda01);
        let spine = 1. - (fold * fold + 0.021).sqrt();
        let flank = vec2(3.65 * u + 1.86 * v, 1.62 * v - 0.37 * u);
        let shoulder = ribs(flank, s ^ 0x1328);
        let incision = ribs(vec2(6.05 * u - 2.66 * v, 4.14 * v), s ^ 0x679b);
        let high = fade(1., 79., margin);
        let backbone = (1.3 + 8.8 * high) * (0.14 + 0.86 * mass);
        let folds = blend(0.87, 0.52 + 0.94 * spine * spine + 0.33 * shoulder, grit);
        let rolling =
            0.42 + 1.49 * swell + 1.22 * low + 0.59 * perlin(q * vec2(3.1, 3.84), s ^ 0xd9c7);
        let gullies = (0.31 + high) * (0.26 + mass) * grit * incision;
        // Keep small hills in proportion when the range spacing changes.
        // The developed banks stay accessible even under steep country.
        let urban = fade(0.03, 0.91, town) * (1. - 0.83 * fade(29., 84., margin));
        let h = (backbone * folds + rolling + gullies) * (h.spacing / 70.).sqrt();
        (0.5 * (h + (h * h + 0.41).sqrt())) * (1. - 0.82 * urban)
    }
}

impl Ridge {
    pub(super) fn at(&self, p: Vec2, grit: f32) -> f32 {
        let start = Vec2::from(self.path[0]);
        let seed = self.seed.wrapping_mul(0x9e3779b1);
        let q = (p - start) / self.width;
        let mut nearest = f32::MAX;
        for pair in self.path.windows(2) {
            let a = Vec2::from(pair[0]);
            let b = Vec2::from(pair[1]);
            let v = b - a;
            let t = (p - a).dot(v) / v.length_squared();
            nearest = nearest.min(p.distance_squared(a + v * t.clamp(0., 1.)));
        }
        if nearest >= self.width * self.width {
            return 0.;
        }
        let x = nearest.sqrt() / self.width;
        let shoulder = (1. - x * x).powi(2);
        let ridge = 1.04 - (x * x + 0.0016).sqrt();
        let swell = perlin(q * 0.87 + Vec2::splat(0.52), seed ^ 0x490d);
        let flutes = ribs(q * 2.64, seed ^ 0x517b);
        let face = blend(1., ridge + 0.24 * swell + 0.21 * flutes, grit);
        self.rise * shoulder * face.max(0.08)
    }
}
