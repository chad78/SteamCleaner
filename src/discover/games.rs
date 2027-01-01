//! Read-only inventory. Deliberately separate from Installer and its recycle operation.
use super::Libraries;
use crate::scan::{checked_metadata, is_link, path_key};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Game {
    pub title: String,
    pub source: &'static str,
    pub id: Option<String>,
    pub path: PathBuf,
    pub folder_title: bool,
    pub info: crate::library::Info,
    /// Evidence from local launcher data, which may be stale or ambiguous.
    pub evidence: Option<&'static str>,
}

#[derive(Debug)]
pub struct GameGroup {
    pub title: String,
    pub reason: &'static str,
    pub installs: Vec<Game>,
}

#[derive(Default, Debug)]
pub struct DuplicateReport {
    pub examined: usize,
    pub groups: Vec<GameGroup>,
    pub unmatched: Vec<Game>,
    pub warnings: Vec<String>,
    pub roots: Vec<PathBuf>,
}

#[derive(Clone)]
pub(super) struct Label {
    source: &'static str,
    name: Option<String>,
    id: Option<String>,
    evidence: Option<&'static str>,
    steam_target: bool,
    version: Option<String>,
    last_played: Option<u64>,
}

impl Label {
    pub(super) fn new(source: &'static str, name: Option<&str>, id: Option<&str>) -> Self {
        let clean = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Self {
            source,
            name: clean(name),
            id: clean(id),
            evidence: None,
            steam_target: false,
            version: None,
            last_played: None,
        }
    }
}

pub fn find_duplicates(manual: &[PathBuf], automatic: bool) -> DuplicateReport {
    inventory(manual, automatic, &[], &crate::Control::default())
}
pub fn inventory(
    manual: &[PathBuf],
    automatic: bool,
    assigned: &[(String, PathBuf)],
    control: &crate::Control,
) -> DuplicateReport {
    let mut libs = Libraries::discover(manual, automatic);
    for (name, dir) in assigned {
        let source = super::clients::source(name);
        if source == "Playnite"
            && dir
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            libs.playnite(dir);
            continue;
        }
        if source == "Steam" && checked_metadata(&dir.join("steamapps")).is_ok_and(|m| m.is_dir()) {
            // Already discovered through the ordinary library parser.
            libs.steam(dir);
            continue;
        }
        if let Some((label, _)) = libs
            .roots
            .iter_mut()
            .find(|(_, root)| path_key(root) == path_key(dir))
        {
            *label = source
        } else {
            libs.add(source, dir.clone())
        }
    }

    #[cfg(windows)]
    if automatic {
        for drive in super::windows::local_drives() {
            libs.drive_libraries(&drive);
        }
    }
    libs.collect_games(control)
}

impl Libraries {
    #[cfg(any(windows, test))]
    fn drive_libraries(&mut self, drive: &Path) {
        // Recognize conventional library layouts without walking unrelated drive contents.
        for base in [
            "",
            "Steam",
            "SteamLibrary",
            "Games/SteamLibrary",
            "Games/Steam",
        ] {
            self.add("Steam", drive.join(base).join("steamapps/common"));
        }
        for (source, base) in [
            ("Game Jolt", "gamejolt-games"),
            ("Game Jolt", "game-jolt-games"),
            ("Game Jolt", "GameJolt Games"),
            ("Game Jolt", "Game Jolt Games"),
            ("itch.io", "itch/apps"),
            ("Xbox / Game Pass", "XboxGames"),
            ("Riot Games", "Riot Games"),
            ("Amazon Games", "Amazon Games/Library"),
            ("Heroic", "Games/Heroic"),
            ("Epic Games", "Epic Games"),
            ("Epic Games", "EpicGames"),
            ("EA / Origin", "EA Games"),
            ("EA / Origin", "Origin Games"),
            ("GOG Galaxy", "GOG Games"),
            ("GOG Galaxy", "GOG Galaxy/Games"),
            ("Ubisoft Connect", "Ubisoft Game Launcher/games"),
            ("Nexon", "Nexon/Library"),
        ] {
            self.add(source, drive.join(base));
        }
    }

    #[cfg(test)]
    fn inventory(self) -> DuplicateReport {
        self.collect_games(&crate::Control::default())
    }
    fn collect_games(mut self, control: &crate::Control) -> DuplicateReport {
        let mut found = BTreeMap::new();
        let roots = std::mem::take(&mut self.roots);
        for (source, path) in &roots {
            if !control.visit(path) {
                break;
            }
            if let Some(label) = self.games.get(&path_key(path)).cloned() {
                self.record(&mut found, path, label);
                continue;
            }
            let entries = self.entries(path);
            if (*source == "Custom" || matches!(*source, "Game Jolt" | "itch.io" | "Standalone"))
                && looks_like_game(&entries)
            {
                self.record(&mut found, path, Label::new(source, None, None));
                continue;
            }
            let source = if *source == "Custom" {
                super::clients::guess(path)
            } else {
                *source
            };
            let mut manifests = BTreeMap::new();
            if source == "Steam"
                && let Some(apps) = path.parent()
            {
                for acf in self.entries(apps) {
                    let file = name(&acf).to_ascii_lowercase();
                    if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
                        continue;
                    }
                    let Some(bytes) = self.read(&acf) else {
                        continue;
                    };
                    if let Some((dir, label)) = steam_game(&bytes) {
                        let mut label = label;
                        if !label
                            .id
                            .as_ref()
                            .is_some_and(|id| file == format!("appmanifest_{id}.acf"))
                        {
                            self.warn(&acf, "App ID and manifest name disagree");
                            continue;
                        }
                        let listed = label.id.as_ref().and_then(|id| self.steam_apps.get(id));
                        label.steam_target = listed.is_some_and(|roots| {
                            roots.len() == 1 && roots.contains(&path_key(path))
                        }) && label
                            .id
                            .as_ref()
                            .is_some_and(|id| self.trusted_apps.contains_key(id));
                        label.evidence = Some(if let Some(roots) = listed {
                            if roots.len() > 1 {
                                "Multiple Steam records"
                            } else if roots.contains(&path_key(path)) {
                                "Steam lists this copy"
                            } else {
                                "Steam lists another library"
                            }
                        } else if self.steam_libraries.contains(&path_key(path)) {
                            "Steam library and manifest"
                        } else {
                            "Steam manifest only"
                        });
                        manifests.insert(path_key(&path.join(dir)), label);
                    } else {
                        self.warn(&acf, "Invalid Steam app manifest");
                    }
                }
            }
            for child in entries {
                if !control.proceed() {
                    break;
                }
                if !game_folder(&child)
                    || !fs::symlink_metadata(&child).is_ok_and(|m| m.is_dir() && !is_link(&m))
                {
                    continue;
                }
                let key = path_key(&child);
                let label = self
                    .games
                    .get(&key)
                    .cloned()
                    .or_else(|| manifests.remove(&key))
                    .unwrap_or_else(|| Label::new(source, None, None));
                self.record(&mut found, &child, label);
            }
        }
        let mut physical = HashSet::new();
        let games: Vec<_> = found
            .into_values()
            .filter_map(|mut game| {
                game.info.directory_id = physical_id(&game.path);
                game.info
                    .directory_id
                    .is_none_or(|id| physical.insert(id))
                    .then_some(game)
            })
            .collect();
        let examined = games.len();
        let (groups, unmatched) = group(games);
        DuplicateReport {
            examined,
            groups,
            unmatched,
            warnings: self.warnings,
            roots: roots.into_iter().map(|(_, root)| root).collect(),
        }
    }

    fn entries(&mut self, dir: &Path) -> Vec<PathBuf> {
        let mut paths = vec![];
        match checked_metadata(dir).and_then(|_| fs::read_dir(dir)) {
            Ok(items) => {
                for item in items {
                    match item {
                        Ok(item) => paths.push(item.path()),
                        Err(e) => self.warn(dir, e),
                    }
                }
            }
            Err(e) => self.warn(dir, e),
        }
        paths.sort();
        paths
    }

    fn record(&mut self, found: &mut BTreeMap<PathBuf, Game>, path: &Path, mut label: Label) {
        let key = path_key(path);
        if !game_folder(path) || found.contains_key(&key) {
            return;
        }
        let evidence = label
            .evidence
            .or_else(|| self.games.contains_key(&key).then_some("Launcher record"));
        let entries = self.entries(path);
        if entries.is_empty() {
            return;
        }
        if label.source == "Custom" {
            if entries.iter().any(|p| p.ends_with(".itch")) {
                label.source = "itch.io"
            } else if entries
                .iter()
                .any(|p| p.ends_with(".gamejolt") || p.ends_with(".game-jolt"))
            {
                label.source = "Game Jolt"
            } else if entries.iter().any(|p| p.ends_with("MicrosoftGame.config")) {
                label.source = "Microsoft Store"
            }
        }
        if label.source == "Custom" || label.source == "GOG Galaxy" {
            // A moved GOG installation can still identify itself offline.
            for file in &entries {
                let filename = name(file).to_ascii_lowercase();
                if filename.starts_with("goggame-")
                    && filename.ends_with(".info")
                    && let Some(json) = self.json(file)
                    && let Some(title) = json["name"].as_str()
                {
                    label = Label::new("GOG Galaxy", Some(title), json["gameId"].as_str());
                    label.version = json["buildId"].as_str().map(String::from);
                    break;
                }
            }
        }
        if (label.source == "Custom" || label.source == "Epic Games")
            && label.id.is_none()
            && entries.iter().any(|entry| entry.ends_with(".egstore"))
        {
            for file in self.entries(&path.join(".egstore")) {
                if file
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("mancpn"))
                    && let Some(json) = self.json(&file)
                    && let Some(id) = json["AppName"].as_str()
                {
                    label = Label::new("Epic Games", label.name.as_deref(), Some(id));
                    break;
                }
            }
        }
        let registered = self.games.contains_key(&key) && label.id.is_some();
        found.insert(
            key,
            Game {
                source: label.source,
                id: label.id,
                info: crate::library::Info {
                    registered_game: registered && looks_like_game(&entries),
                    steam_target: label.steam_target,
                    version: label.version,
                    last_played: label.last_played,
                    ..crate::library::Info::from_folder(path)
                },
                folder_title: label.name.is_none(),
                evidence,
                title: label.name.unwrap_or_else(|| name(path)),
                path: path.into(),
            },
        );
    }
}

// Count a physical installation once even if two launchers, mount points
// or drive letters refer to it. Fall back to the existing path key on error.
#[cfg(unix)]
pub(crate) fn physical_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = checked_metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

#[cfg(windows)]
pub(crate) fn physical_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle,
    };
    let directory = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: The directory stays open throughout the call. The output struct
    // is writable and only read if Windows successfully returned its identity.
    if unsafe { GetFileInformationByHandle(directory.as_raw_handle(), &mut info) } == 0 {
        return None;
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    (index != 0).then_some((u64::from(info.dwVolumeSerialNumber), index))
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn looks_like_game(entries: &[PathBuf]) -> bool {
    entries.iter().any(|path| {
        let file = name(path).to_ascii_lowercase();
        matches!(
            file.as_str(),
            ".itch" | ".gamejolt" | ".game-jolt" | "microsoftgame.config" | ".egstore"
        ) || file.ends_with(".exe")
            || file.ends_with(".x86_64")
            || (file.starts_with("goggame-") && file.ends_with(".info"))
    })
}

fn game_folder(path: &Path) -> bool {
    let n = name(path).to_ascii_lowercase();
    // Amazon stores installation support files beside games in this reserved folder.
    !n.trim_matches('_').eq_ignore_ascii_case("installdata")
        && !n.starts_with('.')
        && !n.starts_with("proton ")
        && !n.starts_with("steamlinuxruntime")
        && !matches!(
            n.as_str(),
            "riot client"
                | "social club"
                | "steamworks shared"
                | "steamapps"
                | "steamvr"
                | "workshop"
                | "userdata"
                | "redist"
                | "_commonredist"
                | "__installer"
                | "support"
                | "binaries"
                | "engine"
                | "bin"
                | "data"
                | "logs"
                | "saves"
                | "mods"
                | "directx"
                | "extras"
                | "lib"
                | "launcher"
                | "temp"
                | "shadercache"
                | "compatdata"
        )
}

fn steam_game(bytes: &[u8]) -> Option<(String, Label)> {
    let text = std::str::from_utf8(bytes)
        .ok()?
        .trim_start_matches('\u{feff}');
    let doc = keyvalues_parser::parse(text).ok()?;
    if !doc.key.eq_ignore_ascii_case("AppState") {
        return None;
    }
    let fields = doc.value.get_obj()?;
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))?
            .1
            .first()?
            .get_str()
    };
    let dir = get("installdir")?;
    // Only associate a manifest with a real, direct child of steamapps/common.
    if dir.is_empty() || matches!(dir, "." | "..") || dir.contains(['/', '\\', ':']) {
        return None;
    }
    let id = get("appid")?.parse::<u32>().ok()?;
    if id == 0 {
        return None;
    }
    let mut label = Label::new("Steam", get("name"), Some(&id.to_string()));
    label.version = get("buildid").map(String::from);
    label.last_played = get("LastPlayed").and_then(|s| s.parse().ok());
    Some((dir.into(), label))
}

fn title_key(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '+')
        .collect()
}

// Peel off common labels at word boundaries only. Keep the original text for
// display, and keep installment numbers (including Roman numerals) in the key.
fn edition_key(title: &str) -> String {
    const SUFFIXES: &[&str] = &[
        "game of the year edition",
        "game of the year",
        "directors cut",
        "director s cut",
        "hd remastered",
        "hd remaster",
        "high definition",
        "full version",
        "full game",
        "playable demo",
        "demo version",
        "free trial",
        "trial version",
        "original version",
        "definitive edition",
        "enhanced edition",
        "special edition",
        "ultimate edition",
        "complete edition",
        "deluxe edition",
        "standard edition",
        "gold edition",
        "anniversary edition",
        "collector s edition",
        "collectors edition",
        "classic edition",
        "original edition",
        "remastered edition",
        "remaster edition",
        "goty edition",
        "hd edition",
        "remastered version",
        "original release",
        "original game",
        "trial edition",
        "tech demo",
        "demo",
        "trial",
        "remastered",
        "remaster",
        "remake",
        "original",
        "classic",
        "goty",
        "hd",
    ];
    let mut words = String::new();
    let mut previous_lower = false;
    for ch in title.chars() {
        if !ch.is_alphanumeric() || (previous_lower && ch.is_uppercase()) {
            words.push(' ');
        }
        previous_lower = ch.is_lowercase() || ch.is_numeric();
        if ch.is_alphanumeric() || ch == '+' {
            words.extend(ch.to_lowercase());
        }
    }
    let clean = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut base = clean.as_str();
    while let Some(shorter) = SUFFIXES
        .iter()
        .find_map(|suffix| base.strip_suffix(suffix)?.strip_suffix(' '))
    {
        base = shorter;
    }
    for prefix in ["demo of ", "demo ", "trial of ", "trial "] {
        if let Some(rest) = base.strip_prefix(prefix) {
            base = rest;
            break;
        }
    }
    base.replace(' ', "")
}

pub(crate) fn group(games: Vec<Game>) -> (Vec<GameGroup>, Vec<Game>) {
    // IDs are scoped to a launcher. An ID match can span renamed directories
    // or localized titles. Compare their most informative titles across stores.
    let mut by_id = BTreeMap::new();
    let mut by_title: BTreeMap<String, Vec<Game>> = BTreeMap::new();
    let mut unmatched = vec![];
    for game in games {
        if let Some(id) = &game.id {
            by_id
                .entry((game.source, id.clone()))
                .or_insert_with(Vec::new)
                .push(game);
        } else {
            let key = edition_key(&game.title);
            if key.is_empty() {
                unmatched.push(game)
            } else {
                by_title.entry(key).or_default().push(game);
            }
        }
    }
    for ((source, id), mut copies) in by_id {
        // Prefer a launcher-supplied title over a folder-derived title when
        // assigning the group to a cross-store edition key.
        copies.sort_by_key(|game| game.folder_title);
        let mut key = edition_key(&copies[0].title);
        if key.is_empty() {
            key = format!(":{source}:{id}");
        }
        by_title.entry(key).or_default().extend(copies);
    }
    let mut groups = vec![];
    for (key, mut installs) in by_title {
        if installs.len() == 1 {
            unmatched.extend(installs);
            continue;
        }
        installs.sort_by_cached_key(|game| {
            (
                title_key(&game.title) != key,
                game.folder_title,
                game.source,
                game.path.clone(),
            )
        });
        let first = &installs[0];
        let same_id = first.id.is_some()
            && installs
                .iter()
                .all(|game| game.source == first.source && game.id == first.id);
        let first_title = title_key(&first.title);
        let editions = installs
            .iter()
            .any(|game| title_key(&game.title) != first_title && edition_key(&game.title) == key);
        // A normalized title is review evidence, not proof of interchangeable
        // installations. Related editions take precedence even for a shared ID.
        let reason = if editions {
            "Related editions"
        } else if same_id {
            "Same launcher ID"
        } else if installs.iter().any(|game| game.folder_title) {
            "Possible match by folder name"
        } else {
            "Possible match by title"
        };
        groups.push(GameGroup {
            title: first.title.clone(),
            reason,
            installs,
        });
    }
    (groups, unmatched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn install(path: &Path) {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("game.exe"), b"test").unwrap();
    }

    fn steam(root: &Path, folder: &str, title: &str, id: u32) {
        let apps = root.join("steamapps");
        install(&apps.join("common").join(folder));
        fs::write(
            apps.join(format!("appmanifest_{id}.acf")),
            format!(r#""AppState" {{ "appid" "{id}" "name" "{title}" "installdir" "{folder}" }}"#),
        )
        .unwrap();
    }

    #[test]
    fn reports_evidence_without_claiming_which_copy_is_active() {
        let root = tempdir().unwrap();
        let one = root.path().join("one");
        let two = root.path().join("two");
        steam(&one, "Example", "Example", 123);
        steam(&two, "Example", "Example", 123);
        let mut libs = Libraries::discover(&[one.clone(), two.clone()], false);
        libs.steam_libraries
            .insert(path_key(&one.join("steamapps/common")));
        let report = libs.inventory();
        let installs = &report.groups[0].installs;
        assert_eq!(installs.len(), 2);
        assert_eq!(
            installs
                .iter()
                .find(|g| g.path.starts_with(&one))
                .unwrap()
                .evidence,
            Some("Steam library and manifest")
        );
        assert_eq!(
            installs
                .iter()
                .find(|g| g.path.starts_with(&two))
                .unwrap()
                .evidence,
            Some("Steam manifest only")
        );
    }

    #[test]
    fn same_steam_id_on_two_drives_including_unregistered_copy() {
        let root = tempdir().unwrap();
        let drive_a = root.path().join("fixed");
        let drive_b = root.path().join("removable");
        steam(&drive_a.join("SteamLibrary"), "Folder A", "Example", 123);
        steam(
            &drive_b.join("Games/SteamLibrary"),
            "Other folder",
            "Localized name",
            123,
        );
        let mut libs = Libraries::default();
        libs.drive_libraries(&drive_a);
        libs.drive_libraries(&drive_b);
        libs.drive_libraries(&drive_a);
        let results = libs.inventory();
        assert_eq!(results.examined, 2);
        assert_eq!(results.groups.len(), 1);
        let group = &results.groups[0];
        assert_eq!(group.reason, "Same launcher ID");
        assert_eq!(group.installs.len(), 2);
        assert!(
            group
                .installs
                .iter()
                .all(|g| g.source == "Steam" && g.id.as_deref() == Some("123"))
        );
    }

    #[test]
    fn compares_editions_across_stores_and_keeps_sequels_separate() {
        let root = tempdir().unwrap();
        let steam_dir = root.path().join("Steam");
        let gog = root.path().join("GOG Games");
        let epic = root.path().join("other_store_folder");
        steam(&steam_dir, "abbrev", "First Light™: 2", 32);
        steam(&steam_dir, "another", "First Light 2 Remastered", 41);
        steam(&steam_dir, "third", "First Light 3", 33);
        let gog_game = gog.join("unrelated-name");
        install(&gog_game);
        fs::write(
            gog_game.join("goggame-78.info"),
            r#"{"name":"First Light 2","gameId":"78"}"#,
        )
        .unwrap();
        install(&epic);
        let manifests = root.path().join("Epic/EpicGamesLauncher/Data/Manifests");
        fs::create_dir_all(&manifests).unwrap();
        fs::write(
            manifests.join("valid.item"),
            serde_json::json!({
                "InstallLocation":epic, "DisplayName":"FIRST-LIGHT 2","AppName":"id1",
            })
            .to_string(),
        )
        .unwrap();
        let mut libs = Libraries::discover(&[steam_dir, gog], false);
        libs.epic(root.path());
        let results = libs.inventory();
        assert!(results.warnings.is_empty());
        assert_eq!(results.examined, 5);
        assert_eq!(results.groups.len(), 1);
        assert_eq!(results.groups[0].reason, "Related editions");
        assert_eq!(results.unmatched.len(), 1);
        assert_eq!(results.unmatched[0].title, "First Light 3");
        assert_eq!(
            results.groups[0]
                .installs
                .iter()
                .map(|g| g.source)
                .collect::<Vec<_>>(),
            ["Epic Games", "GOG Galaxy", "Steam", "Steam"]
        );
    }

    #[test]
    fn shared_folder_multiple_registrations_and_stale_manifests_do_not_count() {
        let root = tempdir().unwrap();
        steam(root.path(), "shared", "Shared", 34);
        let common = root.path().join("steamapps/common");
        let shared = common.join("shared");
        fs::write(
            root.path().join("steamapps/appmanifest_12.acf"),
            r#""AppState" { "appid" "12" "name" "Shared" "installdir" "missing" }"#,
        )
        .unwrap();
        fs::create_dir_all(common.join("empty")).unwrap();
        let mut libs = Libraries::discover(&[root.path().into(), common, shared.clone()], false);
        libs.add_game("EA / Origin", shared, Some("Shared"), Some("3"));
        let results = libs.inventory();
        assert_eq!(results.examined, 1);
        assert!(results.groups.is_empty());
    }

    #[test]
    fn folder_fallback_is_a_hint_and_ignores_infrastructure() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("A");
        let b = dir.path().join("B");
        for root in [&a, &b] {
            for name in [
                "First Light",
                "Engine",
                "Steamworks Shared",
                "Redist",
                "Proton 10",
            ] {
                install(&root.join(name));
            }
        }
        let results = find_duplicates(&[a, b], false);
        assert_eq!(results.groups.len(), 1);
        assert_eq!(results.groups[0].reason, "Possible match by folder name");
        assert_eq!(results.groups[0].title, "First Light");
    }

    #[test]
    fn amazon_install_data_is_excluded_from_inventory_even_with_executables() {
        let dir = tempdir().unwrap();
        let mut libs = Libraries::default();
        for drive in ["K", "M"] {
            let root = dir.path().join(drive).join("Amazon Games/Library");
            for folder in [
                "__InstallData__",
                "_InstallData_",
                "___INSTALLDATA____",
                "First Light",
            ] {
                install(&root.join(folder));
            }
            libs.add("Amazon Games", root);
        }
        let report = libs.inventory();
        assert_eq!(report.examined, 2);
        assert!(report.unmatched.is_empty());
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].title, "First Light");
        assert_eq!(report.groups[0].installs.len(), 2);
        assert!(
            report.groups[0]
                .installs
                .iter()
                .all(|g| g.source == "Amazon Games")
        );
    }

    #[test]
    fn local_epic_markers_pair_renamed_copies() {
        let dir = tempdir().unwrap();
        for folder in ["alpha", "beta"] {
            let marker = dir.path().join(folder).join(".egstore");
            fs::create_dir_all(&marker).unwrap();
            fs::write(marker.join("g.mancpn"), r#"{"AppName":"key"}"#).unwrap();
        }
        let results = find_duplicates(&[dir.path().into()], false);
        assert_eq!(results.groups.len(), 1);
        assert_eq!(results.groups[0].reason, "Same launcher ID");
    }

    #[test]
    fn edition_markers_are_words_and_numbers_are_preserved() {
        for variant in [
            "Horizon Demo",
            "Horizon (Original)",
            "Horizon Full Game",
            "Horizon - HD Remaster",
            "Horizon Remastered Edition",
            "HorizonRemastered",
            "Horizon - Demo Version",
            "Horizon™: Definitive Edition",
            "Horizon DLC Demo",
        ] {
            let expected = if variant == "Horizon DLC Demo" {
                "horizondlc"
            } else {
                "horizon"
            };
            assert_eq!(edition_key(variant), expected, "{variant}");
        }
        for title in [
            "Horizon II",
            "Horizon 2",
            "Horizon II Demo",
            "Horizon 2 Remastered",
            "Horizon 2025",
            "Horizon Legacy",
            "Horizon Demolition",
        ] {
            assert_ne!(edition_key(title), "horizon", "{title}");
        }
        assert_eq!(edition_key("Horizon II: Demo"), edition_key("Horizon II"));
        assert_eq!(
            edition_key("Horizon 2: Remastered"),
            edition_key("Horizon 2")
        );
    }

    #[test]
    fn plus_in_a_title_distinguishes_games_and_preserves_real_duplicate_matches() {
        let root = tempdir().unwrap();
        let mut libs = Libraries::default();
        for (folder, title, id) in [
            ("original", "PAC-MAN MUSEUM", "100"),
            ("plus", "PAC-MAN MUSEUM+", "200"),
            ("plus-copy", "Pac-Man Museum+", "200"),
        ] {
            let path = root.path().join(folder);
            install(&path);
            libs.add_game("Steam", path, Some(title), Some(id));
        }
        let report = libs.inventory();
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].installs.len(), 2);
        assert_eq!(report.groups[0].reason, "Same launcher ID");
        assert!(
            report.groups[0]
                .installs
                .iter()
                .all(|g| g.id.as_deref() == Some("200"))
        );
        assert_eq!(report.unmatched.len(), 1);
        assert_eq!(report.unmatched[0].title, "PAC-MAN MUSEUM");
        assert_ne!(edition_key("Museum+"), edition_key("Museum"));
        assert_ne!(edition_key("Museum++"), edition_key("Museum+"));
        assert_eq!(edition_key("Museum+ Demo"), edition_key("Museum+"));
        assert_eq!(title_key("Pac-Man Museum+"), title_key("PAC MAN MUSEUM +"));
    }

    #[test]
    fn registered_game_roots_can_be_reviewed_across_launchers() {
        let dir = tempdir().unwrap();
        let mut libs = Libraries::default();
        for source in ["GOG Galaxy", "Epic Games"] {
            let path = dir.path().join(source).join("Orbit");
            install(&path);
            libs.add_game(source, path, Some("Orbit"), Some("123"));
        }
        let plan = crate::batch::plan(
            &libs.inventory(),
            &crate::batch::Rules {
                keep_launcher: "GOG Galaxy".into(),
                ..Default::default()
            },
            &Default::default(),
            &Default::default(),
        );
        assert_eq!(plan.removals.len(), 1);
        assert_eq!(plan.removals[0].source, "Epic Games");
        assert_eq!(plan.removals[0].keep_source, "GOG Galaxy");
    }

    #[test]
    fn same_title_across_stores_is_a_suggestion_and_ids_are_scoped() {
        let root = tempdir().unwrap();
        let mut libs = Libraries::default();
        for (source, title, id) in [
            ("Steam", "A New Day", "22"),
            ("GOG Galaxy", "A New Day", "99"),
            ("Epic Games", "Another game", "22"),
        ] {
            let dir = root.path().join(source);
            install(&dir);
            libs.add_game(source, dir, Some(title), Some(id));
        }
        let report = libs.inventory();
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].reason, "Possible match by title");
        assert_eq!(report.groups[0].installs.len(), 2);
        assert_eq!(report.unmatched[0].source, "Epic Games");
    }

    #[test]
    fn rejects_manifest_path_traversal() {
        assert!(
            steam_game(br#""AppState" { "appid" "12" "name" "X" "installdir" "../other" }"#)
                .is_none()
        );
    }
}
#[cfg(test)]
mod target_tests {
    use super::*;
    #[test]
    fn app_list_disambiguates_matching_manifests_but_never_trusts_manual_roots() {
        let root = tempfile::tempdir().unwrap();
        let dirs = ["fixed", "usb"].map(|n| root.path().join(n));
        for dir in &dirs {
            fs::create_dir_all(dir.join("steamapps/common/Test")).unwrap();
            fs::write(dir.join("steamapps/common/Test/run.exe"), b"app").unwrap();
            fs::write(dir.join("steamapps/appmanifest_55.acf"),r#""AppState" {"appid" "55" "name" "Test" "installdir" "Test" "buildid" "37" "LastPlayed" "0"}"#).unwrap();
        }
        for both in [false, true] {
            let entry = |i: usize| {
                format!(
                    r#""{i}" {{ "path" {} "apps" {{ "55" "333" }} }}"#,
                    serde_json::to_string(&dirs[i]).unwrap()
                )
            };
            let body = format!(
                r#""libraryfolders" {{ {} {} }}"#,
                entry(0),
                if both { entry(1) } else { String::new() }
            );
            fs::write(dirs[0].join("steamapps/libraryfolders.vdf"), body).unwrap();
            let report = find_duplicates(&dirs, false);
            assert!(report.games().all(|g| !g.info.steam_target
                && g.info.last_played == Some(0)
                && g.info.version.as_deref() == Some("37")));
            let mut libs = Libraries::discover(&dirs, false);
            libs.trusted_apps = libs.steam_apps.clone();
            let report = libs.inventory();
            assert_eq!(
                report.games().filter(|g| g.info.steam_target).count(),
                usize::from(!both)
            );
            if both {
                assert!(
                    report
                        .games()
                        .all(|g| g.evidence == Some("Multiple Steam records"))
                )
            } else {
                assert!(
                    report
                        .games()
                        .any(|g| g.evidence == Some("Steam lists another library"))
                )
            }
        }
    }
}
