use eframe::egui::{self, Frame, RichText, ScrollArea, Ui};
use steam_cleaner::{DuplicateReport, Game, GameGroup};

#[derive(Default, PartialEq, Clone, Copy)]
enum Scope {
    #[default]
    All,
    Same,
    Across,
}

impl Scope {
    fn matches(self, group: &GameGroup) -> bool {
        if self == Self::All {
            return true;
        }
        let mut known = std::collections::HashSet::new();
        let mut same = false;
        for game in &group.installs {
            if game.source != "Custom" && !known.insert(game.source) {
                same = true;
            }
        }
        if self == Self::Same {
            same
        } else {
            known.len() > 1
        }
    }

    fn text(self) -> &'static str {
        match self {
            Scope::All => "Any launcher",
            Scope::Same => "Same launcher",
            Scope::Across => "Across launchers",
        }
    }
}

#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Matches,
    Editions,
    Inventory,
}

#[derive(Default)]
pub(super) struct View {
    mode: Mode,
    scope: Scope,
    query: String,
    open_error: Option<String>,
}

impl View {
    pub(super) fn show(&mut self, ui: &mut Ui, report: &DuplicateReport) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Matches, "All matches");
            ui.selectable_value(&mut self.mode, Mode::Editions, "Related editions");
            ui.selectable_value(&mut self.mode, Mode::Inventory, "All games");
            if self.mode != Mode::Inventory {
                egui::ComboBox::from_id_salt("scope")
                    .selected_text(self.scope.text())
                    .width(148.)
                    .show_ui(ui, |ui| {
                        for scope in [Scope::All, Scope::Same, Scope::Across] {
                            ui.selectable_value(&mut self.scope, scope, scope.text());
                        }
                    });
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width((ui.available_width() - 18.).max(112.))
                    .hint_text("Game, drive or launcher"),
            );
        });
        if let Some(error) = &self.open_error {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
        let query = self.query.trim().to_lowercase();
        let matches = |game: &Game| {
            query.is_empty()
                || game.title.to_lowercase().contains(&query)
                || game.source.to_lowercase().contains(&query)
                || game.path.to_string_lossy().to_lowercase().contains(&query)
                || game
                    .id
                    .as_ref()
                    .is_some_and(|id| id.to_lowercase().contains(&query))
        };
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().interact_size.y = 21.;
        ScrollArea::vertical().id_salt("duplicates").show(ui, |ui| {
            if !report.warnings.is_empty() {
                ui.collapsing(
                    RichText::new(format!("Scan issues  {}", report.warnings.len()))
                        .color(ui.visuals().warn_fg_color),
                    |ui| {
                        for issue in &report.warnings {
                            ui.label(issue);
                        }
                    },
                );
            }
            ui.collapsing(format!("Search locations  {}", report.roots.len()), |ui| {
                for root in &report.roots {
                    ui.label(root.display().to_string());
                }
            });
            if self.mode == Mode::Inventory {
                let mut games: Vec<_> = report
                    .groups
                    .iter()
                    .flat_map(|group| &group.installs)
                    .chain(&report.unmatched)
                    .filter(|game| matches(game))
                    .collect();
                games.sort_by_cached_key(|game| game.title.to_lowercase());
                if games.is_empty() {
                    ui.label("No installations to show.");
                }
                for game in games {
                    game_row(ui, game, &mut self.open_error);
                    ui.separator();
                }
                return;
            }
            let mut shown = 0;
            for group in &report.groups {
                if self.mode == Mode::Editions && group.reason != "Related editions" {
                    continue;
                }
                if !self.scope.matches(group) || !group.installs.iter().any(matches) {
                    continue;
                }
                shown += 1;
                Frame::NONE
                    .fill(ui.visuals().window_fill)
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&group.title).strong().size(18.));
                            ui.colored_label(ui.visuals().hyperlink_color, group.reason);
                        });
                        for game in &group.installs {
                            ui.separator();
                            game_row(ui, game, &mut self.open_error);
                        }
                    });
            }
            if shown == 0 {
                ui.add_space(18.);
                ui.vertical_centered(|ui| {
                    if report.groups.is_empty() {
                        ui.heading("No duplicate games or related editions detected");
                        ui.label("Connect other drives and rescan, or add another library folder.");
                    } else {
                        ui.heading("No groups match this filter");
                        ui.label(
                            "Choose Any launcher to include folders with an unknown launcher.",
                        );
                    }
                });
            }
        });
    }
}

fn game_row(ui: &mut Ui, game: &Game, open_error: &mut Option<String>) {
    let path = game.path.display().to_string();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&game.title).strong());
        ui.colored_label(ui.visuals().hyperlink_color, game.source);
        if let Some(id) = &game.id {
            ui.colored_label(ui.visuals().weak_text_color(), format!("ID {id}"));
        }
        if game.folder_title {
            ui.colored_label(ui.visuals().weak_text_color(), "Folder name");
        }
        if let Some(evidence) = game.evidence {
            ui.label(evidence).on_hover_text("Local records can be stale or ambiguous. Verify in the launcher before removing a copy.");
        } else {
            ui.label("Launcher status unknown").on_hover_text("No launcher registration could be established for this folder.");
        }
        if ui.small_button("Open folder").clicked() {
            *open_error = open_folder(&game.path).err().map(|e| format!("Could not open {} — {e}", game.path.display()));
        }
        if ui.small_button("Copy path").clicked() {
            ui.ctx().copy_text(path.clone());
        }
    });
    ui.colored_label(ui.visuals().weak_text_color(), path);
}

fn open_folder(path: &std::path::Path) -> std::io::Result<()> {
    if !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Folder is unavailable",
        ));
    }
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(not(windows))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(path).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_filters_cover_mixed_installations_and_unknowns() {
        let mut group = GameGroup {
            title: "A".into(),
            reason: "Possible match by title",
            installs: vec![],
        };
        for (source, same, across) in [
            ("Custom", false, false),
            ("Custom", false, false),
            ("Steam", false, false),
            ("Steam", true, false),
            ("GOG Galaxy", true, true),
        ] {
            group.installs.push(Game {
                title: "A".into(),
                source,
                path: "example".into(),
                id: None,
                folder_title: false,
                evidence: None,
            });
            assert!(Scope::All.matches(&group));
            assert_eq!(Scope::Same.matches(&group), same);
            assert_eq!(Scope::Across.matches(&group), across);
        }
    }
}
