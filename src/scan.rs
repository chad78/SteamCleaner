use std::{
    collections::HashSet,
    fs::{self, Metadata},
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use crate::{Control, discover::Libraries};
pub mod extras;

#[derive(Default)]
pub struct Report {
    pub roots: Vec<(String, PathBuf)>,
    pub files: Vec<Installer>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Installer {
    path: PathBuf,
    pub kind: &'static str,
    pub source: &'static str,
    snapshot: Snapshot,
    pub identical: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    bytes: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64),
}

impl Snapshot {
    fn read(meta: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            bytes: meta.len(),
            modified: meta.modified()?,
            created: meta.created().ok(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino()),
        })
    }
}

impl Installer {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn age_days(&self) -> u64 {
        self.snapshot
            .modified
            .elapsed()
            .unwrap_or_default()
            .as_secs()
            / 86400
    }
    pub fn bytes(&self) -> u64 {
        self.snapshot.bytes
    }

    pub fn recycle(&self) -> Result<(), String> {
        self.try_recycle(crate::recycle::move_to_trash)
    }

    fn try_recycle(
        &self,
        move_file: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        // Revalidate the scanned file before handing its path to the trash backend.
        // A missing file, changed snapshot or unsafe ancestor requires a new scan.
        let meta = checked_metadata(&self.path).map_err(|e| e.to_string())?;
        if !meta.is_file() || Snapshot::read(&meta).map_err(|e| e.to_string())? != self.snapshot {
            return Err("File changed since scan. Scan again.".into());
        }
        move_file(&self.path)
    }
}

pub fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT includes junctions and volume mounts.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

// Check every ancestor, including those outside the supplied library. Canonicalizing
// first would silently turn a junction into a trusted path to its destination.
pub fn checked_metadata(path: &Path) -> io::Result<Metadata> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(io::Error::other("Expected an absolute path without '..'"));
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
            || path.components().any(|c| {
                matches!(c, Component::Normal(n)
                if n.to_string_lossy().ends_with([' ', '.']) || n.to_string_lossy().contains(':'))
            })
        {
            return Err(io::Error::other("Expected a local drive path"));
        }
    }
    let mut current = PathBuf::new();
    let mut last = None;
    for component in path.components() {
        current.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let meta = fs::symlink_metadata(&current)?;
        if is_link(&meta) {
            return Err(io::Error::other("Link or reparse point skipped"));
        }
        last = Some(meta);
    }
    last.ok_or_else(|| io::Error::other("Missing path"))
}

fn protected(path: &Path) -> bool {
    path.iter().any(|part| {
        let name = part.to_string_lossy().to_ascii_lowercase();
        [
            "heroes of the storm",
            "starcraft",
            "penumbra overture",
            "medieval ii total war",
            "steamworks shared",
            "steamlinuxruntime",
            "proton ",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
            || matches!(
                name.as_str(),
                "workshop" | "userdata" | "compatdata" | "shadercache" | "saves" | "mods"
            )
    })
}

fn installer_dir(name: &str) -> bool {
    matches!(
        name,
        "_commonredist"
            | "redist"
            | "redistributables"
            | "_redist"
            | "directx"
            | "directx9"
            | "dxredist"
            | "dxsetup"
            | "vcredist"
            | "vcruntime"
            | "__installer"
            | "installer"
            | "installers"
            | "support"
            | "_support"
            | "prerequisites"
            | "prereqs"
            | "dotnet"
            | "physx"
            | "xna"
    )
}

// An installer-directory match is not sufficient by itself: only known filenames
// qualify. DirectX cabinet names also need a setup executable in that directory.
fn classify(name: &str, dx_bundle: bool) -> Option<&'static str> {
    match name {
        "dxsetup.exe" | "dxwebsetup.exe" | "directx_jun2010_redist.exe" => Some("DirectX"),
        "vcredist_x86.exe"
        | "vcredist_x64.exe"
        | "vcredist_arm.exe"
        | "vc_redist.x86.exe"
        | "vc_redist.x64.exe"
        | "vc_redist.arm64.exe"
        | "vcredist.msi"
        | "vc_runtimeadditional_x64.msi"
        | "vc_runtimeadditional_x86.msi"
        | "vc_runtimeminimum_x64.msi"
        | "vc_runtimeminimum_x86.msi" => Some("Visual C++"),
        "ue4prereqsetup_x64.exe" | "ue4prereqsetup_x86.exe" | "ueprereqsetup_x64.exe" => {
            Some("Unreal Engine")
        }
        "xnafx40_redist.msi" | "xnafx31_redist.msi" => Some("XNA"),
        "oalinst.exe" => Some("OpenAL"),
        "dotnetfx35.exe" | "dotnetfx40_full_x86_x64.exe" | "dotnetfx40_client_x86_x64.exe" => {
            Some(".NET")
        }
        "physx_systemsoftware.exe" | "physx_9.13.0604_systemsoftware.msi" => Some("PhysX"),
        _ if dx_bundle && dx_cab(name) => Some("DirectX"),
        _ => None,
    }
}

fn dx_cab(name: &str) -> bool {
    if matches!(
        name,
        "dxupdate.cab" | "dsetup32.cab" | "dxdllreg_x86.cab" | "dxdllreg_x64.cab"
    ) {
        return true;
    }
    let Some((date, component)) = name.split_once('_') else {
        return false;
    };
    if date.len() != 7 {
        return false;
    }
    let Some(month) = date.get(..3) else {
        return false;
    };
    matches!(
        month,
        "jan"
            | "feb"
            | "mar"
            | "apr"
            | "may"
            | "jun"
            | "jul"
            | "aug"
            | "sep"
            | "oct"
            | "nov"
            | "dec"
    ) && matches!(date[3..].parse::<u16>(), Ok(2004..=2010))
        && [
            "d3dx",
            "d3dcompiler_",
            "xinput_",
            "xaudio_",
            "xact_",
            "x3daudio_",
            "xapofx_",
            "d3dcsx_",
        ]
        .iter()
        .any(|prefix| component.starts_with(prefix))
        && (component.ends_with("_x86.cab") || component.ends_with("_x64.cab"))
}

pub fn run(manual: &[PathBuf], automatic: bool) -> Report {
    inspect(manual, automatic, &Control::default())
}
pub fn inspect(manual: &[PathBuf], automatic: bool, control: &Control) -> Report {
    let libraries = Libraries::discover(manual, automatic);
    let mut report = Report {
        warnings: libraries.warnings,
        ..Report::default()
    };
    let mut visited = HashSet::new();
    for (source, root) in libraries.roots {
        report.roots.push((source.into(), root.clone()));
        // A supplied folder may be a game, a library of games, or the redist folder itself.
        let in_bundle = installer_dir(&file_name(&root));
        let mut pending = vec![(root, 0, in_bundle)];
        while let Some((dir, depth, bundle)) = pending.pop() {
            if !control.visit(&dir) {
                return report;
            }
            // The same directory can be reached through overlapping roots with
            // different installer context. Include that context in the visited key.
            if protected(&dir) || !visited.insert((path_key(&dir), bundle)) {
                continue;
            }
            let entries = match checked_metadata(&dir).and_then(|_| fs::read_dir(&dir)) {
                Ok(entries) => entries,
                Err(e) => {
                    report.warn(&dir, e);
                    continue;
                }
            };
            let mut files = Vec::new();
            for entry in entries {
                if !control.proceed() {
                    return report;
                }
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        report.warn(&dir, e);
                        continue;
                    }
                };
                let path = entry.path();
                // Avoid an extra metadata lookup for every game asset.
                if !bundle && entry.file_type().is_ok_and(|t| !t.is_dir()) {
                    continue;
                }
                let meta = match entry.metadata() {
                    Ok(meta) if !is_link(&meta) => meta,
                    Ok(_) => continue,
                    Err(e) => {
                        report.warn(&path, e);
                        continue;
                    }
                };
                if meta.is_dir() && depth < 7 {
                    let name = file_name(&path);
                    let next_bundle = bundle || installer_dir(&name);
                    // Limit exploration outside known installer trees. Unreal puts
                    // prerequisites under Engine/Extras/Redist/en-us.
                    if next_bundle
                        || depth == 0
                        || matches!(name.as_str(), "engine" | "extras" | "content")
                    {
                        pending.push((path, depth + 1, next_bundle));
                    }
                } else if bundle && meta.is_file() && meta.len() > 0 {
                    files.push((file_name(&path), path, meta));
                }
            }
            let dx_bundle = files.iter().any(|(name, _, _)| name == "dxsetup.exe");
            for (name, path, meta) in files {
                if let Some(kind) = classify(&name, dx_bundle) {
                    match Snapshot::read(&meta) {
                        Ok(snapshot) => report.files.push(Installer {
                            path,
                            kind,
                            source,
                            snapshot,
                            identical: None,
                        }),
                        Err(e) => report.warn(&path, e),
                    }
                }
            }
        }
    }
    report
        .files
        .sort_by(|a, b| b.bytes().cmp(&a.bytes()).then(a.path.cmp(&b.path)));
    report
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

pub fn path_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    return PathBuf::from(path.to_string_lossy().replace('/', "\\").to_lowercase());
    #[cfg(not(windows))]
    path.to_owned()
}

impl Report {
    fn warn(&mut self, path: &Path, error: io::Error) {
        self.warnings.push(format!("{} — {error}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn file(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"sample").unwrap();
        path
    }

    fn scan(root: &Path) -> Report {
        run(&[root.into()], false)
    }

    #[test]
    fn matches_only_installers_in_expected_locations() {
        let root = tempdir().unwrap();
        let expected = [
            (
                "Game/_CommonRedist/vcredist/2019/VC_REDIST.x64.EXE",
                "Visual C++",
            ),
            (
                "Game/Engine/Extras/Redist/en-us/UE4PrereqSetup_x64.exe",
                "Unreal Engine",
            ),
            ("Game/__Installer/directx/redist/DXSETUP.exe", "DirectX"),
            ("Game/Support/XNA/xnafx40_redist.msi", "XNA"),
            ("Game/Installers/oalinst.exe", "OpenAL"),
            ("Game/Redist/dotnetfx35.exe", ".NET"),
            ("Game/Redist/PhysX_SystemSoftware.exe", "PhysX"),
        ];
        for (name, _) in expected {
            file(root.path(), name);
        }
        for name in [
            "Game/Support/Game.exe",
            "Game/Support/also.txt",
            "Game/Support/game.so",
            "Game/Support/files.cab",
            "Game/Support/install.msi",
            "Game/Support/dxsetup.exe.old",
            "Game/lib/linux-x86_64/game.so",
            "Game/lib/darwin/library.dylib",
            "Game/Supportive/dxsetup.exe",
            "Game/dxsetup.exe",
            "Game/Redist/vcredist.dll",
            "Game/Miles/vcredist_x64.exe",
            "Game/Redist/mods/dxsetup.exe",
            "Game/Redist/saves/dxsetup.exe",
        ] {
            file(root.path(), name);
        }
        let report = scan(root.path());
        assert!(report.warnings.is_empty());
        assert_eq!(report.files.len(), expected.len());
        for (name, kind) in expected {
            assert!(
                report
                    .files
                    .iter()
                    .any(|f| f.path == root.path().join(name) && f.kind == kind)
            );
        }
    }

    #[test]
    fn protects_known_games_and_shared_content() {
        let root = tempdir().unwrap();
        for name in [
            "Heroes of the Storm",
            "StarCraft II",
            "Penumbra Overture",
            "Medieval II Total War",
            "Steamworks Shared",
            "SteamLinuxRuntime_soldier",
            "Proton 10.0",
            "workshop",
            "userdata",
            "compatdata",
            "shadercache",
        ] {
            file(root.path(), &format!("{name}/Redist/DXSETUP.exe"));
        }
        assert!(scan(root.path()).files.is_empty());
    }

    #[test]
    fn dx_cabinets_need_matching_setup_in_same_directory() {
        let root = tempdir().unwrap();
        for name in [
            "Jun2010_D3DX9_43_x64.cab",
            "Apr2007_XInput_x86.cab",
            "DXUpdate.cab",
            "JUN2010_XAudio_x86.cab",
            "Jun2010_Game_x64.cab",
            "Jan2009_XACT_x86.cab.bak",
        ] {
            file(root.path(), &format!("DirectX/{name}"));
        }
        assert!(scan(root.path()).files.is_empty());
        file(root.path(), "DirectX/DXSETUP.EXE");
        assert_eq!(scan(root.path()).files.len(), 5);
    }

    #[test]
    fn nested_and_repeated_roots_do_not_duplicate_results() {
        let root = tempdir().unwrap();
        let game = root.path().join("game");
        let first = file(&game, "redist/dxsetup.exe");
        file(&game, "redist/oalinst.exe");
        fs::write(&first, [0; 25]).unwrap();
        let report = run(&[root.path().into(), game.clone(), game], false);
        assert_eq!(report.files.len(), 2);
        assert_eq!(report.files[0].path, first);
        assert_eq!(report.files.iter().map(Installer::bytes).sum::<u64>(), 31);
    }

    #[test]
    fn missing_root_is_reported_and_never_created() {
        let root = tempdir().unwrap();
        let missing = root.path().join("missing");
        file(root.path(), "Game/Redist/DXSetup.exe");
        let report = run(&[missing.clone(), root.path().into()], false);
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.warnings.len(), 1);
        assert!(!missing.exists());
    }

    #[test]
    fn changed_or_missing_file_never_reaches_trash() {
        let root = tempdir().unwrap();
        let path = file(root.path(), "redist/dxsetup.exe");
        let item = scan(root.path()).files.pop().unwrap();
        fs::write(&path, b"replacement").unwrap();
        assert!(item.try_recycle(|_| panic!()).is_err());
        fs::remove_file(path).unwrap();
        assert!(item.try_recycle(|_| panic!()).is_err());
    }

    #[test]
    fn trash_error_is_returned_without_deleting() {
        let root = tempdir().unwrap();
        let path = file(root.path(), "redist/dxsetup.exe");
        let item = scan(root.path()).files.pop().unwrap();
        let result = item.try_recycle(|p| {
            assert_eq!(p, path);
            Err("unavailable".into())
        });
        assert_eq!(result.unwrap_err(), "unavailable");
        assert!(path.exists());
    }

    #[test]
    #[cfg(unix)]
    fn refuses_symlink_roots_files_folders_and_swapped_parents() {
        use std::os::unix::fs::symlink;
        let root = tempdir().unwrap();
        let original = file(root.path(), "redist/dxsetup.exe");
        let item = scan(root.path()).files.pop().unwrap();
        let outside = tempdir().unwrap();
        let moved = outside.path().join("redist");
        fs::rename(original.parent().unwrap(), &moved).unwrap();
        symlink(&moved, original.parent().unwrap()).unwrap();
        assert!(item.try_recycle(|_| panic!()).is_err());
        let sub = root.path().join("DirectX");
        fs::create_dir(&sub).unwrap();
        symlink(&original, sub.join("dxsetup.exe")).unwrap();
        symlink(root.path(), sub.join("loop")).unwrap();
        assert!(scan(root.path()).files.is_empty());
        assert!(!scan(original.parent().unwrap()).warnings.is_empty());
    }
}
