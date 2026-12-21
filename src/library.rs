//! Local measurements and optional snapshots. An offline record is display-only.
use crate::{
    Control, DuplicateReport, Game, checked_metadata,
    discover::{clients::source, games::group},
    path_key,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn days(timestamp: u64) -> u64 {
    now().saturating_sub(timestamp) / 86400
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Info {
    #[serde(skip)]
    pub steam_target: bool,
    #[serde(skip)]
    pub directory_id: Option<(u64, u64)>,
    #[serde(skip)]
    pub scanned_modified: Option<SystemTime>,
    #[serde(skip)]
    pub registered_game: bool,
    pub locales: Vec<String>,
    pub version: Option<String>,
    pub last_played: Option<u64>,
    pub folder_created: Option<i64>,
    pub folder_modified: Option<i64>,
    pub bytes: Option<u64>,
    pub partial: bool,
    pub saves: bool,
    pub mods: bool,
    pub volume: String,
    pub key: String,
    pub last_seen: u64,
    pub observed: u64,
    #[serde(skip)]
    pub offline: bool,
    #[serde(skip)]
    pub running: bool,
    #[serde(skip)]
    pub cover: Option<PathBuf>,
    #[serde(skip)]
    pub fingerprint: Option<[u8; 32]>,
}

/// Exact filesystem timestamps shown in UTC, including dates before the Unix epoch.
pub fn format_timestamp(timestamp: Option<i64>) -> Option<String> {
    chrono::DateTime::from_timestamp(timestamp?, 0)
        .map(|date| date.format("%Y-%m-%d %H:%M:%S UTC").to_string())
}

impl Info {
    pub(crate) fn from_folder(path: &Path) -> Self {
        let Ok(meta) = checked_metadata(path) else {
            return Self::default();
        };
        let stamp = |time: SystemTime| chrono::DateTime::<chrono::Utc>::from(time).timestamp();
        Self {
            scanned_modified: meta.modified().ok(),
            folder_created: meta.created().ok().map(stamp),
            folder_modified: meta.modified().ok().map(stamp),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Drive {
    pub root: PathBuf,
    pub label: String,
    pub free: u64,
    pub total: u64,
    pub id: Option<String>,
}
#[cfg(windows)]
fn volume_id(root: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    let path: Vec<_> = root.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = [0u16; 64];
    // SAFETY: null-terminated mount name, writable output of the supplied length.
    if unsafe { GetVolumeNameForVolumeMountPointW(path.as_ptr(), buffer.as_mut_ptr(), 64) } == 0 {
        return None;
    }
    String::from_utf16(&buffer[..buffer.iter().position(|x| *x == 0)?]).ok()
}
#[cfg(target_os = "linux")]
fn volume_id(root: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let dev = fs::metadata(root).ok()?.dev();
    for entry in fs::read_dir("/dev/disk/by-uuid").ok()?.flatten() {
        if fs::metadata(entry.path()).is_ok_and(|m| m.rdev() == dev) {
            return entry.file_name().into_string().ok();
        }
    }
    None
}
pub fn drives() -> Vec<Drive> {
    let Ok(list) = sysinfo::Disks::new_with_refreshed_list() else {
        return vec![];
    };
    let mut result = vec![];
    for disk in &list {
        let root = disk.mount_point().to_owned();
        if disk.total_space() == 0 || !root.is_absolute() {
            continue;
        }
        result.push(Drive {
            id: volume_id(&root),
            label: format!(
                "{}  {} · {:?}{}",
                root.display(),
                disk.name().to_string_lossy(),
                disk.kind(),
                if disk.is_removable() {
                    " · removable"
                } else {
                    ""
                }
            ),
            root,
            total: disk.total_space(),
            free: disk.available_space(),
        })
    }
    result.sort_by_key(|d| std::cmp::Reverse(d.root.components().count()));
    result
}
pub fn processes() -> Result<Vec<PathBuf>, String> {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System, UpdateKind};
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_processes(ProcessRefreshKind::nothing().with_exe(UpdateKind::Always)),
    )
    .map_err(|e| e.to_string())?;
    Ok(system
        .processes()
        .values()
        .filter_map(|p| p.exe().map(path_key))
        .collect())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub title: String,
    pub source: String,
    pub id: Option<String>,
    pub path: PathBuf,
    pub folder_title: bool,
    pub volume: String,
    pub info: Info,
}
impl Snapshot {
    fn game(&self) -> Game {
        Game {
            title: self.title.clone(),
            source: source(&self.source),
            id: self.id.clone(),
            path: self.path.clone(),
            folder_title: self.folder_title,
            evidence: None,
            info: Info {
                steam_target: false,
                offline: true,
                running: false,
                cover: None,
                fingerprint: None,
                ..self.info.clone()
            },
        }
    }
}

impl DuplicateReport {
    pub fn games(&self) -> impl Iterator<Item = &Game> {
        self.groups
            .iter()
            .flat_map(|g| &g.installs)
            .chain(&self.unmatched)
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub deep: bool,
    pub compare: bool,
    pub remember: bool,
    pub observe: bool,
    pub covers: bool,
    pub snapshots: Vec<Snapshot>,
    pub activity: HashMap<String, u64>,
}
impl Options {
    // Re-find a saved manual library at a new mount point. Only use roots
    // explicitly retained in Folders. Offline records never become cleanup targets.
    pub fn remap(
        &self,
        paths: &mut [PathBuf],
        assigned: &mut [(String, PathBuf)],
        disks: &[Drive],
    ) {
        if !self.remember {
            return;
        }
        for path in paths {
            let Some(saved) = self
                .snapshots
                .iter()
                .find(|s| s.path.starts_with(&*path) && !s.info.volume.is_empty())
            else {
                continue;
            };
            let Some(d) = disks.iter().find(|d| d.id.as_ref() == Some(&saved.volume)) else {
                continue;
            };
            let Ok(relative) = path.strip_prefix(&saved.info.volume) else {
                continue;
            };
            let current = d.root.join(relative);
            if current != *path && checked_metadata(&current).is_ok_and(|m| m.is_dir()) {
                for (_, p) in assigned.iter_mut().filter(|(_, p)| p == path) {
                    *p = current.clone();
                }
                *path = current;
            }
        }
    }
    pub fn analyze(&mut self, report: &mut DuplicateReport, disks: &[Drive], ctrl: &Control) {
        let matches = report
            .groups
            .iter()
            .flat_map(|g| g.installs.iter().map(|i| i.path.clone()))
            .collect::<std::collections::HashSet<_>>();
        let mut games: Vec<_> = std::mem::take(&mut report.groups)
            .into_iter()
            .flat_map(|g| g.installs)
            .chain(std::mem::take(&mut report.unmatched))
            .collect();
        let active = processes().unwrap_or_else(|err| {
            report
                .warnings
                .push(format!("Running game check unavailable — {err}"));
            vec![]
        });
        let mut current = vec![];
        for g in &mut games {
            if !ctrl.visit(&g.path) {
                return;
            }
            let disk = disks.iter().find(|d| g.path.starts_with(&d.root));
            let key = path_key(&g.path);
            let volume = disk.and_then(|d| d.id.as_ref());
            let info = &mut g.info;
            info.volume = disk
                .map(|d| d.root.display().to_string())
                .unwrap_or_default();
            info.key = if let (Some(d), Some(id)) = (disk, volume) {
                format!(
                    "{}|{}",
                    id,
                    path_key(g.path.strip_prefix(&d.root).unwrap()).display()
                )
            } else {
                key.display().to_string()
            };
            info.last_seen = now();
            info.running = active.iter().any(|exe| exe.starts_with(&key));
            if self.observe {
                if info.running {
                    self.activity.insert(info.key.clone(), now());
                }
                info.observed = self.activity.get(&info.key).copied().unwrap_or_default();
            }
            if self.covers
                && g.source == "Steam"
                && let Some(id) = g.id.as_deref().and_then(|id| id.parse::<u32>().ok())
            {
                info.cover = report
                    .roots
                    .iter()
                    .filter_map(|p| {
                        p.ends_with("steamapps/common")
                            .then(|| p.ancestors().nth(2))
                            .flatten()
                    })
                    .flat_map(|base| {
                        let cache = base.join("appcache/librarycache");
                        [
                            cache.join(format!("{id}_library_600x900.jpg")),
                            cache.join(format!("{id}/library_600x900.jpg")),
                            cache.join(format!("{id}_header.jpg")),
                        ]
                    })
                    .find(|p| {
                        checked_metadata(p).is_ok_and(|m| m.is_file() && m.len() < 4 * 1024 * 1024)
                    });
            }
            let matching = matches.contains(&g.path);
            measure(
                &g.path,
                info,
                self.deep || self.compare,
                self.compare && matching,
                ctrl,
            );
            if info.partial {
                report
                    .warnings
                    .push(format!("Incomplete measurement — {}", g.path.display()))
            }
            if self.remember
                && let Some(id) = volume
            {
                current.push(Snapshot {
                    title: g.title.clone(),
                    source: g.source.into(),
                    id: g.id.clone(),
                    path: g.path.clone(),
                    folder_title: g.folder_title,
                    volume: id.clone(),
                    info: info.clone(),
                });
            }
        }
        if self.remember {
            self.snapshots.retain(|s| {
                !disks.iter().any(|d| d.id.as_ref() == Some(&s.volume))
                    && !games.iter().any(|g| g.info.key == s.info.key)
            });
            games.extend(self.snapshots.iter().map(Snapshot::game));
            self.snapshots.extend(current);
        }
        (report.groups, report.unmatched) = group(games);
    }
}

fn measure(root: &Path, info: &mut Info, deep: bool, hash: bool, ctrl: &Control) {
    let mut stack = vec![root.to_owned()];
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    while let Some(dir) = stack.pop() {
        if !ctrl.visit(&dir) {
            return;
        }
        let Ok(entries) = checked_metadata(&dir).and_then(|_| fs::read_dir(&dir)) else {
            info.partial = true;
            continue;
        };
        for item in entries {
            if !ctrl.proceed() {
                return;
            }
            let Ok(item) = item else {
                info.partial = true;
                continue;
            };
            let name = item.file_name().to_string_lossy().to_ascii_lowercase();
            info.saves |= matches!(
                name.as_str(),
                "saves" | "save" | "saved" | "savegames" | "savegame" | "saved games"
            ) || name.ends_with(".sav");
            info.mods |= matches!(
                name.as_str(),
                "mods" | "mod" | "bepinex" | "reshade-shaders" | "plugins" | "modloader"
            ) || name.ends_with(".asi");
            if !deep {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                info.partial = true;
                continue;
            };
            if crate::scan::is_link(&meta) {
                info.partial = true;
                continue;
            }
            if meta.is_dir() {
                if dir.file_name().is_some_and(|n| {
                    matches!(
                        n.to_string_lossy().to_ascii_lowercase().as_str(),
                        "locales" | "localization" | "localisation" | "languages" | "lang"
                    )
                }) && (2..=8).contains(&name.len())
                    && name
                        .chars()
                        .all(|ch| ch.is_ascii_alphabetic() || ch == '-' || ch == '_')
                    && !info.locales.contains(&name)
                    && info.locales.len() < 32
                {
                    info.locales.push(name);
                }
                stack.push(item.path())
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
                if hash {
                    files.insert(item.path(), meta.len());
                }
            }
        }
    }
    if deep {
        info.bytes = Some(total)
    }
    if hash && !info.partial && !files.is_empty() {
        let mut sum = Sha256::new();
        for (path, len) in files {
            if !ctrl.visit(&path) {
                return;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes();
            sum.update((relative.len() as u64).to_le_bytes());
            sum.update(relative);
            sum.update(len.to_le_bytes());
            let Ok(bytes) = crate::extras::digest(&path, ctrl) else {
                info.partial = true;
                return;
            };
            sum.update(bytes);
        }
        info.fingerprint = Some(sum.finalize().into());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_dates_match_metadata_and_survive_saved_snapshots() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Game Jolt Games/Orbit");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("play.exe"), b"game").unwrap();
        let modified = fs::metadata(&folder)
            .unwrap()
            .modified()
            .ok()
            .map(|time| chrono::DateTime::<chrono::Utc>::from(time).timestamp());
        let report = crate::find_duplicates(&[folder.parent().unwrap().into()], false);
        let info = &report.unmatched[0].info;
        assert_eq!(info.folder_modified, modified);
        let created = fs::metadata(&folder)
            .unwrap()
            .created()
            .ok()
            .map(|time| chrono::DateTime::<chrono::Utc>::from(time).timestamp());
        assert_eq!(info.folder_created, created);
        let restored: Info = serde_json::from_slice(&serde_json::to_vec(info).unwrap()).unwrap();
        assert_eq!(restored.folder_created, info.folder_created);
        assert_eq!(restored.folder_modified, info.folder_modified);
        let old: Info = serde_json::from_str("{}").unwrap();
        assert!(old.folder_created.is_none() && old.folder_modified.is_none());
        assert!(
            Info::from_folder(&root.path().join("absent"))
                .folder_created
                .is_none()
        );
        assert_eq!(
            format_timestamp(Some(946684800)).as_deref(),
            Some("2000-01-01 00:00:00 UTC")
        );
        assert_eq!(
            format_timestamp(Some(-1)).as_deref(),
            Some("1969-12-31 23:59:59 UTC")
        );
        assert_eq!(format_timestamp(None), None);
        assert_eq!(format_timestamp(Some(i64::MAX)), None);
    }

    #[test]
    fn remembers_distinct_volumes_at_same_path_and_replaces_on_return() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Game Jolt Games");
        let game = folder.join("Orbit");
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(game.join("play.exe"), b"game").unwrap();
        let mut opt = Options {
            remember: true,
            deep: true,
            ..Default::default()
        };
        let scan = |opt: &mut Options, id: &str| {
            let mut r = crate::find_duplicates(std::slice::from_ref(&folder), false);
            let disk = Drive {
                id: Some(id.to_owned()),
                root: root.path().to_owned(),
                ..Default::default()
            };
            opt.analyze(&mut r, &[disk], &Control::default());
            r
        };
        let first = scan(&mut opt, "a");
        assert_eq!(first.unmatched[0].source, "Game Jolt");
        assert_eq!(first.unmatched[0].info.bytes, Some(4));
        assert!(first.unmatched[0].info.mods);
        let moved = tempfile::tempdir().unwrap();
        let new = moved.path().join("Game Jolt Games");
        fs::create_dir(&new).unwrap();
        let mut paths = [folder.clone()];
        let mut assigned = [("Game Jolt".into(), folder.clone())];
        opt.remap(
            &mut paths,
            &mut assigned,
            &[Drive {
                root: moved.path().into(),
                id: Some("a".into()),
                ..Default::default()
            }],
        );
        assert_eq!(paths[0], new);
        assert_eq!(assigned[0].1, new);
        let mut opt: Options = serde_json::from_slice(&serde_json::to_vec(&opt).unwrap()).unwrap();
        for id in ["b", "a", "a"] {
            let r = scan(&mut opt, id);
            assert_eq!(r.examined, 1);
            assert_eq!(r.groups[0].installs.len(), 2);
            assert_eq!(
                r.games()
                    .filter(|g| g.info.offline && g.evidence.is_none() && !g.info.steam_target)
                    .count(),
                1
            );
        }
    }
    #[test]
    fn checks_content_across_clients_and_reports_save_and_locale_hints() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = ["Game Jolt Games", "itch/apps"].map(|d| temp.path().join(d));
        for p in &dirs {
            fs::create_dir_all(p.join("Orbit/locales/es")).unwrap();
            fs::write(p.join("Orbit/start.exe"), b"1").unwrap();
            fs::write(p.join("Orbit/slot.sav"), b"2").unwrap();
        }
        for same in [true, false] {
            let mut r = crate::find_duplicates(&dirs, false);
            Options {
                compare: true,
                ..Default::default()
            }
            .analyze(&mut r, &[], &Control::default());
            let games = &r.groups[0].installs;
            assert_eq!(games[1].source, "itch.io");
            assert!(games[0].info.saves && games[0].info.locales == ["es"]);
            assert!(games[0].info.fingerprint.is_some());
            assert_eq!(games[0].info.fingerprint == games[1].info.fingerprint, same);
            fs::write(dirs[0].join("Orbit/start.exe"), b"3").unwrap();
        }
    }
}
