use super::Libraries;
use std::{env, path::PathBuf};
use winreg::{RegKey, enums::*};

impl Libraries {
    pub(super) fn windows(&mut self) {
        if let Some(dir) = env::var_os("ProgramData").map(PathBuf::from) {
            self.epic(&dir);
            self.battle_net(&dir);
        }
        if let Some(dir) = env::var_os("APPDATA").map(PathBuf::from) {
            self.nexon(&dir);
        }
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
                let Ok(software) =
                    RegKey::predef(hive).open_subkey_with_flags("Software", KEY_READ | view)
                else {
                    continue;
                };
                if let Ok(steam) = software.open_subkey_with_flags(r"Valve\Steam", KEY_READ | view)
                {
                    for name in ["SteamPath", "InstallPath"] {
                        if let Ok(path) = steam.get_value::<String, _>(name) {
                            self.steam(&PathBuf::from(path));
                        }
                    }
                }
                for (key, source, value) in [
                    (r"GOG.com\Games", "GOG Galaxy", "PATH"),
                    (
                        r"Ubisoft\Launcher\Installs",
                        "Ubisoft Connect",
                        "InstallDir",
                    ),
                    ("Electronic Arts", "EA / Origin", "Install Dir"),
                    ("EA Games", "EA / Origin", "Install Dir"),
                    (
                        r"Microsoft\Windows\CurrentVersion\Uninstall",
                        "Legacy",
                        "InstallLocation",
                    ),
                ] {
                    let Ok(parent) = software.open_subkey_with_flags(key, KEY_READ | view) else {
                        continue;
                    };
                    for child in parent.enum_keys().flatten() {
                        let (source, value) = if source == "Legacy" {
                            let name = child.to_ascii_lowercase();
                            if name.starts_with("desura_") {
                                ("Desura", value)
                            } else if name.starts_with("gamestop_") {
                                ("GameStop", "Install_local")
                            } else {
                                continue;
                            }
                        } else {
                            (source, value)
                        };
                        if let Ok(game) = parent.open_subkey_with_flags(child, KEY_READ | view)
                            && let Ok(path) = game.get_value::<String, _>(value)
                        {
                            self.add(source, path.into());
                        }
                    }
                }
            }
        }
        for folder in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = env::var_os(folder).map(PathBuf::from) {
                self.steam(&base.join("Steam"));
                for (source, path) in [
                    ("EA / Origin", "EA Games"),
                    ("EA / Origin", "Origin Games"),
                    ("Ubisoft Connect", "Ubisoft/Ubisoft Game Launcher/games"),
                    ("GOG Galaxy", "GOG Galaxy/Games"),
                    ("Nexon", "Nexon/Library"),
                ] {
                    self.add(source, base.join(path));
                }
            }
        }
    }
}
