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
            },
            Self::Balanced => Graphics {
                render_scale_percent: 75,
                reflections: Quality::Medium,
                shadows: Quality::Medium,
                show_frame_time: false,
                steady_camera: false,
            },
            Self::High => Graphics {
                render_scale_percent: 100,
                reflections: Quality::High,
                shadows: Quality::High,
                show_frame_time: false,
                steady_camera: false,
            },
            Self::Ultra => Graphics {
                render_scale_percent: 100,
                reflections: Quality::Ultra,
                shadows: Quality::Ultra,
                show_frame_time: false,
                steady_camera: false,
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
    /// bit-for-bit; Ultra raises the Retina pixel ceiling for high-headroom
    /// Apple Silicon while lower scales shrink both axes uniformly.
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
            if native { 6_400_000. } else { 2_400_000. }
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
/// Steps down render scale in gentle 5% increments and separates reflection
/// and shadow tier drops onto distinct levels so a slow moment never visibly
/// pops, then probes back up with exponential backoff once headroom returns.
#[derive(Clone, Debug)]
pub struct FrameGovernor {
    target_ms: f32,
    ceiling: Graphics,
    level: u8,
    over_budget_ms: f32,
    under_budget_ms: f32,
    backoff_s: f32,
    smooth_avg_ms: Option<f32>,
    smooth_p95_ms: Option<f32>,
}

impl FrameGovernor {
    pub const MAX_LEVEL: u8 = 10;

    pub const fn new(ceiling: Graphics, target_ms: f32) -> Self {
        Self {
            target_ms,
            ceiling: ceiling.sanitized(),
            level: 0,
            over_budget_ms: 0.,
            under_budget_ms: 0.,
            backoff_s: 3.5,
            smooth_avg_ms: None,
            smooth_p95_ms: None,
        }
    }

    #[cfg(test)]
    pub const fn level(&self) -> u8 {
        self.level
    }

    pub fn set_ceiling(&mut self, ceiling: Graphics) {
        self.ceiling = ceiling.sanitized();
        self.level = 0;
        self.over_budget_ms = 0.;
        self.under_budget_ms = 0.;
        self.backoff_s = 3.5;
        self.smooth_avg_ms = None;
        self.smooth_p95_ms = None;
    }

    fn effective_for(&self, level: u8) -> Graphics {
        let mut g = self.ceiling;
        match level {
            0 => {}
            1 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(5));
            }
            2 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(10));
            }
            3 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(15));
            }
            4 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(15));
                g.reflections = g.reflections.step(-1);
            }
            5 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(20));
                g.reflections = g.reflections.step(-1);
            }
            6 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(25));
                g.reflections = g.reflections.step(-1);
            }
            7 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(25));
                g.reflections = g.reflections.step(-1);
                g.shadows = g.shadows.step(-1);
            }
            8 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(30));
                g.reflections = g.reflections.step(-1);
                g.shadows = g.shadows.step(-1);
            }
            9 => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(35));
                g.reflections = g.reflections.step(-2);
                g.shadows = g.shadows.step(-1);
            }
            _ => {
                g.set_render_scale_percent(g.render_scale_percent.saturating_sub(40));
                g.reflections = Quality::Low;
                g.shadows = Quality::Low;
            }
        }
        g.sanitized()
    }

    fn next_distinct_level(&self, dir: i8) -> Option<u8> {
        let cur = self.effective_for(self.level);
        let mut next = self.level;
        loop {
            if dir > 0 {
                if next >= Self::MAX_LEVEL {
                    return None;
                }
                next += 1;
            } else {
                if next == 0 {
                    return None;
                }
                next -= 1;
            }
            if self.effective_for(next) != cur {
                return Some(next);
            }
        }
    }

    /// Effective graphics profile at the current governor level, never rising
    /// above the user's selected ceiling or dropping below the safe floor.
    pub fn effective(&self) -> Graphics {
        self.effective_for(self.level)
    }

    /// Feed a rolling `FrameSample` and elapsed wall-clock step in seconds.
    /// Returns `Some(new_graphics)` whenever the effective tier changes.
    pub fn update(&mut self, sample: FrameSample, dt_s: f32) -> Option<Graphics> {
        if !sample.active || sample.samples < 12 || !dt_s.is_finite() || dt_s <= 0. {
            return None;
        }
        let dt_ms = dt_s * 1000.0;
        let alpha = (dt_s / (0.45 + dt_s)).clamp(0.05, 0.65);
        let avg = match self.smooth_avg_ms {
            Some(prev) => prev + (sample.avg_ms - prev) * alpha,
            None => sample.avg_ms,
        };
        let p95 = match self.smooth_p95_ms {
            Some(prev) => prev + (sample.p95_ms - prev) * alpha,
            None => sample.p95_ms,
        };
        self.smooth_avg_ms = Some(avg);
        self.smooth_p95_ms = Some(p95);

        let severe = avg > self.target_ms * 1.32 || p95 > self.target_ms * 1.50;
        let over = avg > self.target_ms * 1.06 || p95 > self.target_ms * 1.18;
        let under = avg < self.target_ms * 0.84 && p95 < self.target_ms * 0.92;
        if over {
            self.over_budget_ms += dt_ms;
            self.under_budget_ms = 0.;
            // Hold off on brief slow moments (~1.2 s) so transient spikes never
            // pop, while still rescuing severe overload quickly (~0.75 s).
            let dwell_ms = if severe { 750. } else { 1200. };
            if self.over_budget_ms >= dwell_ms
                && let Some(next) = self.next_distinct_level(1)
            {
                self.level = next;
                self.over_budget_ms = 0.;
                self.smooth_avg_ms = None;
                self.smooth_p95_ms = None;
                self.backoff_s = (self.backoff_s * 1.5).min(24.0);
                return Some(self.effective());
            }
        } else if under {
            self.under_budget_ms += dt_ms;
            self.over_budget_ms = 0.;
            if self.under_budget_ms >= self.backoff_s * 1000.0
                && let Some(next) = self.next_distinct_level(-1)
            {
                self.level = next;
                self.under_budget_ms = 0.;
                self.smooth_avg_ms = None;
                self.smooth_p95_ms = None;
                self.backoff_s = (self.backoff_s * 0.85).max(3.5);
                return Some(self.effective());
            }
        } else {
            self.over_budget_ms = (self.over_budget_ms - dt_ms).max(0.);
            self.under_budget_ms = (self.under_budget_ms - dt_ms * 0.5).max(0.);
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
        assert_eq!(with_hud.preset(), Some(Preset::Balanced));
        with_hud.apply_preset(Preset::Performance);
        assert_eq!(with_hud.preset(), Some(Preset::Performance));
        assert!(with_hud.show_frame_time && with_hud.steady_camera);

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
            ultra.scaled_dimensions(1280., 800., 2.0, true),
            [2560, 1600]
        );
        assert_eq!(
            ultra.scaled_dimensions(1440., 900., 2.0, true),
            [2880, 1800]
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

    #[test]
    fn frame_governor_rescues_stutter_and_recovers_with_backoff() {
        let mut gov = FrameGovernor::new(Preset::High.graphics(), 33.33);
        assert_eq!(gov.level(), 0);
        assert_eq!(gov.effective(), Preset::High.graphics());

        let mild_slow = FrameSample {
            avg_ms: 37.0,
            p95_ms: 42.0,
            fps: 27.0,
            draw_ms: 35.0,
            samples: 30,
            active: true,
        };
        // Brief slow moment (<1200ms) does not visibly pop.
        assert!(gov.update(mild_slow, 0.9).is_none());
        assert_eq!(gov.level(), 0);

        // Sustained mild load trims render scale by a gentle 5% step first.
        let rescued = gov.update(mild_slow, 0.4).expect("should step down");
        assert_eq!(gov.level(), 1);
        assert_eq!(rescued.render_scale_percent, 95);
        assert_eq!(rescued.reflections, Quality::High);
        assert_eq!(rescued.shadows, Quality::High);

        // Early steps never drop render scale and reflections/shadows together.
        let mut prev = rescued;
        let spike = FrameSample {
            avg_ms: 48.0,
            p95_ms: 56.0,
            fps: 20.8,
            draw_ms: 46.0,
            samples: 30,
            active: true,
        };
        for _ in 0..7 {
            let next = gov.update(spike, 0.8).expect("should step down on spike");
            let changed = usize::from(next.render_scale_percent != prev.render_scale_percent)
                + usize::from(next.reflections != prev.reflections)
                + usize::from(next.shadows != prev.shadows);
            assert_eq!(changed, 1, "expected single-axis step: {prev:?} -> {next:?}");
            prev = next;
        }

        // Continued heavy load reaches floor safely.
        for _ in 0..6 {
            let _ = gov.update(spike, 0.8);
        }
        assert_eq!(gov.level(), FrameGovernor::MAX_LEVEL);
        let floor = gov.effective();
        assert!(floor.render_scale_percent >= MIN_RENDER_SCALE_PERCENT);
        assert_eq!(floor.reflections, Quality::Low);
        assert_eq!(floor.shadows, Quality::Low);

        // Headroom returning does not bounce immediately; waits for backoff window.
        let smooth = FrameSample {
            avg_ms: 21.0,
            p95_ms: 23.0,
            fps: 47.6,
            draw_ms: 19.0,
            samples: 30,
            active: true,
        };
        assert!(gov.update(smooth, 2.0).is_none());
        assert_eq!(gov.level(), FrameGovernor::MAX_LEVEL);

        // Sustained headroom steps back up smoothly and never exceeds ceiling.
        for _ in 0..16 {
            let _ = gov.update(smooth, 25.0);
        }
        assert_eq!(gov.level(), 0);
        assert_eq!(gov.effective(), Preset::High.graphics());

        // Performance ceiling skips no-op reflection/shadow levels cleanly.
        let mut perf_gov = FrameGovernor::new(Preset::Performance.graphics(), 33.33);
        let s1 = perf_gov.update(spike, 0.8).expect("60 -> 55");
        assert_eq!(s1.render_scale_percent, 55);
        let s2 = perf_gov.update(spike, 0.8).expect("55 -> 50");
        assert_eq!(s2.render_scale_percent, 50);
        assert!(perf_gov.update(spike, 0.8).is_none());
    }
}
