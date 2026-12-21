mod discover;
mod progress;
mod recycle;
mod scan;
pub use progress::Control;
pub use scan::{checked_metadata, extras, inspect, path_key};

pub use scan::{Installer, Report, run};

pub fn size(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if n < 1024.0 {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.0;
    }
    format!("{n:.1} EiB")
}

pub use discover::games::{DuplicateReport, Game, GameGroup, find_duplicates};
pub mod library;
pub use discover::{clients::SOURCES, games::inventory};

pub const RELEASE: &str = env!("CARGO_PKG_VERSION");
pub mod batch;
