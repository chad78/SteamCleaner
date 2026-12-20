//! Read-only inventory for terminals and automation.
use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let mut paths = Vec::new();
    for arg in env::args_os().skip(1) {
        if arg == "--help" || arg == "-h" {
            println!(
                "steam-scan [FOLDER ...]\nPrint a read-only inventory. With no arguments, discover installed games."
            );
            return ExitCode::SUCCESS;
        }
        paths.push(PathBuf::from(arg));
    }
    let report = steam_cleaner::run(&paths, paths.is_empty());
    let mut total = 0u64;
    for file in &report.files {
        total = total.saturating_add(file.bytes());
        println!(
            "{}\t{}\t{}\t{}",
            file.bytes(),
            file.source,
            file.kind,
            file.path().display()
        );
    }
    eprintln!(
        "{} folders, {} installers, {} bytes",
        report.roots.len(),
        report.files.len(),
        total
    );
    for message in &report.warnings {
        eprintln!("{message}");
    }
    if report.warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}
