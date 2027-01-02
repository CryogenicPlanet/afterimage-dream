mod audio;
mod avenues;
mod basin;
mod bridge;
#[cfg(test)]
mod checks;
mod construction;
mod contact;
mod crowd;
mod curvature;
mod data;
mod dialogue;
mod dragon;
mod dream_layout;
mod dynamics;
mod effects;
mod environment;
mod equipment;
mod errand;
mod events;
mod evidence;
mod fire;
mod flight;
mod flora;
mod game;
mod geometry;
mod graphics;
mod guest;
mod guideway;
mod hand;
mod history;
mod host;
mod hotel;
mod hud;
mod hyperhotel;
mod impact;
mod interaction;
mod journal;
mod journey;
mod life;
mod liquid;
mod mastery;
mod mechanism;
mod memory;
mod mezzanine;
mod mind;
mod mobius;
mod moulding;
mod native;
mod navigation;
mod outdoors;
mod paradox;
mod party;
mod perception;
mod persona;
mod photograph;
#[cfg(any(test, feature = "ui-checks"))]
mod playtest;
mod plume;
mod portal;
mod precipitation;
mod present;
mod promenade;
mod proof;
mod queue;
mod railpath;
mod reaction;
mod render;
mod scenery_edit;
mod sound;
mod sparks;
mod spotlight;
mod stage;
mod strata;
mod studies;
mod thoroughfare;
mod transit;
mod vigilance;
mod wardrobe;
mod waterloop;
#[cfg(target_os = "windows")]
mod win32_app;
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
const GAME_TITLE: &str = "Borrowed Sleep";

fn main() -> Result<()> {
    if let Some(status) = bridge::transport::maybe_run_mcp_bridge() {
        return status;
    }
    #[cfg(target_os = "windows")]
    {
        let detached_console = win32_app::detach_console_if_gui_launch(win32_app::has_cli_args());
        let res = run();
        if detached_console && let Err(err) = &res {
            win32_app::show_fatal_error(GAME_TITLE, &format!("{err:#}"));
            std::process::exit(1);
        }
        res
    }
    #[cfg(not(target_os = "windows"))]
    {
        run()
    }
}

fn run() -> Result<()> {
    use std::collections::BTreeMap;
    let mut args = std::env::args().skip(1);
    let mut flags = BTreeMap::new();
    while let Some(key) = args.next() {
        let data = match key.as_str() {
            "--help" | "-h" => {
                println!(
                    "{GAME_TITLE} [--seed NUMBER] [--frame] [--offline] [--portable] [--size 1280x800]
  --environment FILE.json    Landscape and sky, or named profiles\nLive models (uses the selected signed-in local CLI)
  --agents codex|luna|terra|sonnet    [--architect MODEL] [--guests MODEL]
  --agent-check DIR    Three synthetic live turns, no display or audio.
Offline checks
  --capture DIR
  --memory DIR
  --album FILE.png
  --shot FILE.png | --bench [--take INPUT.json] | --bench-edits | --rehearse INPUT.json [--path FILE.tsv] | --sequence DIR [--take INPUT.json | --edit JS --pan DEGREES]
    [--quality high|balanced|performance]  Scale --size and set reflection and shadow detail for shots, sequences and benchmarks.
    [--raw]  Leave out the finish: no night grade, bloom, colour fringes or grain.
    [--anamorphic]  Anamorphic cinema glass: sharp middle, soft sides, oval lights and flares. It never changes the grade.
    [--observe-from x,y,z --observe-to x,y,z]  Fixed witness camera on a sequence
    [--layer hotel|platform|archive|Mira/Ada/Nico] [--mastery 0|1|2] [--export-environment FILE.json] [--from X,Y,Z --to X,Y,Z] [--request TEXT] [--before-rule SECONDS] [--at SECONDS] [--walk SECONDS] [--pitch DEGREES] [--rule JS]
  --smoke DIR | --smoke-native DIR   (requires --features ui-checks)"
                );
                return Ok(());
            }
            "--agents"
            | "--architect"
            | "--guests"
            | "--agent-check"
            | "--size"
            | "--quality"
            | "--seed"
            | "--album"
            | "--capture"
            | "--memory"
            | "--smoke"
            | "--smoke-native"
            | "--shot"
            | "--sequence"
            | "--edit"
            | "--pan"
            | "--observe-from"
            | "--observe-to"
            | "--mastery"
            | "--take"
            | "--environment"
            | "--export-environment"
            | "--rehearse"
            | "--path"
            | "--request"
            | "--before-rule"
            | "--at"
            | "--walk"
            | "--pitch"
            | "--from"
            | "--to"
            | "--rule"
            | "--layer" => args
                .next()
                .filter(|s| !s.starts_with("--"))
                .with_context(|| format!("Missing value for {key}"))?,
            "--offline" | "--portable" | "--bench" | "--bench-edits" | "--frame" | "--sandbox"
            | "--raw" | "--anamorphic" => String::new(),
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
        "--sequence",
        "--rehearse",
        "--bench",
        "--bench-edits",
        "--album",
        "--capture",
        "--memory",
    ]
    .into_iter()
    .filter(|k| has(k))
    .count();
    ensure!(modes <= 1, "Choose only one check mode");
    ensure!(
        has("--shot")
            || has("--bench")
            || has("--sequence")
            || has("--rehearse")
            || ![
                "--request",
                "--before-rule",
                "--at",
                "--walk",
                "--pitch",
                "--from",
                "--to",
                "--rule",
                "--mastery",
                "--layer"
            ]
            .into_iter()
            .any(has),
        "Camera, time and rule options require --shot, --bench, --sequence or --rehearse"
    );
    ensure!(
        has("--sequence") || !(has("--edit") || has("--pan")),
        "--edit and --pan require --sequence"
    );
    ensure!(
        !has("--take") || has("--sequence") || has("--bench"),
        "--take requires --sequence or --bench"
    );
    ensure!(
        !has("--path") || has("--rehearse"),
        "--path requires --rehearse"
    );
    ensure!(
        !has("--take") || !(has("--edit") || has("--pan")),
        "A --take already supplies movement and edits"
    );
    ensure!(
        !has("--portable") || !has("--smoke-native"),
        "Native and portable presentation are mutually exclusive"
    );
    ensure!(
        !has("--quality")
            || has("--bench")
            || has("--bench-edits")
            || has("--shot")
            || has("--sequence"),
        "Use --quality with --bench, --bench-edits, --shot or --sequence. Set live graphics in the menu."
    );
    let quality = graphics::Preset::parse(arg("--quality").unwrap_or("high"))
        .context("Expected --quality ultra, high, balanced or performance")?;
    let observer = proof::vantage(arg("--observe-from"), arg("--observe-to"))?;
    ensure!(
        observer.is_none() || has("--sequence"),
        "An observer requires --sequence"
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
    ensure!(
        !has("--export-environment") || has("--shot") || has("--sequence"),
        "Export a landscape alongside --shot or --sequence"
    );
    if let Some(path) = arg("--environment") {
        environment::Environment::load_file(path.as_ref(), arg("--layer"))?;
    }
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
    if has("--bench-edits") {
        return proof::bench_edits(&res, seed, size, quality);
    }
    if let Some(path) = arg("--agent-check") {
        ensure!(!has("--offline"), "--agent-check requires live providers");
        return bridge::agent_check(&res, models, path.as_ref());
    }
    if has("--bench") || has("--shot") || has("--sequence") || has("--rehearse") {
        let shot = proof::Still::new(
            arg("--from"),
            arg("--to"),
            arg("--at"),
            arg("--rule"),
            arg("--layer"),
            arg("--walk"),
            arg("--pitch"),
        )?
        .quality(quality)
        .look(has("--raw"), has("--anamorphic"))
        .mastery(arg("--mastery"))?
        .before_rule(arg("--before-rule"), arg("--request"))?;
        if let Some(input) = arg("--rehearse") {
            return shot.rehearse(seed, input.as_ref(), arg("--path").map(std::path::Path::new));
        }
        if let Some(path) = arg("--shot").or_else(|| arg("--sequence")) {
            let pan = arg("--pan").unwrap_or("0").parse::<f32>()?;
            ensure!(pan.is_finite(), "Expected a finite pan angle in degrees");
            return shot.save(
                &res,
                seed,
                size,
                path.as_ref(),
                arg("--export-environment").map(std::path::Path::new),
                has("--sequence").then_some(proof::Sequence {
                    observer,
                    edit: arg("--edit"),
                    take: arg("--take").map(std::path::Path::new),
                    pan: pan.to_radians(),
                }),
            );
        }
        return proof::benchmark(
            &res,
            seed,
            size,
            &shot,
            arg("--take").map(std::path::Path::new),
        );
    }
    if let Some(path) = arg("--album") {
        return proof::album(&res, seed, path.as_ref());
    }
    if let Some(path) = arg("--capture") {
        return proof::capture(&res, seed, path.as_ref(), size);
    }
    if let Some(path) = arg("--memory") {
        std::fs::create_dir_all(path)?;
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let mut r = render::Renderer::new(&res, &instance, None, size[0], size[1])?;
        return proof::memory(&mut r, seed, path.as_ref());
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
    let prefs = if smoke.is_some() {
        graphics::PrefsStore::isolated()
    } else {
        graphics::PrefsStore::default_for_app()
    };
    host::launch(host::Launch {
        models,
        frame: has("--frame"),
        sandbox: has("--sandbox"),
        res,
        seed,
        offline: has("--offline") || smoke.is_some(),
        portable: has("--portable") || has("--smoke"),
        smoke,
        size,
        prefs,
    })
}
