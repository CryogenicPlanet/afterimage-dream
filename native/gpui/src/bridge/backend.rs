//! Explicit provider selection. No arbitrary CLI arguments, shell evaluation
//! or login-shell startup when launched from Finder.
use super::{Channel, PathBuf, Result, bail, env};
use std::ffi::{OsStr, OsString};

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

/// Preserve existing absolute entries before adding common app launchers.
/// The bridge changes directory, so relative entries (including an empty
/// PATH component meaning ".") would resolve differently in every scene.
pub fn search_path(inherited: Option<&OsStr>, home: Option<&OsStr>) -> OsString {
    let mut paths = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_absolute() && !paths.contains(&p) && env::join_paths([&p]).is_ok() {
            paths.push(p)
        }
    };
    if let Some(path) = inherited {
        env::split_paths(path).for_each(&mut add);
    }
    if let Some(root) = home {
        let home = PathBuf::from(root);
        for sub in [
            ".local/bin",
            ".vite-plus/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ] {
            add(home.join(sub));
        }
    }
    for path in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        add(path.into());
    }
    env::join_paths(paths).expect("validated executable paths")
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
}
