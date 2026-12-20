//! Read-only inventory for terminals and automation.
use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let mut paths = Vec::new();
    let mut duplicates = false;
    let mut all_games = false;
    for arg in env::args_os().skip(1) {
        if arg == "--help" || arg == "-h" {
            println!(
                "steam-scan [--duplicates | --games] [FOLDER ...]\nPrint a read-only installer inventory. Use --duplicates for duplicates and related editions, or --games for every installation. With no arguments, discover installed games."
            );
            return ExitCode::SUCCESS;
        }
        if arg == "--duplicates" {
            duplicates = true;
        } else if arg == "--games" {
            all_games = true;
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    if duplicates || all_games {
        let report = steam_cleaner::find_duplicates(&paths, paths.is_empty());
        for group in &report.groups {
            for game in &group.installs {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}",
                    group.title,
                    group.reason,
                    game.source,
                    game.id.as_deref().unwrap_or("-"),
                    game.title,
                    game.path.display()
                );
            }
        }
        if all_games {
            for game in &report.unmatched {
                println!(
                    "{}\tSingle installation\t{}\t{}\t{}\t{}",
                    game.title,
                    game.source,
                    game.id.as_deref().unwrap_or("-"),
                    game.title,
                    game.path.display()
                );
            }
        }
        eprintln!(
            "{} installations, {} matching groups",
            report.examined,
            report.groups.len()
        );
        return finish(&report.warnings);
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
    finish(&report.warnings)
}

fn finish(warnings: &[String]) -> ExitCode {
    for message in warnings {
        eprintln!("{message}");
    }
    if warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}
