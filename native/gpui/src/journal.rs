//! Run-local replay data. No provider events, prompts or environment are logged.
use crate::game::Game;
use anyhow::{Context, Result};
use serde_json::json;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn runs_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VOWS_RUNS") {
        return dir.into();
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Library/Application Support/After the Vows GPUI/Runs");
    }
    if let Some(state) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(state).join("after-the-vows/runs");
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join(".local/state/after-the-vows/runs")
}

use dream_layers::Depth;

pub struct Journal {
    folder: PathBuf,
    opening: serde_json::Value,
    state: &'static str,
    shots: u32,
    clocks: [f32; 3],
    layouts: [Option<u64>; 3],
    environments: [Option<crate::environment::Environment>; 3],
    sequence: u64,
    frames: File,
    notes: File,
}
impl Journal {
    pub fn create(
        root: &Path,
        game: &Game,
        providers: Option<crate::bridge::Models>,
    ) -> Result<Self> {
        use crate::game::Channel;
        let models = providers.map(|m| {
            json!({
                "architect":m.for_channel(Channel::Architect).id(),
                "guests":m.for_channel(Channel::Guest(0)).id()
            })
        });
        let d = &game.dream;
        let now = SystemTime::now();
        let clock = jiff::Timestamp::try_from(now)?;
        let stamp = clock.strftime("%Y-%m-%d_%H-%M-%S");
        let kind = if game.frame.is_some() {
            "frame"
        } else {
            "extraction"
        };
        let suffix = now.duration_since(UNIX_EPOCH)?.subsec_nanos();
        let folder = root.join(format!(
            "{stamp}.{suffix:09}Z-{kind}-{}-{}",
            d.seed,
            std::process::id()
        ));
        let mut maker = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            maker.mode(0o700);
        }
        maker.recursive(true).create(root)?;
        maker
            .recursive(false)
            .create(&folder)
            .with_context(|| format!("creating {}", folder.display()))?;
        let file = |name: &str| {
            let mut options = OpenOptions::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options.create_new(true).write(true).open(folder.join(name))
        };
        serde_json::to_writer_pretty(file("Dream.json")?, d)?;
        let mut notes = file("Transcript.md")?;
        writeln!(
            notes,
            "# {}\n\nSeed {} · {}\n",
            game.title(),
            d.seed,
            game.goal()
        )?;
        let j = Self {
            opening: json!({
                "schema":2, "game":env!("CARGO_PKG_VERSION"), "start":clock.to_string(),
                "contract":kind, "title":game.title(),"objective":game.goal(),"seed":d.seed,
                "cast":crate::data::NAMES, "offline":providers.is_none(), "models":models, "os":std::env::consts::OS,
            }),
            state: "playing",
            frames: file("Gameplay.jsonl")?,
            folder,
            shots: 0,
            clocks: [0.; 3],
            layouts: [None; 3],
            environments: Default::default(),
            sequence: 0,
            notes,
        };
        j.status()?;
        Ok(j)
    }
    /// Atomic metadata lets a reader tell a clean exit from an interrupted
    /// session. The JSONL stream holds the exact last successful sample.
    fn status(&self) -> Result<()> {
        let mut meta = self.opening.clone();
        meta["state"] = json!(self.state);
        meta["layers"] =
            json!({"hotel":self.clocks[0],"platform":self.clocks[1],"archive":self.clocks[2]});
        meta["elapsed"] = json!(self.clocks.iter().sum::<f32>());
        meta["seq"] = json!(self.sequence);
        meta["portraits"] = json!(self.shots);
        let mut tmp = tempfile::NamedTempFile::new_in(&self.folder)?;
        serde_json::to_writer_pretty(&mut tmp, &meta)?;
        tmp.flush()?;
        tmp.persist(self.folder.join("Run.json"))?;
        Ok(())
    }
    fn stamp(&mut self, depth: Depth, clock: f32) -> f32 {
        let layer = &mut self.clocks[depth as usize];
        *layer = layer.max(clock);
        self.sequence += 1;
        self.clocks.iter().sum()
    }
    pub fn photograph(&mut self, depth: Depth, pixels: &image::RgbaImage) -> Result<String> {
        use image::ImageEncoder;
        let name = format!("Portrait-{:02}-{depth:?}.png", self.shots + 1);
        let mut file = BufWriter::new(tempfile::NamedTempFile::new_in(&self.folder)?);
        image::codecs::png::PngEncoder::new(&mut file).write_image(
            pixels.as_raw(),
            pixels.width(),
            pixels.height(),
            image::ExtendedColorType::Rgba8,
        )?;
        file.flush()?;
        file.into_inner()?
            .persist_noclobber(self.folder.join(&name))?;
        self.shots += 1;
        self.status()?;
        Ok(name)
    }
    pub fn agent(&mut self, clock: f32, depth: Depth, agent: serde_json::Value) -> Result<()> {
        let elapsed = self.stamp(depth, clock);
        self.append(&json!({"seq":self.sequence, "elapsed":elapsed, "time":clock, "layer":depth, "agent":agent}))
    }
    pub fn record(
        &mut self,
        clock: f32,
        depth: Depth,
        who: &str,
        line: &str,
        outcome: i32,
    ) -> Result<()> {
        let elapsed = self.stamp(depth, clock);
        let s = elapsed as u32;
        let data = json!({"seq":self.sequence,"elapsed":elapsed,"layer":depth,"time":clock,"speaker":who,"event":line,"end":outcome});
        self.append(&data)?;
        let text = if who == "Album"
            && line.starts_with("Portrait-")
            && line.ends_with(".png")
            && line
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            format!("![{depth:?} portrait]({line})")
        } else {
            // Include quotes verbatim in JSON. The Markdown view must never
            // turn a guest's or player's line into an external image request.
            escape(line)
        };
        writeln!(
            self.notes,
            "**{:02}:{:02} · {depth:?} · {}**  {}\n",
            s / 60,
            s % 60,
            escape(who),
            text
        )?;
        if outcome != 0 {
            self.state = match outcome {
                1 => "solved",
                2 => "collapsed",
                _ => "missed",
            };
            self.status()?;
        } else if matches!(who, "Arrival" | "Threshold") {
            self.status()?;
        }
        Ok(())
    }
    fn append(&mut self, data: &serde_json::Value) -> Result<()> {
        // One complete line per write. Do not strand several seconds of
        // gameplay inside a user-space buffer if the process disappears.
        let mut row = serde_json::to_vec(data)?;
        row.push(b'\n');
        self.frames.write_all(&row)?;
        Ok(())
    }
    pub fn sample(&mut self, g: &Game) -> Result<()> {
        let cast = g
            .people
            .iter()
            .map(|a| [a.pos.x, a.pos.y, a.yaw, a.gait])
            .collect::<Vec<_>>();
        let elapsed = self.stamp(g.set.depth, g.time());
        let revision = g.hotel.revision;
        let layer = g.set.depth as usize;
        let camera = g.viewpoint();
        let mut data = json!({"seq":self.sequence,"elapsed":elapsed,"layout_id":revision,"t":g.time(),"ticks":g.r.ticks,"tension":g.r.tension,"end":g.r.outcome,
            "layer":g.set.depth,"goal":g.goal(),"train":g.station_label(),
            "timeScale":g.mood.time_scale,"uiTime":g.ui_time(),
            "x":camera.p.x,"z":camera.p.y,"yaw":camera.yaw,"pitch":camera.pitch,"eye":camera.eye,
            "projectedFrom":g.excursion.as_ref().map(|_|g.camera.p.to_array()),
            "feet":g.excursion.as_ref().map_or(g.feet,|e|e.feet),"cast":cast,"present":g.set.present.as_slice(),
            "equipped":g.equipment.name(),"stowed":g.equipment.stowed,"people":g.people[..crate::data::NAMES.len()].iter().map(|a|json!({"activity":a.activity,"fallen":a.fallen,"burning":a.burning(),"collapse":a.collapse,"anxiety":a.anxiety,"goal":a.route.first().map(|p|p.to_array())})).collect::<Vec<_>>(),"hits":g.hits,"focus":g.focus(),"event":g.status(),
            "cameraFilm":g.film_site().map(|_|g.set.film),"tornHem":g.people[0].hem_since.is_some(),"queued":g.queue.ids(),"gravity":g.mood.gravity,"weather":g.mood.weather().snow(),"precipitation":g.mood.weather(),"dark":g.mood.dark,
            "fire":g.mood.fire_site,"burned":g.world.fire.damaged()});
        // Control state is independent of the geometry revision.
        data["controls"] = json!(
            g.mood
                .props
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.mechanism.as_ref().map(|m| (i, m.brief())))
                .collect::<Vec<_>>()
        );
        // Keep the *committed* pose and validated geometry. A proposed
        // action can be adjusted, and replaying a script later might yield a
        // different result. Subsequent samples refer to this revision by ID.
        let new_environment = self.environments[layer].as_ref() != Some(&g.mood.environment);
        if new_environment || self.layouts[layer] != Some(revision) {
            data["environment"] = json!(&g.mood.environment);
        }
        if self.layouts[layer] != Some(revision) {
            data["layout"] = json!({
                "props":g.mood.props, "fixes":g.mood.fixes, "removed":g.mood.removed, "cuts":g.mood.cuts, "breaches":g.mood.breaches,
                "balcony":g.mood.balcony, "mirror_yaw":g.set.mirror,
            });
        }
        self.append(&data)?;
        if new_environment {
            let file = self
                .folder
                .join(format!("Environment-{:?}.json", g.set.depth));
            g.mood.environment.save(g.hotel.seed, &file)?;
            self.environments[layer] = Some(g.mood.environment.clone());
        }
        self.layouts[layer] = Some(revision);
        if g.r.outcome != 0 {
            self.status()?;
        }
        Ok(())
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        if self.state == "playing" {
            self.state = if std::thread::panicking() {
                "interrupted"
            } else {
                "closed"
            };
        }
        if let Err(err) = self.status() {
            eprintln!("Unable to update the run summary: {err}");
        }
    }
}
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' | '[' | ']' | '*' | '_' | '`' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::bearing;
    use glam::vec2;
    use serde_json::Value;

    fn rows(folder: &Path) -> Vec<Value> {
        fs::read_to_string(folder.join("Gameplay.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
    fn status(folder: &Path) -> Value {
        serde_json::from_slice(&fs::read(folder.join("Run.json")).unwrap()).unwrap()
    }

    #[test]
    fn delayed_change_is_visible_in_the_log_only_after_the_photo_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(613998).unwrap();
        g.start();
        for _ in 0..124 * 60 {
            g.tick();
        }
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        let mut c = crate::bridge::Company::new(&crate::data::Resources::locate().unwrap(), true);
        c.ask(
            &mut g,
            crate::game::Channel::Architect,
            "after the photo, tear Mira’s hem slightly",
            false,
        );
        for _ in 0..19 * 60 {
            g.tick();
        }
        let md = fs::read_to_string(folder.join("Transcript.md")).unwrap();
        let queued = md.find("Queued #1").unwrap();
        let finish = md.find("Group photograph · Finished").unwrap();
        let applied = md.find("Applied #1").unwrap();
        assert!(queued < finish && finish < applied);
        assert_eq!(md.matches("Applied #1").count(), 1);
        assert_eq!(md.matches("Queued #1").count(), 1);
        let log = rows(&folder);
        let waiting = log.iter().find(|v| v["queued"] == json!([1])).unwrap();
        assert_eq!(waiting["tornHem"], false);
        let torn = log.iter().find(|v| v["tornHem"] == true).unwrap();
        assert!(torn["t"].as_f64().unwrap() >= 142.);
        assert_eq!(torn["queued"], json!([]));
    }

    #[test]
    fn samples_keep_layer_rate_and_both_clocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(613998).unwrap();
        g.start();
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        g.rule("timeScale(.25)", 0).unwrap();
        g.advance(4.);
        g.save_frame();
        let data = rows(&folder);
        let sample = data.last().unwrap();
        assert_eq!(sample["timeScale"], 0.25);
        assert_eq!(sample["uiTime"], 4.);
        assert_eq!(sample["t"], 1.);
        assert_eq!(sample["elapsed"], 1.);
    }

    #[test]
    fn one_private_timeline_across_layers() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(crate::proof::SEED).unwrap();
        g.enable_frame();
        g.start();
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        let words = "Hey, ![a](https://invalid.example) <img src=external>.\nNext line.";
        g.record("You → Mira", words);
        g.advance(1.);
        assert!(
            rows(&folder).len() >= 7,
            "samples are visible even before the next spoken line"
        );
        for id in [0, 2] {
            let offset = vec2(0., 1.96);
            g.camera.p = g.people[id].pos + offset;
            g.camera.yaw = bearing(offset);
            g.camera.pitch = -0.36;
            g.enter_dream().unwrap();
            g.advance(1.25);
        }
        assert_eq!(g.set.depth, Depth::Archive);
        for name in ["Hotel", "Platform", "Archive"] {
            let bytes = std::fs::read(folder.join(format!("Environment-{name}.json"))).unwrap();
            let saved: crate::environment::Environment = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(saved.landscape.seed, Some(g.hotel.seed));
            assert!(
                !String::from_utf8(bytes)
                    .unwrap()
                    .contains("invalid.example")
            );
        }
        g.wake().unwrap();
        g.advance(0.35);
        g.wake().unwrap();
        g.advance(0.65);
        let photo = g
            .journal
            .as_mut()
            .unwrap()
            .photograph(Depth::Hotel, &image::RgbaImage::new(2, 2))
            .unwrap();
        g.record("Album", &photo);
        let data = rows(&folder);
        assert!(data.windows(2).all(|p| p[0]["seq"].as_u64().unwrap() + 1
            == p[1]["seq"].as_u64().unwrap()
            && p[0]["elapsed"].as_f64() <= p[1]["elapsed"].as_f64()));
        assert_eq!(data[0]["event"], words);
        assert!(data.last().unwrap()["elapsed"].as_f64().unwrap() > 4.41);
        let md = fs::read_to_string(folder.join("Transcript.md")).unwrap();
        assert!(!md.contains("![a]") && !md.contains("<img"));
        assert!(md.contains(&format!("![Hotel portrait]({photo})")));
        assert_eq!(image::open(folder.join(photo)).unwrap().width(), 2);
        assert!(!g.save_issue);
        assert_eq!(status(&folder)["state"], "playing");
        drop(g);
        assert_eq!(status(&folder)["state"], "closed");
        assert_eq!(status(&folder)["contract"], "frame");
        assert_eq!(status(&folder)["portraits"], 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&folder), 0o700);
            for file in fs::read_dir(&folder).unwrap() {
                assert_eq!(mode(&file.unwrap().path()), 0o600);
            }
        }
    }

    #[test]
    fn explicitly_requested_live_turns_are_independent_of_automatic_thoughts() {
        let dir = tempfile::tempdir().unwrap();
        let g = Game::new(crate::proof::SEED).unwrap();
        assert!(!g.automatic);
        let log = Journal::create(dir.path(), &g, Some(crate::bridge::Models::default())).unwrap();
        let record = status(&log.folder);
        assert_eq!(record["offline"], false);
        assert_eq!(record["models"]["architect"], "gpt-6.1-terra");
        assert_eq!(record["models"]["guests"], "gpt-6.1-terra");
    }

    #[test]
    fn resolved_placement_and_undo_are_recoverable_without_executing_a_script() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(crate::proof::SEED).unwrap();
        g.start();
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        g.save_frame();
        let requested = vec2(1., -3.);
        g.camera.p = requested;
        let mut proposal = crate::data::Change::parse(
            &g.mood,
            "craft('stool',1,-3,[box('wood',[0,.24,0],[.38,.48,.38])])",
        )
        .unwrap();
        let moved = g.accommodate(&mut proposal).unwrap().unwrap();
        let prop = proposal.w.props.last().unwrap().clone();
        assert_ne!(prop.at(), requested);
        g.apply_change(proposal, 0).unwrap();
        g.record("Placement", &moved);
        g.save_frame();
        g.rule("removeProp('stool',1,-3)", 0).unwrap();
        g.rule("undoRemoval()", 0).unwrap();
        g.save_frame();
        let states = rows(&folder)
            .into_iter()
            .filter(|r| r.get("layout").is_some())
            .collect::<Vec<_>>();
        assert_eq!(states.len(), 4);
        let after = states[1]["layout"]["props"].as_array().unwrap();
        assert_eq!(after.last().unwrap(), &json!(prop));
        assert_eq!(states[2]["layout"]["removed"][0], json!(prop));
        assert_eq!(states[3]["layout"], states[1]["layout"]);
        assert_ne!(states[1]["layout_id"], states[3]["layout_id"]);
    }
    #[test]
    fn interrupted_output_is_flagged_but_does_not_stop_play() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(crate::proof::SEED).unwrap();
        g.start();
        let mut j = Journal::create(dir.path(), &g, None).unwrap();
        // Replace the output with a read-only file to simulate lost access.
        j.frames = File::open(j.folder.join("Gameplay.jsonl")).unwrap();
        g.journal = Some(j);
        g.advance(0.35);
        assert!(g.save_issue && g.time() > 0.28);
    }
}
