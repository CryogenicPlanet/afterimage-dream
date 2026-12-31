//! Fixed-seed edit benchmark using the public Game and synchronized Renderer APIs.
//!
//! Each benchmark group runs on an independent, reproducible scene with setup,
//! warmup, suspicion resets, and outcome assertions excluded from measured timings.
use super::{advance, camera};
use crate::{data::Resources, game::Game, graphics::Preset, render::Renderer, stage::Camera};
use anyhow::{Result, anyhow, ensure};
use dream_layers::Depth;
use glam::vec2;
use serde_json::{Value, json};
use std::time::Instant;

const REPS: usize = 5;
const WARMUP: usize = 12;
const GROUP_WARMUP: usize = 4;
const SETTLE: usize = 2;
const STEADY: usize = 60;
const P95_MIN: usize = 20; // omit p95 tails when sample count is too small (p95 == max)

const MOVERS: &[(&str, &str)] = &[
    ("medusa", include_str!("../studies/medusa.js")),
    ("nautilus", include_str!("../studies/nautilus.js")),
    ("eclipse", include_str!("../studies/eclipse.js")),
];
const STORM: &str = "w.snow=1;sky({daylight:.45,haze:.65,clouds:.55})";
const CLEAR: &str = "w.snow=0;sky({daylight:1,haze:.25,clouds:.2})";
const STORM_SKY: [f32; 3] = [0.45, 0.65, 0.55];
const CLEAR_SKY: [f32; 3] = [1.0, 0.25, 0.2];

/// `(group, case, cold)` and `[apply_ms, step_ms, frame_ms, total_ms]`.
type Case = (&'static str, &'static str, bool);
type Sample = [f64; 4];

fn sample(apply: f64, step: f64, frame: f64) -> Sample {
    [apply, step, frame, apply + step + frame]
}
fn r3(v: f64) -> f64 {
    (v * 1000.).round() / 1000.
}
fn timed<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let t = Instant::now();
    let out = f();
    (t.elapsed().as_secs_f64() * 1000., out)
}

fn summary_json((group, case, cold): Case, samples: &[Sample]) -> Value {
    let mut val = json!({
        "kind": "summary", "group": group, "case": case, "cold": cold, "n": samples.len(),
    });
    for (i, p) in ["apply", "step", "frame", "total"].into_iter().enumerate() {
        distribution(&mut val, p, samples.iter().map(|s| s[i]).collect());
    }
    val
}

pub(super) fn distribution(summary: &mut Value, p: &str, mut v: Vec<f64>) {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return;
    }
    let m = summary.as_object_mut().expect("summary object");
    let p50 = (v[(n - 1) / 2] + v[n / 2]) * 0.5;
    for (k, x) in [("min", v[0]), ("p50", p50), ("max", v[n - 1])] {
        m.insert(format!("{p}_{k}_ms"), json!(r3(x)));
    }
    if n >= P95_MIN {
        let p95 = v[(n * 95).div_ceil(100) - 1];
        m.insert(format!("{p}_p95_ms"), json!(r3(p95)));
    }
}

fn calm(g: &mut Game) {
    if g.r.tension > 0 {
        g.r.step(-100 - g.r.tension);
    }
    g.stand_down();
    g.alarm = None;
    for p in &mut g.people {
        p.anxiety = 0;
        p.observation = None;
        p.notice.shock = None;
        p.reaction = None;
    }
}
fn check_state(g: &Game, calm: bool, ctx: &str) -> Result<()> {
    ensure!(g.r.outcome == 0, "{ctx}: outcome={}", g.r.outcome);
    ensure!(!g.hunted(), "{ctx}: hunted ({})", g.status());
    ensure!(!calm || g.r.tension == 0, "{ctx}: t={}", g.r.tension);
    Ok(())
}
fn check_weather(g: &Game, snow: f32, want: [f32; 3], ctx: &str) -> Result<()> {
    let s = &g.mood.environment.sky;
    let got = [s.daylight, s.haze, s.clouds];
    let ok = got.into_iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4);
    ensure!(ok && (g.mood.snow - snow).abs() < 1e-6, "{ctx}: weather");
    Ok(())
}
fn scene_raw(seed: u32, heavy: bool) -> Result<Game> {
    let mut g = Game::new(seed)?;
    g.enable_frame();
    g.start();
    g.rule("stage('dance')", 0)?;
    advance(&mut g, 3.0);
    g.camera = Camera::default();
    calm(&mut g);
    check_state(&g, true, "base")?;
    if heavy {
        for &(name, js) in MOVERS {
            let n = g.mood.environment.motion.len();
            g.rule(js, 0)?;
            ensure!(g.mood.environment.motion.len() == n + 1, "heavy: {name}");
            check_state(&g, false, name)?;
            calm(&mut g);
        }
        g.camera = Camera::default();
        check_state(&g, true, "heavy")?;
    }
    let clean = g.mood.snow.abs() < 1e-6 && (g.mood.time_scale - 1.).abs() < 1e-6;
    let ok = clean && g.mood.environment.motion.len() == usize::from(heavy) * MOVERS.len();
    ensure!(ok, "scene_raw");
    Ok(g)
}
fn craft_js(rep: usize) -> String {
    let twist = 6 + rep as u32 * 3;
    format!(
        "const bell=fluted(\"opal#9AC8F5\",[[.46,.22],[.40,.42],[.26,.82],[.20,1.25],[.34,1.62],[.18,1.88],[0,1.94]],\
        {{count:10,twist:{twist},rib:\"brass#D99A44\",gauge:.012,scallop:.03,beads:\"light#FFE2A8\",trim:\"gold#F7C76B\"}});\
        buildHere(\"Lantern {rep}\",[drum(\"stone\",[[.56,0],[.54,.12],[.46,.22]],[0,0,0]),\
        hoop(\"gold#F2C464\",[0,1.62,0],.34,.014),oval(\"light#FFD78A\",[0,1.94,0],[.12,.12,.12]),...bell]);"
    )
}
fn face_host(g: &mut Game) -> Result<()> {
    let p = g.people[0].pos;
    for dist in [1.6_f32, 2.3] {
        for step in 0..8 {
            let a = step as f32 * std::f32::consts::FRAC_PI_4;
            g.camera = camera(p + vec2(a.sin(), a.cos()) * dist, p, -0.05);
            if g.focus() == Some(0) && g.can_talk(0) {
                return Ok(());
            }
        }
    }
    Err(anyhow!("Could not face host to enter dream"))
}

struct Bench {
    seed: u32,
    r: Renderer,
    cases: Vec<(Case, Vec<Sample>)>,
}
impl Bench {
    fn record(&mut self, case: Case, s: Sample) {
        match self.cases.iter_mut().find(|(c, _)| *c == case) {
            Some((_, list)) => list.push(s),
            None => self.cases.push((case, vec![s])),
        }
    }
    fn emit(&mut self, case: Case, rep: usize, variant: Option<&str>, s: Sample) {
        let [a, st, f, t] = s.map(r3);
        let mut val = json!({
            "kind": "sample", "group": case.0, "case": case.1, "cold": case.2,
            "rep": rep, "apply_ms": a, "step_ms": st, "frame_ms": f, "total_ms": t,
        });
        if let Some(v) = variant {
            val["variant"] = json!(v);
        }
        println!("{val}");
        self.record(case, s);
    }
    fn rest(&mut self, g: &mut Game, frames: usize) -> Result<()> {
        calm(g);
        for _ in 0..frames {
            g.tick();
            self.r.offscreen(g.view())?;
        }
        calm(g);
        Ok(())
    }
    fn scene(&mut self, heavy: bool, warmup: usize) -> Result<Game> {
        let mut g = scene_raw(self.seed, heavy)?;
        self.rest(&mut g, warmup)?;
        check_state(&g, true, if heavy { "heavy_scene" } else { "base_scene" })?;
        Ok(g)
    }
    fn time<T>(
        &mut self,
        g: &mut Game,
        ctx: &str,
        op: impl FnOnce(&mut Game) -> T,
    ) -> Result<(Sample, T)> {
        check_state(g, true, ctx)?;
        let (apply, out) = timed(|| op(g));
        let before = g.step_no;
        let step = timed(|| g.tick()).0;
        let (frame, res) = timed(|| self.r.offscreen(g.view()));
        res?;
        ensure!(g.step_no == before + 1, "{ctx}: step stuck");
        check_state(g, false, ctx)?;
        Ok((sample(apply, step, frame), out))
    }
    fn heavy_reps(
        &mut self,
        name: &'static str,
        cold: bool,
        mut f: impl FnMut(&mut Self, &mut Game, usize) -> Result<Sample>,
    ) -> Result<()> {
        let mut g = self.scene(true, GROUP_WARMUP)?;
        for rep in 0..REPS {
            let s = f(self, &mut g, rep)?;
            self.emit((name, name, cold), rep, None, s);
            self.rest(&mut g, SETTLE)?;
        }
        Ok(())
    }
}

pub fn run(res: &Resources, seed: u32, size: [u32; 2], quality: Preset) -> Result<()> {
    let g = quality.graphics();
    let [w, h] = g.scaled_size(size);
    let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut b = Bench {
        seed,
        r: Renderer::with_quality(res, &inst, None, w, h, g.quality_args())?,
        cases: Vec::new(),
    };
    let meta = json!({
        "kind": "meta", "bench": "edits", "seed": seed, "size": [w, h],
        "quality": g.profile_label(), "adapter": b.r.description, "reps": REPS,
        "steady_frames": STEADY, "procedural_objects": MOVERS.len(), "p95_min_n": P95_MIN,
    });
    println!("{meta}");
    // 1. Cold moving additions before heavy scenes warm ASSETS and EXPOSURE_CACHE.
    for &(name, js) in MOVERS {
        let mut g = b.scene(false, WARMUP)?;
        let (s, res) = b.time(&mut g, "moving_add", |g| g.rule(js, 0))?;
        res?;
        let ok = g.mood.environment.motion.len() == 1 && g.fleet.active();
        ensure!(ok, "moving_add({name})");
        b.emit(("moving_add", name, true), 0, None, s);
    }
    // 2. Layers: cold first entry into Platform separated from cached enter/wake swaps.
    let mut g = b.scene(true, GROUP_WARMUP)?;
    let layers = std::iter::once(("layer_enter_cold", true, 0))
        .chain((0..REPS).map(|r| ("layer_enter", false, r)));
    for (case, cold, rep) in layers {
        face_host(&mut g)?;
        let (s, res) = b.time(&mut g, case, Game::enter_dream)?;
        res?;
        ensure!(g.set.depth == Depth::Platform, "{case}");
        b.emit(("layers", case, cold), rep, None, s);
        b.rest(&mut g, SETTLE)?;
        if cold {
            g.wake()?;
            ensure!(g.set.depth == Depth::Hotel, "warmup wake");
        } else {
            let (s, res) = b.time(&mut g, "layer_wake", Game::wake)?;
            res?;
            let ok = g.set.depth == Depth::Hotel && g.mood.environment.motion.len() == MOVERS.len();
            ensure!(ok, "layer_wake");
            b.emit(("layers", "layer_wake", false), rep, None, s);
        }
        b.rest(&mut g, SETTLE)?;
    }
    // 3. Static prop recolor (alternating colors so every rep mutates the piano).
    b.heavy_reps("prop_recolor", false, |b, g, rep| {
        let color = [0x2b4c6f_u32, 0x7c3b2a][rep % 2];
        let js = format!("styleProp('piano',-3,-5,{{color:0x{color:06x}}})");
        let rev = g.hotel.revision;
        let (s, res) = b.time(g, "prop_recolor", |g| g.rule(&js, 0))?;
        res?;
        let styled = g
            .mood
            .props
            .iter()
            .any(|p| p.asset == "piano" && p.finish.color == Some(color));
        ensure!(g.hotel.revision != rev && styled, "prop_recolor");
        Ok(s)
    })?;
    // 4. Procedural craft placement (unmeasured undo restores baseline each rep).
    b.heavy_reps("craft_place", true, |b, g, rep| {
        let (base, js, rev) = (g.mood.props.len(), craft_js(rep), g.hotel.revision);
        let (s, res) = b.time(g, "craft_place", |g| g.rule(&js, 0))?;
        res?;
        let ok = g.mood.props.len() == base + 1 && g.hotel.revision != rev;
        ensure!(ok, "craft_place");
        calm(g);
        g.quick_effect("undo").ok_or_else(|| anyhow!("undo"))??;
        ensure!(g.mood.props.len() == base, "craft_place cleanup");
        Ok(s)
    })?;
    // 5. Undo of a placed procedural craft (placement excluded from timing).
    b.heavy_reps("undo", false, |b, g, rep| {
        let base = g.mood.props.len();
        g.rule(&craft_js(rep + REPS), 0)?;
        ensure!(g.mood.props.len() == base + 1, "undo setup");
        b.rest(g, SETTLE)?;
        let rev = g.hotel.revision;
        let (s, res) = b.time(g, "undo", |g| g.quick_effect("undo"))?;
        res.ok_or_else(|| anyhow!("Missing undo"))??;
        let ok = g.mood.props.len() == base && g.hotel.revision != rev;
        ensure!(ok, "undo");
        Ok(s)
    })?;
    // 6. No-op rule rejection (error check excluded from timing).
    b.heavy_reps("noop", false, |b, g, _| {
        let (rev, props, snow) = (g.hotel.revision, g.mood.props.len(), g.mood.snow);
        let (s, res) = b.time(g, "noop", |g| g.rule("w.snow=w.snow", 0))?;
        let err = res.err().ok_or_else(|| anyhow!("Expected no-op"))?;
        ensure!(err.to_string().contains("No visible change"), "{err}");
        let same = g.hotel.revision == rev && g.mood.props.len() == props;
        ensure!(same && (g.mood.snow - snow).abs() < 1e-6, "noop mutated");
        Ok(s)
    })?;
    // 7. Weather storm and clear edits on fresh isolated heavy scenes per rep.
    for (name, var, setup, rule, snow, sky) in [
        ("weather", "snow_haze", None, STORM, 1.0, STORM_SKY),
        ("weather_clear", "clear", Some(STORM), CLEAR, 0.0, CLEAR_SKY),
    ] {
        for rep in 0..REPS {
            let mut g = b.scene(true, GROUP_WARMUP)?;
            if let Some(prep) = setup {
                g.rule(prep, 0)?;
                // Let snow settle in simulation before warming the renderer.
                // Otherwise this only measures cancelling a new shower.
                calm(&mut g);
                for _ in 0..120 {
                    g.tick();
                }
                b.rest(&mut g, SETTLE)?;
                ensure!(g.world.snow.cover > 0.1, "{name}: no settled snow");
            }
            let (s, res) = b.time(&mut g, name, |g| g.rule(rule, 0))?;
            res?;
            check_weather(&g, snow, sky, name)?;
            b.emit((name, name, false), rep, Some(var), s);
        }
    }
    // 8. Steady-state panning on a clean, calm, clear heavy scene.
    let mut g = b.scene(true, GROUP_WARMUP)?;
    let (yaw, steady) = (g.camera.yaw, ("steady_moving", "steady_moving", false));
    for i in 0..(WARMUP + STEADY) {
        let before = g.step_no;
        let step = timed(|| g.tick()).0;
        g.camera.yaw = yaw + (i as f32 * 0.04).sin() * 0.32;
        let (frame, res) = timed(|| b.r.offscreen(g.view()));
        res?;
        if i + 1 == WARMUP {
            calm(&mut g);
            check_state(&g, true, "steady_moving warmup")?;
            let ok = g.mood.snow.abs() < 1e-6 && g.mood.environment.motion.len() == MOVERS.len();
            ensure!(ok, "steady_moving setup");
        } else if i >= WARMUP {
            ensure!(g.step_no == before + 1, "steady_moving: step stuck");
            check_state(&g, false, "steady_moving")?;
            b.emit(steady, i - WARMUP, None, sample(0., step, frame));
        }
    }
    check_state(&g, true, "steady_moving end")?;
    ensure!(g.mood.snow.abs() < 1e-6, "steady_moving ended with snow");
    for (case, samples) in &b.cases {
        println!("{}", summary_json(*case, samples));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proof::SEED;

    #[test]
    fn summary_p95_threshold_and_stats() {
        let small: Vec<_> = (1..=REPS).map(|i| sample(i as f64, 0.1, 10.)).collect();
        let s = summary_json(("prop_recolor", "prop_recolor", false), &small);
        assert!(s["n"] == REPS && s["apply_min_ms"] == 1.0 && s["apply_p50_ms"] == 3.0);
        assert_eq!(s["apply_max_ms"], 5.0);
        assert!(s.get("apply_p95_ms").is_none() && s.get("total_p95_ms").is_none());
        let large: Vec<_> = (1..=STEADY).map(|i| sample(0.0, 0.1, i as f64)).collect();
        let l = summary_json(("steady_moving", "steady_moving", false), &large);
        assert!(l["n"] == STEADY && l["frame_min_ms"] == 1.0 && l["frame_p50_ms"] == 30.5);
        assert!(l["frame_p95_ms"] == 57.0 && l["frame_max_ms"] == 60.0);
    }

    #[test]
    fn scenes_stay_calm_and_isolated() {
        for &(name, js) in MOVERS {
            let mut g = scene_raw(SEED, false).unwrap();
            g.rule(js, 0).unwrap();
            check_state(&g, false, name).unwrap();
            assert!(g.mood.environment.motion.len() == 1 && g.fleet.active());
        }
        let mut g = scene_raw(SEED, true).unwrap();
        for ctx in ["cold", "cached"] {
            calm(&mut g);
            face_host(&mut g).unwrap();
            g.enter_dream().unwrap();
            let before = g.step_no;
            g.tick();
            assert!(g.step_no == before + 1 && g.set.depth == Depth::Platform);
            check_state(&g, false, ctx).unwrap();
            g.wake().unwrap();
            assert!(g.set.depth == Depth::Hotel && g.mood.environment.motion.len() == MOVERS.len());
        }
        check_state(&g, true, "layer_cycles").unwrap();
        g.rule(STORM, 0).unwrap();
        check_weather(&g, 1.0, STORM_SKY, "storm").unwrap();
        calm(&mut g);
        g.rule(CLEAR, 0).unwrap();
        check_weather(&g, 0.0, CLEAR_SKY, "clear").unwrap();
        let mut steady = scene_raw(SEED, true).unwrap();
        let base = steady.mood.props.len();
        steady.rule(&craft_js(0), 0).unwrap();
        assert_eq!(steady.mood.props.len(), base + 1);
        calm(&mut steady);
        steady.quick_effect("undo").unwrap().unwrap();
        assert_eq!(steady.mood.props.len(), base);
        let err = steady.rule("w.snow=w.snow", 0).unwrap_err();
        assert!(err.to_string().contains("No visible change"));
    }
}
