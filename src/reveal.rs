//! Select the original item inside its parent. Never construct a shell command.
use std::{io, path::Path};

pub fn containing_folder(path: &Path) -> io::Result<()> {
    if !games_rustodian::checked_metadata(path).is_ok_and(|m| m.is_file() || m.is_dir()) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Folder or file is unavailable. Connect the drive and rescan.",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("No containing folder"))?;
    if !select(path) {
        super::game_view::open_folder(parent)?;
    }
    Ok(())
}

#[cfg(windows)]
fn select(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::PCWSTR,
    };
    let path: std::path::PathBuf = path.components().collect();
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: wide is terminated and lives through the parse. With no child
    // array the Shell selects the item identified by this absolute PIDL.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return false;
        }
        let item = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        let ok = !item.is_null() && SHOpenFolderAndSelectItems(item, None, 0).is_ok();
        if !item.is_null() {
            ILFree(Some(item));
        }
        CoUninitialize();
        ok
    }
}

#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    let mut uri = "file://".to_owned();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(char::from(b))
        } else {
            write!(uri, "%{b:02X}").unwrap();
        }
    }
    uri
}

#[cfg(target_os = "linux")]
fn select(path: &Path) -> bool {
    std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "2",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("['{}']", file_uri(path)))
        .arg("")
        .output()
        .is_ok_and(|o| o.status.success())
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn preserves_literal_characters_in_file_manager_requests() {
    assert_eq!(
        file_uri(Path::new("/games/Chad's #2, 50% [β]")),
        "file:///games/Chad%27s%20%232%2C%2050%25%20%5B%CE%B2%5D"
    );
}
