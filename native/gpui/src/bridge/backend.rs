//! Explicit provider selection. No arbitrary CLI arguments, shell evaluation
//! or login-shell startup when launched from Finder.
use super::{Channel, PathBuf, Result, bail, env};
use std::ffi::{OsStr, OsString};
#[cfg(any(target_os = "windows", test))]
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Luna,
    Terra,
    Sonnet,
}
impl Model {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "luna" | "gpt-6-luna" => Ok(Self::Luna),
            "terra" | "gpt-6.1-terra" => Ok(Self::Terra),
            "sonnet" => Ok(Self::Sonnet),
            _ => bail!("Choose luna, terra or sonnet for a model"),
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Luna => "gpt-6-luna",
            Self::Terra => "gpt-6.1-terra",
            Self::Sonnet => "sonnet",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Models {
    architect: Model,
    guests: Model,
}
impl Default for Models {
    fn default() -> Self {
        Self::DEFAULT
    }
}
impl Models {
    pub const DEFAULT: Self = Self::all(Model::Terra);
    pub const MIXED: Self = Self {
        architect: Model::Luna,
        guests: Model::Terra,
    };
    pub const fn all(model: Model) -> Self {
        Self {
            architect: model,
            guests: model,
        }
    }
    pub fn choose(
        pair: Option<&str>,
        architect: Option<&str>,
        guests: Option<&str>,
    ) -> Result<Self> {
        let mut models = match pair {
            None | Some("codex") => Self::default(),
            Some(value) => Self::all(Model::parse(value)?),
        };
        if let Some(value) = architect {
            models.architect = Model::parse(value)?;
        }
        if let Some(value) = guests {
            models.guests = Model::parse(value)?;
        }
        Ok(models)
    }
    pub fn for_channel(self, who: Channel) -> Model {
        if who == Channel::Architect {
            self.architect
        } else {
            self.guests
        }
    }
}

fn add_unique(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_absolute() && !paths.contains(&path) && env::join_paths([&path]).is_ok() {
        paths.push(path);
    }
}

#[cfg(not(target_os = "windows"))]
fn search_path_unix(
    inherited: Option<&OsStr>,
    home: Option<&OsStr>,
    include_homebrew: bool,
) -> OsString {
    let mut paths = Vec::new();
    if let Some(path) = inherited {
        for entry in env::split_paths(path) {
            add_unique(&mut paths, entry);
        }
    }
    if let Some(root) = home.filter(|v| !v.is_empty()) {
        let home = PathBuf::from(root);
        for sub in [
            ".local/bin",
            ".vite-plus/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ] {
            add_unique(&mut paths, home.join(sub));
        }
    }
    if include_homebrew {
        add_unique(&mut paths, PathBuf::from("/opt/homebrew/bin"));
    }
    for path in ["/usr/local/bin", "/usr/bin", "/bin"] {
        add_unique(&mut paths, PathBuf::from(path));
    }
    env::join_paths(paths).expect("validated executable paths")
}

#[cfg(any(target_os = "windows", test))]
fn is_windows_absolute(path: &Path) -> bool {
    if cfg!(target_os = "windows") {
        return path.is_absolute();
    }
    let raw = path.to_string_lossy();
    let bytes = raw.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/'))
        || raw.starts_with(r"\\")
}

#[cfg(any(target_os = "windows", test))]
fn windows_launcher_dirs(
    home: Option<&OsStr>,
    user_profile: Option<&OsStr>,
    appdata: Option<&OsStr>,
    local_appdata: Option<&OsStr>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push = |p: PathBuf| {
        if is_windows_absolute(&p) && !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    for root in [home, user_profile]
        .into_iter()
        .flatten()
        .filter(|v| !v.is_empty())
    {
        let root = PathBuf::from(root);
        for [first, second] in [
            [".local", "bin"],
            [".vite-plus", "bin"],
            [".bun", "bin"],
            [".volta", "bin"],
            [".cargo", "bin"],
        ] {
            push(root.join(first).join(second));
        }
    }
    if let Some(roaming) = appdata.filter(|v| !v.is_empty()) {
        push(PathBuf::from(roaming).join("npm"));
    }
    if let Some(local) = local_appdata.filter(|v| !v.is_empty()) {
        push(PathBuf::from(local).join("Programs"));
    }
    dirs
}

/// Preserve existing absolute entries before adding common app launchers.
/// The bridge changes directory, so relative entries (including an empty
/// PATH component meaning ".") would resolve differently in every scene.
pub fn search_path(inherited: Option<&OsStr>, home: Option<&OsStr>) -> OsString {
    #[cfg(target_os = "windows")]
    {
        let mut paths = Vec::new();
        if let Some(path) = inherited {
            for entry in env::split_paths(path) {
                add_unique(&mut paths, entry);
            }
        }
        let user_profile = env::var_os("USERPROFILE");
        let appdata = env::var_os("APPDATA");
        let local_appdata = env::var_os("LOCALAPPDATA");
        for dir in windows_launcher_dirs(
            home,
            user_profile.as_deref(),
            appdata.as_deref(),
            local_appdata.as_deref(),
        ) {
            add_unique(&mut paths, dir);
        }
        env::join_paths(paths).expect("validated executable paths")
    }
    #[cfg(not(target_os = "windows"))]
    {
        search_path_unix(inherited, home, cfg!(target_os = "macos"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_codex_roles_default_to_terra() {
        for preset in [None, Some("codex"), Some("terra")] {
            let m = Models::choose(preset, None, None).unwrap();
            assert_eq!(m.for_channel(Channel::Architect), Model::Terra);
            assert_eq!(m.for_channel(Channel::Guest(1)), Model::Terra);
        }
        assert_eq!(
            Models::choose(None, Some("luna"), None).unwrap(),
            Models::MIXED
        );
    }
    #[test]
    fn overrides_are_per_role() {
        let m = Models::choose(Some("sonnet"), Some("luna"), None).unwrap();
        assert_eq!(m.for_channel(Channel::Guest(2)), Model::Sonnet);
        assert_eq!(m.for_channel(Channel::Architect), Model::Luna);
        assert!(Models::choose(None, None, Some("--extra")).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn finder_path_includes_user_launchers_without_pwd() {
        let path = search_path(
            Some("/usr/bin::/bin:.".as_ref()),
            Some("/Users/Example User".as_ref()),
        );
        let dirs: Vec<_> = env::split_paths(&path).collect();
        assert_eq!(dirs[0], PathBuf::from("/usr/bin"));
        assert!(dirs.iter().all(|p| p.is_absolute()));
        assert!(dirs.contains(&PathBuf::from("/Users/Example User/.vite-plus/bin")));
        assert_eq!(dirs.iter().filter(|p| p.as_os_str() == "/bin").count(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn linux_search_path_adds_standard_dirs_without_homebrew() {
        let path = search_path_unix(
            Some("/usr/local/bin:.:".as_ref()),
            Some("/home/alice".as_ref()),
            false,
        );
        let dirs: Vec<_> = env::split_paths(&path).collect();
        assert_eq!(dirs[0], PathBuf::from("/usr/local/bin"));
        assert!(dirs.iter().all(|p| p.is_absolute()));
        assert!(dirs.contains(&PathBuf::from("/home/alice/.local/bin")));
        assert!(dirs.contains(&PathBuf::from("/usr/bin")));
        assert!(dirs.contains(&PathBuf::from("/bin")));
        assert!(!dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
    }
    #[test]
    fn windows_launcher_dirs_include_profile_npm_and_local_programs() {
        let dirs = windows_launcher_dirs(
            Some(OsStr::new("relative\\ignored")),
            Some(OsStr::new(r"C:\Users\Alice")),
            Some(OsStr::new(r"C:\Users\Alice\AppData\Roaming")),
            Some(OsStr::new(r"C:\Users\Alice\AppData\Local")),
        );
        assert!(dirs.iter().all(|p| is_windows_absolute(p)));
        assert!(dirs.contains(&PathBuf::from(r"C:\Users\Alice").join(".local").join("bin")));
        assert!(dirs.contains(&PathBuf::from(r"C:\Users\Alice").join(".cargo").join("bin")));
        assert!(dirs.contains(&PathBuf::from(r"C:\Users\Alice\AppData\Roaming").join("npm")));
        assert!(dirs.contains(&PathBuf::from(r"C:\Users\Alice\AppData\Local").join("Programs")));
    }
}
