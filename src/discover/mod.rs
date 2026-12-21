use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use crate::scan::{checked_metadata, path_key};

pub mod clients;
pub mod games;
#[cfg(any(windows, test))]
mod manifests;
#[cfg(windows)]
mod windows;

#[derive(Default)]
pub struct Libraries {
    pub roots: Vec<(&'static str, PathBuf)>,
    pub warnings: Vec<String>,
    seen: HashSet<PathBuf>,
    games: HashMap<PathBuf, games::Label>,
    trusted_apps: HashMap<String, HashSet<PathBuf>>,
    steam_apps: HashMap<String, HashSet<PathBuf>>,
    steam_libraries: HashSet<PathBuf>,
}

impl Libraries {
    pub fn discover(manual: &[PathBuf], automatic: bool) -> Self {
        let mut libraries = Self::default();
        if automatic {
            #[cfg(windows)]
            libraries.windows();
            #[cfg(target_os = "linux")]
            if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
                for folder in [
                    ".local/share/Steam",
                    ".steam/debian-installation",
                    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                    "snap/steam/common/.local/share/Steam",
                ] {
                    libraries.steam(&home.join(folder));
                }
            }
        }
        if automatic {
            libraries.trusted_apps = libraries.steam_apps.clone();
            libraries.other_clients();
            libraries.steam_libraries.extend(
                libraries
                    .roots
                    .iter()
                    .filter(|(source, _)| *source == "Steam")
                    .map(|(_, path)| path_key(path)),
            );
        }
        for path in manual {
            let path = if path.is_relative() {
                match env::current_dir() {
                    Ok(cwd) => cwd.join(path),
                    Err(e) => {
                        libraries.warn(path, e);
                        continue;
                    }
                }
            } else {
                path.clone()
            };
            match checked_metadata(&path) {
                Ok(meta) if meta.is_dir() && path.parent().is_some() => {
                    if checked_metadata(&path.join("steamapps")).is_ok_and(|m| m.is_dir()) {
                        libraries.steam(&path);
                    } else if path.ends_with("steamapps") {
                        libraries.steam(path.parent().unwrap());
                    } else if path.ends_with("steamapps/common") {
                        libraries.add("Steam", path);
                    } else {
                        libraries.add("Custom", path);
                    }
                }
                Ok(_) => libraries.warn(
                    &path,
                    "Choose a game or library folder below the drive root",
                ),
                Err(e) => libraries.warn(&path, e),
            }
        }
        libraries
    }

    fn add_game(
        &mut self,
        source: &'static str,
        path: PathBuf,
        name: Option<&str>,
        id: Option<&str>,
    ) {
        let key = path_key(&path);
        self.add(source, path);
        self.games
            .entry(key)
            .or_insert_with(|| games::Label::new(source, name, id));
    }

    fn warn(&mut self, path: &Path, error: impl std::fmt::Display) {
        self.warnings.push(format!("{} — {error}", path.display()));
    }

    // Missing defaults and stale launcher entries are normal.
    fn add(&mut self, source: &'static str, path: PathBuf) {
        // Launchers can mix slash styles. Give the Windows shell ordinary drive paths.
        #[cfg(windows)]
        let path: PathBuf = path.components().collect();
        if !path.is_absolute() || path.parent().is_none() || !self.seen.insert(path_key(&path)) {
            return;
        }
        match checked_metadata(&path) {
            Ok(meta) if meta.is_dir() => self.roots.push((source, path)),
            Err(e) if e.kind() != io::ErrorKind::NotFound => self.warn(&path, e),
            _ => {}
        }
    }

    fn read(&mut self, path: &Path) -> Option<Vec<u8>> {
        let result = (|| {
            const LIMIT: u64 = 8 * 1024 * 1024;
            let meta = checked_metadata(path)?;
            if !meta.is_file() || meta.len() > LIMIT {
                return Err(io::Error::other("Expected a manifest up to 8 MiB"));
            }
            let mut data = Vec::new();
            fs::File::open(path)?
                .take(LIMIT + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > LIMIT {
                return Err(io::Error::other("Manifest grew during scan"));
            }
            Ok(data)
        })();
        match result {
            Ok(data) => Some(data),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                self.warn(path, e);
                None
            }
        }
    }

    fn json(&mut self, path: &Path) -> Option<serde_json::Value> {
        let data = self.read(path)?;
        match serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data)) {
            Ok(value) => Some(value),
            Err(e) => {
                self.warn(path, e);
                None
            }
        }
    }

    fn steam(&mut self, base: &Path) {
        self.add("Steam", base.join("steamapps/common"));
        for file in [
            "steamapps/libraryfolders.vdf",
            "config/libraryfolders.vdf",
            "config/config.vdf",
        ] {
            let path = base.join(file);
            let Some(data) = self.read(&path) else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(&data) else {
                self.warn(&path, "Invalid UTF-8");
                continue;
            };
            match steam_paths(text, file == "config/config.vdf") {
                Ok(paths) => {
                    for (library, apps) in paths {
                        let common = library.join("steamapps/common");
                        for id in apps {
                            self.steam_apps
                                .entry(id)
                                .or_default()
                                .insert(path_key(&common));
                        }
                        self.add("Steam", common);
                    }
                }
                Err(e) => self.warn(&path, e),
            }
        }
    }
}

type LibraryApps = (PathBuf, Vec<String>);
fn steam_paths(text: &str, legacy: bool) -> Result<Vec<LibraryApps>, &'static str> {
    let doc = keyvalues_parser::parse(text.trim_start_matches('\u{feff}'))
        .map_err(|_| "Invalid Steam configuration")?;
    let mut fields = doc
        .value
        .get_obj()
        .ok_or("Expected Steam configuration object")?;
    if legacy {
        for section in ["Software", "Valve", "Steam"] {
            let Some(next) = fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(section))
                .and_then(|(_, v)| v.first()?.get_obj())
            else {
                return Ok(vec![]);
            };
            fields = next;
        }
    } else if !doc.key.eq_ignore_ascii_case("libraryfolders") {
        return Err("Expected LibraryFolders");
    }
    let mut paths = Vec::new();
    for (key, entries) in fields.iter() {
        let key = key.to_ascii_lowercase();
        let index = if legacy {
            key.strip_prefix("baseinstallfolder_")
        } else {
            Some(key.as_str())
        };
        if !index.is_some_and(|n| n.parse::<u32>().is_ok()) {
            continue;
        }
        for entry in entries {
            let path = entry
                .get_str()
                .or_else(|| entry.get_obj()?.get("path")?.first()?.get_str());
            if let Some(path) = path.filter(|p| Path::new(p).is_absolute()) {
                let ids = entry
                    .get_obj()
                    .and_then(|o| o.get("apps")?.first()?.get_obj())
                    .map(|apps| {
                        apps.keys()
                            .filter_map(|k| k.parse::<u32>().ok().map(|id| id.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                paths.push((PathBuf::from(path), ids));
            }
        }
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn discovers_old_and_new_noncontiguous_steam_libraries() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let primary = root.join("Steam");
        let new = root.join("New games");
        let old = root.join("Old");
        let legacy = root.join("Legacy");
        for path in [&new, &old, &legacy] {
            fs::create_dir_all(path.join("steamapps/common/Game/Redist")).unwrap();
            fs::write(
                path.join("steamapps/common/Game/Redist/dxsetup.exe"),
                b"data",
            )
            .unwrap();
        }
        fs::create_dir_all(primary.join("steamapps")).unwrap();
        fs::create_dir_all(primary.join("config")).unwrap();
        let quote = |path: &Path| serde_json::to_string(path).unwrap();
        fs::write(
            primary.join("steamapps/libraryfolders.vdf"),
            format!(
                r#"
            "LibraryFolders" {{
                "1" {}
                "5" {{ "path" {} "apps" {{ "123" "5" }} }}
                "7" {{ "path" {} }}
                "8" {{ "path" "relative" }}
            }}"#,
                quote(&old),
                quote(&new),
                quote(&new)
            ),
        )
        .unwrap();
        fs::write(primary.join("config/config.vdf"),format!(r#"
            "InstallConfigStore" {{ "Software" {{ "Valve" {{ "Steam" {{ "BaseInstallFolder_9" {} }} }} }} }}"#,quote(&legacy))).unwrap();
        let result = crate::run(std::slice::from_ref(&primary), false);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(result.roots.len(), 3);
        assert_eq!(result.files.len(), 3);
        assert!(result.files.iter().all(|file| file.source == "Steam"));
        assert!(!primary.join("steamapps/common").exists());
    }

    #[test]
    fn broken_configuration_keeps_primary_library() {
        let root = tempdir().unwrap();
        fs::create_dir_all(root.path().join("steamapps/common")).unwrap();
        fs::write(root.path().join("steamapps/libraryfolders.vdf"), "bad {").unwrap();
        let result = crate::run(&[root.path().into()], false);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.roots.len(), 1);
    }
}
