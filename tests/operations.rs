use std::{fs, process::Command};
use tempfile::tempdir;

#[test]
fn terminal_scans_only_requested_paths_and_never_cleans() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Redist");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("dxsetup.exe");
    fs::write(&file, b"sample").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_steam-scan"))
        .arg(&dir)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(
        String::from_utf8(result.stdout).unwrap().trim_end(),
        format!("6\tCustom\tDirectX\t{}", file.display())
    );
    assert_eq!(fs::read(&file).unwrap(), b"sample");
    let result = Command::new(env!("CARGO_BIN_EXE_steam-scan"))
        .arg(dir.join("missing"))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_trash_preserves_file_and_restore_metadata() {
    // Isolate GIO in a child process so the test runner's environment is unchanged.
    if std::env::var_os("STEAM_CLEANER_TRASH_TEST").is_none() {
        let root = tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "linux_trash_preserves_file_and_restore_metadata"])
            .env("STEAM_CLEANER_TRASH_TEST", "1")
            .env("XDG_DATA_HOME", root.path())
            .env("HOME", root.path())
            .env("TMPDIR", root.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Redist");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("dxsetup.exe");
    fs::write(&file, b"sample").unwrap();
    let result = steam_cleaner::run(&[dir], false);
    result.files[0].recycle().unwrap();
    let trash = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("Trash");
    assert!(!file.exists());
    assert_eq!(
        fs::read(trash.join("files/dxsetup.exe")).unwrap(),
        b"sample"
    );
    assert!(
        fs::read_to_string(trash.join("info/dxsetup.exe.trashinfo"))
            .unwrap()
            .contains("Path=")
    );
}

#[cfg(windows)]
#[test]
fn scanner_never_follows_windows_junctions() {
    let local = tempdir().unwrap();
    let external = tempdir().unwrap();
    fs::write(external.path().join("dxsetup.exe"), b"sample").unwrap();
    let link = local.path().join("Redist");
    assert!(
        Command::new("cmd.exe")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(&link)
            .arg(external.path())
            .status()
            .unwrap()
            .success()
    );
    assert!(
        steam_cleaner::run(&[local.path().into()], false)
            .files
            .is_empty()
    );
    let direct = steam_cleaner::run(&[link], false);
    assert!(direct.files.is_empty());
    assert!(!direct.warnings.is_empty());
}

#[cfg(windows)]
#[test]
#[ignore = "Run on a disposable Windows runner with a Recycle Bin"]
fn recycle_disposable_windows_installer() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Redist");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("dxsetup.exe");
    let keep = dir.join("game.exe");
    fs::write(&file, b"Steam Cleaner test").unwrap();
    fs::write(&keep, b"keep").unwrap();
    let report = steam_cleaner::run(&[dir], false);
    assert_eq!(report.files.len(), 1);
    report.files[0].recycle().unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read(keep).unwrap(), b"keep");
}
