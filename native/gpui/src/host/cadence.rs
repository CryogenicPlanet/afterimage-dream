//! Replay real GPUI + surface draws under a synthetic display cadence.
//! Offscreen --bench drains the GPU after every frame and cannot catch a
//! presenter that silently drops every other draw on a 60 Hz display.
use super::*;
use crate::graphics::Preset;
use anyhow::ensure;
use std::time::Duration;

pub(super) fn measure(
    handle: gpui::WindowHandle<Host>,
    cx: &mut App,
    hz: u32,
    tick: impl Fn(&mut App) -> Result<()>,
    redraw: impl Fn(&mut App) -> Result<()>,
) -> Result<()> {
    ensure!(
        (24..=240).contains(&hz),
        "Expected a refresh rate between 24 and 240 Hz"
    );
    let interval = Duration::from_secs_f64(1. / hz as f64);
    for preset in [Preset::High, Preset::Balanced, Preset::Performance] {
        handle.update(cx, |host, _, _| -> Result<()> {
            host.restart(host.config.seed);
            host.paced = true;
            let display = host.display.as_mut().context("No display")?;
            host.graphics = preset.graphics();
            display.set_graphics(host.graphics);
            let game = host.game.as_mut().context("No game")?;
            game.start();
            game.rule("stage('dance')", 0)?;
            for _ in 0..540 {
                game.tick();
            }
            Ok(())
        })??;
        let mut calls = vec![];
        let mut gaps = vec![];
        let mut due = Instant::now();
        let mut previous = due;
        let mut last = None;
        let mut deferred = 0;
        for frame in 0..hz / 2 + hz * 3 {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            let now = Instant::now();
            // Missed refreshes aren't a licence to submit a burst.
            due += interval;
            while due <= now {
                due += interval;
            }
            tick(cx)?;
            let count = handle.update(cx, |host, _, _| {
                let game = host.game.as_mut().unwrap();
                game.advance(now.duration_since(previous).as_secs_f64().min(0.08));
                game.camera.yaw = (frame as f32 * 2.4 / hz as f32).sin() * 0.32;
                host.display.as_ref().unwrap().presented
            })?;
            previous = now;
            redraw(cx)?;
            // Simulate a pointer redraw between refreshes in the warm-up.
            // A fast GPU must not cause a second acquisition from the FIFO.
            if frame < hz / 2 && frame > 1 && handle.read(cx)?.display.as_ref().unwrap().native() {
                let prior = handle.update(cx, |host, _, _| {
                    host.game.as_mut().unwrap().camera.yaw += 0.01;
                    host.display.as_ref().unwrap().presented
                })?;
                redraw(cx)?;
                ensure!(
                    handle.read(cx)?.display.as_ref().unwrap().presented == prior,
                    "Extra native submission between refreshes"
                );
            }
            if frame < hz / 2 {
                continue;
            }
            let end = Instant::now();
            calls.push(end.duration_since(now).as_secs_f64() * 1000.);
            if handle.read(cx)?.display.as_ref().unwrap().presented == count {
                deferred += 1;
            } else if let Some(prev) = last.replace(end) {
                gaps.push(end.duration_since(prev).as_secs_f64() * 1000.);
            }
        }
        let seconds = gaps.iter().sum::<f64>() / 1000.;
        let display = handle.read(cx)?.display.as_ref().unwrap();
        let [w, h] = display.render_size();
        ensure!(!gaps.is_empty(), "Presentation stalled at {}×{}", w, h);
        calls.sort_by(f64::total_cmp);
        gaps.sort_by(f64::total_cmp);
        println!(
            "GPUI replay {}×{} {} @ {hz} Hz, native={}, {:.1} submissions/s, {deferred}/{} deferred, median/p95 interval {:.2}/{:.2} ms, p95 host {:.2} ms",
            w,
            h,
            preset.label(),
            display.native(),
            gaps.len() as f64 / seconds,
            calls.len(),
            gaps[gaps.len() / 2],
            gaps[gaps.len() * 95 / 100],
            calls[calls.len() * 95 / 100]
        );
    }
    Ok(())
}
