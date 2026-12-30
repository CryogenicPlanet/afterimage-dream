//! Scene-independent sky controls. Bearings are measured clockwise from -Z.
//! The client can move these without rebuilding any terrain or textures.
use super::*;
pub const MAX_BODIES: usize = 5;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub azimuth: f32,
    pub elevation: f32,
    pub size: f32,
    pub color: u32,
    #[serde(default)]
    pub rings: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Sky {
    pub daylight: f32,
    pub moon: f32,
    pub azimuth: f32,
    pub elevation: f32,
    pub stars: f32,
    pub aurora: f32,
    pub haze: f32,
    pub ridges: f32,
    /// Degrees clockwise around the horizon. Cloud drift is degrees/second.
    pub range_yaw: f32,
    pub clouds: f32,
    pub drift: f32,
    pub horizon: Option<u32>,
    pub zenith: Option<u32>,
    pub tint: u32,
    pub bodies: Vec<Body>,
}
fn angles(azimuth: f32, elevation: f32) -> bool {
    (-360. ..=360.).contains(&azimuth) && (0. ..=90.).contains(&elevation)
}
impl Default for Sky {
    fn default() -> Self {
        Self {
            daylight: 0.,
            moon: 1.,
            azimuth: 8.,
            elevation: 13.75,
            stars: 1.,
            aurora: 0.,
            haze: 1.,
            ridges: 1.,
            range_yaw: 0.,
            clouds: 0.39,
            drift: 0.114,
            horizon: None,
            zenith: None,
            tint: 0xffffff,
            bodies: Vec::new(),
        }
    }
}
impl Sky {
    pub fn validate(&self) -> Result<(), &'static str> {
        for (value, max, error) in [
            (self.daylight, 1., "daylight must be 0 to 1"),
            (self.moon, 18., "moon size must be 0 to 18"),
            (self.stars, 6., "starlight must be 0 to 6"),
            (self.aurora, 3., "aurora must be 0 to 3"),
            (self.haze, 4., "haze must be 0 to 4"),
            (self.ridges, 2.5, "ridges must be 0 to 2.5"),
        ] {
            if !(0. ..=max).contains(&value) {
                return Err(error);
            }
        }
        if !(-360. ..=360.).contains(&self.range_yaw)
            || !(-30. ..=30.).contains(&self.drift)
            || !(0. ..=1.).contains(&self.clouds)
        {
            return Err(
                "Set clouds to 0–1, drift to ±30 degrees/sec and range_yaw to ±360 degrees",
            );
        }
        if !angles(self.azimuth, self.elevation)
            || self.tint > 0xffffff
            || [self.horizon, self.zenith]
                .into_iter()
                .flatten()
                .any(|c| c > 0xffffff)
        {
            return Err("use a sky bearing within 360 degrees, elevation 0–90 and an RGB tint");
        }
        if self.bodies.len() > MAX_BODIES
            || self.bodies.iter().any(|b| {
                !angles(b.azimuth, b.elevation)
                    || !(0.25..=28.).contains(&b.size)
                    || b.color > 0xffffff
            })
        {
            return Err(
                "use up to 5 planets with bearing -360 to 360, elevation 0–90, size 0.25–28 and RGB colour",
            );
        }
        Ok(())
    }
}
