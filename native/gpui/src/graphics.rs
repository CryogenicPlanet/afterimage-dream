//! Graphics quality profiles, 3D render-scale calculation, versioned
//! preferences persistence and rolling frame-time metering.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::Instant,
};

pub const SCHEMA_VERSION: u32 = 1;
pub const MIN_RENDER_SCALE_PERCENT: u8 = 50;
pub const MAX_RENDER_SCALE_PERCENT: u8 = 100;
pub const RENDER_SCALE_STEP_PERCENT: u8 = 5;
pub const RENDER_SCALE_STOPS: [u8; 11] = [50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100];

const fn default_render_scale_percent() -> u8 {
    MAX_RENDER_SCALE_PERCENT
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low = 0,
    Medium = 1,
    #[default]
    High = 2,
    Ultra = 3,
}

impl Quality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    pub const fn step(self, delta: isize) -> Self {
        let next = self as isize + delta;
        let max = (Self::ALL.len() - 1) as isize;
        let idx = if next < 0 {
            0
        } else if next > max {
            max as usize
        } else {
            next as usize
        };
        Self::ALL[idx]
    }

    pub const fn next_wrap(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Performance,
    Balanced,
    #[default]
    High,
    Ultra,
}

impl Preset {
    pub const ALL: [Self; 4] = [Self::Performance, Self::Balanced, Self::High, Self::Ultra];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "performance" | "perf" | "low" => Some(Self::Performance),
            "balanced" | "medium" | "med" => Some(Self::Balanced),
            "high" | "default" => Some(Self::High),
            "ultra" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub const fn graphics(self) -> Graphics {
        match self {
            Self::Performance => Graphics {
                render_scale_percent: 60,
                reflections: Quality::Low,
                shadows: Quality::Low,
                show_frame_time: false,
                steady_camera: false,
                raw_picture: false,
                anamorphic: false,
            },
            Self::Balanced => Graphics {
                render_scale_percent: 75,
                reflections: Quality::Medium,
                shadows: Quality::Medium,
                show_frame_time: false,
                steady_camera: false,
                raw_picture: false,
                anamorphic: false,
            },
            Self::High => Graphics {
                render_scale_percent: 100,
                reflections: Quality::High,
                shadows: Quality::High,
                show_frame_time: false,
                steady_camera: false,
                raw_picture: false,
                anamorphic: false,
            },
            Self::Ultra => Graphics {
                render_scale_percent: 100,
                reflections: Quality::Ultra,
                shadows: Quality::Ultra,
                show_frame_time: false,
                steady_camera: false,
                raw_picture: false,
                anamorphic: false,
            },
        }
    }

    pub const fn step(self, delta: isize) -> Self {
        let next = self as isize + delta;
        let max = (Self::ALL.len() - 1) as isize;
        let idx = if next < 0 {
            0
        } else if next > max {
            max as usize
        } else {
            next as usize
        };
        Self::ALL[idx]
    }

    pub const fn next_wrap(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graphics {
    #[serde(default = "default_render_scale_percent")]
    pub render_scale_percent: u8,
    #[serde(default)]
    pub reflections: Quality,
    #[serde(default)]
    pub shadows: Quality,
    #[serde(default)]
    pub show_frame_time: bool,
    /// Reduced motion. The body still walks, but the lens stays level.
    #[serde(default)]
    pub steady_camera: bool,
    /// The picture without its finish: no night grade, bloom, colour fringes or grain.
    #[serde(default)]
    pub raw_picture: bool,
    /// Anamorphic cinema glass, with either finish.
    #[serde(default)]
    pub anamorphic: bool,
}

impl Default for Graphics {
    fn default() -> Self {
        Preset::High.graphics()
    }
}

impl Graphics {
    pub const fn sanitized(mut self) -> Self {
        if self.render_scale_percent < MIN_RENDER_SCALE_PERCENT {
            self.render_scale_percent = MIN_RENDER_SCALE_PERCENT;
        } else if self.render_scale_percent > MAX_RENDER_SCALE_PERCENT {
            self.render_scale_percent = MAX_RENDER_SCALE_PERCENT;
        }
        self
    }

    /// Matches the named quality profiles. The overlay and camera motion are not quality.
    pub const fn preset(self) -> Option<Preset> {
        let clean = self.sanitized();
        let mut i = 0;
        while i < Preset::ALL.len() {
            let p = Preset::ALL[i];
            let g = p.graphics();
            if clean.render_scale_percent == g.render_scale_percent
                && clean.reflections as u8 == g.reflections as u8
                && clean.shadows as u8 == g.shadows as u8
            {
                return Some(p);
            }
            i += 1;
        }
        None
    }

    pub const fn profile_label(self) -> &'static str {
        match self.preset() {
            Some(preset) => preset.label(),
            None => "Custom",
        }
    }

    pub fn apply_preset(&mut self, preset: Preset) {
        *self = Self {
            show_frame_time: self.show_frame_time,
            steady_camera: self.steady_camera,
            raw_picture: self.raw_picture,
            anamorphic: self.anamorphic,
            ..preset.graphics()
        };
    }

    pub fn render_scale(self) -> f32 {
        f32::from(self.sanitized().render_scale_percent) / 100.
    }

    /// Arguments for `crate::render::Renderer::set_quality(reflections, shadows)`.
    pub const fn quality_args(self) -> (u8, u8) {
        (self.reflections.as_u8(), self.shadows.as_u8())
    }

    pub fn set_render_scale_percent(&mut self, percent: u8) {
        self.render_scale_percent =
            percent.clamp(MIN_RENDER_SCALE_PERCENT, MAX_RENDER_SCALE_PERCENT);
    }

    pub fn step_render_scale(&mut self, steps: i16) {
        if steps == 0 {
            return;
        }
        let step = i16::from(RENDER_SCALE_STEP_PERCENT);
        let cur = i16::from(self.sanitized().render_scale_percent);
        let rem = cur % step;
        let next = if steps > 0 {
            let first = if rem == 0 {
                cur + step
            } else {
                cur + (step - rem)
            };
            first + (steps - 1) * step
        } else {
            let first = if rem == 0 { cur - step } else { cur - rem };
            first + (steps + 1) * step
        };
        self.render_scale_percent = next.clamp(
            i16::from(MIN_RENDER_SCALE_PERCENT),
            i16::from(MAX_RENDER_SCALE_PERCENT),
        ) as u8;
    }

    /// Scale an explicit offscreen target size (such as `--bench`) while keeping aspect ratio.
    pub fn scaled_size(self, size: [u32; 2]) -> [u32; 2] {
        let clean = self.sanitized();
        if clean.render_scale_percent >= MAX_RENDER_SCALE_PERCENT {
            return [size[0].max(2), size[1].max(2)];
        }
        let scale = clean.render_scale();
        [
            ((size[0] as f32) * scale).round().max(2.) as u32,
            ((size[1] as f32) * scale).round().max(2.) as u32,
        ]
    }

    /// True when either quality axis requests the high-headroom Ultra tier.
    pub const fn is_ultra(self) -> bool {
        matches!(self.reflections, Quality::Ultra) || matches!(self.shadows, Quality::Ultra)
    }

    /// Compute the 3D framebuffer dimensions for a GPUI viewport.
    /// At 100% scale on High this matches the original full-quality budget
    /// bit-for-bit; Ultra spends more on each of slightly fewer pixels, while lower
    /// scales shrink both axes uniformly.
    pub fn scaled_dimensions(
        self,
        viewport_width: f32,
        viewport_height: f32,
        scale_factor: f32,
        native: bool,
    ) -> [u32; 2] {
        let w = viewport_width.max(16.);
        let h = viewport_height.max(16.);
        // Leave enough bandwidth to composite the full-resolution GPUI overlay.
        let pixel_budget = if self.is_ultra() {
            // The ballroom takes 16.7 ms at this size on an M4 Max.
            if native { 3_000_000. } else { 2_400_000. }
        } else if native {
            3_200_000.
        } else {
            1_300_000.
        };
        let base = scale_factor.min((pixel_budget / (w * h)).sqrt());
        let factor = base * self.render_scale();
        [
            (w * factor).round().max(2.) as u32,
            (h * factor).round().max(2.) as u32,
        ]
    }

    /// The finish and the lens, which the renderer reads anew on every frame.
    pub fn apply_look(self, renderer: &mut crate::render::Renderer) {
        renderer.raw = self.raw_picture;
        renderer.anamorphic = self.anamorphic;
    }

    /// Apply renderer-side reflection and shadow quality levels.
    pub fn apply_to_renderer(self, renderer: &mut crate::render::Renderer) {
        let (reflections, shadows) = self.quality_args();
        renderer.set_quality(reflections, shadows);
    }
}

#[derive(Serialize, Deserialize)]
struct PrefsFile {
    schema: u32,
    #[serde(default)]
    graphics: Graphics,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PrefsStore {
    /// Isolated in-memory settings: never reads or writes user preferences.
    #[default]
    Memory,
    /// Persistent versioned JSON file.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadReport {
    pub graphics: Graphics,
    pub warning: Option<String>,
}

#[cfg(not(any(test, feature = "ui-checks")))]
fn default_prefs_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VOWS_PREFS").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path));
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(home)
                .join("Library/Application Support/After the Vows GPUI/Preferences.json"),
        );
    }
    #[cfg(target_os = "windows")]
    for key in ["APPDATA", "USERPROFILE"] {
        if let Some(base) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            return Some(
                PathBuf::from(base)
                    .join("After the Vows")
                    .join("preferences.json"),
            );
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(config).join("after-the-vows/preferences.json"));
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(home).join(".config/after-the-vows/preferences.json"));
        }
    }
    None
}

impl PrefsStore {
    pub const fn isolated() -> Self {
        Self::Memory
    }

    /// Default store for launching the interactive host.
    /// Test builds and `--features ui-checks` builds never touch real user
    /// preferences unless `VOWS_PREFS` is explicitly provided.
    pub fn default_for_app() -> Self {
        #[cfg(any(test, feature = "ui-checks"))]
        {
            std::env::var_os("VOWS_PREFS")
                .filter(|v| !v.is_empty())
                .map_or(Self::Memory, |p| Self::File(PathBuf::from(p)))
        }
        #[cfg(not(any(test, feature = "ui-checks")))]
        {
            default_prefs_path().map_or(Self::Memory, Self::File)
        }
    }

    #[cfg(any(test, feature = "ui-checks"))]
    pub const fn is_persistent(&self) -> bool {
        matches!(self, Self::File(_))
    }

    pub fn load(&self) -> LoadReport {
        let Self::File(path) = self else {
            return LoadReport {
                graphics: Graphics::default(),
                warning: None,
            };
        };
        load_file(path)
    }

    pub fn save(&self, graphics: Graphics) -> Result<()> {
        let Self::File(path) = self else {
            return Ok(());
        };
        save_file(path, graphics)
    }
}

fn load_file(path: &Path) -> LoadReport {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return LoadReport {
                graphics: Graphics::default(),
                warning: None,
            };
        }
        Err(err) => {
            let msg = format!("Could not read preferences ({err}); using High defaults.");
            eprintln!("{msg}");
            return LoadReport {
                graphics: Graphics::default(),
                warning: Some(msg),
            };
        }
    };
    let parsed: PrefsFile = match serde_json::from_slice(&bytes) {
        Ok(file) => file,
        Err(err) => {
            let msg = format!("Ignored unreadable preferences ({err}); using High defaults.");
            eprintln!("{msg}");
            return LoadReport {
                graphics: Graphics::default(),
                warning: Some(msg),
            };
        }
    };
    if parsed.schema != SCHEMA_VERSION {
        let msg = format!(
            "Ignored preferences schema v{} (expected v{SCHEMA_VERSION}); using High defaults.",
            parsed.schema
        );
        eprintln!("{msg}");
        return LoadReport {
            graphics: Graphics::default(),
            warning: Some(msg),
        };
    }
    LoadReport {
        graphics: parsed.graphics.sanitized(),
        warning: None,
    }
}

fn save_file(path: &Path, graphics: Graphics) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut maker = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        maker.mode(0o700);
    }
    maker
        .recursive(true)
        .create(parent)
        .with_context(|| format!("creating {}", parent.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("creating temporary preferences in {}", parent.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tmp
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600));
    }
    let payload = PrefsFile {
        schema: SCHEMA_VERSION,
        graphics: graphics.sanitized(),
    };
    serde_json::to_writer_pretty(tmp.as_file_mut(), &payload)?;
    writeln!(tmp.as_file_mut())?;
    tmp.as_file_mut().flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)
        .map_err(|e| e.error)
        .with_context(|| format!("saving {}", path.display()))?;
    Ok(())
}

const FRAME_WINDOW: usize = 60;
const DRAW_WINDOW: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameSample {
    pub avg_ms: f32,
    pub p95_ms: f32,
    pub fps: f32,
    pub draw_ms: f32,
    pub samples: usize,
    pub active: bool,
}

/// Rolling frame-cadence and draw-submission meter.
/// Ignores paused/idle gaps so wall-clock frame times reflect actual active play.
#[derive(Clone, Debug)]
pub struct FrameMeter {
    intervals: [f32; FRAME_WINDOW],
    interval_len: usize,
    interval_cursor: usize,
    draws: [f32; DRAW_WINDOW],
    draw_len: usize,
    draw_cursor: usize,
    last_at: Option<Instant>,
    last_continuous: bool,
}

impl Default for FrameMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameMeter {
    pub const fn new() -> Self {
        Self {
            intervals: [0.; FRAME_WINDOW],
            interval_len: 0,
            interval_cursor: 0,
            draws: [0.; DRAW_WINDOW],
            draw_len: 0,
            draw_cursor: 0,
            last_at: None,
            last_continuous: false,
        }
    }

    pub fn note_discontinuity(&mut self) {
        self.last_continuous = false;
    }

    /// Clear previous interval samples after a quality change so the readout
    /// immediately reflects the newly active profile.
    pub fn reset_cadence(&mut self) {
        self.interval_len = 0;
        self.interval_cursor = 0;
        self.draw_len = 0;
        self.draw_cursor = 0;
        self.last_continuous = false;
    }

    pub fn record(&mut self, now: Instant, draw_ms: f32, continuous: bool) {
        if draw_ms.is_finite() && draw_ms >= 0. {
            self.draws[self.draw_cursor] = draw_ms;
            self.draw_cursor = (self.draw_cursor + 1) % DRAW_WINDOW;
            self.draw_len = (self.draw_len + 1).min(DRAW_WINDOW);
        }
        if self.last_continuous
            && let Some(prev) = self.last_at
        {
            let dt_ms = now.saturating_duration_since(prev).as_secs_f64() * 1000.0;
            if (0.5..=500.0).contains(&dt_ms) {
                self.intervals[self.interval_cursor] = dt_ms as f32;
                self.interval_cursor = (self.interval_cursor + 1) % FRAME_WINDOW;
                self.interval_len = (self.interval_len + 1).min(FRAME_WINDOW);
            }
        }
        self.last_at = Some(now);
        self.last_continuous = continuous;
    }

    pub fn snapshot(&self) -> FrameSample {
        let draw_ms = if self.draw_len > 0 {
            self.draws[..self.draw_len].iter().sum::<f32>() / self.draw_len as f32
        } else {
            0.
        };
        if self.interval_len == 0 {
            return FrameSample {
                avg_ms: 0.,
                p95_ms: 0.,
                fps: 0.,
                draw_ms,
                samples: 0,
                active: self.last_continuous,
            };
        }
        let mut sorted = [0.0f32; FRAME_WINDOW];
        sorted[..self.interval_len].copy_from_slice(&self.intervals[..self.interval_len]);
        sorted[..self.interval_len].sort_by(f32::total_cmp);
        let sum: f32 = sorted[..self.interval_len].iter().sum();
        let avg_ms = sum / self.interval_len as f32;
        let p95_idx = ((self.interval_len * 95) / 100).min(self.interval_len - 1);
        let p95_ms = sorted[p95_idx];
        let fps = if avg_ms > 0. { 1000. / avg_ms } else { 0. };
        FrameSample {
            avg_ms,
            p95_ms,
            fps,
            draw_ms,
            samples: self.interval_len,
            active: self.last_continuous,
        }
    }
}

/// Adaptive frame-time governor (inspired by Terminus's `src/quality.ts`).
///
/// Tuned against Apple M1 Pro (`VOWS_ADAPTIVE_FPS=30`, `33.33 ms`) and Apple
/// M4 Max (`VOWS_ADAPTIVE_FPS=60`, `16.67 ms`) workloads:
/// - Keeps a calm dead-zone around the frame budget (`0.88×..1.08×` avg,
///   `0.98×..1.20×` p95) so steady Hotel High (`~33 ms` on M1 Pro) and Retina
///   Ultra (`~15.8 ms` on M4 Max) never churn.
/// - Rescues moderate spikes (e.g. `attention` at `~40 ms`) in one calm step
///   (`850 ms` hysteresis) and severe stutters (e.g. `bench-edits` moving
///   creations at `~56 ms`, `>= 1.50×` budget) with a fast 2-tier drop
///   (`425 ms`) to skip guaranteed-failing intermediate resizes.
/// - Exits `Ultra` cleanly (`100% Ultra -> 90% Ultra -> 100% High`) so
///   dropping `is_ultra()` never creates a pixel-budget + scale cliff.
/// - Detects upward probe bounces (`< 8 s` after step-up) and applies
///   exponential backoff (`4 s -> 60 s`) so boundary scenes stay rock-solid.
#[derive(Clone, Debug)]
pub struct FrameGovernor {
    target_ms: f32,
    ceiling: Graphics,
    level: u8,
    over_budget_ms: f32,
    under_budget_ms: f32,
    backoff_s: f32,
    since_step_up_s: f32,
    stable_s: f32,
    pending_probe: bool,
}

impl FrameGovernor {
    pub const MAX_LEVEL: u8 = 5;
    const MIN_BACKOFF_S: f32 = 4.0;
    const MAX_BACKOFF_S: f32 = 60.0;
    const MAX_STEP_S: f32 = 0.5;
    const STEP_DOWN_MS: f32 = 850.0;
    const AVG_HIGH_WATER: f32 = 1.08;
    const P95_HIGH_WATER: f32 = 1.20;
    const SEVERE_AVG_FACTOR: f32 = 1.50;
    const AVG_LOW_WATER: f32 = 0.88;
    const P95_LOW_WATER: f32 = 0.98;
    const PROBE_BOUNCE_WINDOW_S: f32 = 8.0;
    const STABLE_RESET_S: f32 = 12.0;

    pub const fn new(ceiling: Graphics, target_ms: f32) -> Self {
        Self {
            target_ms,
            ceiling: ceiling.sanitized(),
            level: 0,
            over_budget_ms: 0.,
            under_budget_ms: 0.,
            backoff_s: Self::MIN_BACKOFF_S,
            since_step_up_s: Self::MAX_BACKOFF_S,
            stable_s: 0.,
            pending_probe: false,
        }
    }

    #[cfg(test)]
    pub const fn level(&self) -> u8 {
        self.level
    }

    #[cfg(test)]
    pub const fn backoff_s(&self) -> f32 {
        self.backoff_s
    }

    pub fn set_ceiling(&mut self, ceiling: Graphics) {
        self.ceiling = ceiling.sanitized();
        self.level = 0;
        self.over_budget_ms = 0.;
        self.under_budget_ms = 0.;
        self.backoff_s = Self::MIN_BACKOFF_S;
        self.since_step_up_s = Self::MAX_BACKOFF_S;
        self.stable_s = 0.;
        self.pending_probe = false;
    }

    fn effective_at(&self, level: u8) -> Graphics {
        let mut g = self.ceiling;
        if self.ceiling.is_ultra() {
            // Ultra runs full-res room air and 1:1 reflections. Shave 10% scale
            // inside Ultra first (resize only), then step cleanly to High at
            // ceiling scale before reducing scale/reflections/shadows further.
            let cap_high = |q: Quality| match q {
                Quality::Ultra => Quality::High,
                other => other,
            };
            match level {
                0 => {}
                1 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(10));
                }
                2 => {
                    g.reflections = cap_high(g.reflections);
                    g.shadows = cap_high(g.shadows);
                }
                3 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(20));
                    g.reflections = cap_high(g.reflections).step(-1);
                    g.shadows = cap_high(g.shadows);
                }
                4 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(30));
                    g.reflections = cap_high(g.reflections).step(-1);
                    g.shadows = cap_high(g.shadows).step(-1);
                }
                _ => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(40));
                    g.reflections = Quality::Low;
                    g.shadows = Quality::Low;
                }
            }
        } else {
            match level {
                0 => {}
                1 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(10));
                }
                2 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(20));
                    g.reflections = g.reflections.step(-1);
                }
                3 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(30));
                    g.reflections = g.reflections.step(-1);
                    g.shadows = g.shadows.step(-1);
                }
                4 => {
                    g.set_render_scale_percent(g.render_scale_percent.saturating_sub(40));
                    g.reflections = Quality::Low;
                    g.shadows = Quality::Low;
                }
                _ => {
                    g.set_render_scale_percent(MIN_RENDER_SCALE_PERCENT);
                    g.reflections = Quality::Low;
                    g.shadows = Quality::Low;
                }
            }
        }
        g.sanitized()
    }

    fn next_distinct_down(&self, steps: u8) -> Option<u8> {
        let mut cur = self.level;
        let mut cur_gfx = self.effective_at(cur);
        let mut moved = 0;
        while cur < Self::MAX_LEVEL && moved < steps {
            let mut cand = cur + 1;
            while cand <= Self::MAX_LEVEL && self.effective_at(cand) == cur_gfx {
                cand += 1;
            }
            if cand > Self::MAX_LEVEL {
                break;
            }
            cur = cand;
            cur_gfx = self.effective_at(cur);
            moved += 1;
        }
        (cur != self.level).then_some(cur)
    }

    fn next_distinct_up(&self) -> Option<u8> {
        if self.level == 0 {
            return None;
        }
        let cur_gfx = self.effective_at(self.level);
        let mut cand = self.level - 1;
        loop {
            if self.effective_at(cand) != cur_gfx {
                return Some(cand);
            }
            if cand == 0 {
                return None;
            }
            cand -= 1;
        }
    }

    /// Effective graphics profile at the current governor level, never rising
    /// above the user's selected ceiling or dropping below the safe floor.
    pub fn effective(&self) -> Graphics {
        self.effective_at(self.level)
    }

    /// Feed a rolling `FrameSample` and elapsed wall-clock step in seconds.
    /// Returns `Some(new_graphics)` whenever the effective tier changes.
    pub fn update(&mut self, sample: FrameSample, dt_s: f32) -> Option<Graphics> {
        if !sample.active || sample.samples < 12 || !dt_s.is_finite() || dt_s <= 0. {
            return None;
        }
        // Clamp wall-clock step so pause/unfocus gaps never trigger an instant
        // tier change from stale pre-pause cadence samples.
        let dt_s = dt_s.min(Self::MAX_STEP_S);
        let dt_ms = dt_s * 1000.0;
        self.since_step_up_s = (self.since_step_up_s + dt_s).min(Self::MAX_BACKOFF_S * 2.0);

        let avg_high = self.target_ms * Self::AVG_HIGH_WATER;
        let p95_high = self.target_ms * Self::P95_HIGH_WATER;
        let avg_low = self.target_ms * Self::AVG_LOW_WATER;
        let p95_low = self.target_ms * Self::P95_LOW_WATER;
        let severe = sample.avg_ms >= self.target_ms * Self::SEVERE_AVG_FACTOR;

        if sample.avg_ms > avg_high || sample.p95_ms > p95_high {
            let rate = if severe { 2.0 } else { 1.0 };
            self.over_budget_ms += dt_ms * rate;
            self.under_budget_ms = 0.;
            self.stable_s = 0.;
            if self.over_budget_ms >= Self::STEP_DOWN_MS {
                let steps = if severe { 2 } else { 1 };
                if let Some(next_level) = self.next_distinct_down(steps) {
                    self.level = next_level;
                    self.over_budget_ms = 0.;
                    let bounced =
                        self.pending_probe && self.since_step_up_s < Self::PROBE_BOUNCE_WINDOW_S;
                    let mult = if bounced { 2.5 } else { 1.5 };
                    self.backoff_s = (self.backoff_s * mult).min(Self::MAX_BACKOFF_S);
                    self.pending_probe = false;
                    self.since_step_up_s = Self::MAX_BACKOFF_S;
                    return Some(self.effective());
                }
                self.over_budget_ms = Self::STEP_DOWN_MS;
            }
        } else {
            if self.pending_probe && self.since_step_up_s >= Self::PROBE_BOUNCE_WINDOW_S {
                // Previous upward probe held cleanly past the bounce window.
                self.pending_probe = false;
                self.backoff_s = (self.backoff_s * 0.75).max(Self::MIN_BACKOFF_S);
            }
            if sample.avg_ms < avg_low && sample.p95_ms < p95_low {
                self.over_budget_ms = 0.;
                self.stable_s += dt_s;
                if self.level > 0 {
                    self.under_budget_ms += dt_ms;
                    if self.under_budget_ms >= self.backoff_s * 1000.0
                        && let Some(prev_level) = self.next_distinct_up()
                    {
                        if self.pending_probe {
                            // Sustained headroom across a full backoff window
                            // confirms the prior probe succeeded.
                            self.backoff_s = (self.backoff_s * 0.75).max(Self::MIN_BACKOFF_S);
                        }
                        self.level = prev_level;
                        self.under_budget_ms = 0.;
                        self.stable_s = 0.;
                        self.pending_probe = true;
                        self.since_step_up_s = 0.;
                        return Some(self.effective());
                    }
                } else if self.stable_s >= Self::STABLE_RESET_S {
                    self.backoff_s = Self::MIN_BACKOFF_S;
                    self.stable_s = Self::STABLE_RESET_S;
                }
            } else {
                // In-band dead-zone: decay accumulators gently so minor jitter
                // neither drifts downward nor prematurely probes upward.
                self.over_budget_ms = (self.over_budget_ms - dt_ms * 0.5).max(0.);
                self.under_budget_ms = (self.under_budget_ms - dt_ms * 0.5).max(0.);
                self.stable_s += dt_s;
                if self.level == 0 && self.stable_s >= Self::STABLE_RESET_S {
                    self.backoff_s = Self::MIN_BACKOFF_S;
                    self.stable_s = Self::STABLE_RESET_S;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn defaults_match_current_full_quality_and_presets_round_trip() {
        let default = Graphics::default();
        assert_eq!(default, Preset::High.graphics());
        assert_eq!(default.render_scale_percent, 100);
        assert_eq!(default.quality_args(), (2, 2));
        assert!(!default.show_frame_time);
        assert_eq!(default.preset(), Some(Preset::High));
        assert_eq!(default.profile_label(), "High");

        let perf = Preset::Performance.graphics();
        assert_eq!(perf.render_scale_percent, 60);
        assert_eq!(perf.quality_args(), (0, 0));
        assert_eq!(perf.preset(), Some(Preset::Performance));

        let balanced = Preset::Balanced.graphics();
        assert_eq!(balanced.render_scale_percent, 75);
        assert_eq!(balanced.quality_args(), (1, 1));
        assert_eq!(balanced.preset(), Some(Preset::Balanced));

        // Toggling frame-time overlay does not turn a named preset into Custom.
        let mut with_hud = balanced;
        with_hud.show_frame_time = true;
        with_hud.steady_camera = true;
        with_hud.raw_picture = true;
        with_hud.anamorphic = true;
        assert_eq!(with_hud.preset(), Some(Preset::Balanced));
        with_hud.apply_preset(Preset::Performance);
        assert_eq!(with_hud.preset(), Some(Preset::Performance));
        assert!(with_hud.show_frame_time && with_hud.steady_camera);
        assert!(with_hud.raw_picture && with_hud.anamorphic);

        // Tweaking a quality knob switches profile label to Custom.
        with_hud.shadows = Quality::High;
        assert_eq!(with_hud.preset(), None);
        assert_eq!(with_hud.profile_label(), "Custom");

        assert_eq!(Preset::parse("Performance"), Some(Preset::Performance));
        assert_eq!(Preset::parse("med"), Some(Preset::Balanced));
        assert_eq!(Preset::parse("HIGH"), Some(Preset::High));
        assert_eq!(Preset::parse("ultra"), Some(Preset::Ultra));
        assert_eq!(Preset::parse("extreme"), None);

        let ultra = Preset::Ultra.graphics();
        assert_eq!(ultra.render_scale_percent, 100);
        assert_eq!(ultra.quality_args(), (3, 3));
        assert!(ultra.is_ultra());
        assert_eq!(ultra.preset(), Some(Preset::Ultra));
        assert_eq!(ultra.profile_label(), "Ultra");
        assert_eq!(
            ultra.scaled_dimensions(1440., 900., 2.0, true),
            [2191, 1369]
        );
        assert_eq!(
            ultra.scaled_dimensions(1920., 1080., 2.0, true),
            [2309, 1299]
        );
    }

    #[test]
    fn test_and_ui_checks_default_store_ignores_user_prefs() {
        if std::env::var_os("VOWS_PREFS").is_none_or(|v| v.is_empty()) {
            assert_eq!(PrefsStore::default_for_app(), PrefsStore::Memory);
            assert!(!PrefsStore::default_for_app().is_persistent());
        }
    }

    #[test]
    fn render_scale_preserves_aspect_ratio_and_matches_legacy_full_budget() {
        // Legacy dimensions() at 100% on 1280x800 Retina (2x) native and portable.
        let high = Graphics::default();
        assert_eq!(high.scaled_dimensions(1280., 800., 2.0, true), [2263, 1414]);
        assert_eq!(high.scaled_dimensions(1280., 800., 2.0, false), [1442, 901]);
        assert_eq!(high.scaled_size([1280, 800]), [1280, 800]);

        for native in [true, false] {
            for &pct in &RENDER_SCALE_STOPS {
                let mut g = Graphics::default();
                g.set_render_scale_percent(pct);
                let [w, h] = g.scaled_dimensions(1280., 800., 2.0, native);
                assert!(w >= 2 && h >= 2);
                let ratio = w as f32 / h as f32;
                assert!(
                    (ratio - 1.6).abs() < 0.01,
                    "aspect stretched at {pct}% (native={native}): {w}x{h} ratio={ratio}"
                );
            }
        }

        let perf = Preset::Performance.graphics();
        assert_eq!(perf.scaled_size([1280, 800]), [768, 480]);
        let balanced = Preset::Balanced.graphics();
        assert_eq!(balanced.scaled_size([1280, 800]), [960, 600]);
    }

    #[test]
    fn stepping_render_scale_clamps_and_snaps_to_grid() {
        let mut g = Graphics::default();
        g.step_render_scale(1);
        assert_eq!(g.render_scale_percent, 100);
        g.step_render_scale(-1);
        assert_eq!(g.render_scale_percent, 95);
        g.step_render_scale(-20);
        assert_eq!(g.render_scale_percent, 50);

        // Non-grid manual value snaps cleanly to nearest step in direction of travel.
        g.set_render_scale_percent(72);
        g.step_render_scale(1);
        assert_eq!(g.render_scale_percent, 75);
        g.set_render_scale_percent(72);
        g.step_render_scale(-1);
        assert_eq!(g.render_scale_percent, 70);
    }

    #[test]
    fn isolated_prefs_persistence_handles_round_trip_corrupt_and_schema_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs/preferences.json");
        let store = PrefsStore::File(path.clone());

        // Missing file loads cleanly as High default without creating a file.
        let initial = store.load();
        assert_eq!(initial.graphics, Graphics::default());
        assert!(initial.warning.is_none());
        assert!(!path.exists());

        // Save and reload custom settings atomically.
        let custom = Graphics {
            render_scale_percent: 70,
            reflections: Quality::Low,
            shadows: Quality::Medium,
            show_frame_time: true,
            steady_camera: true,
            raw_picture: true,
            anamorphic: true,
        };
        store.save(custom).unwrap();
        assert!(path.is_file());
        let loaded = store.load();
        assert_eq!(loaded.graphics, custom);
        assert!(loaded.warning.is_none());

        // Corrupt JSON falls back safely to High defaults.
        fs::write(&path, b"{not valid json").unwrap();
        let corrupt = store.load();
        assert_eq!(corrupt.graphics, Graphics::default());
        assert!(corrupt.warning.is_some());

        // Unknown schema version falls back safely to High defaults.
        fs::write(
            &path,
            br#"{"schema":99,"graphics":{"render_scale_percent":50,"reflections":"low","shadows":"low"}}"#,
        )
        .unwrap();
        let future = store.load();
        assert_eq!(future.graphics, Graphics::default());
        assert!(future.warning.is_some());

        // Out-of-range scale and missing fields in v1 are sanitized to safe bounds/defaults.
        fs::write(
            &path,
            br#"{"schema":1,"graphics":{"render_scale_percent":12,"unknown_future_flag":true}}"#,
        )
        .unwrap();
        let partial = store.load();
        assert!(partial.warning.is_none());
        assert_eq!(
            partial.graphics.render_scale_percent,
            MIN_RENDER_SCALE_PERCENT
        );
        assert_eq!(partial.graphics.reflections, Quality::High);
        assert_eq!(partial.graphics.shadows, Quality::High);
        assert!(!partial.graphics.show_frame_time);

        // In-memory store never writes or reads disk.
        let mem = PrefsStore::isolated();
        assert!(!mem.is_persistent());
        mem.save(custom).unwrap();
        assert_eq!(mem.load().graphics, Graphics::default());
    }

    #[test]
    fn frame_meter_tracks_active_cadence_and_ignores_pause_gaps() {
        let mut meter = FrameMeter::new();
        let mut now = Instant::now();
        meter.record(now, 4.0, true);
        for i in 0..20 {
            let dt = if i == 19 { 32 } else { 16 };
            now += Duration::from_millis(dt);
            meter.record(now, 5.0, true);
        }
        let s = meter.snapshot();
        assert_eq!(s.samples, 20);
        assert!(s.active);
        assert!((s.avg_ms - 16.8).abs() < 0.2, "avg={}", s.avg_ms);
        assert!((s.p95_ms - 32.0).abs() < 0.2, "p95={}", s.p95_ms);
        assert!((s.fps - (1000.0 / s.avg_ms)).abs() < 0.5);
        assert!((s.draw_ms - 5.0).abs() < 0.1);

        // Pausing for 4 seconds must not record a 4000 ms frame when play resumes.
        meter.note_discontinuity();
        now += Duration::from_secs(4);
        meter.record(now, 4.5, true);
        assert_eq!(meter.snapshot().samples, 20);

        meter.reset_cadence();
        assert_eq!(meter.snapshot().samples, 0);
    }

    fn sample_ms(avg_ms: f32, p95_ms: f32) -> FrameSample {
        FrameSample {
            avg_ms,
            p95_ms,
            fps: if avg_ms > 0. { 1000.0 / avg_ms } else { 0. },
            draw_ms: (avg_ms - 1.5).max(0.5),
            samples: 30,
            active: true,
        }
    }

    fn advance_gov(
        gov: &mut FrameGovernor,
        sample: FrameSample,
        total_s: f32,
        step_s: f32,
    ) -> Vec<Graphics> {
        let mut changes = Vec::new();
        let mut elapsed = 0.0;
        while elapsed + 1e-5 < total_s {
            let dt = step_s.min(total_s - elapsed);
            if let Some(gfx) = gov.update(sample, dt) {
                changes.push(gfx);
            }
            elapsed += dt;
        }
        changes
    }

    #[test]
    fn frame_governor_rescues_stutter_and_recovers_with_backoff() {
        let mut gov = FrameGovernor::new(Preset::High.graphics(), 33.33);
        assert_eq!(gov.level(), 0);
        assert_eq!(gov.effective(), Preset::High.graphics());

        // Moderate breach (~1.20x budget, like M1 Pro `attention` at ~40 ms).
        let spike = sample_ms(40.1, 45.6);
        // Short blip (<850ms) does not drop quality prematurely.
        assert!(gov.update(spike, 0.5).is_none());
        assert_eq!(gov.level(), 0);

        // Sustained spike (>850ms) triggers calm single-step rescue.
        let rescued = gov.update(spike, 0.4).expect("should step down");
        assert_eq!(gov.level(), 1);
        assert_eq!(rescued.render_scale_percent, 90);
        assert_eq!(rescued.reflections, Quality::High);

        // Continued heavy load steps down reflections and scale further, clamping safely.
        let _ = advance_gov(&mut gov, spike, 10.0, 0.25);
        assert_eq!(gov.level(), FrameGovernor::MAX_LEVEL);
        let floor = gov.effective();
        assert_eq!(floor.render_scale_percent, MIN_RENDER_SCALE_PERCENT);
        assert_eq!(floor.reflections, Quality::Low);
        assert_eq!(floor.shadows, Quality::Low);

        // Headroom returning does not bounce immediately; waits for backoff window.
        let smooth = sample_ms(21.0, 23.0);
        assert!(advance_gov(&mut gov, smooth, 3.0, 0.25).is_empty());
        assert_eq!(gov.level(), FrameGovernor::MAX_LEVEL);

        // Sustained headroom steps back up smoothly and never exceeds ceiling.
        let recovered = advance_gov(&mut gov, smooth, 120.0, 0.25);
        assert_eq!(recovered.len(), usize::from(FrameGovernor::MAX_LEVEL));
        assert_eq!(gov.level(), 0);
        assert_eq!(gov.effective(), Preset::High.graphics());
    }

    #[test]
    fn frame_governor_fast_rescues_bench_edits_spikes_and_recovers_smoothly() {
        // Apple M1 Pro `VOWS_ADAPTIVE_FPS=30` (33.33 ms budget) on High ceiling.
        let mut gov = FrameGovernor::new(Preset::High.graphics(), 33.33);

        // Normal M1 Pro workloads (Hotel ~33.2 ms, Descent 31.2/38.2 ms, Lanterns
        // 33.1/39.5 ms) sit inside the calm dead-zone and never drop quality.
        for steady in [
            sample_ms(33.2, 34.5),
            sample_ms(31.2, 38.2),
            sample_ms(33.1, 39.5),
        ] {
            assert!(advance_gov(&mut gov, steady, 20.0, 0.1).is_empty());
            assert_eq!(gov.level(), 0);
        }

        // Three moving creations (`bench-edits` ~56 ms avg / ~57 ms p95 = 1.68x).
        let movers = sample_ms(56.0, 57.0);
        // Brief 200 ms crossing hitch does not trip rescue prematurely.
        assert!(advance_gov(&mut gov, movers, 0.20, 0.05).is_empty());
        assert_eq!(gov.level(), 0);

        // By 450 ms of sustained severe overload, fast 2-tier rescue fires
        // directly to Level 2 (80%, Medium reflections, High shadows), skipping
        // the guaranteed-failing 90% resize.
        let rescue = advance_gov(&mut gov, movers, 0.25, 0.05);
        assert_eq!(rescue.len(), 1);
        assert_eq!(gov.level(), 2);
        assert_eq!(rescue[0].render_scale_percent, 80);
        assert_eq!(rescue[0].reflections, Quality::Medium);
        assert_eq!(rescue[0].shadows, Quality::High);

        // Once creations clear and normal Hotel resumes (~25 ms at L2, ~28.5 ms
        // at L1), the governor smoothly ramps back up all the way to 100% High
        // without stalling at Level 1.
        let l2_hotel = sample_ms(25.0, 27.0);
        let up_to_l1 = advance_gov(&mut gov, l2_hotel, 10.0, 0.1);
        assert_eq!(up_to_l1.len(), 1);
        assert_eq!(gov.level(), 1);
        assert_eq!(up_to_l1[0].render_scale_percent, 90);

        let l1_hotel = sample_ms(28.5, 30.5);
        let up_to_l0 = advance_gov(&mut gov, l1_hotel, 10.0, 0.1);
        assert_eq!(up_to_l0.len(), 1);
        assert_eq!(gov.level(), 0);
        assert_eq!(up_to_l0[0], Preset::High.graphics());

        // Long calm run at Level 0 resets backoff back to minimum.
        assert!(advance_gov(&mut gov, sample_ms(33.2, 34.5), 15.0, 0.25).is_empty());
        assert!((gov.backoff_s() - 4.0).abs() < 1e-3);
    }

    #[test]
    fn frame_governor_resists_boundary_oscillation_with_exponential_backoff() {
        // Boundary trap: Level 0 runs over budget (40.5 ms on 30 fps M1 Pro),
        // while Level 1 runs well under low-water (26.5 ms) so it probes back up.
        for (ceiling, target_ms, over, under) in [
            (
                Preset::High.graphics(),
                33.33,
                sample_ms(40.5, 45.0),
                sample_ms(26.5, 29.0),
            ),
            (
                Preset::Ultra.graphics(),
                16.67,
                sample_ms(20.5, 22.5),
                sample_ms(13.2, 14.5),
            ),
        ] {
            let mut gov = FrameGovernor::new(ceiling, target_ms);
            let mut transitions = 0usize;
            let mut last_transition_s = 0.0f32;
            let mut elapsed = 0.0f32;
            let dt = 0.1f32;
            while elapsed < 120.0 {
                let sample = if gov.level() == 0 { over } else { under };
                if gov.update(sample, dt).is_some() {
                    transitions += 1;
                    last_transition_s = elapsed;
                }
                elapsed += dt;
            }
            // Probe-bounce backoff (6s -> 15s -> 37.5s -> 60s) keeps total
            // switches over 2 full minutes tightly bounded and hits max backoff.
            assert!(
                transitions <= 8,
                "too many boundary oscillations ({transitions}) for target {target_ms} ms"
            );
            assert!(
                gov.backoff_s() >= 59.9,
                "expected backoff saturation, got {}",
                gov.backoff_s()
            );
            assert!(
                120.0 - last_transition_s >= 40.0,
                "expected long quiet stretch at end of 120s, last switch at {last_transition_s:.1}s"
            );
        }
    }

    #[test]
    fn frame_governor_ultra_exits_cleanly_and_m4_max_60fps_holds_steady() {
        // Apple M4 Max `VOWS_ADAPTIVE_FPS=60` (16.67 ms budget) on Ultra.
        let mut gov = FrameGovernor::new(Preset::Ultra.graphics(), 16.67);

        // Full Retina Hotel Ultra (15.81/17.52 ms) and 3 moving creations at
        // 2263x1414 Ultra (17.21/18.36 ms) stay rock-solid at Level 0.
        for steady in [sample_ms(15.81, 17.52), sample_ms(17.21, 18.36)] {
            assert!(advance_gov(&mut gov, steady, 20.0, 0.1).is_empty());
            assert_eq!(gov.level(), 0);
        }

        // Moderate Retina Ultra overload (~21 ms = 1.26x): Level 1 trims render
        // scale to 90% while staying in Ultra (cheap resize, no shadow rebuild).
        let load = sample_ms(21.0, 23.0);
        let l1 = advance_gov(&mut gov, load, 1.0, 0.1);
        assert_eq!(l1.len(), 1);
        assert_eq!(gov.level(), 1);
        assert!(l1[0].is_ultra());
        assert_eq!(l1[0].render_scale_percent, 90);
        assert_eq!(l1[0].quality_args(), (3, 3));

        // Continued overload: Level 2 exits Ultra cleanly to 100% High without
        // dropping scale and pixel budget simultaneously.
        let l2 = advance_gov(&mut gov, load, 1.0, 0.1);
        assert_eq!(l2.len(), 1);
        assert_eq!(gov.level(), 2);
        assert!(!l2[0].is_ultra());
        assert_eq!(l2[0], Preset::High.graphics());

        // Subsequent levels descend smoothly to Performance floor.
        let rest = advance_gov(&mut gov, load, 10.0, 0.1);
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[0].render_scale_percent, 80);
        assert_eq!(rest[0].quality_args(), (1, 2));
        assert_eq!(rest[1].render_scale_percent, 70);
        assert_eq!(rest[1].quality_args(), (1, 1));
        assert_eq!(rest[2], Preset::Performance.graphics());

        // Recovery returns cleanly to 100% Ultra.
        let calm = sample_ms(12.0, 13.5);
        let ups = advance_gov(&mut gov, calm, 120.0, 0.25);
        assert_eq!(ups.len(), 5);
        assert_eq!(gov.level(), 0);
        assert_eq!(gov.effective(), Preset::Ultra.graphics());
    }

    #[test]
    fn frame_governor_clamps_pause_gaps_and_skips_noop_floor_levels() {
        let mut gov = FrameGovernor::new(Preset::High.graphics(), 33.33);
        let spike = sample_ms(44.0, 48.0);
        // Returning from a 25-second pause with stale samples must not jump a
        // tier in a single frame.
        assert!(gov.update(spike, 25.0).is_none());
        assert_eq!(gov.level(), 0);

        // Low ceiling (Performance: 60%, Low, Low) only has one distinct lower
        // tier (50%, Low, Low) and must never emit duplicate no-op changes.
        gov.set_ceiling(Preset::Performance.graphics());
        assert_eq!(gov.level(), 0);
        let drops = advance_gov(&mut gov, sample_ms(56.0, 60.0), 10.0, 0.25);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].render_scale_percent, MIN_RENDER_SCALE_PERCENT);
        assert_eq!(drops[0].quality_args(), (0, 0));

        // Recovery steps cleanly back to 60% Performance in one transition.
        let ups = advance_gov(&mut gov, sample_ms(16.0, 18.0), 30.0, 0.25);
        assert_eq!(ups.len(), 1);
        assert_eq!(ups[0], Preset::Performance.graphics());
        assert_eq!(gov.level(), 0);
    }
}
