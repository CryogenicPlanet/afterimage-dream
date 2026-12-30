mod audio;
mod basin;
mod bridge;
#[cfg(test)]
mod checks;
mod construction;
mod crowd;
mod data;
mod dialogue;
mod dragon;
mod dynamics;
mod effects;
mod errand;
mod events;
mod evidence;
mod fire;
mod game;
mod geometry;
mod guest;
mod host;
mod hotel;
mod hud;
mod interaction;
mod journal;
mod journey;
mod native;
mod navigation;
mod perception;
mod persona;
mod photograph;
#[cfg(any(test, feature = "ui-checks"))]
mod playtest;
mod present;
mod proof;
mod queue;
mod render;
mod sparks;
mod stage;
mod wardrobe;
use anyhow::{Context, Result, ensure};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn fresh_seed() -> u32 {
    (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        % 3_000_000) as u32
}
fn main() -> Result<()> {
    use std::collections::BTreeMap;
    let mut args = std::env::args().skip(1);
    let mut flags = BTreeMap::new();
    while let Some(key) = args.next() {
        let data = match key.as_str() {
            "--help" | "-h" => {
                println!(
                    "After the Vows GPUI [--seed NUMBER] [--frame] [--offline] [--portable] [--size 1280x800]
Live models (uses the selected signed-in local CLI)
  --agents codex|luna|terra|sonnet    [--architect MODEL] [--guests MODEL]
  --agent-check DIR    Three synthetic live turns, no display or audio.
Offline checks
  --capture DIR
  --memory DIR
  --album FILE.png
  --shot FILE.png [--from X,Y,Z --to X,Y,Z] [--at SECONDS] [--rule JS]
  --bench
  --smoke DIR | --smoke-native DIR   (requires --features ui-checks)"
                );
                return Ok(());
            }
            "--agents" | "--architect" | "--guests" | "--agent-check" | "--size" | "--seed"
            | "--album" | "--capture" | "--memory" | "--smoke" | "--smoke-native" | "--shot"
            | "--at" | "--from" | "--to" | "--rule" => args
                .next()
                .filter(|s| !s.starts_with("--"))
                .with_context(|| format!("Missing value for {key}"))?,
            "--offline" | "--portable" | "--bench" | "--frame" => String::new(),
            _ => anyhow::bail!("Unknown option {key}. Use --help for options."),
        };
        ensure!(
            flags.insert(key.clone(), data).is_none(),
            "Repeated option {key}"
        );
    }
    let has = |key: &str| flags.contains_key(key);
    let arg = |key: &str| flags.get(key).map(String::as_str);
    let models = bridge::Models::choose(arg("--agents"), arg("--architect"), arg("--guests"))?;
    let modes = [
        "--agent-check",
        "--smoke",
        "--smoke-native",
        "--shot",
        "--bench",
        "--album",
        "--capture",
        "--memory",
    ]
    .into_iter()
    .filter(|k| has(k))
    .count();
    ensure!(modes <= 1, "Choose only one check mode");
    ensure!(
        has("--shot") || !["--at", "--from", "--to", "--rule"].into_iter().any(has),
        "Camera, time and rule options require --shot"
    );
    ensure!(
        !has("--portable") || !has("--smoke-native"),
        "Native and portable presentation are mutually exclusive"
    );
    let (w, h) = arg("--size")
        .unwrap_or("1280x800")
        .split_once('x')
        .context("Expected --size WIDTHxHEIGHT")?;
    let size = [w.parse::<u32>()?, h.parse::<u32>()?];
    ensure!(
        (480..=4096).contains(&size[0]) && (300..=3072).contains(&size[1]),
        "Invalid image size."
    );
    let res = data::Resources::locate()?;
    let requested = std::env::var("DREAM_SEED").ok().filter(|_| modes == 0);
    let seed = arg("--seed")
        .or(requested.as_deref())
        .map(str::parse::<u32>)
        .transpose()?
        .unwrap_or_else(|| {
            if modes > 0 {
                proof::SEED
            } else {
                let n = data::MISSIONS.len() as u32;
                fresh_seed() / n * n
            }
        });
    if let Some(path) = arg("--agent-check") {
        ensure!(!has("--offline"), "--agent-check requires live providers");
        return bridge::agent_check(&res, models, path.as_ref());
    }
    if has("--bench") {
        return proof::benchmark(&res, seed, size);
    }
    if let Some(path) = arg("--album") {
        return proof::album(&res, seed, path.as_ref());
    }
    if let Some(path) = arg("--capture") {
        return proof::capture(&res, seed, path.as_ref(), size);
    }
    if let Some(path) = arg("--memory") {
        std::fs::create_dir_all(path)?;
        let mut r =
            render::Renderer::new(&res, &wgpu::Instance::default(), None, size[0], size[1])?;
        return proof::memory(&mut r, seed, path.as_ref());
    }
    if let Some(path) = arg("--shot") {
        let shot = proof::Still::new(arg("--from"), arg("--to"), arg("--at"), arg("--rule"))?;
        return shot.save(&res, seed, size, path.as_ref());
    }
    let smoke = if let Some(p) = arg("--smoke").or_else(|| arg("--smoke-native")) {
        ensure!(
            cfg!(feature = "ui-checks"),
            "Build with --features ui-checks"
        );
        std::fs::create_dir_all(p)?;
        Some(PathBuf::from(p))
    } else {
        None
    };
    host::launch(host::Launch {
        models,
        frame: has("--frame"),
        res,
        seed,
        offline: has("--offline") || smoke.is_some(),
        portable: has("--portable") || has("--smoke"),
        smoke,
        size,
    })
}
