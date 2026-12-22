//! Explicitly scoped user-space cleanup. Exclude system caches and personal content.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Category {
    Packages,
    Partial,
    Temp,
    Logs,
    Dumps,
    Cache,
    Shaders,
    Screenshots,
    Recordings,
    Backups,
    Downloads,
    Workshop,
    Proton,
}
use Category::*;
pub const CATEGORIES: [Category; 13] = [
    Packages,
    Partial,
    Temp,
    Logs,
    Dumps,
    Cache,
    Shaders,
    Screenshots,
    Recordings,
    Backups,
    Downloads,
    Workshop,
    Proton,
];
impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Packages => "Downloaded installers",
            Partial => "Partial downloads",
            Temp => "Temporary files",
            Logs => "Old logs",
            Dumps => "Crash dumps",
            Cache => "App caches",
            Shaders => "Shader caches",
            Screenshots => "Screenshots",
            Recordings => "Recordings",
            Backups => "Backups",
            Downloads => "Steam downloads",
            Workshop => "Workshop",
            Proton => "Proton prefixes",
        }
    }
    pub fn reason(self) -> &'static str {
        match self {
            Packages => "Older setup packages in Downloads. Keep offline installers you need.",
            Partial => "Interrupted downloads may still be resumable.",
            Temp => "Temporary file extensions in a user temp folder. Close applications first.",
            Logs => "Diagnostic logs can help with troubleshooting.",
            Dumps => "Crash reports may be needed for support.",
            Cache => "Recognized browser, launcher and thumbnail caches. Apps may rebuild them.",
            Shaders => "Compiled graphics caches. Removing them can cause stuttering.",
            Screenshots => "Image files in capture folders. Check for identical copies.",
            Recordings => "Video clips in capture folders.",
            Backups => "Archives and backup files may contain your only copy.",
            Downloads => "Steam staging folders. Check for paused updates.",
            Workshop => "Subscribed content may be downloaded again.",
            Proton => "Compatibility folders can contain local saves and settings.",
        }
    }
    pub fn review(self) -> bool {
        matches!(
            self,
            Screenshots | Recordings | Backups | Downloads | Workshop | Proton
        )
    }
}
#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub enabled: Vec<Category>,
    pub age: u32,
    pub custom: Vec<(Category, PathBuf)>,
    pub minimum_mib: u32,
}
#[derive(Debug)]
pub struct Finding {
    pub path: PathBuf,
    pub kind: &'static str,
    pub bytes: u64,
    pub note: String,
}
#[derive(Default)]
pub struct Extra {
    pub report: Report,
    pub review: Vec<Finding>,
}

fn class(c: Category, n: &str) -> bool {
    let ext = n.rsplit_once('.').map_or("", |x| x.1);
    match c {
        Packages => {
            matches!(
                ext,
                "msi" | "msix" | "msixbundle" | "appx" | "deb" | "rpm" | "pkg" | "dmg"
            ) || (ext == "exe"
                && ["setup", "install", "redist"].iter().any(|s| n.contains(s))
                && !n.contains("uninstall"))
        }
        Partial => matches!(ext, "crdownload" | "part" | "partial" | "download"),
        Temp => matches!(ext, "tmp" | "temp"),
        Logs => matches!(ext, "log" | "oldlog") || n.ends_with(".log.1") || n.ends_with(".log.gz"),
        Dumps => matches!(ext, "dmp" | "mdmp" | "dump"),
        Cache => {
            matches!(ext, "cache" | "thumb" | "png" | "webp")
                || n.starts_with("f_")
                || n.ends_with("_0")
                || n.ends_with("_1")
        }
        Shaders => matches!(
            ext,
            "bin" | "cache" | "foz" | "toc" | "dxvk-cache" | "shadercache"
        ),
        Screenshots => matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "jxr"),
        Recordings => matches!(ext, "mp4" | "webm" | "mkv" | "avi" | "mov" | "m4s"),
        Backups => matches!(
            ext,
            "zip" | "7z" | "rar" | "bak" | "backup" | "csm" | "csd" | "tar" | "gz"
        ),
        _ => false,
    }
}
fn locations(libraries: &[(String, PathBuf)]) -> Vec<(Category, PathBuf)> {
    let mut v = vec![];
    let mut add = |c, path: PathBuf| {
        if path.is_absolute() && path.parent().is_some() {
            #[cfg(windows)]
            let path = path.components().collect();
            v.push((c, path))
        }
    };
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(h) = home {
        for c in [Packages, Partial, Backups] {
            add(c, h.join("Downloads"))
        }
        add(Screenshots, h.join("Pictures/Screenshots"));
        add(Recordings, h.join("Videos/Captures"));
        add(Recordings, h.join("Videos/Recordings"));
        add(Backups, h.join("Backups"));
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| h.join("AppData/Local"));
        let tmp = env::temp_dir();
        if tmp.starts_with(&h) && tmp != h {
            add(Temp, tmp.clone());
            add(Logs, tmp.clone());
            add(Dumps, tmp);
        }
        #[cfg(target_os = "linux")]
        add(Temp, PathBuf::from("/tmp"));
        add(Temp, h.join(".cache/tmp"));
        add(Dumps, local.join("CrashDumps"));
        add(Logs, h.join(".local/state/logs"));
        for dir in [
            "EpicGamesLauncher/Saved/Logs",
            "GameJoltClient/logs",
            "itch/logs",
        ] {
            add(Logs, local.join(dir))
        }
        for dir in [
            "Google/Chrome/User Data/Default/Cache/Cache_Data",
            "Microsoft/Edge/User Data/Default/Cache/Cache_Data",
            "EpicGamesLauncher/Saved/webcache/Cache/Cache_Data",
            "Steam/htmlcache/Cache/Cache_Data",
        ] {
            add(Cache, local.join(dir))
        }
        for dir in [
            "thumbnails",
            "google-chrome/Default/Cache/Cache_Data",
            "chromium/Default/Cache/Cache_Data",
        ] {
            add(Cache, h.join(".cache").join(dir))
        }
        for dir in [
            "D3DSCache",
            "NVIDIA/DXCache",
            "NVIDIA/GLCache",
            "AMD/DxCache",
        ] {
            add(Shaders, local.join(dir))
        }
        add(Shaders, h.join(".cache/mesa_shader_cache"));
    }
    for (src, path) in libraries {
        if src == "Steam" && path.ends_with("steamapps/common") {
            let apps = path.parent().unwrap();
            for (kind, d) in [
                (Downloads, "downloading"),
                (Workshop, "workshop/content"),
                (Proton, "compatdata"),
                (Shaders, "shadercache"),
            ] {
                add(kind, apps.join(d))
            }
            if let Some(base) = apps.parent() {
                add(Logs, base.join("logs"));
                add(Dumps, base.join("dumps"));
                add(Backups, base.join("Backups"));
                add(Screenshots, base.join("userdata"));
                add(Recordings, base.join("userdata"));
            }
        }
    }
    v
}

pub fn scan(rules: &Rules, libraries: &[(String, PathBuf)], ctrl: &Control) -> Extra {
    scan_roots(rules, libraries, ctrl, locations(libraries))
}
fn scan_roots(
    rules: &Rules,
    libraries: &[(String, PathBuf)],
    ctrl: &Control,
    mut roots: Vec<(Category, PathBuf)>,
) -> Extra {
    let mut extra = Extra::default();
    let mut seen = HashSet::new();
    #[cfg(target_os = "linux")]
    let uid = std::fs::metadata("/proc/self")
        .ok()
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m));
    let defaults = roots.len();
    roots.extend(rules.custom.iter().cloned());
    for (idx, (c, root)) in roots.into_iter().enumerate() {
        if !rules.enabled.contains(&c) || !ctrl.proceed() {
            continue;
        }
        let custom = idx >= defaults;
        if !root.is_absolute() || root.parent().is_none() {
            continue;
        }
        match checked_metadata(&root) {
            Ok(m) if m.is_dir() => {}
            Err(e) if custom || e.kind() != io::ErrorKind::NotFound => {
                extra.report.warn(&root, e);
                continue;
            }
            _ => continue,
        }
        extra.report.roots.push((c.name().into(), root.clone()));
        let mut stack = vec![(root.clone(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            if !ctrl.visit(&dir) {
                return extra;
            }
            let Ok(items) = checked_metadata(&dir).and_then(|_| fs::read_dir(&dir)) else {
                extra
                    .report
                    .warnings
                    .push(format!("Cannot read {}", dir.display()));
                continue;
            };
            for item in items.flatten() {
                if !ctrl.proceed() {
                    return extra;
                }
                let path = item.path();
                let n = file_name(&path);
                let Ok(m) = item.metadata() else { continue };
                #[cfg(target_os = "linux")]
                if root == Path::new("/tmp")
                    && (m.is_dir() || Some(std::os::unix::fs::MetadataExt::uid(&m)) != uid)
                {
                    continue;
                }
                if is_link(&m) {
                    continue;
                }
                if matches!(c, Downloads | Workshop | Proton) {
                    if !m.is_dir() || n.parse::<u32>().is_err() {
                        continue;
                    }
                    let listed = libraries.iter().any(|(s, p)| {
                        s == "Steam"
                            && p.parent().is_some_and(|d| {
                                checked_metadata(&d.join(format!("appmanifest_{n}.acf"))).is_ok()
                            })
                    });
                    if !listed || c == Downloads {
                        extra.review.push(Finding {
                            path,
                            kind: c.name(),
                            bytes: 0,
                            note: if listed {
                                "App manifest found"
                            } else {
                                "No matching manifest found in scanned libraries"
                            }
                            .into(),
                        })
                    }
                    continue;
                }
                if !c.review()
                    && (path.iter().any(|p| {
                        matches!(
                            p.to_string_lossy().to_ascii_lowercase().as_str(),
                            "windows"
                                | "windowsapps"
                                | "program files"
                                | "program files (x86)"
                                | "programdata"
                                | "system32"
                                | "installer"
                                | "package cache"
                                | "winsxs"
                                | "saved games"
                                | "save"
                                | "savegames"
                                | "saves"
                                | "mods"
                                | "workshop"
                                | "compatdata"
                                | "userdata"
                                | "common"
                                | "documents"
                                | ".git"
                                | ".trash"
                                | "trash"
                                | "$recycle.bin"
                                | "etc"
                                | "usr"
                                | "var"
                                | "boot"
                                | "sys"
                                | "proc"
                                | "dev"
                        )
                    }) || (custom && path.iter().any(|p| p.eq_ignore_ascii_case("saved")))
                        || matches!(n.as_str(), "index" | "data_0"))
                {
                    continue;
                }
                if m.is_dir() {
                    if depth
                        < if matches!(c, Packages | Partial) {
                            1
                        } else {
                            8
                        }
                    {
                        stack.push((path, depth + 1))
                    }
                    continue;
                }
                // Do not treat arbitrary pictures, binary data or cache database
                // segments as disposable when a custom folder is supplied.
                if custom
                    && match c {
                        Cache => !n.ends_with(".cache"),
                        Shaders => ![".shadercache", ".dxvk-cache", ".foz"]
                            .iter()
                            .any(|s| n.ends_with(s)),
                        _ => false,
                    }
                {
                    continue;
                }
                if !m.is_file()
                    || !class(c, &n)
                    || m.len() == 0
                    || m.len() < u64::from(rules.minimum_mib) * 1048576
                {
                    continue;
                }
                if root.ends_with("userdata")
                    && !path
                        .iter()
                        .any(|v| v == "screenshots" || v == "gamerecordings")
                {
                    continue;
                }
                let Ok(snapshot) = Snapshot::read(&m) else {
                    continue;
                };
                if !c.review()
                    && snapshot.modified.elapsed().unwrap_or_default()
                        < Duration::from_secs(u64::from(rules.age.max(1)) * 86400)
                {
                    continue;
                }
                if !seen.insert(path_key(&path)) {
                    continue;
                }
                if c.review() {
                    extra.review.push(Finding {
                        path,
                        kind: c.name(),
                        bytes: m.len(),
                        note: "Inspect in folder".into(),
                    })
                } else {
                    extra.report.files.push(Installer {
                        path,
                        kind: c.name(),
                        source: "PC",
                        snapshot,
                        identical: None,
                    })
                }
            }
        }
    }
    extra
        .report
        .files
        .sort_by_key(|f| std::cmp::Reverse(f.bytes()));
    extra.review.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    extra
}

pub fn digest(path: &Path, ctrl: &Control) -> io::Result<[u8; 32]> {
    if !checked_metadata(path)?.is_file() {
        return Err(io::Error::other("Expected a regular file"));
    }
    let mut f = fs::File::open(path)?;
    let mut sha = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        if !ctrl.proceed() {
            return Err(io::Error::other("Cancelled"));
        }
        let n = std::io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finalize().into())
}
// Hash only equal-size candidates. A match never selects a file for recycling.
pub fn compare(files: &mut [Installer], review: &mut [Finding], ctrl: &Control) -> Vec<String> {
    let mut sizes = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        sizes
            .entry((false, f.bytes()))
            .or_insert_with(Vec::new)
            .push(i)
    }
    for (i, f) in review.iter().enumerate() {
        if f.kind == Screenshots.name() {
            sizes
                .entry((true, f.bytes))
                .or_insert_with(Vec::new)
                .push(i)
        }
    }
    let mut warnings = vec![];
    let mut number = 0;
    for ((media, _), indices) in sizes {
        if indices.len() < 2 {
            continue;
        }
        let mut hashes = BTreeMap::new();
        for i in indices {
            let path = if media {
                &review[i].path
            } else {
                files[i].path()
            };
            if !ctrl.visit(path) {
                return warnings;
            }
            match digest(path, ctrl) {
                Ok(hash) => hashes.entry(hash).or_insert_with(Vec::new).push(i),
                Err(e) => warnings.push(format!("{} — {e}", path.display())),
            }
        }
        for group in hashes.values().filter(|v| v.len() > 1) {
            number += 1;
            for &i in group {
                if media {
                    review[i].note = format!("Identical content #{number}")
                } else {
                    files[i].identical = Some(number)
                }
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    fn old(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"old").unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(40 * 86400))
            .unwrap()
    }
    #[test]
    fn cleanup_is_opt_in_age_limited_and_ignores_personal_content() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        for n in [
            "build-setup.exe",
            "client.msi",
            "random.exe",
            "uninstall.exe",
            "video.mp4",
            "photo.png",
            "old.tmp",
            "notes.log",
            "app.cache",
            "cache.bin",
            "old.dmp",
            "data.part",
            "mods/old.tmp",
            "saves/old.tmp",
            "Windows/old.tmp",
            "data.shadercache",
        ] {
            old(&p.join(n))
        }
        fs::write(p.join("new.tmp"), b"recent").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(p.join("old.tmp"), p.join("link.tmp")).unwrap();
        let mut rules = Rules {
            age: 30,
            custom: CATEGORIES.iter().map(|c| (*c, p.into())).collect(),
            ..Default::default()
        };
        let ctrl = Control::default();
        assert!(
            scan_roots(&rules, &[], &ctrl, vec![])
                .report
                .files
                .is_empty()
        );
        rules.enabled = CATEGORIES.to_vec();
        let mut extra = scan_roots(&rules, &[], &ctrl, vec![]);
        let mut files: Vec<_> = extra
            .report
            .files
            .iter()
            .map(|f| file_name(f.path()))
            .collect();
        files.sort();
        assert_eq!(
            files,
            [
                "app.cache",
                "build-setup.exe",
                "client.msi",
                "data.part",
                "data.shadercache",
                "notes.log",
                "old.dmp",
                "old.tmp"
            ]
        );
        assert_eq!(extra.review.len(), 2);
        assert!(compare(&mut extra.report.files, &mut extra.review, &ctrl).is_empty());
        assert!(extra.report.files.iter().all(|f| f.identical == Some(1)));
        assert_eq!(fs::read(p.join("photo.png")).unwrap(), b"old");
        ctrl.cancel();
        assert!(
            scan_roots(&rules, &[], &ctrl, vec![])
                .report
                .files
                .is_empty()
        );
    }
    #[test]
    fn missing_workshop_and_proton_manifests_produce_review_only_results() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("steamapps");
        for dir in [
            "workshop/content/101",
            "workshop/content/102",
            "compatdata/101",
            "compatdata/102",
            "downloading/102",
        ] {
            old(&p.join(dir).join("save.tmp"))
        }
        fs::write(p.join("appmanifest_102.acf"), b"record").unwrap();
        let rules = Rules {
            enabled: vec![Workshop, Proton, Downloads],
            ..Default::default()
        };
        let r = scan(
            &rules,
            &[("Steam".into(), p.join("common"))],
            &Control::default(),
        );
        assert_eq!(r.review.len(), 3);
        assert!(r.report.files.is_empty());
    }
}
