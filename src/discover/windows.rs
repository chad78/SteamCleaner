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
                        if let Ok(game) = parent.open_subkey_with_flags(&child, KEY_READ | view)
                            && let Ok(path) = game.get_value::<String, _>(value)
                        {
                            let title = ["gameName", "DisplayName", "Game Name"]
                                .iter()
                                .find_map(|value| game.get_value::<String, _>(value).ok());
                            self.add_game(source, path.into(), title.as_deref(), Some(&child));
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

// Only the opt-in game inventory probes attached drives. The installer scan
// must never acquire extra cleanup targets from a duplicate search.
pub(super) fn local_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
        System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
    };
    // SAFETY: GetLogicalDrives takes no pointers. GetDriveTypeW reads a
    // nul-terminated UTF-16 drive root for the duration of the call.
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = vec![];
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let path = format!("{}:\\", (b'A' + i) as char);
        let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if matches!(kind, DRIVE_FIXED | DRIVE_REMOVABLE) {
            roots.push(path.into());
        }
    }
    roots
}
