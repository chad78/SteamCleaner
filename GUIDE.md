# Games Rustodian user guide

Version 1.0.2-preview.1 for Windows and Linux x64

[Download stable 1.0.1](https://github.com/chad78/SteamCleaner/releases/tag/1.0.1) · [Overview](README.md) · [License](LICENSE)

Extract the package or download an individual executable. On Linux, make standalone downloads executable with `chmod +x games-rustodian` or `chmod +x rustodian-scan`. The desktop app and the read-only scanner are written in Rust. Both run locally. Back up important saves and mods before making changes to an installation.

## Using the desktop app

Choose **System**, **Light** or **Dark** from the **Theme** menu at the top of the window. System follows your desktop appearance by default. Games Rustodian remembers your choice between launches.

1. Run `games-rustodian.exe` on Windows or `games-rustodian` on Linux as your regular user. Open **Folders** to check the scan locations. **Add folder** accepts a game, a library of games, a Steam installation or an installer folder. Games Rustodian remembers these folders. Choose **Forget** to stop including one manually. Automatically discovered paths can still appear.
2. Check **Scan issues** if present. Unavailable folders or invalid manifests can leave the results incomplete. Use **Rescan** after changing a library.
3. Review the largest files first. Filter by path, launcher or installer type. **Select visible** adds the matches to your selection. **Clear all** clears it across filters.
4. Close games, launchers and affected applications. Choose **Review selection** to see every selected path, including hidden matches. **Cancel** leaves the files untouched. **Move to trash** runs the cleanup and scans again.
5. Start your games before emptying the bin. Restore any needed files using the operating system. The displayed sizes are file lengths. Disk space is recovered only after the items leave the trash.

Keep installers for games that have yet to run or need offline repair. A matching name cannot establish whether a file is still needed. Launchers may restore the files on verification or update. Windows may deny changes to protected installations. Games Rustodian reports failures and has no permanent-delete fallback.

## Cleanup results

If an item fails, a summary opens automatically. **Cleanup failed** means no items moved to trash. **Cleanup partially completed** means some moved and others failed. A stopped batch also shows how many folders were never attempted. If cleanup was interrupted and the outcome is unknown, check the system trash and rescan before continuing.

Repeated errors appear together with a count, suggested next step and sample path. Expand **Affected paths** to see the group. **Copy error** copies the count and message. **Copy paths** includes local folder names, which may contain personal information.

Close the summary to return to your results. Choose **View details** on the banner to reopen it after a rescan. **Dismiss** clears the banner. Summary details stay in memory during this session. **Scan issues** lists problems reading the current scan separately.

## PC cleanup

Go to **PC cleanup → Categories**, check the categories you want, set an age and minimum size, then choose **Scan PC**. All categories start off. The default age is 30 days since modification. Age is a clue, and even very old files may be in use. Review individual matches in **Files**. Hover over a filename for the rule, choose **Reveal** to see it in context, or **Ignore** to hide that path. Switching tabs clears selections. Settings lets you restore ignored results.

| Category | Scope |
| --- | --- |
| Downloaded installers and partial downloads | Setup packages and interrupted downloads in the user’s Downloads folder and one level below it. A partial file may still be resumable. |
| Temporary files, old logs and crash dumps | Specific file extensions in user temp and diagnostic folders. On Linux, only directly contained, user-owned temporary files qualify in shared `/tmp`. |
| App and shader caches | Selected thumbnail, browser, launcher and graphics caches. They can be regenerated and may temporarily affect performance. |
| Inspect only | Screenshots, videos, backups, Steam downloads, Workshop folders and Proton prefixes. The app offers folder navigation for these items. Personal content may be irreplaceable. Missing app manifests can mean a library is disconnected. |

**Advanced mode** in Settings adds a folder picker to each PC category. Choose dedicated folders. Custom cache rules use narrow extensions to protect ordinary pictures and binary files. These scans don't clean the Windows Installer database or perform registry cleanup. Review-only results do not use the age cutoff. Steam folder checks look at numeric app directories. Folder sizes for these review-only directories are unknown.

**Settings → Compare file contents** calculates SHA-256 for equal-size candidate files and screenshots. Search for `identical #` to find matching files. Group numbers are local to the scan. Files with identical content may still be needed independently by different applications.

## Compare games and editions

Connect the drives you want to compare and open **Duplicate games**. Choose **Rescan** after connecting or disconnecting a drive. **Search locations** lists the folders checked. On Windows the comparison also checks common library layouts on attached fixed and removable drives, including `SteamLibrary`, `Games\SteamLibrary`, `Epic Games`, `GOG Games` and `EA Games`. These extra locations are only probed for the game comparison. On either platform, use **Add folder** for a custom or unregistered library. On Linux, select a mounted library if Steam doesn't list it.

| View or label | What it means |
| --- | --- |
| All matches | Repeated installations and related editions. Filter by **Same launcher** or **Across launchers**. Use **Any launcher** to include unidentified folders. |
| Same launcher ID | Two or more distinct install directories share a product identifier within one launcher. IDs from different stores are never equated. |
| Possible match by title or folder name | Titles agree after case, most punctuation and spacing are normalized. A plus sign remains significant. A folder label is a fallback where metadata is missing. |
| Related editions | Titles share a base name after recognizing common labels such as Demo, Original, Full Game, HD Remaster and Definitive Edition. Each original title and path stays visible. |
| All games | Search the complete detected inventory, including unmatched titles and sequels. A numbered sequel has its own comparison key. |

Steam app manifests, launcher records, local GOG game information and Epic installation markers supply IDs or titles where available. A directory registered twice counts once. Matching uses local metadata and title patterns without a game database. Similar names may refer to different games. Unusual subtitles, localized names and renamed folders can prevent matches. The scanner cannot tell which save data or edition you want to keep.

**Open containing folder** asks Explorer or a Linux file manager to highlight the game directory in its parent. If the request fails, the parent folder opens without selection. **Open folder** goes inside the installation. **Copy path** copies its location. Offline entries allow copying the saved path only.

Comparison rows highlight the newest known folder, most recently modified folder, largest complete measured copy and highest numeric Steam build when values differ. Build IDs are compared only within the same Steam app ID. Unknown values and disconnected copies do not compete for these highlights. Dates, sizes and build IDs are clues to review, and the app does not automatically choose a copy to keep. Different languages, DLC, mods and Steam branches can affect the comparison.

**Keep** marks your preferred installation and shows the combined size of the other connected copies where measurement is complete. Shared data, hard links, compression and different editions can change actual savings. **Ignore match** hides that set of installations from matches. All games still lists each one. Clear ignored matches in Settings.

**Steam lists this copy** means Steam's library list contains the app ID for the library with a matching app manifest. Other labels describe a different library, conflicting records, a known library with a manifest, or a manifest alone. Other launchers may provide a **Launcher record**. Records can be stale. Verify locations in the launcher and back up saves and mods first. **View in Steam** opens the app page. For a single matching library in automatically discovered Steam records, **Uninstall via Steam** offers a confirmation and rechecks the record. It sends the app ID to Steam, which chooses the installation. Kept, running and offline rows have no uninstall shortcut. Individual duplicate rows do not recycle game folders. The separate Batch cleanup dialog can recycle entire reviewed duplicate folders. Steam uninstalls are handled by the launcher and may bypass the Recycle Bin or trash.

## Batch duplicate cleanup

Open **Duplicate games → Batch cleanup** to choose which connected copy to retain in each non-ignored matching group. The preview includes groups outside the current search filter. Related editions and groups with running games are skipped.

Choose newest folder modification, newest folder creation, largest complete measured size, highest Steam build, or lowest drive letter/path. Select a second rule for ties or unavailable values. Numeric Steam builds are compared only for the same Steam app ID. Saved launcher preferences can favor keeping one storefront and removing another. An existing manual Keep mark takes priority, followed by keep-launcher, remove-launcher, Steam's listed copy when enabled, the primary rule and the tie breaker. Multiple manual Keep marks remain protected. A removal preference never removes the sole connected copy.

**Generate preview** shows the full removal path and retained path for every proposal. Only proposals with the same launcher ID start checked. Review matches based on titles or folder names individually, or choose **Select all proposals** to include them. **Clear selection** unchecks every proposal. Uncheck any removal you want to keep. Unknown or tied values that the second rule cannot resolve are skipped. Folder dates, size and matching titles are clues, and a proposed match can be wrong.

Confirmation becomes available after three seconds. **Move selected game folders to trash** removes the entire selected folders, including saves and mods stored inside them. Back up needed content and close games and launchers first. This action uses the system Recycle Bin or trash and does not invoke launcher uninstalls. Launcher records may need repair, and shared or externally stored files may remain. No permanent-delete fallback is used if trash is unavailable.

At preview time the app checks for replaced or missing folders, including a different drive mounted at the old path. Before each removal the app rechecks both directory identities and timestamps, verifies the retained folder is still present and checks running processes. Changed, replaced or disconnected folders are reported as failures. Overlapping installation and library paths are excluded from the preview. Filesystem checks and recycling are separate operations, so avoid changing installations during cleanup.

The dialog reports each outcome. **Stop after current folder** stops before the next operation. Successful removals leave the current inventory and saved offline snapshots. Restore from system trash before emptying it, then rescan. Moving to trash does not recover space until the trash is emptied.

## Storage and drive memory

**Storage** shows connected drives, available space, game sizes, launcher totals, an interactive map of the largest 100 installations, and size history. Click a tile or launcher to filter. **Possible leftovers** lists Steam folders without matching manifests. Check for custom games and mods. **Drive status** requests Windows physical disk health from PowerShell or Linux device state from `lsblk`. **Move games** opens Steam storage settings for launcher-managed moves.

Game scans measure logical file sizes by default. Disable both measurement and content comparison for a quick scan. Full comparison reads the file paths and contents of connected games in matching groups. Skipped links and unreadable files can make measurement incomplete. Save, mod and language hints use folder and filename patterns inside the installation. Check external saves, cloud sync and launcher language settings separately. Build IDs and Steam play dates appear when available. Each installation also shows the folder creation and modification timestamps in UTC, or Unknown when unavailable. These filesystem dates are recorded during the scan and retained for offline entries. Copying or restoring folders can change them. A folder modification timestamp does not establish when the game last received an update. CSV and JSON reports include both dates. A zero play date means no play recorded, while an absent field means unknown.

In **Settings**, turn on **Remember games on disconnected drives** and scan **Duplicate games** or **Storage** with each drive attached. A Windows volume GUID or Linux filesystem UUID is required. A different mount path can be recognized by that identifier. Last-known offline records remain separate from live results and don't count toward connected storage. Disabling the setting clears snapshots. Optional activity history records sightings of running executables inside game folders during scans. Inaccessible processes may go undetected. The app also checks for running installer executables and Steam games before recycling.

## Preferences and reports

- **Ctrl+1–4** switch views. **Ctrl+R** rescans. **Ctrl+E** exports available results including local paths to CSV or JSON. The report includes hidden results. Select the desired filename extension.
- Timed scans and drive-change checks operate while the app is open, in an active results view without a pending selection. They never authorize cleanup. Pause, resume or cancel a scan between filesystem operations. Recycling already confirmed files runs to completion.
- Settings includes display scaling, local Steam artwork, up to 2,000 recycled paths, 180 library size totals and a shortcut to system trash. Restore through the OS before emptying the bin. Local history can be cleared.
- Preferences, paths and optional snapshots are stored in `%APPDATA%\GamesRustodian` or `$XDG_CONFIG_HOME/GamesRustodian` (normally `~/.config/GamesRustodian`). For portable mode use `--portable` or put `portable.txt` beside the executable. The app then uses `GamesRustodian-data` beside it. On first use, the app tries to copy settings and appearance from a previous Steam Cleaner Rust build in the same location. It leaves the old folder in place. Keep these folders private.
- Release checks are off by default. **Check GitHub now** uses `curl` to request the latest stable release. **Download Games Rustodian** opens its page in your browser. The app sends no inventory with them. It never downloads or runs updates automatically.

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
| Game Jolt and itch.io | Conventional library names such as `gamejolt-games`, `Game Jolt Games`, `.itch/apps` and `itch/apps`, plus folder markers and manual assignment |
| Heroic and Lutris | Heroic/Legendary installed JSON, simple absolute paths in Lutris YAML and common library folders, including selected Flatpak paths |
| Xbox / Game Pass and Microsoft Store | XboxGames drives and readable game folders with MicrosoftGame.config. Protected WindowsApps contents may be inaccessible. |
| Riot, Amazon, Rockstar, Wargaming, Minecraft, HoYoPlay and Humble | Common folders and, for Riot, associated client paths when available |
| Playnite | **Folders → Add Playnite JSON export** accepts a local array or a Games array with InstallDirectory, Name, Id and optional IsInstalled. Only the game inventory uses the export. |
| Other locations and standalone games | **Add folder** on either platform, or **Folders → Add library** to label the folder containing games |

Windows registry and ProgramData discovery are Windows-only. Folder probes and supported local client configurations also work on Linux. **Folders → Add library** lets you choose a launcher explicitly, including Game Jolt and itch.io. These labels describe a library and cannot establish launcher registration. Launchers can change formats or omit install locations. Use the actual local game folder for an unrecognized installation. Selecting a Steam installation also reads its library list.

The scanner looks for known DirectX, Visual C++, Unreal Engine, .NET, PhysX, XNA and OpenAL installer names under recognized installer directories. It includes selected DirectX cabinets only alongside `DXSETUP.exe`. See [the matching rules](https://github.com/chad78/SteamCleaner/blob/1.0.1/src/scan.rs). Scans are depth-limited and don't create folders. Steamworks Shared, Proton runtimes, protected game locations and common saves, mods and workshop directories are excluded. The old broad matches for executable files, shared libraries and Ren'Py platform files have been retired.

The app skips symlinks and Windows reparse points. It rechecks the path, file type, size and timestamps immediately before recycling. Use trusted game folders and avoid concurrent changes. The final filesystem check and the system trash operation are separate steps.

## Read-only command line

Run `rustodian-scan` without arguments for automatic discovery or pass absolute folder paths to limit the starting locations. Use `--help` for options or `--version` to check the installed version. The command has no cleanup mode.

```powershell
.\rustodian-scan.exe "D:\SteamLibrary" "D:\EA Games"
.\rustodian-scan.exe --duplicates
.\rustodian-scan.exe --games "D:\SteamLibrary" "E:\SteamLibrary" "F:\GOG Games"
```

On Linux, run the scanner from the extracted directory.

```sh
./rustodian-scan --duplicates "/mnt/drive1/SteamLibrary" "/mnt/drive2/SteamLibrary"
```

The default output lists tab-separated bytes, launcher, prerequisite and full path. Use `--duplicates` to list matching games and related editions, or `--games` to include single installations. Game rows contain group title, reason, launcher, ID, original title and path. Counts and warnings go to standard error. Exit code 2 means the scan reported issues.

## Build and test

Use stable Rust with Cargo (edition 2024, Rust 1.95 or newer). The Windows MSVC target needs Visual Studio C++ build tools and the Windows SDK. The Linux x64 download requires glibc 2.39 or newer. If your distribution uses an older glibc, try building from source on that machine. Linux desktop builds use X11 or Wayland, OpenGL and a file chooser portal. Linux cleanup requires GIO (`libglib2.0-bin` on Debian or Ubuntu). Selection uses `gdbus` with the desktop FileManager1 service. Linux folder navigation requires a working system opener such as `xdg-open`.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release --bins
```

Executables land in `target/release`. To build just the terminal scanner, use `cargo build --locked --release --no-default-features --bin rustodian-scan`. The [build workflow](https://github.com/chad78/SteamCleaner/blob/1.0.1/.github/workflows/build.yml) checks Windows and Linux and packages binaries as workflow artifacts.
