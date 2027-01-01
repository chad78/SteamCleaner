# Contributing to Games Rustodian

Thanks for helping improve Games Rustodian. The project compares game installations, inventories storage and reviews cleanup candidates on Windows and Linux. Please keep the safety boundary between read-only discovery and user-approved recycling intact.

## Set up a development checkout

1. Fork or clone the [repository](https://github.com/chad78/SteamCleaner).
2. Use stable Rust and Cargo, Rust 1.95 or newer (edition 2024). See [Cargo.toml](Cargo.toml) and the [build and platform notes in GUIDE.md](GUIDE.md). The Windows MSVC build needs Visual Studio C++ build tools and the Windows SDK. The Linux desktop build needs a working X11 or Wayland/OpenGL environment; recycling uses GIO.
3. Install the formatting and lint components:

   ```sh
   rustup component add rustfmt clippy --toolchain stable
   ```

4. Run the same checks as the [Windows/Linux CI workflow](.github/workflows/build.yml) from the repository root:

   ```sh
   cargo +stable fmt --check
   cargo +stable clippy --locked --all-targets -- -D warnings
   cargo +stable test --locked --all-targets
   cargo +stable build --locked --release --bins
   ```

   The binaries are `games-rustodian` (desktop, default feature) and `rustodian-scan` (read-only CLI), under `target/release`. To build only the scanner without desktop dependencies:

   ```sh
   cargo +stable build --locked --release --no-default-features --bin rustodian-scan
   ```

   See [GUIDE.md](GUIDE.md) for platform-specific prerequisites, execution and launcher support. On a **disposable Windows runner** with a Recycle Bin, CI additionally runs the ignored recycling integration tests:

   ```sh
   cargo +stable test --locked --test operations recycle_disposable_windows -- --ignored
   ```

## Where to start

| Location | Responsibility |
| --- | --- |
| [src/scan.rs](src/scan.rs) | Scoped installer discovery, filename matching, path and file-snapshot checks |
| [src/discover/games.rs](src/discover/games.rs) | Read-only game inventory, launcher IDs, title/edition grouping and physical-directory identity |
| [src/scan/extras.rs](src/scan/extras.rs) | Opt-in extra cleanup findings and content-hash comparisons |
| [src/batch.rs](src/batch.rs) | Duplicate-folder cleanup preview, keeper rules, revalidation and outcomes |
| [src/recycle.rs](src/recycle.rs) | Platform trash/Recycle Bin backend |
| [src/main.rs](src/main.rs) / [src/bin/rustodian-scan.rs](src/bin/rustodian-scan.rs) | Desktop UI / read-only terminal entry point |
| [tests/operations.rs](tests/operations.rs) | Integration tests using disposable temporary directories |

## Safety and test fixtures

- Never test recycling or cleanup against personal game libraries, saves, mods, system folders, or real launcher data. Use `tempfile::tempdir()`, small dummy files and synthetic manifests in a temporary directory. For manual read-only scanner tests, pass an explicit absolute fixture path (without `..`) so automatic discovery is not used.
- Keep path checks conservative. Preserve symlink, junction/reparse-point, protected directory and overlapping-root exclusions; never turn them into trusted paths by canonicalizing first.
- Treat same-title and folder-name matches as suggestions, not evidence that files or editions are interchangeable. Keep launcher IDs scoped to their launcher, keep sequels distinct, and require individual review for related editions.
- Preserve manual Keep selections, fail safely when rule values cannot resolve a keeper, and revalidate both the removal and retained installation before recycling. Never add a permanent-delete fallback for an unavailable trash backend.
- Add regression tests for both the expected match and the unsafe near-match. Existing tests cover shared/overlapping paths, changed snapshots, disconnected or running games, ambiguous editions, and platform trash behavior. For filesystem/link behavior, use platform-gated fixtures; run the Windows-only recycle test only in a disposable environment.

## Submit a contribution

1. Create a focused branch from the current default branch. Describe the problem and intended change; avoid mixing unrelated edits.
2. Update tests and the relevant documentation when changing behavior, including the user-facing guide for changes affecting cleanup decisions.
3. Run the checks above that apply to your change. State your operating system, what passed, what was skipped and why. Do not claim Windows or Linux behavior you did not test.
4. Open a pull request against the default branch. Explain the changes, the safety implications, the fixture used, and any known limitations. Include a sanitized reproduction, logs or screenshots where helpful; omit personal paths, account IDs and other private information.
5. Let the maintainer review the proposal and CI results before merging. The project is licensed under [GPL-3.0-only](LICENSE).

For bug reports, include the application version, OS, launcher or folder layout, expected and observed behavior, and minimal reproducible steps. If the issue involves cleanup, stop before removing anything, and reproduce it with a disposable fixture.
