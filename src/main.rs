#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, Button, Frame, Label, RichText, ScrollArea, Ui};
use std::{
    path::PathBuf,
    thread::{self, JoinHandle},
    time::Duration,
};
use steam_cleaner::{DuplicateReport, Installer, Report, size};

mod appearance;
use appearance::configure;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 660.0])
            .with_min_inner_size([740.0, 490.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Steam Cleaner",
        options,
        Box::new(|cc| {
            configure(&cc.egui_ctx);
            let mut app = App {
                theme_path: appearance::settings_path(),
                ..Default::default()
            };
            cc.egui_ctx
                .set_theme(appearance::load(app.theme_path.as_deref()));
            app.start(vec![]);
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default, PartialEq)]
enum Tab {
    #[default]
    Files,
    Duplicates,
    Folders,
    Issues,
}

enum Scan {
    Installers(Report, String),
    Duplicates(DuplicateReport),
}

mod game_view;

#[derive(Default)]
struct App {
    theme_path: Option<PathBuf>,
    manual: Vec<PathBuf>,
    report: Report,
    selected: Vec<bool>,
    filter: String,
    tab: Tab,
    review: Vec<Installer>,
    status: String,
    worker: Option<JoinHandle<Scan>>,
    games: Option<DuplicateReport>,
    game_view: game_view::View,
}

impl App {
    fn start(&mut self, files: Vec<Installer>) {
        if self.worker.is_some() {
            return;
        }
        self.games = None;
        let paths = self.manual.clone();
        self.status = if files.is_empty() {
            "Scanning game folders…"
        } else {
            "Recycling and rescanning…"
        }
        .into();
        self.worker = Some(thread::spawn(move || {
            let mut failures = vec![];
            for file in &files {
                if let Err(e) = file.recycle() {
                    failures.push(format!("{} — {e}", file.path().display()));
                }
            }
            let mut report = steam_cleaner::run(&paths, true);
            let status = if files.is_empty() {
                "Scan complete".to_owned()
            } else {
                format!(
                    "{} recycled · {} failed",
                    files.len() - failures.len(),
                    failures.len()
                )
            };
            report.warnings.extend(failures);
            Scan::Installers(report, status)
        }));
    }

    fn compare_games(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let paths = self.manual.clone();
        self.status = "Comparing game installations…".into();
        self.worker = Some(thread::spawn(move || {
            Scan::Duplicates(steam_cleaner::find_duplicates(&paths, true))
        }));
    }

    fn poll(&mut self) {
        if !self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        match self.worker.take().unwrap().join() {
            Ok(Scan::Installers(report, status)) => {
                self.report = report;
                self.status = status;
                self.selected = vec![false; self.report.files.len()];
                self.filter.clear();
                if self.tab == Tab::Duplicates {
                    self.compare_games();
                } else {
                    self.tab = Tab::Files;
                }
            }
            Ok(Scan::Duplicates(report)) => {
                self.games = Some(report);
                self.status = "Scan complete".into();
                self.game_view = game_view::View::default();
            }
            Err(_) => {
                self.status = "Operation interrupted. Scan again.".into();
                self.report = Report::default();
                self.games = None;
                self.selected.clear();
                self.tab = Tab::Files;
            }
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Steam Cleaner").size(25.).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Rescan").clicked() {
                    self.start(vec![]);
                }
                if ui.button("+ Add folder").clicked()
                    && let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select a game or library")
                        .pick_folder()
                    && !self.manual.contains(&folder)
                {
                    self.manual.push(folder);
                    self.start(vec![]);
                }
                if appearance::menu(ui, self.theme_path.as_deref()).is_err() {
                    self.status = "Theme not saved".into();
                }
                ui.colored_label(ui.visuals().weak_text_color(), &self.status);
            });
        });
        if self.tab == Tab::Duplicates {
            if let Some(report) = &self.games {
                let count = report.groups.len();
                let examined = report.examined;
                ui.horizontal_wrapped(|ui| {
                    let label = if count == 1 { "group" } else { "groups" };
                    ui.label(
                        RichText::new(format!("{count} {label}"))
                            .color(ui.visuals().hyperlink_color)
                            .size(20.)
                            .strong(),
                    );
                    ui.colored_label(
                        ui.visuals().weak_text_color(),
                        format!("·  {examined} installations checked"),
                    );
                    if ui.available_width() > 370. {
                        ui.label("Use All games to compare sequels and other titles.");
                    }
                });
            }
        } else {
            ui.add_space(10.);
            let total = self
                .report
                .files
                .iter()
                .map(Installer::bytes)
                .fold(0, u64::saturating_add);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(size(total))
                        .size(32.)
                        .strong()
                        .color(ui.visuals().hyperlink_color),
                );
                ui.colored_label(ui.visuals().weak_text_color(), "in prerequisite installers");
            });
            ui.label("Keep installers for games you haven't started yet. A repair or update may download them again.");
            ui.add_space(10.);
        }
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.tab,
                Tab::Files,
                format!("Installers  {}", self.report.files.len()),
            );
            if ui
                .selectable_value(&mut self.tab, Tab::Duplicates, "Duplicate games")
                .clicked()
                && self.games.is_none()
            {
                self.compare_games();
            }
            ui.selectable_value(
                &mut self.tab,
                Tab::Folders,
                format!("Folders  {}", self.report.roots.len()),
            );
            let count = self.report.warnings.len();
            if count > 0 {
                ui.selectable_value(
                    &mut self.tab,
                    Tab::Issues,
                    RichText::new(format!("Issues  {count}")).color(ui.visuals().warn_fg_color),
                );
            }
        });
        ui.separator();
    }

    fn files(&mut self, ui: &mut Ui) {
        if self.report.files.is_empty() {
            ui.add_space(38.);
            ui.vertical_centered(|ui| {
                ui.heading(if self.report.roots.is_empty() {
                    "No game folders detected"
                } else {
                    "No matching installers"
                });
                ui.colored_label(
                    ui.visuals().weak_text_color(),
                    "Use Add folder to scan a game or library in another location.",
                );
            });
            return;
        }
        let query = self.filter.trim().to_lowercase();
        let visible: Vec<_> = self
            .report
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| {
                query.is_empty()
                    || file
                        .path()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
                    || file.kind.to_lowercase().contains(&query)
                    || file.source.to_lowercase().contains(&query)
            })
            .collect();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter by game, launcher or installer")
                    .desired_width(310.),
            );
            if ui.button("Select visible").clicked() {
                for (i, _) in &visible {
                    self.selected[*i] = true;
                }
            }
            if ui.button("Clear all").clicked() {
                self.selected.fill(false);
            }
            ui.colored_label(ui.visuals().weak_text_color(), "Largest first");
        });
        if visible.is_empty() {
            ui.label("No installers match your filter.");
        }
        ScrollArea::vertical()
            .id_salt("results")
            .show_rows(ui, 56., visible.len(), |ui, rows| {
                for row in rows {
                    let (i, file) = visible[row];
                    ui.push_id(i, |ui| installer_row(ui, file, &mut self.selected[i]));
                }
            });
    }

    fn folders(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("folders").show(ui, |ui| {
            for path in self.manual.clone() {
                ui.horizontal(|ui| {
                    if ui
                        .button("Forget")
                        .on_hover_text("Remove from this session's scan list")
                        .clicked()
                    {
                        self.manual.retain(|p| *p != path);
                        self.start(vec![]);
                    }
                    ui.label(format!("Added folder · {}", path.display()));
                });
            }
            for (source, path) in &self.report.roots {
                ui.colored_label(ui.visuals().hyperlink_color, source);
                ui.label(path.display().to_string());
                ui.separator();
            }
        });
    }

    fn footer(&mut self, ui: &mut Ui) {
        if self.tab == Tab::Duplicates {
            ui.horizontal(|ui| {
                ui.colored_label(ui.visuals().hyperlink_color, "Read only");
                ui.label(
                    "Connect all drives and rescan. Use the launcher to uninstall any unwanted copies.",
                );
            });
            return;
        }
        let selection = self
            .report
            .files
            .iter()
            .zip(&self.selected)
            .filter(|(_, on)| **on)
            .map(|(file, _)| file);
        let count = selection.clone().count();
        let bytes = selection
            .clone()
            .map(Installer::bytes)
            .fold(0, u64::saturating_add);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{count} selected   ·   {}", size(bytes))).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(count > 0, action(ui, "Review selection"))
                    .clicked()
                {
                    self.review = selection.cloned().collect();
                }
            });
        });
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let modal = egui::Modal::new(egui::Id::unique("confirm"))
            .frame(Frame::popup(&ctx.global_style()).inner_margin(18))
            .show(ctx, |ui| {
                ui.set_width(535.);
                let count = self.review.len();
                let bytes = self
                    .review
                    .iter()
                    .map(Installer::bytes)
                    .fold(0, u64::saturating_add);
                let noun = if count == 1 { "file" } else { "files" };
                ui.heading(format!("Recycle {count} {noun} ({})?", size(bytes)));
                ui.label(concat!(
                    "Close games and launchers first. You can restore files from ",
                    "the trash until you empty it to free the space."
                ));
                ScrollArea::vertical().max_height(200.).show(ui, |ui| {
                    for file in &self.review {
                        ui.label(file.path().display().to_string());
                        ui.separator();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    if ui.add(action(ui, "Move to trash")).clicked() {
                        let files = std::mem::take(&mut self.review);
                        self.start(files);
                    }
                });
            });
        if modal.should_close() {
            self.review.clear();
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        if self.worker.is_some() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.heading(&self.status);
                });
            });
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        let padding = if self.tab == Tab::Duplicates { 10 } else { 16 };
        egui::Panel::bottom("selection")
            .frame(
                Frame::NONE
                    .fill(ui.visuals().window_fill)
                    .inner_margin(padding),
            )
            .show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(22))
            .show(ui, |ui| {
                self.header(ui);
                match self.tab {
                    Tab::Files => self.files(ui),
                    Tab::Duplicates => {
                        if let Some(games) = &self.games {
                            self.game_view.show(ui, games);
                        }
                    }
                    Tab::Folders => self.folders(ui),
                    Tab::Issues => {
                        ScrollArea::vertical().id_salt("issues").show(ui, |ui| {
                            for message in &self.report.warnings {
                                ui.label(message);
                                ui.separator();
                            }
                        });
                    }
                }
            });
        if !self.review.is_empty() {
            self.confirm(&ctx);
        }
        if self.worker.is_some() {
            ctx.request_repaint();
        }
    }
}

fn installer_row(ui: &mut Ui, file: &Installer, selected: &mut bool) {
    let path = file.path().display().to_string();
    let name = file
        .path()
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let title = format!("{name}   ·   {}   ·   {}", file.kind, file.source);
    Frame::NONE
        .fill(ui.visuals().window_fill)
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(40.);
            ui.horizontal(|ui| {
                ui.checkbox(selected, "").on_hover_text(&path);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width() - 105., 40.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.add(Label::new(RichText::new(title).strong()).truncate());
                        ui.add(
                            Label::new(
                                RichText::new(&path)
                                    .size(13.)
                                    .color(ui.visuals().weak_text_color()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&path);
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(size(file.bytes())).color(ui.visuals().hyperlink_color));
                });
            });
        });
}

fn action<'a>(ui: &Ui, title: &'a str) -> Button<'a> {
    Button::new(RichText::new(title).color(ui.visuals().panel_fill).strong())
        .fill(ui.visuals().hyperlink_color)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape};
    use std::fs;

    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<Event>) -> Vec<(String, Rect)> {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(740., 490.));
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(text) => {
                    Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect()
    }

    fn click(ctx: &egui::Context, app: &mut App, title: &str) {
        let labels = frame(ctx, app, vec![]);
        let pos = labels
            .iter()
            .find(|(t, _)| t == title)
            .unwrap_or_else(|| panic!("Missing {title} in {labels:?}"))
            .1
            .center();
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }

    #[test]
    fn theme_menu_changes_and_remembers_each_preference() {
        use egui::ThemePreference::{Dark, Light, System};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings/theme");
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            theme_path: Some(path.clone()),
            ..Default::default()
        };
        ctx.set_theme(appearance::load(Some(&path)));
        frame(&ctx, &mut app, vec![]);
        for (current, label, expected) in [
            ("System", "Light", Light),
            ("Light", "Dark", Dark),
            ("Dark", "System", System),
        ] {
            click(&ctx, &mut app, &format!("Theme · {current}"));
            frame(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, label);
            frame(&ctx, &mut app, vec![]);
            assert_eq!(ctx.options(|o| o.theme_preference), expected);
            assert_eq!(appearance::load(Some(&path)), expected);
            if expected != System {
                assert_eq!(ctx.global_style().visuals.dark_mode, expected == Dark);
            }
        }
        fs::write(&path, "unknown").unwrap();
        assert_eq!(appearance::load(Some(&path)), System);
    }

    #[test]
    fn games_tab_has_no_cleanup_action_and_all_games_includes_sequels() {
        let temp = tempfile::tempdir().unwrap();
        for game in ["Orbit", "Orbit Demo", "Orbit II"] {
            let dir = temp.path().join(game);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("game.exe"), b"game").unwrap();
        }
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            games: Some(steam_cleaner::find_duplicates(&[temp.path().into()], false)),
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Duplicate games");
        click(&ctx, &mut app, "Related editions");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(labels.iter().any(|(text, _)| text == "Orbit Demo"));
        assert!(
            !labels
                .iter()
                .any(|(text, _)| text == "Orbit II" || text == "Review selection")
        );
        click(&ctx, &mut app, "All games");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(
            labels.iter().any(|(text, _)| text == "Orbit II"),
            "{labels:?}"
        );
        assert!(app.review.is_empty() && app.worker.is_none());
    }

    #[test]
    fn game_folder_button_reports_unavailable_path() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Orbit");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("game.exe"), b"game").unwrap();
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            games: Some(steam_cleaner::find_duplicates(&[temp.path().into()], false)),
            ..Default::default()
        };
        click(&ctx, &mut app, "Duplicate games");
        click(&ctx, &mut app, "All games");
        fs::remove_dir_all(&dir).unwrap();
        click(&ctx, &mut app, "Open folder");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(
            labels
                .iter()
                .any(|(text, _)| text.contains("Folder is unavailable")),
            "{labels:?}"
        );
    }

    #[test]
    fn review_respects_filter_and_cancel_keeps_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Redist");
        fs::create_dir(&dir).unwrap();
        for name in ["dxsetup.exe", "vcredist_x86.exe"] {
            fs::write(dir.join(name), b"sample").unwrap();
        }
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            report: steam_cleaner::run(std::slice::from_ref(&dir), false),
            selected: vec![false, false],
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Review selection");
        assert!(app.review.is_empty());
        app.filter = "Visual".into();
        click(&ctx, &mut app, "Select visible");
        app.filter = "DirectX".into();
        click(&ctx, &mut app, "Review selection");
        assert_eq!(app.review.len(), 1);
        assert_eq!(app.review[0].kind, "Visual C++");
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Cancel");
        assert!(app.review.is_empty());
        assert!(app.worker.is_none());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    }
}
