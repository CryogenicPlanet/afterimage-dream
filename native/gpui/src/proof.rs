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
    let frame = r.readback(g.view(), false)?;
    let (min, max) = frame
        .pixels()
        .fold((255, 0), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    ensure!(max - min >= 20, "Blank frame at {}", path.display());
    frame.save(&path)?;
    println!("{}   t={:.2} s   {}", path.display(), g.time(), g.status());
    Ok(())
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
    let mut r = Renderer::new(res, &wgpu::Instance::default(), None, size[0], size[1])?;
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
    Ok(())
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
    g.set
        .exposure
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("No mirror exposure"))?
        .develop(&g, r)?
        .save(dir.join("silver-print.png"))?;
    // A closer decorative glass in the same sightline must not steal
    // the reflected sitter from this camera's reserved silvering pass.
    g.camera.p = vec2(-3.77, 7.9);
    g.rule("create('mirror',0.9,0.18)", 0)?;
    g.set
        .exposure
        .as_ref()
        .unwrap()
        .develop(&g, r)?
        .save(dir.join("second-mirror.png"))?;
    Ok(())
}

pub fn benchmark(res: &Resources, seed: u32, size: [u32; 2]) -> Result<()> {
    let mut r = Renderer::new(res, &wgpu::Instance::default(), None, size[0], size[1])?;
    let mut g = Game::new(seed)?;
    g.start();
    g.rule("stage('dance')", 0)?;
    advance(&mut g, 9.);
    let mut samples = vec![];
    for frame in 0..132 {
        let t = Instant::now();
        g.tick();
        g.camera.yaw = (frame as f32 * 0.04).sin() * 0.32;
        r.offscreen(g.view())?;
        if frame >= 12 {
            samples.push(t.elapsed().as_secs_f64() * 1000.);
        }
    }
    samples.sort_by(f64::total_cmp);
    let p50 = samples[60];
    let p95 = samples[114];
    println!(
        "{} {}×{} · 120 synchronized offscreen frames, gameplay + animation + GPU, no readback · median {:.2} ms, p95 {:.2} ms",
        r.description, size[0], size[1], p50, p95
    );
    Ok(())
}

/// A noninteractive camera for checking new scenery and directing experiments.
/// The simulation runs from the spawn point, then this camera samples the scene.
pub struct Still<'a> {
    camera: Option<Camera>,
    seconds: f32,
    rule: Option<&'a str>,
}
impl<'a> Still<'a> {
    pub fn new(
        from: Option<&str>,
        to: Option<&str>,
        at: Option<&str>,
        rule: Option<&'a str>,
    ) -> Result<Self> {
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
        let seconds = at.unwrap_or("0").parse::<f32>()?;
        ensure!(
            (0.0..=600.).contains(&seconds),
            "Expected a time between 0 and 600 seconds"
        );
        Ok(Self {
            camera,
            seconds,
            rule,
        })
    }
    pub fn save(&self, res: &Resources, seed: u32, size: [u32; 2], path: &Path) -> Result<()> {
        ensure!(
            path.extension().is_some_and(|ext| ext == "png"),
            "Use a .png output file"
        );
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut g = Game::new(seed)?;
        g.start();
        if let Some(rule) = self.rule {
            g.rule(rule, 0)?;
        }
        advance(&mut g, self.seconds);
        if let Some(camera) = self.camera {
            g.camera = camera;
        }
        let mut renderer = Renderer::new(res, &wgpu::Instance::default(), None, size[0], size[1])?;
        renderer.readback(g.view(), false)?.save(path)?;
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
    let mut r = Renderer::new(res, &wgpu::Instance::default(), None, W * 2, H * 2)?;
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
