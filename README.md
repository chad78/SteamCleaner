# Steam Cleaner

Steam Cleaner compares installed games across launchers and drives. It also finds copies of prerequisite installers bundled with PC games. Review the files, select the ones you want to remove and send them to the Windows Recycle Bin or Linux trash. The scan runs locally and starts with **nothing selected**.

This is a Rust beta of [Chad's fork](https://github.com/chad78/SteamCleaner) of [Andrew Sampson's Steam Cleaner](https://github.com/Codeusa/SteamCleaner). It replaces version 2.4's Windows-only .NET app. There are no advertisements, background update requests or administrator prompts.

## Using the desktop app

Choose **System**, **Light** or **Dark** from the **Theme** menu at the top of the window. System follows your desktop appearance by default. Steam Cleaner remembers your choice between launches.

1. Run `steam-cleaner.exe` on Windows or `steam-cleaner` on Linux as your regular user. Open **Folders** to check the scan locations. **Add folder** accepts a game, a library of games, a Steam installation or an installer folder. Added folders last for the session.
2. Check **Issues** if present. Unavailable folders or invalid manifests can leave the results incomplete. Use **Rescan** after changing a library.
3. Review the largest files first. Filter by path, launcher or installer type. **Select visible** adds the matches to your selection. **Clear all** clears it across filters.
4. Close games and launchers. Choose **Review selection** to see every selected path, including hidden matches. **Cancel** leaves the files untouched. **Move to trash** runs the cleanup and scans again.
5. Start your games before emptying the bin. Restore any needed files using the operating system. The displayed sizes are file lengths. Disk space is recovered only after the items leave the trash.

Keep installers for games that have yet to run or need offline repair. A matching name cannot establish whether a file is still needed. Launchers may restore the files on verification or update. Windows may deny changes to protected installations. Steam Cleaner reports failures and has no permanent-delete fallback.

## Compare games and editions

Connect the drives you want to compare and open **Duplicate games**. Choose **Rescan** after connecting or disconnecting a drive. **Search locations** lists the folders checked. On Windows the comparison also checks common library layouts on attached fixed and removable drives, including `SteamLibrary`, `Games\SteamLibrary`, `Epic Games`, `GOG Games` and `EA Games`. These extra locations are only probed for the game comparison. On either platform, use **Add folder** for a custom or unregistered library. On Linux, select a mounted library if Steam doesn't list it.

| View or label | What it means |
| --- | --- |
| All matches | Repeated installations and related editions. Filter by **Same launcher** or **Across launchers**. Use **Any launcher** to include unidentified folders. |
| Same launcher ID | Two or more distinct install directories share a product identifier within one launcher. IDs from different stores are never equated. |
| Possible match by title or folder name | Titles agree after case, punctuation and spacing are normalized. A folder label is a fallback where metadata is missing. |
| Related editions | Titles share a base name after recognizing common labels such as Demo, Original, Full Game, HD Remaster and Definitive Edition. Each original title and path stays visible. |
| All games | Search the complete detected inventory, including unmatched titles and sequels. A numbered sequel has its own comparison key. |

Steam app manifests, launcher records, local GOG game information and Epic installation markers supply IDs or titles where available. A directory registered twice counts once. Matching uses local metadata and title patterns without a game database. Similar names may refer to different games. Unusual subtitles, localized names and renamed folders can prevent matches. The scanner cannot tell which save data or edition you want to keep.

Use **Open folder** beside a game to open its location in the system file manager. **Copy path** copies its location. A **Steam library and manifest** label means the scan found a game manifest in a Steam library detected from local configuration or common installation locations. **Steam manifest only** means a manifest was found without that library being automatically detected. **Launcher record** means another launcher’s local record names the folder. Records can be stale, and multiple copies can have records. These labels do not prove which copy the launcher will start. If no such evidence is available, the app shows **Launcher status unknown**. Verify the location in the launcher before choosing a copy to remove.

The game comparison is **read-only**. Check the launcher, ID and installation path before choosing whether to uninstall through that launcher. Only files in the separate **Installers** view can be recycled.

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
.\steam-scan.exe --duplicates
.\steam-scan.exe --games "D:\SteamLibrary" "E:\SteamLibrary" "F:\GOG Games"
```

The default output lists tab-separated bytes, launcher, prerequisite and full path. Use `--duplicates` to list matching games and related editions, or `--games` to include single installations. Game rows contain group title, reason, launcher, ID, original title and path. Counts and warnings go to standard error. Exit code 2 means the scan reported issues.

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
