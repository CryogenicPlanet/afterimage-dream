//! Run-local replay data. No provider events, prompts or environment are logged.
use crate::game::Game;
use anyhow::{Context, Result};
use dream_layers::Depth;
use serde::Serialize;
use serde_json::{
    json,
    ser::{CompactFormatter, Formatter},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

impl Game {
    /// Show only observed leads the player can still raise with this guest.
    pub(crate) fn unused_leverage(&self, i: usize) -> Vec<&str> {
        let rooms = self
            .dream
            .mission()
            .clues
            .keys()
            .map(|s| (s.as_str(), s.as_str()));
        rooms
            .chain([
                ("witness", "witness"),
                ("observed", "opportunity"),
                ("tell", "tell"),
                ("memory/1", "memory_1"),
                ("memory/2", "memory_2"),
                ("memory/3", "memory_3"),
            ])
            .filter(|(key, tag)| {
                self.discovered(key) && !self.mind.cast[i].leverage.iter().any(|v| v == tag)
            })
            .map(|(_, tag)| tag)
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Platform {
    Macos,
    Windows,
    Other,
}

impl Platform {
    const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::Macos
    } else if cfg!(target_os = "windows") {
        Self::Windows
    } else {
        Self::Other
    };
}

fn resolve_runs_dir(
    platform: Platform,
    get: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> PathBuf {
    let var = |key| get(key).filter(|v| !v.is_empty());
    if let Some(dir) = var("VOWS_RUNS") {
        return PathBuf::from(dir);
    }
    match platform {
        Platform::Macos => {
            if let Some(home) = var("HOME") {
                return PathBuf::from(home)
                    .join("Library/Application Support/After the Vows GPUI/Runs");
            }
        }
        Platform::Windows => {
            for key in ["LOCALAPPDATA", "APPDATA"] {
                if let Some(base) = var(key) {
                    return PathBuf::from(base).join("After the Vows GPUI").join("Runs");
                }
            }
            if let Some(profile) = var("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("After the Vows GPUI")
                    .join("Runs");
            }
            return PathBuf::from("Runs");
        }
        Platform::Other => {}
    }
    if let Some(state) = var("XDG_STATE_HOME") {
        return PathBuf::from(state).join("after-the-vows/runs");
    }
    PathBuf::from(var("HOME").unwrap_or_default()).join(".local/state/after-the-vows/runs")
}

pub fn runs_dir() -> PathBuf {
    resolve_runs_dir(Platform::CURRENT, |key| std::env::var_os(key))
}

/// Match `serde_json::Value`'s `f32 -> f64` numeric representation while
/// streaming directly to bytes without building an intermediate DOM tree.
struct ValueFloatFormatter;
impl Formatter for ValueFloatFormatter {
    fn write_f32<W: ?Sized + Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        CompactFormatter.write_f64(writer, f64::from(value))
    }
}

fn write_json<T: Serialize + ?Sized>(buf: &mut Vec<u8>, value: &T) -> Result<()> {
    let mut ser = serde_json::Serializer::with_formatter(buf, ValueFloatFormatter);
    value.serialize(&mut ser)?;
    Ok(())
}

#[derive(Clone)]
struct CachedProp(Arc<CachedPropInner>);

struct CachedPropInner {
    prop: crate::data::Prop,
    json: Box<serde_json::value::RawValue>,
}

impl Serialize for CachedProp {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.0.json.serialize(s)
    }
}

#[derive(Serialize)]
struct LayerLayout {
    #[serde(skip)]
    seen_revision: u64,
    #[serde(skip)]
    emitted_revision: u64,
    props: Vec<CachedProp>,
    fixes: crate::scenery_edit::Edits,
    removed: Vec<CachedProp>,
    cuts: Vec<crate::data::Cut>,
    breaches: Vec<crate::hotel::breach::Breach>,
    balcony: bool,
    mirror_yaw: Option<f32>,
}

impl LayerLayout {
    fn matches(&self, g: &Game) -> bool {
        self.balcony == g.mood.balcony
            && self.mirror_yaw == g.set.mirror
            && self.fixes == g.mood.fixes
            && self.cuts == g.mood.cuts
            && self.breaches == g.mood.breaches
            && props_match(&self.props, &g.mood.props)
            && props_match(&self.removed, &g.mood.removed)
    }

    fn capture(g: &Game, revision: u64, previous: Option<&Self>) -> Result<Self> {
        let props = cache_props(
            &g.mood.props,
            previous.map_or(&[][..], |p| &p.props),
            previous.map_or(&[][..], |p| &p.removed),
        )?;
        let removed = cache_props(
            &g.mood.removed,
            previous.map_or(&[][..], |p| &p.removed),
            previous.map_or(&[][..], |p| &p.props),
        )?;
        Ok(Self {
            seen_revision: revision,
            emitted_revision: revision,
            props,
            fixes: g.mood.fixes.clone(),
            removed,
            cuts: g.mood.cuts.clone(),
            breaches: g.mood.breaches.clone(),
            balcony: g.mood.balcony,
            mirror_yaw: g.set.mirror,
        })
    }
}

fn props_match(cached: &[CachedProp], live: &[crate::data::Prop]) -> bool {
    cached.len() == live.len() && cached.iter().zip(live).all(|(c, p)| c.0.prop == *p)
}

fn cache_props(
    live: &[crate::data::Prop],
    primary: &[CachedProp],
    secondary: &[CachedProp],
) -> Result<Vec<CachedProp>> {
    let mut out = Vec::with_capacity(live.len());
    for (i, prop) in live.iter().enumerate() {
        let hit = primary
            .get(i)
            .filter(|c| c.0.prop == *prop)
            .or_else(|| primary.iter().chain(secondary).find(|c| c.0.prop == *prop));
        if let Some(cached) = hit {
            out.push(cached.clone());
        } else {
            // Store one validated JSON value with the immutable snapshot.
            // Reuse it when a sibling moves, is removed or is put back.
            let mut scratch = Vec::new();
            write_json(&mut scratch, prop)?;
            out.push(CachedProp(Arc::new(CachedPropInner {
                prop: prop.clone(),
                json: serde_json::value::RawValue::from_string(String::from_utf8(scratch)?)?,
            })));
        }
    }
    Ok(out)
}

struct Cast<'a>(&'a [crate::game::Person]);
impl Serialize for Cast<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|a| [a.pos.x, a.pos.y, a.yaw, a.gait]))
    }
}

#[derive(Serialize)]
struct PersonSample<'a> {
    activity: &'a str,
    fallen: bool,
    burning: bool,
    frozen: bool,
    collapse: f32,
    anxiety: i32,
    goal: Option<[f32; 2]>,
}

struct People<'a>(&'a [crate::game::Person]);
impl Serialize for People<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|a| PersonSample {
            activity: &a.activity,
            fallen: a.fallen,
            burning: a.burning(),
            frozen: a.frozen(),
            collapse: a.collapse,
            anxiety: a.anxiety,
            goal: a.route.first().map(|p| p.to_array()),
        }))
    }
}

struct Controls<'a>(&'a [crate::data::Prop]);
impl Serialize for Controls<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(
            self.0
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.mechanism.as_ref().map(|m| (i, m.brief()))),
        )
    }
}

#[derive(Serialize)]
struct AgentRow<'a> {
    seq: u64,
    elapsed: f32,
    time: f32,
    layer: Depth,
    #[serde(skip_serializing_if = "Option::is_none")]
    dreamer: Option<&'static str>,
    agent: &'a serde_json::Value,
}

#[derive(Serialize)]
struct RecordRow<'a> {
    seq: u64,
    elapsed: f32,
    layer: Depth,
    #[serde(skip_serializing_if = "Option::is_none")]
    dreamer: Option<&'static str>,
    time: f32,
    speaker: &'a str,
    event: &'a str,
    end: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SampleRow<'a> {
    seq: u64,
    elapsed: f32,
    #[serde(rename = "layout_id")]
    layout_id: u64,
    t: f32,
    ticks: i32,
    tension: i32,
    end: i32,
    layer: Depth,
    #[serde(skip_serializing_if = "Option::is_none")]
    dreamer: Option<&'static str>,
    goal: &'a str,
    train: Option<String>,
    time_scale: f64,
    ui_time: f32,
    x: f32,
    z: f32,
    yaw: f32,
    pitch: f32,
    eye: f32,
    projected_from: Option<[f32; 2]>,
    feet: f32,
    cast: Cast<'a>,
    present: &'a [bool],
    equipped: Option<&'a str>,
    stowed: bool,
    people: People<'a>,
    hits: u32,
    focus: Option<usize>,
    event: &'a str,
    camera_film: Option<crate::photograph::Film>,
    torn_hem: bool,
    queued: Vec<u32>,
    gravity: f32,
    weather: f32,
    precipitation: crate::environment::Shower,
    dark: bool,
    #[serde(skip_serializing_if = "<[crate::spotlight::Cue]>::is_empty")]
    spots: &'a [crate::spotlight::Cue],
    fire: Option<&'a crate::data::FireSite>,
    burned: f32,
    controls: Controls<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    environment: Option<&'a crate::environment::Environment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<&'a LayerLayout>,
}

const SCENES: usize = Depth::Memory as usize + crate::data::NAMES.len();
pub struct Journal {
    folder: PathBuf,
    opening: serde_json::Value,
    state: &'static str,
    shots: u32,
    owner: Option<usize>,
    clocks: [f32; SCENES],
    layouts: [Option<LayerLayout>; SCENES],
    environments: [Option<crate::environment::Environment>; SCENES],
    sequence: u64,
    frames: File,
    notes: File,
    buf: Vec<u8>,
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
        let mut dream = BufWriter::new(file("Dream.json")?);
        serde_json::to_writer_pretty(&mut dream, d)?;
        dream.flush()?;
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
            owner: game.set.memory.map(|w| w.owner),
            clocks: [0.; SCENES],
            layouts: Default::default(),
            environments: Default::default(),
            sequence: 0,
            notes,
            buf: Vec::with_capacity(4096),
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
        meta["memories"] = json!(&self.clocks[3..]);
        meta["elapsed"] = json!(self.clocks.iter().sum::<f32>());
        meta["seq"] = json!(self.sequence);
        meta["portraits"] = json!(self.shots);
        let bytes = serde_json::to_vec_pretty(&meta)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.folder)?;
        tmp.write_all(&bytes)?;
        tmp.flush()?;
        tmp.persist(self.folder.join("Run.json"))?;
        Ok(())
    }
    pub(crate) fn enter_scene(&mut self, owner: Option<usize>) {
        self.owner = owner;
    }
    fn stamp(&mut self, depth: Depth, clock: f32) -> f32 {
        let layer = &mut self.clocks[depth as usize + self.owner.unwrap_or_default()];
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
        let row = AgentRow {
            seq: self.sequence,
            elapsed,
            time: clock,
            layer: depth,
            dreamer: self.owner.map(|i| crate::data::NAMES[i]),
            agent: &agent,
        };
        self.append_serializable(&row)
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
        let row = RecordRow {
            seq: self.sequence,
            elapsed,
            layer: depth,
            dreamer: self.owner.map(|i| crate::data::NAMES[i]),
            time: clock,
            speaker: who,
            event: line,
            end: outcome,
        };
        self.append_serializable(&row)?;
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
        self.buf.clear();
        writeln!(
            &mut self.buf,
            "**{:02}:{:02} · {depth:?} · {}**  {}\n",
            s / 60,
            s % 60,
            escape(who),
            text
        )?;
        self.notes.write_all(&self.buf)?;
        if outcome != 0 && depth != Depth::Memory {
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
    fn append_serializable<T: Serialize>(&mut self, data: &T) -> Result<()> {
        // One complete line per write. Do not strand several seconds of
        // gameplay inside a user-space buffer if the process disappears.
        self.buf.clear();
        write_json(&mut self.buf, data)?;
        self.buf.push(b'\n');
        self.frames.write_all(&self.buf)?;
        Ok(())
    }
    pub fn sample(&mut self, g: &Game) -> Result<()> {
        let elapsed = self.stamp(g.set.depth, g.time());
        let revision = g.hotel.revision;
        let layer = g.scene_id() as usize;
        let camera = g.viewpoint();

        // Keep the *committed* pose and validated geometry. A proposed
        // action can be adjusted, and replaying a script later might yield a
        // different result. Subsequent samples refer to this revision by ID.
        // Skip duplicate layout dumps when instance motion (chairs, table
        // service) bumps `hotel.revision` without changing the committed layout.
        let (layout_id, next_layout) = match self.layouts[layer].as_ref() {
            Some(prev) if prev.seen_revision == revision => (prev.emitted_revision, None),
            Some(prev) if prev.matches(g) => (prev.emitted_revision, None),
            prev => (revision, Some(LayerLayout::capture(g, revision, prev)?)),
        };
        let new_environment = self.environments[layer].as_ref() != Some(&g.mood.environment);

        let row = SampleRow {
            seq: self.sequence,
            elapsed,
            layout_id,
            t: g.time(),
            ticks: g.r.ticks,
            tension: g.r.tension,
            end: g.r.outcome,
            layer: g.set.depth,
            dreamer: self.owner.map(|i| crate::data::NAMES[i]),
            goal: g.goal(),
            train: g.station_label(),
            time_scale: g.mood.time_scale,
            ui_time: g.ui_time(),
            x: camera.p.x,
            z: camera.p.y,
            yaw: camera.yaw,
            pitch: camera.pitch,
            eye: camera.eye,
            projected_from: g.excursion.as_ref().map(|_| g.camera.p.to_array()),
            feet: g.excursion.as_ref().map_or(g.feet, |e| e.feet),
            cast: Cast(&g.people),
            present: g.set.present.as_slice(),
            equipped: g.equipment.name(),
            stowed: g.equipment.stowed,
            people: People(&g.people[..crate::data::NAMES.len()]),
            hits: g.hits,
            focus: g.focus(),
            event: g.status(),
            camera_film: g.film_site().map(|_| g.set.film),
            torn_hem: g.people[0].hem_since.is_some(),
            queued: g.queue.ids(),
            gravity: g.mood.gravity,
            weather: g.mood.weather().snow(),
            precipitation: g.mood.weather(),
            dark: g.mood.dark,
            spots: &g.mood.spots,
            fire: g.mood.fire_site.as_ref(),
            burned: g.world.fire.damaged(),
            // Control state is independent of the geometry revision.
            controls: Controls(&g.mood.props),
            environment: new_environment.then_some(&g.mood.environment),
            layout: next_layout.as_ref(),
        };
        self.append_serializable(&row)?;

        if new_environment {
            let path = self.folder.join(match g.set.memory {
                Some(w) => format!("Environment-Memory-{}.json", w.room.host),
                None => format!("Environment-{:?}.json", g.set.depth),
            });
            g.mood.environment.save(g.hotel.seed, &path)?;
            self.environments[layer] = Some(g.mood.environment.clone());
        }
        if let Some(layout) = next_layout {
            self.layouts[layer] = Some(layout);
        } else if let Some(prev) = &mut self.layouts[layer] {
            prev.seen_revision = revision;
        }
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
        for _ in 0..(g.dream.program().at("portrait") as usize + 4) * 60 {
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
        assert!(torn["t"].as_f64().unwrap() >= f64::from(g.dream.program().at("portrait")) + 22.);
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
    fn personal_clocks_and_paths_survive_a_kick() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(1737325).unwrap();
        g.dives.loadout = crate::mastery::Loadout::staged(1);
        g.start();
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        for id in [0, 2] {
            crate::proof::face_guest(&mut g, id).unwrap();
            g.enter_dream().unwrap();
            g.advance(1.);
        }
        g.camera.p = g.vault_approach().unwrap();
        g.quick_effect("crack the safe").unwrap().unwrap();
        g.read_memory(g.set.memory.unwrap());
        g.r.ticks = g.r.deadline - 1;
        g.advance(0.25);
        assert_eq!(g.dives.depth(), 1);
        assert_eq!(status(&folder)["state"], "playing");
        g.wake().unwrap();
        g.advance(0.5);
        assert_eq!(g.notes.len(), 1);
        assert!(!g.save_issue);
        let data = rows(&folder);
        for guest in ["Mira", "Ada"] {
            assert!(data.iter().any(|line| line["dreamer"] == guest));
            assert!(
                folder
                    .join(format!("Environment-Memory-{guest}.json"))
                    .is_file()
            );
        }
        assert!(
            data.windows(2)
                .all(|p| p[0]["elapsed"].as_f64() <= p[1]["elapsed"].as_f64())
        );
        assert!(data.last().unwrap()["dreamer"].is_null());
        drop(g);
        assert_eq!(status(&folder)["state"], "closed");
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

    #[test]
    fn instance_motion_revision_churn_reuses_committed_layout_and_skips_unchanged_environment() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let j = Journal::create(dir.path(), &g, None).unwrap();
        let folder = j.folder.clone();
        g.journal = Some(j);
        g.save_frame();
        g.rule("blast({x:7.68,y:1.06,z:-4.85},2.2,1)", 0).unwrap();
        let rev_after_blast = g.hotel.revision;
        for _ in 0..45 {
            g.tick();
        }
        assert_ne!(g.hotel.revision, rev_after_blast);
        let log = rows(&folder);
        let samples: Vec<_> = log
            .iter()
            .filter(|r| r.get("layout_id").is_some())
            .collect();
        let layouts: Vec<_> = samples
            .iter()
            .filter(|r| r.get("layout").is_some())
            .collect();
        let envs: Vec<_> = samples
            .iter()
            .filter(|r| r.get("environment").is_some())
            .collect();
        // Initial layout + post-blast chair fall; motion-only revision bumps emit no duplicates.
        assert_eq!(layouts.len(), 2);
        // Environment never changed after initial sample.
        assert_eq!(envs.len(), 1);
        // Every sample's layout_id resolves to an emitted layout row.
        let known_ids: std::collections::BTreeSet<u64> = layouts
            .iter()
            .map(|r| r["layout_id"].as_u64().unwrap())
            .collect();
        for s in &samples {
            assert!(known_ids.contains(&s["layout_id"].as_u64().unwrap()));
        }
        // Check that toggling a door emits the new layout without duplicating unchanged environment.
        g.rule("alter('door.1', {hidden: true})", 0).unwrap();
        g.rule("alter('door.1', {hidden: false})", 0).unwrap();
        let log2 = rows(&folder);
        let layouts2: Vec<_> = log2.iter().filter(|r| r.get("layout").is_some()).collect();
        let envs2: Vec<_> = log2
            .iter()
            .filter(|r| r.get("environment").is_some())
            .collect();
        assert_eq!(layouts2.len(), 4);
        assert_eq!(envs2.len(), 1);
        assert_eq!(layouts2[2]["layout"]["fixes"]["door.1"]["hidden"], true);
        assert_eq!(layouts2[3]["layout"]["fixes"]["door.1"]["hidden"], false);

        // Moving a prop preserves exact serialized props (including cached siblings).
        g.rule(
            "craft('Relic',-10.5,-2.5,[box('wood',[0,.24,0],[.38,.48,.38])]);create('door',-10.5,2.5)",
            0,
        )
        .unwrap();
        g.rule("moveProp('door',-10.5,2.5,-10.5,3.3)", 0).unwrap();
        let log3 = rows(&folder);
        let last_layout = log3
            .iter()
            .rev()
            .find(|r| r.get("layout").is_some())
            .unwrap();
        assert_eq!(last_layout["layout"]["props"], json!(g.mood.props));
        assert_eq!(
            log3.iter()
                .filter(|r| r.get("environment").is_some())
                .count(),
            1
        );

        // An actual environment change emits both the row field and Environment-Hotel.json.
        g.rule("sky({haze:0.42})", 0).unwrap();
        let log4 = rows(&folder);
        let envs4: Vec<_> = log4
            .iter()
            .filter(|r| r.get("environment").is_some())
            .collect();
        assert_eq!(envs4.len(), 2);
        let saved: crate::environment::Environment =
            serde_json::from_slice(&fs::read(folder.join("Environment-Hotel.json")).unwrap())
                .unwrap();
        assert_eq!(saved.sky.haze, g.mood.environment.sky.haze);
        assert_eq!(saved.landscape.seed, Some(g.hotel.seed));
    }

    #[test]
    fn runs_dir_resolves_per_platform_and_respects_override() {
        fn lookup<'a>(
            pairs: &'a [(&'a str, &'a str)],
        ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        }

        assert_eq!(
            resolve_runs_dir(
                Platform::Windows,
                lookup(&[
                    ("VOWS_RUNS", "/custom/runs"),
                    ("LOCALAPPDATA", r"C:\Users\Alice\AppData\Local"),
                ]),
            ),
            PathBuf::from("/custom/runs")
        );
        assert_eq!(
            resolve_runs_dir(
                Platform::Macos,
                lookup(&[("VOWS_RUNS", ""), ("HOME", "/Users/alice")]),
            ),
            PathBuf::from("/Users/alice/Library/Application Support/After the Vows GPUI/Runs")
        );
        assert_eq!(
            resolve_runs_dir(
                Platform::Other,
                lookup(&[
                    ("XDG_STATE_HOME", "/var/lib/alice-state"),
                    ("HOME", "/home/alice"),
                ]),
            ),
            PathBuf::from("/var/lib/alice-state/after-the-vows/runs")
        );
        assert_eq!(
            resolve_runs_dir(
                Platform::Other,
                lookup(&[("XDG_STATE_HOME", ""), ("HOME", "/home/alice")]),
            ),
            PathBuf::from("/home/alice/.local/state/after-the-vows/runs")
        );
        assert_eq!(
            resolve_runs_dir(
                Platform::Windows,
                lookup(&[
                    ("LOCALAPPDATA", r"C:\Users\Alice\AppData\Local"),
                    ("APPDATA", r"C:\Users\Alice\AppData\Roaming"),
                ]),
            ),
            PathBuf::from(r"C:\Users\Alice\AppData\Local")
                .join("After the Vows GPUI")
                .join("Runs")
        );
        assert_eq!(
            resolve_runs_dir(
                Platform::Windows,
                lookup(&[("LOCALAPPDATA", ""), ("USERPROFILE", r"C:\Users\Alice")]),
            ),
            PathBuf::from(r"C:\Users\Alice")
                .join("AppData")
                .join("Local")
                .join("After the Vows GPUI")
                .join("Runs")
        );
    }
}
