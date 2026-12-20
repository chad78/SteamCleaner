use super::Libraries;
use crate::scan::checked_metadata;
use prost::Message;
use std::{fs, path::Path};

// Only decode the installation path in the Battle.net Agent product database.
// Unknown protobuf fields are skipped, never interpreted as filesystem paths.
#[derive(Message)]
struct Database {
    #[prost(message, repeated, tag = "1")]
    products: Vec<Product>,
}
#[derive(Message)]
struct Product {
    #[prost(string, tag = "2")]
    code: String,
    #[prost(message, optional, tag = "3")]
    settings: Option<Settings>,
}
#[derive(Message)]
struct Settings {
    #[prost(string, tag = "1")]
    install_path: String,
}

impl Libraries {
    pub(super) fn nexon(&mut self, app_data: &Path) {
        if let Some(data) = self.json(&app_data.join("NexonLauncher/apps-settings.db"))
            && let Some(apps) = data["installedApps"].as_object()
        {
            for (id, game) in apps {
                if let Some(path) = game["installPath"].as_str() {
                    self.add_game("Nexon", path.into(), game["name"].as_str(), Some(id));
                }
            }
        }
    }

    pub(super) fn battle_net(&mut self, program_data: &Path) {
        let path = program_data.join("Battle.net/Agent/product.db");
        let Some(bytes) = self.read(&path) else {
            return;
        };
        match Database::decode(bytes.as_slice()) {
            Ok(db) => {
                for product in db.products {
                    if let Some(settings) = product.settings {
                        self.add_game(
                            "Battle.net",
                            settings.install_path.into(),
                            None,
                            Some(&product.code),
                        );
                    }
                }
            }
            Err(e) => self.warn(&path, e),
        }
    }

    pub(super) fn epic(&mut self, program_data: &Path) {
        let dir = program_data.join("Epic/EpicGamesLauncher/Data/Manifests");
        let entries = match checked_metadata(&dir).and_then(|_| fs::read_dir(&dir)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                self.warn(&dir, e);
                return;
            }
        };
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(e) => {
                    self.warn(&dir, e);
                    continue;
                }
            };
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("item"))
                && let Some(data) = self.json(&path)
                && data["bIsIncompleteInstall"] != true
                && let Some(folder) = data["InstallLocation"].as_str()
            {
                self.add_game(
                    "Epic Games",
                    folder.into(),
                    data["DisplayName"].as_str(),
                    data["AppName"].as_str(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn epic_skips_incomplete_and_recovers_after_bad_json() {
        let root = tempdir().unwrap();
        let dir = root.path().join("Epic/EpicGamesLauncher/Data/Manifests");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("broken.item"), "{").unwrap();
        for (name, incomplete) in [("good", false), ("pending", true)] {
            let path = root.path().join(name);
            fs::create_dir(&path).unwrap();
            let data = json!({"InstallLocation":path, "bIsIncompleteInstall":incomplete});
            fs::write(dir.join(format!("{name}.item")), format!("\u{feff}{data}")).unwrap();
        }
        let mut libs = Libraries::default();
        libs.epic(root.path());
        assert_eq!(libs.roots, vec![("Epic Games", root.path().join("good"))]);
        assert_eq!(libs.warnings.len(), 1);
    }

    #[test]
    fn nexon_reads_installed_apps_only() {
        let root = tempdir().unwrap();
        let dir = root.path().join("NexonLauncher");
        fs::create_dir(&dir).unwrap();
        let data =
            json!({"installedApps":{"42":{"installPath":dir},"43":{}},"installPath":root.path()});
        fs::write(dir.join("apps-settings.db"), data.to_string()).unwrap();
        let mut libs = Libraries::default();
        libs.nexon(root.path());
        assert_eq!(libs.roots, vec![("Nexon", dir)]);
    }

    #[test]
    fn battle_net_reads_product_settings_and_rejects_truncated_bytes() {
        let root = tempdir().unwrap();
        let dir = root.path().join("Battle.net/Agent");
        fs::create_dir_all(&dir).unwrap();
        let db = Database {
            products: vec![Product {
                code: "test".into(),
                settings: Some(Settings {
                    install_path: root.path().display().to_string(),
                }),
            }],
        };
        let path = dir.join("product.db");
        fs::write(&path, db.encode_to_vec()).unwrap();
        let mut libs = Libraries::default();
        libs.battle_net(root.path());
        assert_eq!(libs.roots, vec![("Battle.net", root.path().into())]);
        fs::write(&path, [10, 40]).unwrap();
        libs.battle_net(root.path());
        assert_eq!(libs.warnings.len(), 1);
    }
}
