use super::*;
use std::fmt::Write;
fn cell(s: &str) -> String {
    let prefix =
        if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']) {
            "'"
        } else {
            ""
        };
    format!("\"{prefix}{}\"", s.replace('"', "\"\""))
}
impl App {
    pub(super) fn export_report(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export all scan results including paths")
            .add_filter("CSV", &["csv"])
            .add_filter("JSON", &["json"])
            .set_file_name("GamesRustodian.csv")
            .save_file()
        else {
            return;
        };
        let mut rows = vec![];
        for f in &self.report.files {
            rows.push([
                f.source.into(),
                f.kind.into(),
                f.bytes().to_string(),
                f.path().display().to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
        for item in &self.review_only {
            rows.push([
                "Inspect only".into(),
                item.kind.into(),
                item.bytes.to_string(),
                item.path.display().to_string(),
                item.note.clone(),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
        if let Some(report) = &self.games {
            for game in report.games() {
                rows.push([
                    game.source.into(),
                    game.title.clone(),
                    game.info.bytes.map(|n| n.to_string()).unwrap_or_default(),
                    game.path.display().to_string(),
                    if game.info.offline {
                        "Offline".into()
                    } else {
                        game.evidence.unwrap_or("Unknown").to_owned()
                    },
                    game.id.clone().unwrap_or_default(),
                    library::format_timestamp(game.info.folder_created).unwrap_or_default(),
                    library::format_timestamp(game.info.folder_modified).unwrap_or_default(),
                ]);
            }
        }
        let headers = [
            "source",
            "title",
            "bytes",
            "path",
            "evidence",
            "id",
            "folder_created_utc",
            "folder_modified_utc",
        ];
        let data = if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            let objects: Vec<_> = rows
                .into_iter()
                .map(|row| {
                    headers
                        .into_iter()
                        .zip(row)
                        .collect::<std::collections::BTreeMap<_, _>>()
                })
                .collect();
            serde_json::to_string_pretty(&objects).unwrap()
        } else {
            let mut text = headers.join(",") + "\r\n";
            for row in rows {
                let _ = write!(text, "{}\r\n", row.map(|s| cell(&s)).join(","));
            }
            text
        };
        self.message = match std::fs::write(&path, data) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Export failed — {e}"),
        };
    }
}
