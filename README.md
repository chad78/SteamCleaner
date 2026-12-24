# Games Rustodian

**Reclaim your space. Keep your games.**

**New in 1.0.2** — Windows recycling handles paths with mixed slashes. [Cleanup results](GUIDE.md#cleanup-results) show prominent outcome banners and group repeated errors. Refreshed file lists and settings make results and actions easier to find.

<a href="https://github.com/chad78/SteamCleaner/releases/download/1.0.2/Games-Rustodian-1.0.2-Windows-x64.zip"><img src="docs/download-windows.png" width="300" alt="Download for Windows x64 (ZIP)"></a> <a href="https://github.com/chad78/SteamCleaner/releases/download/1.0.2/Games-Rustodian-1.0.2-Linux-x64.tar.gz"><img src="docs/download-linux.png" width="300" alt="Download for Linux x64 (tar.gz)"></a>

**Desktop app only** · [Windows x64 EXE](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/games-rustodian.exe) · [Linux x64 executable](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/games-rustodian)

**Command-line scanner only** · [Windows x64 EXE](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/rustodian-scan.exe) · [Linux x64 executable](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/rustodian-scan)

**[Version 1.0.2](https://github.com/chad78/SteamCleaner/releases/tag/1.0.2)** · [User guide](GUIDE.md) · [SHA-256 checksums](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/SHA256SUMS.txt) · [All releases](https://github.com/chad78/SteamCleaner/releases)

Games Rustodian is a free, open-source **Rust** app for Windows and Linux. Find duplicate game installs across drives and launchers, see where your disk space went, and review old installers, temporary files and caches. Scans run locally. You choose what to keep.

[Batch cleanup](GUIDE.md#batch-duplicate-cleanup) lets you apply saved rules, compare both paths and review proposed removals together. Only matches with the same launcher ID start selected. Confirming moves entire selected game folders to the system trash, including any saves and mods inside them.

## Get started

| Download | Run the desktop app |
| --- | --- |
| [Windows x64 ZIP](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/Games-Rustodian-1.0.2-Windows-x64.zip) | Extract the ZIP and open `games-rustodian.exe`. The executable is unsigned, so Windows may show an unknown publisher warning. |
| [Linux x64 tar.gz](https://github.com/chad78/SteamCleaner/releases/download/1.0.2/Games-Rustodian-1.0.2-Linux-x64.tar.gz) | Requires glibc 2.39 or newer (for example, Ubuntu 24.04 or Debian 13). Extract the archive, open the `GamesRustodian` directory and run `./games-rustodian`. See [Linux requirements](GUIDE.md#build-and-test). |

For a standalone Linux download, run `chmod +x games-rustodian` or `chmod +x rustodian-scan` before launching it.

Both packages include the desktop app, the read-only `rustodian-scan` command, the guide and the license. You don’t need a Rust toolchain to run them.

Connect your drives, check **Folders** and add any libraries the scan missed. Open **Duplicate games** to compare installations or **Storage** to find the largest games. For a first cleanup, review **Installers**. All files start unselected.

![Games Rustodian showing the original game, a remaster and a demo together, plus a Game Jolt and itch.io match](docs/duplicate-games.png)

*The screenshots use sample libraries and fictional titles.*

## Which copy do I keep?

- **Compare installations** from the same launcher or different stores. Look for matching IDs, similar names and related editions such as demos and remasters. Use **All games** to compare sequels.
- **Check the evidence.** Steam library records can point to a specific copy. Conflicting or missing records leave room for doubt. Verify the path in the launcher before uninstalling.
- **Open containing folder** asks your file manager to highlight the installation. **Open folder** takes you inside. Mark a copy **Keep**, hide a match or copy a path for later.
- **Track removable drives.** Turn on drive memory to see the last known games on a disconnected drive. The storage map counts connected installations.

Discovery includes Steam, Epic Games, GOG Galaxy, EA, Ubisoft Connect, Battle.net, itch.io, Game Jolt, Heroic, Lutris and more. [See what each launcher exposes](GUIDE.md#what-gets-scanned). You can also add custom libraries and import a Playnite JSON export.

## Clean up on your terms

**Installers** looks for known game prerequisites. **PC cleanup** lets you opt into downloaded installers, partial downloads, temporary files, logs, crash dumps and selected caches. Adjust the age and size filters before scanning. See [PC cleanup](GUIDE.md#pc-cleanup) for the rules and items you can only inspect.

![PC cleanup in light mode with categories initially turned off and an adjustable age and size filter](docs/pc-cleanup.png)

Review the selected paths and close affected apps before confirming. File cleanup uses the Windows Recycle Bin or Linux trash. Test your games before emptying it. Back up saves and mods before using a launcher to uninstall a game. **Uninstall via Steam** is a separate, confirmed action that lets Steam choose the installation.

Choose **System**, **Light** or **Dark** from the appearance menu. Export reports to CSV or JSON, use portable settings or enable optional GitHub update checks. Reports include local paths. See the [guide](GUIDE.md) for privacy, shortcuts, [command-line examples](GUIDE.md#read-only-command-line) and [building from source](GUIDE.md#build-and-test).

## Origins and license

Games Rustodian is a modified project maintained by Chad Smith (chad78), originating from [Steam Cleaner](https://github.com/Codeusa/SteamCleaner) by Andrew Sampson and its contributors. The project was rebranded on December 21, 2026.

The original Windows C# app is available in [the project history](https://github.com/chad78/SteamCleaner/tree/166f7a4d0e3ee63631ae833fea344e45f576c1b1). The existing GNU General Public License version 3 is retained. See [LICENSE](LICENSE) for the full terms. Original copyright notices and attribution remain applicable.

Games Rustodian is an independent community project and is not affiliated with Steam or other game storefronts.
