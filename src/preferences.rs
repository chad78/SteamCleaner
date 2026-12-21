use games_rustodian::{
    extras::{Category, Rules},
    library::{Options, now},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Preferences {
    pub batch: games_rustodian::batch::Rules,
    pub folders: Vec<PathBuf>,
    pub assigned: Vec<(String, PathBuf)>,
    pub rules: Rules,
    pub library: Options,
    pub ignored: BTreeSet<PathBuf>,
    pub hidden: BTreeSet<Vec<String>>,
    pub keep: BTreeSet<String>,
    pub history: Vec<(u64, PathBuf, u64)>,
    pub totals: Vec<(u64, u64)>,
    pub advanced: bool,
    pub zoom: u32,
    pub interval: u32,
    pub watch: bool,
    pub updates: bool,
    pub group_files: bool,
}
impl Preferences {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut prefs: Self = match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut default = Self::default();
                default.library.deep = true;
                default.rules.age = 30;
                default.zoom = 100;
                default
            }
            Err(e) => return Err(e),
        };
        prefs.zoom = prefs.zoom.clamp(80, 150);
        prefs.rules.age = prefs.rules.age.clamp(1, 3650);
        Ok(prefs)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let mut tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if tmp.exists() {
            tmp = path.with_extension(format!("{}-{}.tmp", std::process::id(), now()))
        }
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.write(true).create_new(true).open(&tmp)?;
        serde_json::to_writer(&mut file, self)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, path)
    }
    pub fn toggle_category(&mut self, c: Category, on: bool) {
        self.rules.enabled.retain(|k| *k != c);
        if on {
            self.rules.enabled.push(c)
        }
    }
}
