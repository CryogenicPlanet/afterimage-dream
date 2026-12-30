//! Bounded, versioned local persistence for contract mastery progress.
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const SCHEMA_VERSION: u32 = 1;
const MAX_WINS: usize = 64;
const MAX_ID_LEN: usize = 64;
const MAX_FILE_BYTES: u64 = 16 * 1024;

/// Only the best clean return per guest matters. Stable names keep older
/// profiles valid if a cast is reordered. No clue text or answers go to disk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct Returns(BTreeMap<String, u8>);

impl Returns {
    pub fn bring_back(&mut self, name: &str, depth: usize) {
        debug_assert!((1..=3).contains(&depth));
        let best = self.0.entry(name.to_owned()).or_default();
        *best = (*best).max(depth as u8);
    }

    pub fn merge(&mut self, other: &Self) {
        for (name, &depth) in &other.0 {
            self.bring_back(name, usize::from(depth));
        }
    }

    fn at_least(&self, depth: u8) -> usize {
        self.0.values().filter(|&&best| best >= depth).count()
    }

    fn valid(&self) -> bool {
        self.0.len() <= MAX_WINS
            && self
                .0
                .iter()
                .all(|(id, depth)| is_valid_id(id) && (1..=3).contains(depth))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Sedative {
    #[default]
    Light,
    Sustained,
    Deep,
}
impl Sedative {
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Sustained => "Sustained",
            Self::Deep => "Deep",
        }
    }
    pub fn layers(self) -> usize {
        match self {
            Self::Light => 1,
            Self::Sustained => 2,
            Self::Deep => 3,
        }
    }
    pub fn seconds(self) -> i32 {
        match self {
            Self::Light => 60,
            Self::Sustained => 90,
            Self::Deep => 120,
        }
    }
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Light => Some(Self::Sustained),
            Self::Sustained => Some(Self::Deep),
            Self::Deep => None,
        }
    }
    pub fn staged(rank: u8) -> Self {
        match rank {
            0 => Self::Light,
            1 => Self::Sustained,
            2 => Self::Deep,
            _ => unreachable!("validated rehearsal rank"),
        }
    }
}

/// A rank is permission to equip a sedative at the briefing. Switching
/// contracts or restarting never silently arms the strongest dose.
#[derive(Clone, Copy, Default)]
pub(crate) struct Loadout {
    unlocked: Sedative,
    selected: Sedative,
}
impl Loadout {
    pub fn from_career(career: &Career) -> Self {
        Self {
            unlocked: career.unlocked(),
            ..Self::default()
        }
    }
    pub fn staged(rank: u8) -> Self {
        let selected = Sedative::staged(rank);
        Self {
            unlocked: selected,
            selected,
        }
    }
    pub fn selected(self) -> Sedative {
        self.selected.min(self.unlocked)
    }
    pub fn unlocked(self) -> Sedative {
        self.unlocked
    }
    pub fn equip(&mut self, choice: Sedative) -> bool {
        if choice > self.unlocked {
            return false;
        }
        self.selected = choice;
        true
    }
    pub fn cycle(&mut self) {
        let next = self
            .selected
            .next()
            .filter(|&s| s <= self.unlocked)
            .unwrap_or_default();
        self.equip(next);
    }
}

struct Goal {
    dose: Sedative,
    contracts: usize,
    guests: usize,
    depth: u8,
}
const GOALS: [Goal; 2] = [
    Goal {
        dose: Sedative::Sustained,
        contracts: 2,
        guests: 2,
        depth: 1,
    },
    Goal {
        dose: Sedative::Deep,
        contracts: 3,
        guests: 4,
        depth: 2,
    },
];

#[derive(Deserialize)]
struct Header {
    schema: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CareerFile {
    schema: u32,
    won: Vec<String>,
    #[serde(default)]
    returns: Returns,
}

#[derive(Serialize)]
struct CareerOut<'a> {
    schema: u32,
    won: &'a BTreeSet<String>,
    returns: &'a Returns,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Career {
    file: Option<PathBuf>,
    won: BTreeSet<String>,
    returns: Returns,
    preserve_disk: bool,
    dirty: bool,
    pub warning: Option<String>,
}

impl Career {
    pub(crate) fn open(file: Option<PathBuf>) -> Self {
        let Some(path) = file else {
            return Self::default();
        };
        match read_disk(&path) {
            Ok(record) => {
                let (won, returns) = record.unwrap_or_default();
                Self {
                    file: Some(path),
                    won,
                    returns,
                    ..Self::default()
                }
            }
            Err(reason) => Self {
                file: Some(path),
                preserve_disk: true,
                warning: Some(unsaved_warning(&reason)),
                ..Self::default()
            },
        }
    }

    fn reached(&self, goal: &Goal) -> bool {
        self.won.len() >= goal.contracts && self.returns.at_least(goal.depth) >= goal.guests
    }
    fn next_goal(&self) -> Option<&'static Goal> {
        GOALS.iter().find(|goal| !self.reached(goal))
    }
    pub fn unlocked(&self) -> Sedative {
        GOALS
            .iter()
            .take_while(|goal| self.reached(goal))
            .last()
            .map(|goal| goal.dose)
            .unwrap_or_default()
    }
    pub fn progress(&self) -> Option<String> {
        let goal = self.next_goal()?;
        Some(format!(
            "{}   ·   {}/{} missions   ·   {}/{} dreamers at depth {}",
            goal.dose.name(),
            self.won.len().min(goal.contracts),
            goal.contracts,
            self.returns.at_least(goal.depth).min(goal.guests),
            goal.guests,
            goal.depth
        ))
    }
    #[cfg(test)]
    fn win(&mut self, id: &str) {
        self.complete(id, &Returns::default());
    }
    pub fn complete(&mut self, id: &str, returned: &Returns) {
        let id = id.trim();
        if !is_valid_id(id) {
            return;
        }
        let added =
            !self.won.contains(id) && self.won.len() < MAX_WINS && self.won.insert(id.to_owned());
        let before = self.returns.clone();
        self.returns.merge(returned);
        if !added && self.returns == before && !self.dirty {
            return;
        }
        let Some(path) = self.file.clone() else {
            return;
        };
        if self.preserve_disk {
            self.warning
                .get_or_insert_with(|| unsaved_warning("existing profile preserved"));
            return;
        }
        match save_merged(&path, &mut self.won, &mut self.returns) {
            Ok(()) => {
                self.dirty = false;
                self.warning = None;
            }
            Err((preserve, reason)) => {
                self.preserve_disk |= preserve;
                self.dirty = true;
                self.warning = Some(unsaved_warning(&reason));
            }
        }
    }
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_LEN && id.trim() == id && !id.chars().any(char::is_control)
}

fn unsaved_warning(reason: &str) -> String {
    format!("Progress is unsaved ({reason}).")
}

fn lock_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".lock");
    PathBuf::from(os)
}

fn read_disk(path: &Path) -> Result<Option<(BTreeSet<String>, Returns)>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("read failed: {e}")),
    };
    if !meta.file_type().is_file() {
        return Err("profile is not a regular file".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err("profile exceeds size limit".into());
    }
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("open failed: {e}")),
    };
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("read failed: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("profile exceeds size limit".into());
    }
    if let Ok(h) = serde_json::from_slice::<Header>(&bytes)
        && h.schema != SCHEMA_VERSION
    {
        return Err(format!("unsupported profile v{}", h.schema));
    }
    let parsed: CareerFile = serde_json::from_slice(&bytes)
        .map_err(|_| "corrupt or unrecognized profile".to_string())?;
    if parsed.schema != SCHEMA_VERSION {
        return Err(format!("unsupported profile v{}", parsed.schema));
    }
    if !parsed.returns.valid()
        || parsed.won.len() > MAX_WINS
        || !parsed.won.iter().all(|id| is_valid_id(id))
    {
        return Err("profile entries out of bounds".into());
    }
    Ok(Some((parsed.won.into_iter().collect(), parsed.returns)))
}

fn open_lock(path: &Path) -> Result<File, String> {
    let lp = lock_path(path);
    if let Ok(m) = fs::symlink_metadata(&lp)
        && !m.file_type().is_file()
    {
        return Err("lock path is not a regular file".into());
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let lock = opts
        .open(&lp)
        .map_err(|e| format!("lock open failed: {e}"))?;
    #[cfg(unix)]
    let _ = lock.set_permissions(fs::Permissions::from_mode(0o600));
    let started = std::time::Instant::now();
    wait_for_writer(path, &lock, || {
        std::thread::sleep(std::time::Duration::from_millis(2));
        started.elapsed()
    })?;
    Ok(lock)
}

// Do not hold up the result screen for a stalled writer. A queue of winners
// publishing new profiles can share one extra interval, even on slow disks.
fn wait_for_writer(
    path: &Path,
    lock: &File,
    mut pause: impl FnMut() -> std::time::Duration,
) -> Result<(), String> {
    use std::{fs::TryLockError, time::Duration};
    const WAIT: Duration = Duration::from_millis(180);
    let mut elapsed = Duration::ZERO;
    let mut budget = WAIT;
    let mut initial = None;
    // Only observe atomic replacements on contention. The actual merge
    // always reads again under the lock and reports any profile errors.
    let snapshot = || read_disk(path).ok().flatten();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => return Ok(()),
            Err(TryLockError::Error(e)) => return Err(format!("lock failed: {e}")),
            Err(TryLockError::WouldBlock) => {
                let before = initial.get_or_insert_with(snapshot);
                if elapsed >= budget {
                    if budget != WAIT || snapshot().is_none_or(|now| Some(&now) == before.as_ref())
                    {
                        return Err("profile is in use".into());
                    }
                    budget += WAIT;
                }
                elapsed = pause();
            }
        }
    }
}

fn save_merged(
    path: &Path,
    won: &mut BTreeSet<String>,
    returns: &mut Returns,
) -> Result<(), (bool, String)> {
    let io_err = |msg: String| (false, msg);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut dirs = fs::DirBuilder::new();
    #[cfg(unix)]
    dirs.mode(0o700);
    dirs.recursive(true)
        .create(parent)
        .map_err(|e| io_err(format!("dir create failed: {e}")))?;
    let lock = open_lock(path).map_err(io_err)?;

    let (mut unchanged, (mut merged, mut received)) = match read_disk(path) {
        Ok(None) => (false, Default::default()),
        Ok(Some(disk)) => (true, disk),
        Err(reason) => return Err((true, reason)),
    };
    for id in won.iter() {
        if merged.len() >= MAX_WINS {
            break;
        }
        unchanged &= !merged.insert(id.clone());
    }
    let on_disk = received.clone();
    received.merge(returns);
    if !received.valid() {
        return Err((true, "profile entries out of bounds".into()));
    }
    *returns = received;
    if unchanged && *returns == on_disk {
        *won = merged;
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| io_err(format!("temp file failed: {e}")))?;
    #[cfg(unix)]
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|e| io_err(format!("chmod failed: {e}")))?;
    serde_json::to_writer_pretty(
        tmp.as_file_mut(),
        &CareerOut {
            schema: SCHEMA_VERSION,
            won: &merged,
            returns,
        },
    )
    .map_err(|e| io_err(format!("encode failed: {e}")))?;
    writeln!(tmp.as_file_mut())
        .and_then(|()| tmp.as_file_mut().flush())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|e| io_err(format!("write failed: {e}")))?;
    // Escaping can expand valid IDs. Never replace a profile with a file the
    // same reader would reject on the next launch.
    let size = tmp
        .as_file()
        .metadata()
        .map_err(|e| io_err(format!("stat failed: {e}")))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(io_err("profile exceeds size limit".into()));
    }
    tmp.persist(path)
        .map_err(|e| io_err(format!("persist failed: {}", e.error)))?;
    // The replacement is visible. The next winner can merge while the
    // directory sync completes.
    drop(lock);
    #[cfg(unix)]
    let _ = File::open(parent).and_then(|dir| dir.sync_all());
    *won = merged;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn wins_alone_never_unlock_deeper_sedation() {
        let mut career = Career::open(None);
        assert_eq!(career.won.len(), 0);
        assert!(career.warning.is_none());

        career.win("");
        career.win("   ");
        career.win("bad\nid");
        assert_eq!(career.won.len(), 0);

        career.win("contract-a");
        assert_eq!(career.won.len(), 1);
        career.win("contract-a");
        assert_eq!(career.won.len(), 1);

        career.win("contract-b");
        assert_eq!(career.won.len(), 2);
        career.win("contract-c");
        assert_eq!(career.won.len(), 3);
        assert_eq!(career.unlocked(), Sedative::Light);
        assert!(career.warning.is_none());
    }

    #[test]
    fn old_wins_need_training_and_a_new_round_starts_light() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Mastery.json");
        fs::write(&path, br#"{"schema":1,"won":["A","B"]}"#).unwrap();
        let open = || Career::open(Some(path.clone()));
        let mut a = open();
        assert_eq!(a.unlocked(), Sedative::Light);
        let mut evidence = Returns::default();
        evidence.bring_back("Ada", 1);
        a.complete("A", &evidence);
        a.complete("A", &evidence);
        assert_eq!(open().unlocked(), Sedative::Light);
        evidence.bring_back("Mira", 1);
        a.complete("B", &evidence);
        assert_eq!(open().unlocked(), Sedative::Sustained);

        let mut b = open();
        let mut returning = Returns::default();
        for name in ["Nico", "Mira", "Ada"] {
            returning.bring_back(name, 2);
        }
        returning.bring_back("Nico", 1);
        a.complete("C", &returning);
        assert_eq!(open().unlocked(), Sedative::Sustained);
        // A concurrent run's completion merges both the old win and each
        // dreamer's deepest successful recovery, even on a repeated mission.
        evidence.bring_back("Julian", 2);
        b.complete("B", &evidence);
        let trained = open();
        assert_eq!(trained.unlocked(), Sedative::Deep);
        assert!(trained.progress().is_none());
        let mut dose = Loadout::from_career(&trained);
        assert_eq!(dose.selected(), Sedative::Light);
        for expected in [Sedative::Sustained, Sedative::Deep, Sedative::Light] {
            dose.cycle();
            assert_eq!(dose.selected(), expected);
        }
    }

    #[test]
    fn unreadable_save_cannot_replace_a_good_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Mastery.json");
        let good = br#"{"schema":1,"won":["A"]}"#;
        fs::write(&path, good).unwrap();
        let mut wins = BTreeSet::new();
        let mut gifts = Returns::default();
        for n in 0..MAX_WINS {
            let key = format!("{n:02}{}", "\\".repeat(MAX_ID_LEN - 2));
            wins.insert(key.clone());
            gifts.bring_back(&key, 1);
        }
        assert!(save_merged(&path, &mut wins, &mut gifts).is_err());
        assert_eq!(fs::read(&path).unwrap(), good);
    }

    #[test]
    fn persistent_round_trip_permissions_and_idempotency() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile/mastery.json");

        let mut career = Career::open(Some(path.clone()));
        assert_eq!(career.won.len(), 0);
        assert!(career.warning.is_none());
        assert!(!path.exists());

        career.win("first");
        assert_eq!(career.won.len(), 1);
        assert!(career.warning.is_none());
        assert!(path.is_file());

        #[cfg(unix)]
        {
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let lock_mode = fs::metadata(lock_path(&path)).unwrap().permissions().mode() & 0o777;
            assert_eq!(lock_mode, 0o600);
        }

        let before = fs::read(&path).unwrap();
        career.win("first");
        assert_eq!(fs::read(&path).unwrap(), before);

        let mut reopened = Career::open(Some(path.clone()));
        assert_eq!(reopened.won.len(), 1);
        assert!(reopened.warning.is_none());
        reopened.win("first");
        assert_eq!(reopened.won.len(), 1);
        reopened.win("second");
        reopened.win("third");
        assert_eq!(reopened.won.len(), 3);

        let final_load = Career::open(Some(path));
        assert_eq!(final_load.unlocked(), Sedative::Light);
        assert_eq!(final_load.won.len(), 3);
        assert!(final_load.warning.is_none());
    }

    #[test]
    fn preserves_corrupt_unknown_and_oversized_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let cases: &[(&str, Vec<u8>)] = &[
            ("corrupt.json", b"{not valid json".to_vec()),
            (
                "future.json",
                br#"{"schema":99,"contracts":["a"]}"#.to_vec(),
            ),
            (
                "extra.json",
                br#"{"schema":1,"won":["a"],"future":true}"#.to_vec(),
            ),
            (
                "invalid_id.json",
                br#"{"schema":1,"won":["ok","bad\nentry"]}"#.to_vec(),
            ),
            ("oversized.json", vec![b' '; (MAX_FILE_BYTES + 32) as usize]),
        ];

        for (name, raw) in cases {
            let path = dir.path().join(name);
            fs::write(&path, raw).unwrap();

            let mut career = Career::open(Some(path.clone()));
            assert_eq!(career.won.len(), 0, "case {name}");
            let warn = career.warning.as_deref().expect("warning expected");
            assert!(warn.contains("unsaved"), "case {name}: {warn}");

            career.win("session-win");
            assert_eq!(career.won.len(), 1, "case {name}");
            assert!(career.warning.as_deref().unwrap().contains("unsaved"));
            assert_eq!(fs::read(&path).unwrap(), *raw, "clobbered {name}");
        }
    }

    #[test]
    fn preserves_profile_corrupted_mid_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mastery.json");

        let mut career = Career::open(Some(path.clone()));
        career.win("first");
        assert!(career.warning.is_none());

        let foreign = br#"{"schema":2,"won":["first","second"]}"#;
        fs::write(&path, foreign).unwrap();

        career.win("third");
        assert_eq!(career.won.len(), 2);
        assert!(career.warning.as_deref().unwrap().contains("unsaved"));
        assert_eq!(fs::read(&path).unwrap(), foreign);
    }

    #[test]
    fn busy_profile_warns_but_the_round_still_credits_the_win() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mastery.json");
        let mut career = Career::open(Some(path.clone()));
        let lock = open_lock(&path).unwrap();
        career.win("alpha");
        assert_eq!(career.won.len(), 1);
        assert!(career.warning.as_deref().unwrap().contains("unsaved"));
        drop(lock);
        career.win("beta");
        assert_eq!(Career::open(Some(path)).won.len(), 2);
    }

    #[test]
    fn only_an_advancing_profile_earns_one_extra_wait() {
        use std::time::Duration;
        for (progress, release) in [(false, false), (true, false), (true, true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("mastery.json");
            let mut writer = Some(open_lock(&path).unwrap());
            let next = OpenOptions::new()
                .read(true)
                .write(true)
                .open(lock_path(&path))
                .unwrap();
            let mut pauses = 0;
            let result = wait_for_writer(&path, &next, || {
                pauses += 1;
                assert!(pauses <= 2);
                if progress {
                    fs::write(&path, format!(r#"{{"schema":1,"won":["{pauses}"]}}"#)).unwrap();
                }
                if release && pauses == 2 {
                    drop(writer.take());
                }
                Duration::from_millis(180 * pauses)
            });
            assert_eq!(result.is_ok(), release);
            assert_eq!(pauses, if progress { 2 } else { 1 });
        }
    }

    #[test]
    fn concurrent_runs_merge_without_losing_wins() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mastery.json");

        let mut a = Career::open(Some(path.clone()));
        let mut b = Career::open(Some(path.clone()));
        a.win("alpha");
        b.win("beta");

        let merged = Career::open(Some(path.clone()));
        assert_eq!(merged.won.len(), 2);
        assert!(merged.won.contains("alpha"));
        assert!(merged.won.contains("beta"));
        assert!(merged.warning.is_none());

        let mut handles = Vec::new();
        for idx in 0..8 {
            let p = path.clone();
            handles.push(thread::spawn(move || {
                let mut c = Career::open(Some(p));
                c.win(&format!("parallel-{idx}"));
                assert!(c.warning.is_none(), "{:?}", c.warning);
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let reloaded = Career::open(Some(path));
        assert!(reloaded.warning.is_none());
        assert_eq!(reloaded.won.len(), 10);
        for idx in 0..8 {
            assert!(reloaded.won.contains(&format!("parallel-{idx}")));
        }
    }

    #[test]
    fn unwritable_destination_warns_and_bounds_stay_valid() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        let blocked_path = blocker.join("mastery.json");

        let mut blocked = Career::open(Some(blocked_path));
        assert!(blocked.warning.is_none());
        fs::write(&blocker, b"not a directory").unwrap();

        blocked.win("first");
        assert_eq!(blocked.won.len(), 1);
        assert!(blocked.warning.as_deref().unwrap().contains("unsaved"));

        let bounded_path = dir.path().join("bounded.json");
        let mut bounded = Career::open(Some(bounded_path.clone()));
        for idx in 0..(MAX_WINS + 10) {
            bounded.win(&format!("c-{idx:03}"));
        }
        assert_eq!(bounded.unlocked(), Sedative::Light);
        assert_eq!(bounded.won.len(), MAX_WINS);
        assert!(bounded.warning.is_none());
        assert_eq!(Career::open(Some(bounded_path)).won.len(), MAX_WINS);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_profile() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.json");
        let link = dir.path().join("link.json");
        fs::write(&target, br#"{"schema":1,"won":["a"]}"#).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let mut career = Career::open(Some(link));
        assert_eq!(career.won.len(), 0);
        assert!(career.warning.as_deref().unwrap().contains("unsaved"));
        career.win("b");
        assert_eq!(fs::read(&target).unwrap(), br#"{"schema":1,"won":["a"]}"#);
    }
}
