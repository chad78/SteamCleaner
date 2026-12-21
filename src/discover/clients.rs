//! Optional libraries are probed by location. A matching folder alone never
//! proves registration. A picker can map nonstandard locations to a client.
use super::Libraries;
use crate::scan::checked_metadata;
use std::{
    env,
    path::{Path, PathBuf},
};

pub const SOURCES: &[&str] = &[
    "Custom",
    "Game Jolt",
    "itch.io",
    "Xbox / Game Pass",
    "Microsoft Store",
    "Amazon Games",
    "Rockstar Games",
    "Riot Games",
    "Heroic",
    "Lutris",
    "Playnite",
    "Humble",
    "HoYoPlay",
    "Wargaming",
    "Minecraft",
    "Standalone",
    "Steam",
    "GOG Galaxy",
    "Epic Games",
    "Ubisoft Connect",
    "EA / Origin",
    "Battle.net",
    "Nexon",
    "Desura",
    "GameStop",
];
pub fn source(name: &str) -> &'static str {
    SOURCES
        .iter()
        .copied()
        .find(|s| *s == name)
        .unwrap_or("Custom")
}

pub(super) fn guess(path: &Path) -> &'static str {
    let lower = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match lower.as_str() {
        "gamejolt-games" | "game jolt games" | "gamejolt games" | "game-jolt-games"
        | "gamejolt" | "game jolt" => "Game Jolt",
        "itch" | "itch.io" | "itch games" | "itchapps" => "itch.io",
        "apps"
            if path
                .parent()
                .is_some_and(|p| p.ends_with("itch") || p.ends_with(".itch")) =>
        {
            "itch.io"
        }
        "xboxgames" => "Xbox / Game Pass",
        "amazon games" => "Amazon Games",
        "rockstar games" => "Rockstar Games",
        "riot games" => "Riot Games",
        "heroic" => "Heroic",
        "lutris" => "Lutris",
        "humble games" => "Humble",
        "wargaming.net" => "Wargaming",
        "hoyoplay" | "hoyoverse" => "HoYoPlay",
        "gog games" => "GOG Galaxy",
        "epic games" | "epicgames" => "Epic Games",
        "ea games" | "origin games" => "EA / Origin",
        _ => "Custom",
    }
}

impl Libraries {
    pub(super) fn other_clients(&mut self) {
        let var = |name| env::var_os(name).map(PathBuf::from);
        if let Some(h) = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            for (source, dir) in [
                ("itch.io", ".itch/apps"),
                ("Game Jolt", "Game Jolt Games"),
                ("Game Jolt", "GameJolt Games"),
                ("Game Jolt", "game-jolt-games"),
                ("Game Jolt", "Games/Game Jolt Games"),
                ("Game Jolt", "gamejolt-games"),
                ("Game Jolt", "Games/Game Jolt"),
                ("Game Jolt", "Games/gamejolt-games"),
                ("Heroic", "Games/Heroic"),
                ("Lutris", "Games/Lutris"),
                ("Minecraft", ".minecraft/versions"),
            ] {
                self.add(source, h.join(dir));
            }
            for config in [
                h.join(".config"),
                h.join(".var/app/com.heroicgameslauncher.hgl/config"),
                h.join(".var/app/net.lutris.Lutris/config"),
            ] {
                self.client_config(&config);
            }
            for base in [
                h.join(".local/share"),
                h.join(".var/app/net.lutris.Lutris/data"),
            ] {
                self.lutris(&base.join("lutris/games"));
            }
        }
        #[cfg(windows)]
        {
            if let Some(dir) = var("APPDATA") {
                self.client_config(&dir);
                self.add("Minecraft", dir.join(".minecraft/versions"));
            }
            if let Some(dir) = var("LOCALAPPDATA") {
                self.add("itch.io", dir.join("itch/apps"));
                self.add("Game Jolt", dir.join("game-jolt-client/games"));
                self.add("Game Jolt", dir.join("game-jolt-client/gamejolt-games"));
                self.add("Game Jolt", dir.join("GameJoltClient/Games"));
                self.add("Amazon Games", dir.join("Amazon Games/Library"));
            }
            for name in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(p) = var(name) {
                    for (src, folder) in [
                        ("Rockstar Games", "Rockstar Games"),
                        ("Amazon Games", "Amazon Games/Library"),
                        ("HoYoPlay", "HoYoPlay/games"),
                        ("Wargaming", "Wargaming.net/Games"),
                        ("Humble", "Humble Games"),
                    ] {
                        self.add(src, p.join(folder));
                    }
                }
            }
            if let Some(data) = var("ProgramData")
                && let Some(db) = self.json(&data.join("Riot Games/RiotClientInstalls.json"))
                && let Some(games) = db["associated_client"].as_object()
            {
                for dir in games.keys() {
                    self.add_game("Riot Games", dir.into(), None, None)
                }
            }
        }
    }
    // Only parse explicit local exports. No Playnite commands or scripts are read.
    pub(super) fn playnite(&mut self, file: &Path) {
        let Some(data) = self.json(file) else {
            self.warn(file, "Could not read Playnite export");
            return;
        };
        let Some(items) = data.as_array().or_else(|| data["Games"].as_array()) else {
            self.warn(file, "Expected a Playnite game array");
            return;
        };
        for game in items {
            if game["IsInstalled"] == false {
                continue;
            }
            if let Some(folder) = game["InstallDirectory"].as_str()
                && Path::new(folder).is_absolute()
                && Path::new(folder).components().count() > 2
            {
                self.add_game(
                    "Playnite",
                    folder.into(),
                    game["Name"].as_str(),
                    game["Id"].as_str(),
                );
            }
        }
    }
    fn client_config(&mut self, p: &Path) {
        self.add("Game Jolt", p.join("game-jolt-client/games"));
        self.add("Game Jolt", p.join("game-jolt-client/gamejolt-games"));
        self.lutris(&p.join("lutris/games"));
        for dir in ["heroic/legendaryConfig/legendary", "legendary"] {
            if let Some(db) = self.json(&p.join(dir).join("installed.json"))
                && let Some(games) = db.as_object()
            {
                for (id, g) in games {
                    if let Some(path) = g["install_path"].as_str() {
                        self.add_game("Heroic", path.into(), g["title"].as_str(), Some(id))
                    }
                }
            }
        }
    }
    fn lutris(&mut self, p: &Path) {
        if checked_metadata(p).is_err() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(p) else {
            return;
        };
        for item in entries.flatten() {
            let file = item.path();
            if !file.extension().is_some_and(|v| v == "yml" || v == "yaml") {
                continue;
            }
            let Some(bytes) = self.read(&file) else {
                continue;
            };
            // Accept only simple absolute scalar values, never expand YAML or run commands.
            let text = String::from_utf8_lossy(&bytes);
            let field = |key: &str| {
                text.lines()
                    .find_map(|line| line.trim().strip_prefix(key))
                    .map(|s| s.trim().trim_matches(['\'', '"']))
            };
            if let Some(dir) = field("working_dir:")
                .map(PathBuf::from)
                .or_else(|| Some(Path::new(field("exe:")?).parent()?.to_owned()))
                && dir.is_absolute()
                && dir.components().count() > 3
                && !dir.starts_with("/usr")
            {
                self.add_game("Lutris", dir, field("name:"), None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn discover_local_launcher_records_without_running_launch_commands() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for path in [
            "legendary",
            "lutris/games",
            "one",
            "two",
            "three",
            "missing",
        ] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        for game in ["one", "two", "three", "missing"] {
            fs::write(root.join(game).join("a.exe"), b"sample").unwrap();
        }
        fs::write(
            root.join("legendary/installed.json"),
            serde_json::json!({"id1":{"title":"One","install_path":root.join("one")}}).to_string(),
        )
        .unwrap();
        fs::write(
            root.join("lutris/games/test.yml"),
            format!(
                "game:\n  working_dir: '{}'\n  name: Two",
                root.join("two").display()
            ),
        )
        .unwrap();
        let file = root.join("export.json");
        fs::write(
            &file,
            serde_json::json!([
                {"Id":"id2","InstallDirectory":root.join("three"),"Name":"Three"},
                {"IsInstalled":false,"InstallDirectory":root.join("missing")}
            ])
            .to_string(),
        )
        .unwrap();
        let mut libs = Libraries::default();
        libs.client_config(root);
        libs.playnite(&file);
        assert_eq!(libs.roots.len(), 3);
        for label in ["Heroic", "Lutris", "Playnite"] {
            assert!(libs.roots.iter().any(|(src, _)| *src == label))
        }
        let report = crate::inventory(
            &[],
            false,
            &[("Playnite".into(), file)],
            &crate::Control::default(),
        );
        assert_eq!(report.unmatched[0].title, "Three");
    }
}
