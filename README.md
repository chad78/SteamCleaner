# Steam Cleaner

Steam Cleaner finds copies of prerequisite installers bundled with PC games. Review the files, select the ones you want to remove and send them to the Windows Recycle Bin or Linux trash. The scan runs locally and starts with **nothing selected**.

This is a Rust beta of [Chad's fork](https://github.com/chad78/SteamCleaner) of [Andrew Sampson's Steam Cleaner](https://github.com/Codeusa/SteamCleaner). It replaces version 2.4's Windows-only .NET app. There are no advertisements, background update requests or administrator prompts.

## Using the desktop app

1. Run `steam-cleaner.exe` on Windows or `steam-cleaner` on Linux as your regular user. Open **Folders** to check the scan locations. **Add folder** accepts a game, a library of games, a Steam installation or an installer folder. Added folders last for the session.
2. Check **Issues** if present. Unavailable folders or invalid manifests can leave the results incomplete. Use **Rescan** after changing a library.
3. Review the largest files first. Filter by path, launcher or installer type. **Select visible** adds the matches to your selection. **Clear all** clears it across filters.
4. Close games and launchers. Choose **Review selection** to see every selected path, including hidden matches. **Cancel** leaves the files untouched. **Move to trash** runs the cleanup and scans again.
5. Start your games before emptying the bin. Restore any needed files using the operating system. The displayed sizes are file lengths. Disk space is recovered only after the items leave the trash.

Keep installers for games that have yet to run or need offline repair. A matching name cannot establish whether a file is still needed. Launchers may restore the files on verification or update. Windows may deny changes to protected installations. Steam Cleaner reports failures and has no permanent-delete fallback.

## What gets scanned

| Source | Discovery |
| --- | --- |
| Steam on Windows | User and machine registry entries, Program Files |
| Steam on Linux | Standard Steam, Debian, Flatpak and Snap locations |
| Additional Steam libraries | Current and legacy `libraryfolders.vdf` entries and older `BaseInstallFolder_*` values. Only the corresponding `steamapps/common` trees are scanned. |
| EA app and Origin | EA Games and Electronic Arts registry entries and default game folders |
| Ubisoft Connect and Uplay | Launcher install keys and default games folder |
| GOG Galaxy | GOG game registry entries and default games folder |
| Epic Games | Completed installations in launcher `.item` manifests |
| Battle.net | Installation paths from the Agent's protobuf `product.db` |
| Nexon | `installedApps` entries in `apps-settings.db` and the default library |
| Desura and GameStop | Legacy uninstall registry entries |
| Other locations | **Add folder** on either platform |

Non-Steam automatic detection is Windows-only. Launchers can change formats or omit install locations. Use the actual local game folder for an unrecognized installation. Selecting a Steam installation also reads its library list.

The scanner looks for known DirectX, Visual C++, Unreal Engine, .NET, PhysX, XNA and OpenAL installer names under recognized installer directories. It includes selected DirectX cabinets only alongside `DXSETUP.exe`. See [the matching rules](src/scan.rs). Scans are depth-limited and don't create folders. Steamworks Shared, Proton runtimes, protected game locations and common saves, mods and workshop directories are excluded. The old broad matches for executable files, shared libraries and Ren'Py platform files have been retired.

The app skips symlinks and Windows reparse points. It rechecks the path, file type, size and timestamps immediately before recycling. Use trusted game folders and avoid concurrent changes. The final filesystem check and the system trash operation are separate steps.

## Read-only command line

Run `steam-scan` without arguments for automatic discovery or pass folders to limit the starting locations. The command has no cleanup mode.

```powershell
.\steam-scan.exe "D:\SteamLibrary" "D:\EA Games"
```

Each output line has tab-separated bytes, launcher, prerequisite and full path. Counts and warnings go to standard error. Exit code 2 means the scan reported issues.

## Build and test

Use stable Rust with Cargo (edition 2024, Rust 1.95 or newer). The Windows MSVC target needs Visual Studio C++ build tools and the Windows SDK. Linux desktop builds use X11 or Wayland, OpenGL and a file chooser portal. Linux cleanup requires GIO (`libglib2.0-bin` on Debian or Ubuntu).

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release --bins
```

Executables land in `target/release`. To build just the terminal scanner, use `cargo build --locked --release --no-default-features --bin steam-scan`. The [build workflow](.github/workflows/build.yml) checks Windows and Linux and packages binaries as workflow artifacts.

## License

[GNU GPL version 3](LICENSE). The original C# implementation remains in [the fork's history](https://github.com/chad78/SteamCleaner/tree/166f7a4d0e3ee63631ae833fea344e45f576c1b1).
