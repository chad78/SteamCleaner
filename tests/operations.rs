use std::{fs, process::Command};
use tempfile::tempdir;

#[test]
fn terminal_scans_only_requested_paths_and_never_cleans() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Redist");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("dxsetup.exe");
    fs::write(&file, b"sample").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_rustodian-scan"))
        .arg(&dir)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(
        String::from_utf8(result.stdout).unwrap().trim_end(),
        format!("6\tCustom\tDirectX\t{}", file.display())
    );
    assert_eq!(fs::read(&file).unwrap(), b"sample");
    let result = Command::new(env!("CARGO_BIN_EXE_rustodian-scan"))
        .arg(dir.join("missing"))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_trash_preserves_file_and_restore_metadata() {
    // Isolate GIO in a child process so the test runner's environment is unchanged.
    if std::env::var_os("GAMES_RUSTODIAN_TRASH_TEST").is_none() {
        let root = tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "linux_trash_preserves_file_and_restore_metadata"])
            .env("GAMES_RUSTODIAN_TRASH_TEST", "1")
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
    let result = games_rustodian::run(&[dir], false);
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
        games_rustodian::run(&[local.path().into()], false)
            .files
            .is_empty()
    );
    let direct = games_rustodian::run(&[link], false);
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
    fs::write(&file, b"Games Rustodian test").unwrap();
    fs::write(&keep, b"keep").unwrap();
    let report = games_rustodian::run(&[dir], false);
    assert_eq!(report.files.len(), 1);
    report.files[0].recycle().unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read(keep).unwrap(), b"keep");
}

#[test]
fn terminal_compares_installs_and_reports_editions_without_modifying_games() {
    let root = tempdir().unwrap();
    let mut files = vec![];
    let drives = [root.path().join("A"), root.path().join("B")];
    for (drive, game) in [
        (0, "Aurora"),
        (1, "Aurora"),
        (1, "Aurora Demo"),
        (1, "Aurora Remastered"),
        (0, "Aurora 2"),
    ] {
        let path = drives[drive].join(game);
        fs::create_dir_all(&path).unwrap();
        let file = path.join("run.exe");
        fs::write(&file, b"sample").unwrap();
        files.push(file);
    }
    for (flag, expected) in [("--duplicates", 4), ("--games", 5)] {
        let output = Command::new(env!("CARGO_BIN_EXE_rustodian-scan"))
            .arg(flag)
            .args(&drives)
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), expected);
        assert!(text.contains("Related editions"));
        assert!(text.contains("Aurora Demo") && text.contains("Aurora Remastered"));
        assert_eq!(text.contains("Aurora 2"), flag == "--games");
        assert!(text.lines().all(|row| row.split('\t').count() == 6));
    }
    for path in files {
        assert_eq!(fs::read(path).unwrap(), b"sample");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_batch_trash_preserves_game_folder_and_retained_copy() {
    if std::env::var_os("RUSTODIAN_BATCH_TRASH_TEST").is_none() {
        let root = tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "linux_batch_trash_preserves_game_folder_and_retained_copy",
            ])
            .env("RUSTODIAN_BATCH_TRASH_TEST", "1")
            .env("XDG_DATA_HOME", root.path())
            .env("HOME", root.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let root = tempdir().unwrap();
    let a = root.path().join("A/Orbit");
    let b = root.path().join("B/Orbit");
    for folder in [&a, &b] {
        fs::create_dir_all(folder.join("saves")).unwrap();
        fs::write(folder.join("game.exe"), b"game").unwrap();
        fs::write(folder.join("saves/slot.sav"), b"save").unwrap();
    }
    let report = games_rustodian::find_duplicates(
        &[a.parent().unwrap().into(), b.parent().unwrap().into()],
        false,
    );
    let plan = games_rustodian::batch::plan(
        &report,
        &games_rustodian::batch::Rules::default(),
        &Default::default(),
        &Default::default(),
    );
    assert_eq!(plan.removals.len(), 1);
    assert_eq!(plan.removals[0].path, b);
    plan.removals[0].recycle().unwrap();
    assert!(a.join("game.exe").exists() && !b.exists());
    let trash = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("Trash");
    assert_eq!(
        fs::read(trash.join("files/Orbit/saves/slot.sav")).unwrap(),
        b"save"
    );
    assert!(
        fs::read_to_string(trash.join("info/Orbit.trashinfo"))
            .unwrap()
            .contains("Path=")
    );
}

#[cfg(windows)]
#[test]
#[ignore = "Run on a disposable Windows runner with a Recycle Bin"]
fn recycle_disposable_windows_game_folder() {
    let root = tempdir().unwrap();
    let a = root.path().join("A/Orbit");
    let b = root.path().join("B/Orbit");
    for folder in [&a, &b] {
        fs::create_dir_all(folder.join("saves")).unwrap();
        fs::write(folder.join("game.exe"), b"game").unwrap();
        fs::write(folder.join("saves/slot.sav"), b"save").unwrap();
    }
    let report = games_rustodian::find_duplicates(
        &[a.parent().unwrap().into(), b.parent().unwrap().into()],
        false,
    );
    let plan = games_rustodian::batch::plan(
        &report,
        &games_rustodian::batch::Rules::default(),
        &Default::default(),
        &Default::default(),
    );
    assert_eq!(plan.removals.len(), 1);
    assert_eq!(plan.removals[0].path, b);
    plan.removals[0].recycle().unwrap();
    assert!(a.join("game.exe").exists() && a.join("saves/slot.sav").exists() && !b.exists());
}

#[cfg(windows)]
#[test]
#[ignore = "Run on a disposable Windows runner with a Recycle Bin"]
fn recycle_disposable_windows_cache_with_mixed_separators() {
    use games_rustodian::{
        Control,
        extras::{Category, Rules, scan},
    };
    use std::time::{Duration, SystemTime};
    let temp = tempdir().unwrap();
    let dir = temp
        .path()
        .join("Microsoft/Edge/User Data/Default/Cache/Cache_Data");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.cache");
    let keep = dir.join("index");
    fs::write(&keep, b"keep").unwrap();
    fs::write(&file, b"Games Rustodian test").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(82 * 86400))
        .unwrap();
    let rules = Rules {
        enabled: vec![Category::Cache],
        custom: vec![(Category::Cache, dir)],
        age: 30,
        minimum_mib: 0,
    };
    let results = scan(&rules, &[], &Control::default());
    let target = results
        .report
        .files
        .iter()
        .find(|f| f.path() == file)
        .unwrap();
    target.recycle().unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read(keep).unwrap(), b"keep");
}
