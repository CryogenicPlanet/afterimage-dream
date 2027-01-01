//! Deterministic cameras for unwindowed, offline regression checks.
use crate::{
    data::{Gesture, Resources, bearing},
    game::Game,
    render::Renderer,
    stage::Camera,
};
use anyhow::{Result, ensure};
use glam::{Vec2, vec2};
use std::{fs, path::Path, time::Instant};

pub const SEED: u32 = 1737324;
fn advance(g: &mut Game, seconds: f32) {
    for _ in 0..(60. * seconds).round() as usize {
        g.tick();
    }
}
fn shot(g: &Game, r: &mut Renderer, dir: &Path, name: &str) -> Result<()> {
    let path = dir.join(format!("{name}.png"));
    let frame = still(r, g)?;
    let (min, max) = frame
        .pixels()
        .fold((255, 0), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    ensure!(max - min >= 20, "Blank frame at {}", path.display());
    frame.save(&path)?;
    println!("{}   t={:.2} s   {}", path.display(), g.time(), g.status());
    Ok(())
}
/// Let the temporal history settle on a fixed instant before saving it.
fn still(r: &mut Renderer, g: &Game) -> Result<image::RgbaImage> {
    for _ in 1..Renderer::SETTLE {
        r.offscreen(g.view())?;
    }
    r.readback(g.view(), false)
}
fn camera(p: Vec2, focus: Vec2, pitch: f32) -> Camera {
    Camera {
        p,
        yaw: bearing(p - focus),
        pitch,
        ..Default::default()
    }
}

pub fn capture(res: &Resources, seed: u32, dir: &Path, size: [u32; 2]) -> Result<()> {
    fs::create_dir_all(dir)?;
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut r = Renderer::new(res, &instance, None, size[0], size[1])?;
    let mut g = Game::new(seed)?;
    g.start();
    shot(&g, &mut r, dir, "arrival")?;
    let bride = g.people[0].pos;
    g.camera = camera(bride + vec2(0., 1.19), bride, -0.177);
    shot(&g, &mut r, dir, "mira")?;
    g.people[0].speaking = 1.7;
    advance(&mut g, 0.55);
    shot(&g, &mut r, dir, "speaking")?;
    g.camera = camera(bride + vec2(2.74, 0.27), bride, -0.24);
    shot(&g, &mut r, dir, "side")?;
    g.camera = Camera::default();
    g.rule("stage('dance')", 0)?;
    advance(&mut g, 9.);
    ensure!(
        g.people[0].gesture == Gesture::Duet,
        "{}",
        g.director.summary()
    );
    shot(&g, &mut r, dir, "dance")?;
    g.camera = camera(vec2(0., 2.58), Vec2::ZERO, -0.245);
    for (name, t) in [("duet", 0.64), ("turn", 1.34), ("hold", 2.10)] {
        advance(&mut g, t);
        shot(&g, &mut r, dir, name)?;
    }
    g.camera = Camera::default();
    g.rule("stage('toast')", 0)?;
    advance(&mut g, 12.);
    g.camera = camera(vec2(0., -2.72), vec2(0., -5.), -0.22);
    shot(&g, &mut r, dir, "toast")?;
    g.camera = Camera::default();
    g.rule("stage('portrait')", 0)?;
    advance(&mut g, 11.);
    g.camera = camera(vec2(1.1, 4.95), Vec2::ZERO, -0.115);
    shot(&g, &mut r, dir, "group")?;
    g.rule("w.dark=true", 0)?;
    advance(&mut g, 0.75);
    shot(&g, &mut r, dir, "power")?;
    drop(g);
    let mut g = Game::new(seed)?;
    g.start();
    g.rule("w.snow=1", 0).ok();
    advance(&mut g, 0.6);
    for (name, p, look, pitch) in [
        ("garden", vec2(0., -8.72), vec2(-1.8, -14.), 0.03),
        ("garage", vec2(0.12, 9.62), vec2(4.57, 13.5), -0.114),
        ("kitchen", vec2(-13., 0.), vec2(-21.3, 1.5), -0.15),
        ("suites", vec2(15., -1.75), vec2(23.54, -1.75), -0.12),
        ("table", vec2(3.53, -2.81), vec2(6.55, -4.85), -0.225),
        ("partition", vec2(0., 5.65), vec2(0., 9.), -0.105),
    ] {
        g.camera = camera(p, look, pitch);
        shot(&g, &mut r, dir, name)?;
    }
    if let Some(&q) = g.hotel.fountains.first() {
        g.camera = camera(q + vec2(-1.78, 2.56), q, -0.188);
        shot(&g, &mut r, dir, "fountain")?;
        g.rule("w.gravity=0.2", 0)?;
        advance(&mut g, 0.5);
        shot(&g, &mut r, dir, "fountain-low")?;
        g.rule("w.gravity=1", 0)?;
    }
    g.camera = camera(vec2(0., 5.65), vec2(0., 9.), -0.105);
    g.rule("carve()", 0)?;
    shot(&g, &mut r, dir, "passage")?;
    g.camera = Camera::default();
    g.rule("fallCandle()", 0)?;
    advance(&mut g, 4.5);
    if let Some(fire) = g.world.fire.origin {
        let p = vec2(fire.x, fire.z);
        g.camera = camera(p + vec2(0., 3.25), p, -0.32);
    }
    shot(&g, &mut r, dir, "wick")?;
    g.rule("extinguish(); restoreCandles()", 0)?;
    g.camera = Camera::default();
    g.quick_effect("Summon a dragon").unwrap()?;
    g.camera.pitch = 0.18;
    advance(&mut g, 1.2);
    shot(&g, &mut r, dir, "dragon")?;
    drop(g);
    memory(&mut r, seed, dir)?;
    #[cfg(feature = "ui-checks")]
    if size == [1280, 800] {
        check_window_contrast(&mut r)?;
    }
    Ok(())
}

// Check the actual material and filtered skyline together. Sampling the
// encoded atlas as colour washes out the shaded pane in Ada's archive.
#[cfg(feature = "ui-checks")]
fn check_window_contrast(r: &mut Renderer) -> Result<()> {
    let g = Still::new(
        Some("-0.914,1.63,2.687"),
        Some("-1.745,1.587,2.131"),
        Some("3.73"),
        None,
        Some("Mira/Ada"),
        None,
        None,
    )?
    .mastery(Some("2"))?
    .simulate(1737325, false)?;
    let frame = still(r, &g)?;
    // Average green over two panes to tolerate snow, dithering and MSAA.
    let pane = |left: u32| {
        let mut sum = 0u32;
        for y in 385..413 {
            for x in left..left + 20 {
                sum += u32::from(frame.get_pixel(x, y)[1]);
            }
        }
        sum / (20 * 28)
    };
    let (shaded, lit) = (pane(385), pane(452));
    ensure!(
        shaded + 58 < lit,
        "Lost skyline contrast in Ada's windows (shaded {shaded}, lit {lit})"
    );
    Ok(())
}

// Rehearsals and simulation fixtures have no career or player save. The
// live invitation uses select_planting and the player's chosen sedative.
impl Game {
    pub(super) fn enable_frame(&mut self) {
        self.select_planting();
        self.dives.loadout = crate::mastery::Loadout::staged(1);
    }
}

pub fn memory(r: &mut Renderer, seed: u32, dir: &Path) -> Result<()> {
    let mut g = Game::new(seed)?;
    g.enable_frame();
    g.start();
    let p = g.people[0].pos;
    g.camera = camera(p + vec2(0., 2.3), p, 0.);
    g.enter_dream()?;
    advance(&mut g, 1.);
    shot(&g, r, dir, "platform")?;
    g.camera = camera(vec2(-4.36, 7.2), vec2(4.2, 1.9), 0.04);
    shot(&g, r, dir, "train")?;
    let p = g.people[2].pos;
    g.camera = camera(p + vec2(0., 1.65), p, -0.13);
    shot(&g, r, dir, "ada")?;
    g.enter_dream()?;
    advance(&mut g, 1.);
    shot(&g, r, dir, "archive")?;
    g.camera = camera(vec2(-1.5, 1.2), vec2(0., -1.66), -0.144);
    g.set.lamp = true;
    shot(&g, r, dir, "enlarger")?;
    g.camera = camera(vec2(2.3, 1.1), vec2(3.9, 1.14), -0.2);
    shot(&g, r, dir, "prints")?;
    g.camera = camera(vec2(0., -3.3), vec2(0., -7.), -0.068);
    shot(&g, r, dir, "cascade")?;
    g.camera = camera(vec2(0., 0.09), vec2(0., -1.66), -0.395);
    shot(&g, r, dir, "negative")?;
    g.wake()?;
    g.request_picture(dream_layers::Method::Reflection)?;
    g.camera = camera(vec2(-2., 3.08), vec2(0.99, -1.47), -0.066);
    advance(&mut g, 4.3);
    shot(&g, r, dir, "mirror")?;
    g.camera = camera(vec2(-2.0, 3.0), vec2(-0.44, -1.06), -0.13);
    shot(&g, r, dir, "reflection")?;
    advance(&mut g, 6.);
    let print = g
        .set
        .exposure
        .take()
        .ok_or_else(|| anyhow::anyhow!("No mirror exposure"))?;
    let marks = print.marks;
    print.develop(r)?.save(dir.join("silver-print.png"))?;
    // A closer decorative glass in the same sightline must not steal
    // the reflected sitter from this camera's reserved silvering pass.
    g.camera.p = vec2(-3.77, 7.9);
    g.rule("create('mirror',0.9,0.18)", 0)?;
    crate::photograph::Exposure::take(&g, marks)
        .develop(r)?
        .save(dir.join("second-mirror.png"))?;
    Ok(())
}

pub fn benchmark(
    res: &Resources,
    seed: u32,
    size: [u32; 2],
    still: &Still,
    script: Option<&Path>,
) -> Result<()> {
    let mut r = still.renderer(res, size)?;
    let size = r.size();
    let mut g = still.simulate(seed, script.is_none())?;
    if let Some(path) = script {
        return take::benchmark(path, &mut g, &mut r, seed, still.graphics.profile_label());
    }
    if still.camera.is_none()
        && still.rule.is_none()
        && still.seconds == 0.
        && still.depth == 0
        && still.sleepers.is_empty()
    {
        g.rule("stage('dance')", 0)?;
        advance(&mut g, 9.);
    }
    let yaw = g.excursion.as_ref().map_or(g.camera.yaw, |e| e.camera.yaw);
    let mut samples = Vec::with_capacity(120);
    for frame in 0..132 {
        let t = Instant::now();
        g.tick();
        still.place_camera(&mut g).yaw = yaw + (frame as f32 * 0.04).sin() * 0.32;
        r.offscreen(g.view())?;
        if frame >= 12 {
            samples.push(t.elapsed().as_secs_f64() * 1000.);
        }
    }
    samples.sort_by(f64::total_cmp);
    let p50 = samples[60];
    let p95 = samples[114];
    println!(
        "{} {}×{} · 120 synchronized offscreen frames, gameplay + animation + GPU, no readback · median {:.2} ms, p95 {:.2} ms, p99 {:.2} ms · {}",
        r.description,
        size[0],
        size[1],
        p50,
        p95,
        samples[118],
        still.graphics.profile_label()
    );
    Ok(())
}

/// A noninteractive camera for checking new scenery and directing experiments.
/// The simulation runs from the spawn point, then this camera samples the scene.
pub struct Still<'a> {
    graphics: crate::graphics::Graphics,
    camera: Option<Camera>,
    request: Option<&'a str>,
    before: f32,
    seconds: f32,
    walk: f32,
    pitch: Option<f32>,
    rule: Option<&'a str>,
    depth: usize,
    sleepers: Vec<usize>,
    mastery: u8,
}
pub fn vantage(from: Option<&str>, to: Option<&str>) -> Result<Option<Camera>> {
    use glam::{Vec3, Vec3Swizzles};
    let vector = |value: &str| -> Result<Vec3> {
        let vals = value
            .split(',')
            .map(|s| s.trim().parse::<f32>())
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            vals.len() == 3 && vals.iter().all(|x| x.abs() < 160.),
            "Use three finite metre coordinates, e.g. 0,1.63,7.5"
        );
        Ok(Vec3::from_slice(&vals))
    };
    let camera = match (from, to) {
        (None, None) => None,
        (Some(a), Some(b)) => {
            let p = vector(a)?;
            let d = vector(b)? - p;
            ensure!(d.length() > 0.001, "Choose two distinct camera points");
            let mut c = camera(p.xz(), p.xz() + d.xz(), d.y.atan2(d.xz().length()));
            c.eye = p.y;
            Some(c)
        }
        _ => anyhow::bail!("Use --from and --to together"),
    };
    Ok(camera)
}

/// Find a nearby, visible spot in the active room for a staged transition.
/// The normal focus, stasis, sight and dream checks still apply.
pub(crate) fn face_guest(g: &mut Game, who: usize) -> Result<()> {
    ensure!(g.alive(who), "{} is absent here", crate::data::NAMES[who]);
    let p = g.people[who].pos;
    let original = g.camera;
    for r in [2.1, 1.3, 0.86] {
        for i in 0..24 {
            let eye = p + crate::data::heading(i as f32 * std::f32::consts::TAU / 24.) * r;
            if !g.nav.player(eye, 0.) {
                continue;
            }
            g.camera = camera(eye, p, 0.);
            if g.focus() == Some(who) && g.can_talk(who) {
                return Ok(());
            }
        }
    }
    g.camera = original;
    anyhow::bail!("Unable to approach {}", crate::data::NAMES[who])
}

impl<'a> Still<'a> {
    pub fn new(
        from: Option<&str>,
        to: Option<&str>,
        at: Option<&str>,
        rule: Option<&'a str>,
        layer: Option<&str>,
        walk: Option<&str>,
        pitch: Option<&str>,
    ) -> Result<Self> {
        let camera = vantage(from, to)?;
        let seconds = at.unwrap_or("0").parse::<f32>()?;
        ensure!(
            (0.0..=600.).contains(&seconds),
            "Expected a time between 0 and 600 seconds"
        );
        let mut sleepers = Vec::new();
        let depth = match layer.unwrap_or("hotel") {
            "hotel" => 0,
            "platform" => 1,
            "archive" => 2,
            path => {
                for name in path.split('/') {
                    let who = crate::data::NAMES
                        .iter()
                        .position(|s| s.eq_ignore_ascii_case(name))
                        .ok_or_else(|| {
                            anyhow::anyhow!("Choose hotel, platform, archive, or a named dreamer")
                        })?;
                    ensure!(
                        !sleepers.contains(&who) && sleepers.len() < 3,
                        "Use up to three different dreamers"
                    );
                    sleepers.push(who);
                }
                0
            }
        };
        let walk = walk.unwrap_or("0").parse::<f32>()?;
        let pitch = pitch.map(str::parse::<f32>).transpose()?;
        ensure!(
            (0.0..=120.).contains(&walk),
            "Expected walk duration from 0 to 120 seconds"
        );
        ensure!(
            pitch.is_none_or(|p| p.abs() <= 89.),
            "Expected pitch between -89 and 89 degrees"
        );
        Ok(Self {
            graphics: Default::default(),
            depth,
            mastery: sleepers.len().saturating_sub(1) as u8,
            sleepers,
            walk,
            pitch: pitch.map(f32::to_radians),
            camera,
            request: None,
            before: 0.,
            seconds,
            rule,
        })
    }
    pub fn quality(mut self, quality: crate::graphics::Preset) -> Self {
        self.graphics = quality.graphics();
        self
    }
    pub fn look(mut self, raw: bool, anamorphic: bool) -> Self {
        self.graphics.raw_picture = raw;
        self.graphics.anamorphic = anamorphic;
        self
    }
    fn renderer(&self, res: &Resources, size: [u32; 2]) -> Result<Renderer> {
        let [w, h] = self.graphics.scaled_size(size);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let mut r = Renderer::with_quality(res, &instance, None, w, h, self.graphics.quality_args())?;
        self.graphics.apply_look(&mut r);
        Ok(r)
    }
    /// Reproduce the delay until the live rule landed. Occupancy and
    /// sight lines depend on where guests were at the time of the edit.
    pub fn mastery(mut self, tier: Option<&str>) -> Result<Self> {
        if let Some(value) = tier {
            let tier = value.parse::<u8>()?;
            ensure!(
                tier <= 2 && tier >= self.mastery,
                "Use mastery 0, 1 or 2 with enough layers for this path"
            );
            self.mastery = tier;
        }
        Ok(self)
    }
    pub fn before_rule(mut self, seconds: Option<&str>, request: Option<&'a str>) -> Result<Self> {
        ensure!(
            request.is_none_or(|s| self.rule.is_some() && !s.trim().is_empty() && s.len() <= 4096),
            "Supply the original nonempty --request alongside --rule"
        );
        self.request = request;
        if let Some(delay) = seconds {
            self.before = delay.parse()?;
            ensure!(
                self.rule.is_some() && (0.0..=600.).contains(&self.before),
                "Set --rule and use a delay between 0 and 600 seconds"
            );
        }
        Ok(self)
    }
    /// Play a take without drawing it. `track` receives the camera on every
    /// tick, to plot how a movement feels.
    pub fn rehearse(&self, seed: u32, path: &Path, track: Option<&Path>) -> Result<()> {
        let mut g = self.simulate(seed, true)?;
        let mut lines = String::from("x\teye\tz\tyaw\tpitch\troll\n");
        let mut stage = String::new();
        take::run(
            path,
            &mut g,
            |frame, g| {
                let hint = g.pressure_hint().unwrap_or_default();
                let next = format!("{hint} {}", g.hits);
                if stage != next {
                    if !hint.is_empty() || g.hits != 0 {
                        println!("Frame {frame} · {hint} · {} hits", g.hits);
                    }
                    stage = next;
                }
                Ok(())
            },
            &mut |g| {
                let c = g.player_camera();
                lines += &format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\n",
                    c.p.x, c.eye, c.p.y, c.yaw, c.pitch, c.roll
                );
                Ok(())
            },
        )?;
        if let Some(file) = track {
            fs::write(file, lines)?;
        }
        Ok(())
    }
    fn simulate(&self, seed: u32, report_edits: bool) -> Result<Game> {
        let mut g = Game::new(seed)?;
        if self.depth > 0 {
            g.enable_frame();
        }
        g.start();
        for &(who, range) in [(0, 2.3), (2, 1.65)].iter().take(self.depth) {
            let p = g.people[who].pos;
            g.camera = camera(p + vec2(0., range), p, 0.);
            g.enter_dream()?;
            advance(&mut g, 1.);
        }
        if self.depth == 0 {
            g.dives.loadout = crate::mastery::Loadout::staged(self.mastery);
        }
        if !self.sleepers.is_empty() {
            ensure!(
                g.can_dive(),
                "Use a layered extraction such as --seed 1737325"
            );
            // Staged captures use the real F transition. Grant the required
            // skill only to this in-memory run and never write a profile.
            for &who in &self.sleepers {
                face_guest(&mut g, who)?;
                g.enter_dream()?;
                advance(&mut g, 1.);
            }
        }
        if let Some(rule) = self.rule {
            let aim = self
                .request
                .and_then(|s| crate::persona::Aim::requested(&g, s));
            advance(&mut g, self.before);
            let n = g.mood.props.len();
            let (receipt, _) = g.execute_aimed_rule(rule, 0, self.request, aim.as_ref())?;
            if report_edits {
                println!("Edit at tick {}   {receipt}", g.step_no);
                for p in g.mood.props.iter().skip(n) {
                    let at = p.at();
                    println!(
                        "Placed {:?} at [{:.3},{:.3},{:.3}] yaw {:.1}",
                        p.name(),
                        at.x,
                        p.finish.lift.unwrap_or_default(),
                        at.y,
                        p.finish.yaw.unwrap_or_default()
                    );
                }
            }
            g.construction.flux = Default::default();
        }
        advance(&mut g, self.seconds);
        if self.walk > 0. {
            g.input.forward = 1.;
            advance(&mut g, self.walk);
            g.input.forward = 0.;
        }
        self.place_camera(&mut g);
        Ok(g)
    }
    fn place_camera<'g>(&self, g: &'g mut Game) -> &'g mut Camera {
        let view = g
            .excursion
            .as_mut()
            .map_or(&mut g.camera, |e| &mut e.camera);
        if let Some(camera) = self.camera {
            *view = camera;
        }
        if let Some(angle) = self.pitch {
            view.pitch = angle;
        }
        view
    }
    pub fn save(
        &self,
        res: &Resources,
        seed: u32,
        size: [u32; 2],
        path: &Path,
        export: Option<&Path>,
        sequence: Option<Sequence<'_>>,
    ) -> Result<()> {
        if sequence.is_some() {
            fs::create_dir_all(path)?;
            ensure!(
                fs::read_dir(path)?.next().is_none(),
                "Use a new or empty --sequence directory: {}",
                path.display()
            );
        } else {
            ensure!(
                path.extension().is_some_and(|ext| ext == "png"),
                "Use a .png output file"
            );
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut g = self.simulate(seed, true)?;
        let mut renderer = self.renderer(res, size)?;
        if let Some(sequence) = sequence {
            sequence.save(path, self, &mut g, &mut renderer)?;
        } else {
            self::still(&mut renderer, &g)?.save(path)?;
        }
        if let Some(p) = export {
            g.mood.environment.save(g.hotel.seed, p)?;
        }
        println!(
            "{}   seed {}   t={:.2} s   {}",
            path.display(),
            seed,
            g.time(),
            g.status()
        );
        Ok(())
    }
}

mod edits;
mod take;
pub use edits::run as bench_edits;

pub struct Sequence<'a> {
    pub observer: Option<Camera>,
    pub take: Option<&'a Path>,
    pub edit: Option<&'a str>,
    pub pan: f32,
}
impl Sequence<'_> {
    fn save(self, dir: &Path, still: &Still, g: &mut Game, r: &mut Renderer) -> Result<()> {
        use std::io::{BufWriter, Write};

        let observer = self.observer;
        let interactive = self.take.is_some();
        let frame = |index: u32, game: &Game| -> Result<()> {
            let path = dir.join(format!("frame-{index:04}.png"));
            let mut out = BufWriter::new(tempfile::NamedTempFile::new_in(dir)?);
            let mut view = game.view();
            if let Some(camera) = observer {
                view.camera = camera;
                view.hand = None;
                view.zoom = 1.;
            } else if interactive {
                // Input replays must use exactly the camera seen in play,
                // including stride, impacts and interpolation in slow time.
                view.camera = game.player_camera();
            }
            r.readback(view, false)?
                .write_to(&mut out, image::ImageFormat::Png)?;
            out.flush()?;
            out.into_inner()?.persist_noclobber(path)?;
            Ok(())
        };
        crate::audio::record(g, |g, sample| self.play(still, g, frame, sample))
    }

    fn play(
        self,
        still: &Still,
        g: &mut Game,
        mut frame: impl FnMut(u32, &Game) -> Result<()>,
        sample: &mut dyn FnMut(&Game) -> Result<()>,
    ) -> Result<()> {
        if let Some(script) = self.take {
            return take::run(script, g, frame, sample);
        }
        // Sample 3.8 seconds at 30 fps. The edit falls between frames 40 and
        // 41. Pan and edit in real time, even if the simulation rate changes.
        const LAST_TICK: u32 = (114 - 1) * 2;
        let start = g.ui_tick();
        g.construction.flux = Default::default();
        for tick in 0..=LAST_TICK {
            if tick > 0 {
                g.advance(1. / 60.);
                ensure!(g.ui_tick() == start + tick, "Dream ended during --sequence");
                let camera = still.place_camera(g);
                camera.yaw += if still.camera.is_some() {
                    self.pan * (tick as f32 / LAST_TICK as f32)
                } else {
                    // Keep natural turns, e.g. riding a moving bridge.
                    self.pan / LAST_TICK as f32
                };
            }
            if let Some(edit) = self.edit {
                if (12..81).contains(&tick) {
                    g.construction.flux.pending(true, g.ui_tick());
                } else if tick == 81 {
                    g.construction.flux.pending(false, g.ui_tick());
                    let result = g.rule(edit, 0)?;
                    println!("Edit at +1.35 s (tick {})   {result}", g.step_no);
                }
            }
            sample(g)?;
            if tick.is_multiple_of(2) {
                frame(tick / 2, g)?;
            }
        }
        // Hold the last PNG for the full two ticks without moving the camera.
        sample(g)
    }
}

// Reproducible darkroom contact sheet. Each cell is exposed through the same
// renderer as play, with a staged pose and a real camera in the hotel.
pub fn album(res: &Resources, seed: u32, path: &Path) -> Result<()> {
    use image::{
        GrayImage,
        imageops::{self, FilterType},
    };
    const W: u32 = 480;
    const H: u32 = 320;
    let mut out = GrayImage::new(W * 2, H * 3);
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut r = Renderer::new(res, &instance, None, W * 2, H * 2)?;
    let mut g = Game::new(seed)?;
    g.start();
    let portraits: &[(&[usize], f32, f32)] = &[
        (&[3, 4, 8], 1.53, -0.02),
        (&[4, 3], 1.13, 0.17),
        (&[9, 4, 3, 10], 1.92, -0.09),
        (&[4], 0.89, 0.18),
        (&[12], 1.02, 0.),
        (&[0, 2], 1.32, 0.),
    ];
    for (index, &(group, distance, offset)) in portraits.iter().enumerate() {
        let mut v = g.view();
        v.present.fill(false);
        // Stage the contact sheet independently of whoever is performing
        // in the reception. In particular, the pianist is standing here.
        let center = [
            vec2(0., 1.35),
            vec2(-0.7, -10.42),
            vec2(0., 3.1),
            vec2(0.36, -11.6),
            vec2(0.58, 1.88),
            vec2(-0.46, 2.16),
        ][index];
        let lens = center + vec2(offset, distance);
        v.show.clock = 1.15;
        v.lens_focus = distance;
        v.zoom = if index == 4 { 1.11 } else { 1.04 };
        v.camera = Camera {
            eye: 1.52,
            ..camera(lens, center, -0.12)
        };
        v.time = index as f32 * 3.7;
        v.flash = 0.18;
        for (idx, &who) in group.iter().enumerate() {
            v.present[who] = true;
            let x = (idx as f32 - (group.len() - 1) as f32 * 0.5) * 0.52;
            let pos = center + vec2(x, 0.12 * x * x);
            v.cast[who] = crate::wardrobe::Motion {
                pos,
                yaw: bearing(lens - pos) * 0.75,
                look_at: crate::data::xz(lens, v.camera.eye),
                attention: 1.,
                ..Default::default()
            };
            v.cast[who].gesture = if index == 4 {
                Gesture::Camera
            } else {
                Gesture::Pose
            };
        }
        let color = r.readback(v, false)?;
        let mono = imageops::grayscale(&color);
        let mut cell = imageops::resize(&mono, W, H, FilterType::Lanczos3);
        // Print contrast and optical falloff before the enlarger exposes it.
        for (x, y, pixel) in cell.enumerate_pixels_mut() {
            let dx = x as f32 / W as f32 - 0.5;
            let dy = y as f32 / H as f32 - 0.5;
            let exposure = 1. - (dx * dx + dy * dy) * 0.49;
            pixel[0] = ((pixel[0] as f32 - 17.) * exposure * 1.17 + 12.).round() as u8;
        }
        imageops::replace(
            &mut out,
            &cell,
            (index % 2) as i64 * W as i64,
            (index / 2) as i64 * H as i64,
        );
    }
    out.save(path)?;
    Ok(())
}
