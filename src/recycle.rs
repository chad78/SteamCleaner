use std::path::Path;

#[cfg(windows)]
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::PCWSTR,
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: created only after successful initialization on this thread.
            unsafe { CoUninitialize() };
        }
    }

    // The Shell can reject mixed separators (E_INVALIDARG) even when Rust opened the file.
    let path: std::path::PathBuf = path.components().collect();
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: COM calls stay on this worker. The path is a checked local file
    // and its nul-terminated buffer lives through the synchronous shell calls.
    let recycle = || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let file: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let bin: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let source: ITransferSource = file.GetParent()?.BindToHandler(None, &BHID_Transfer)?;
        // RecycleItem can fail if the bin is unavailable. Never fall back to DeleteItem.
        source.RecycleItem(&file, &bin, TSF_NORMAL.0 as u32)?;
        Ok::<_, windows::core::Error>(())
    };
    recycle().map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    let output = std::process::Command::new("gio")
        .arg("trash")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| format!("Could not run gio trash — {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().into())
    }
}
