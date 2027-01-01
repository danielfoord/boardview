//! Where an installed KiCad has its libraries and settings, and what the variables in its tables stand for.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The version whose files BoardView writes.
const VERSION: &str = "10.0";

#[derive(Clone, Debug, Default)]
pub struct Places {
    /// The folder with `sym-lib-table`, for all projects. It is there once KiCad was started.
    pub config: Option<PathBuf>,
    /// The folder with `symbols` and `footprints`, as KiCad installs it.
    pub share: Option<PathBuf>,
    vars: HashMap<String, String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn config() -> Option<PathBuf> {
    let own = std::env::var_os("KICAD_CONFIG_HOME").map(PathBuf::from);
    let base = own.or_else(|| {
        Some(if cfg!(target_os = "macos") {
            home()?.join("Library/Preferences/kicad")
        } else if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?).join("kicad")
        } else {
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(home()?.join(".config")))?.join("kicad")
        })
    })?;
    Some(base.join(VERSION))
}

/// The first is the one to use. Trials set one of their own.
fn shares() -> Vec<PathBuf> {
    if let Some(own) = std::env::var_os("BOARDVIEW_KICAD") {
        return vec![own.into()];
    }
    let mut all = Vec::new();
    if cfg!(target_os = "macos") {
        let app = "Applications/KiCad/KiCad.app/Contents/SharedSupport";
        all.push(Path::new("/").join(app));
        all.extend(home().map(|h| h.join(app)));
    } else if cfg!(windows) {
        for (var, within) in [("ProgramFiles", "KiCad"), ("LOCALAPPDATA", "Programs/KiCad")] {
            all.extend(std::env::var_os(var).map(|d| PathBuf::from(d).join(within).join(VERSION).join("share/kicad")));
        }
    } else {
        all.extend(["/usr/share/kicad", "/usr/local/share/kicad"].map(PathBuf::from));
    }
    all
}

fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

impl Places {
    /// `own` is where BoardView keeps libraries that it has fetched, for those without KiCad.
    pub fn find(own: Option<PathBuf>) -> Self {
        let share = shares().into_iter().chain(own).find(|s| s.join("symbols").is_dir() || s.join("footprints").is_dir());
        let documents = std::env::var_os("KICAD_DOCUMENTS_HOME").map(PathBuf::from).or_else(|| Some(home()?.join("Documents/KiCad")));
        Self::with(config(), share, documents.map(|d| d.join(VERSION)), |name| std::env::var(name).ok())
    }

    fn with(config: Option<PathBuf>, share: Option<PathBuf>, documents: Option<PathBuf>, env: impl Fn(&str) -> Option<String>) -> Self {
        let mut vars = HashMap::new();
        let mut set = |name: &str, base: &Option<PathBuf>, within: &str| {
            if let Some(base) = base {
                vars.insert(name.to_string(), slashes(&base.join(within)));
            }
        };
        for (name, within) in [("SYMBOL", "symbols"), ("FOOTPRINT", "footprints"), ("3DMODEL", "3dmodels"), ("TEMPLATE", "template")] {
            set(&format!("KICAD10_{name}_DIR"), &share, within);
        }
        set("KICAD10_3RD_PARTY", &documents, "3rdparty");
        set("KICAD_USER_TEMPLATE_DIR", &documents, "template");
        // Those that the user has set in KiCad, and then those of the system.
        let common = config.as_ref().and_then(|c| std::fs::read(c.join("kicad_common.json")).ok()).and_then(|t| serde_json::from_slice::<serde_json::Value>(&t).ok());
        for (name, value) in common.iter().filter_map(|c| c["environment"]["vars"].as_object()).flatten() {
            vars.extend(value.as_str().map(|v| (name.clone(), v.to_string())));
        }
        let names: Vec<String> = vars.keys().cloned().collect();
        vars.extend(names.into_iter().filter_map(|n| Some((n.clone(), env(&n)?))));
        Places { config, share, vars }
    }

    #[cfg(test)]
    pub fn of(config: Option<PathBuf>, share: Option<PathBuf>) -> Self {
        Self::with(config, share, None, |_| None)
    }

    /// Whether it came with KiCad.
    pub fn is_kicads(&self, path: &Path) -> bool {
        let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
        self.share.as_ref().is_some_and(|share| real(path).starts_with(real(share)))
    }

    /// Those of older versions stand for what this one has, as in KiCad.
    fn var(&self, name: &str, env: impl Fn(&str) -> Option<String>) -> Option<String> {
        let now = || {
            let rest = name.strip_prefix("KICAD")?.trim_start_matches(|c: char| c.is_ascii_digit());
            self.vars.get(&format!("KICAD10{rest}")).cloned()
        };
        self.vars.get(name).cloned().or_else(|| env(name)).or_else(now).or_else(|| if name == "KISYSMOD" { self.vars.get("KICAD10_FOOTPRINT_DIR").cloned() } else { None })
    }

    /// The path of a library. `project` is the folder that the table is used in.
    pub fn expand(&self, uri: &str, project: Option<&Path>) -> Result<PathBuf, String> {
        let (mut out, mut rest) = (String::new(), uri);
        while let Some((at, end)) = [("${", "}"), ("$(", ")")].iter().filter_map(|(open, close)| Some((rest.find(open)?, *close))).min() {
            let Some(len) = rest[at..].find(end) else { break };
            let name = &rest[at + 2..at + len];
            let value = if name == "KIPRJMOD" { project.map(slashes) } else { self.var(name, |n| std::env::var(n).ok()) };
            out += &rest[..at];
            out += &value.ok_or_else(|| format!("BoardView doesn't know what {} stands for. KiCad has it under Preferences ▸ Configure Paths.", &rest[at..=at + len]))?;
            rest = &rest[at + len + 1..];
        }
        out += rest;
        if out.contains("://") {
            return Err("It is on the network, and BoardView can't read that yet.".into());
        }
        let path = PathBuf::from(out);
        Ok(match project {
            Some(project) if path.is_relative() => project.join(path),
            _ => path,
        })
    }

    /// How a table names a path: from the project if it is in there, or from KiCad's own folders. One for all projects has no `project`.
    pub fn uri(&self, path: &Path, project: Option<&Path>) -> String {
        if let Some(within) = project.and_then(|p| path.strip_prefix(p).ok()) {
            return format!("${{KIPRJMOD}}/{}", slashes(within));
        }
        let from = ["KICAD10_SYMBOL_DIR", "KICAD10_FOOTPRINT_DIR", "KICAD10_3RD_PARTY"].iter().find_map(|name| Some((name, path.strip_prefix(self.vars.get(*name)?).ok()?)));
        from.map_or_else(|| slashes(path), |(name, within)| format!("${{{name}}}/{}", slashes(within)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(common: &str) -> (Places, PathBuf) {
        let dir = std::env::temp_dir().join(format!("boardview-places-{}-{}", common.len(), std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kicad_common.json"), common).unwrap();
        let env = |name: &str| (name == "KICAD10_FOOTPRINT_DIR").then(|| "/mine/footprints".to_string());
        let it = Places::with(Some(dir.clone()), Some("/kicad".into()), Some("/docs".into()), env);
        (it, dir)
    }

    #[test]
    fn variables_stand_for_kicads_folders_the_users_and_those_of_the_system() {
        let (it, dir) = places(r#"{"environment": {"vars": {"PARTS": "/team/parts", "KICAD10_SYMBOL_DIR": "/other/symbols"}}}"#);
        let lamp = Path::new("/lamp");
        let to = |uri: &str| it.expand(uri, Some(lamp)).unwrap();
        assert_eq!(to("${KIPRJMOD}/a b/parts.kicad_sym"), Path::new("/lamp/a b/parts.kicad_sym"));
        assert_eq!(to("${KICAD10_SYMBOL_DIR}/Device.kicad_sym"), Path::new("/other/symbols/Device.kicad_sym"));
        assert_eq!(to("$(KICAD8_FOOTPRINT_DIR)/R.pretty"), Path::new("/mine/footprints/R.pretty"));
        assert_eq!(to("${KISYSMOD}/R.pretty"), Path::new("/mine/footprints/R.pretty"));
        assert_eq!(to("${PARTS}/${KICAD10_TEMPLATE_DIR}"), Path::new("/team/parts//kicad/template"));
        assert_eq!(to("own.pretty"), Path::new("/lamp/own.pretty"));
        assert!(it.expand("${NOBODY_KNOWS}/a", None).unwrap_err().contains("${NOBODY_KNOWS}"));
        assert!(it.expand("https://x/a", None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_library_in_the_project_is_named_from_there() {
        let (it, dir) = places("{}");
        let lamp = Some(Path::new("/lamp"));
        assert_eq!(it.uri(Path::new("/lamp/parts.kicad_sym"), None), "/lamp/parts.kicad_sym");
        assert_eq!(it.uri(Path::new("/lamp/lib/parts.kicad_sym"), lamp), "${KIPRJMOD}/lib/parts.kicad_sym");
        assert_eq!(it.uri(Path::new("/kicad/symbols/Device.kicad_sym"), lamp), "${KICAD10_SYMBOL_DIR}/Device.kicad_sym");
        assert_eq!(it.uri(Path::new("/team/parts.pretty"), lamp), "/team/parts.pretty");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
