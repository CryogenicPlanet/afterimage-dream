//! Persistent samples of a function, never executable code. Levels can
//! paint masks in other tools and produce the same terrain on another OS.
use super::*;

/// Four metre samples out to ±112m. A monotone cubic between samples
/// preserves flats and sharp banks without inventing extra peaks.
pub const SIDE: usize = 57;
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Fields {
    /// Height change in centimetres.
    pub rise: Vec<i16>,
    /// Local density, 0-1000. Empty channels use the scene default.
    pub town: Vec<i16>,
    pub forest: Vec<i16>,
}
impl Fields {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        for (values, range) in [
            (&self.rise, -4800..=4800),
            (&self.town, 0..=1000),
            (&self.forest, 0..=1000),
        ] {
            if !(values.is_empty()
                || values.len() == SIDE * SIDE && values.iter().all(|v| range.contains(v)))
            {
                return Err("Use mapField for elevation in ±48m or forest/town density 0–1");
            }
        }
        Ok(())
    }
    pub fn rise_at(&self, p: Vec2) -> f32 {
        sample(&self.rise, p).unwrap_or(0.) * 0.01
    }
    pub fn town_at(&self, p: Vec2, default: f32) -> f32 {
        sample(&self.town, p).map_or(default, |v| v * 0.001)
    }
    pub fn forest_at(&self, p: Vec2, default: f32) -> f32 {
        sample(&self.forest, p).map_or(default, |v| v * 0.001)
    }
}
fn spline([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    let slope = |l: f32, r: f32| {
        if l * r <= 0. {
            0.
        } else {
            2. * l * r / (l + r)
        }
    };
    let rise = c - b;
    let m0 = slope(b - a, rise);
    let m1 = slope(rise, d - c);
    b + t * (m0 + t * ((3. * rise - 2. * m0 - m1) + t * (m0 + m1 - 2. * rise)))
}
fn sample(data: &[i16], p: Vec2) -> Option<f32> {
    if data.len() != SIDE * SIDE {
        return None;
    }
    let v = (p * 0.25 + (SIDE / 2) as f32).clamp(Vec2::ZERO, Vec2::splat((SIDE - 1) as f32));
    let at = |q: f32, i: usize| (q as usize + i).saturating_sub(1).min(SIDE - 1);
    let rows = std::array::from_fn(|j| {
        let offset = at(v.y, j) * SIDE;
        spline(
            std::array::from_fn(|i| data[offset + at(v.x, i)] as f32),
            v.x.fract(),
        )
    });
    Some(spline(rows, v.y.fract()))
}
