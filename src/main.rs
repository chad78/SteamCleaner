#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, Button, Frame, Label, RichText, ScrollArea, Ui};
use games_rustodian::{DuplicateReport, Installer, Report, size};
use std::{
    path::PathBuf,
    thread::{self, JoinHandle},
    time::Duration,
};

mod appearance;
mod export;
mod panels;
mod preferences;
mod reveal;
mod storage;
use appearance::configure;
use games_rustodian::{
    Control,
    extras::{self, Finding},
    library::{self, Drive, Options, now},
    path_key,
};
use preferences::Preferences;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 660.0])
            .with_min_inner_size([740.0, 490.0]),
        ..Default::default()
    };
    eframe::run_native(
        &format!("Games Rustodian · {}", games_rustodian::RELEASE),
        options,
        Box::new(|cc| {
            configure(&cc.egui_ctx);
            let mut app = App {
                theme_path: appearance::settings_path(),
                ..Default::default()
            };
            cc.egui_ctx
                .set_theme(appearance::load(app.theme_path.as_deref()));
            if let Some(p) = app
                .theme_path
                .as_ref()
                .map(|p| p.with_file_name("settings.json"))
            {
                match Preferences::load(&p) {
                    Ok(settings) => {
                        app.settings = settings;
                        app.config = Some(p);
                    }
                    Err(e) => {
                        app.message = format!("Cannot read preferences. Changes are temporary. {e}")
                    }
                }
            }
            if app.settings.zoom > 0 {
                cc.egui_ctx.set_zoom_factor(app.settings.zoom as f32 / 100.);
            }
            if app.settings.updates {
                app.check_update()
            }
            app.start(vec![]);
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Tab {
    #[default]
    Files,
    Duplicates,
    Pc,
    Storage,
    Settings,
    Folders,
    Issues,
}

enum Scan {
    Installers(Report, Vec<Finding>, String, Vec<(u64, PathBuf, u64)>),
    Duplicates(
        DuplicateReport,
        Vec<Drive>,
        Box<Options>,
        Vec<PathBuf>,
        Vec<(String, PathBuf)>,
    ),
}

mod game_view;

#[derive(Default)]
struct App {
    theme_path: Option<PathBuf>,
    settings: Preferences,
    config: Option<PathBuf>,
    control: Control,
    recycling: bool,
    review_only: Vec<Finding>,
    pc_setup: bool,
    applied: extras::Rules,
    pc_review: bool,
    disks: Vec<Drive>,
    message: String,
    selected_source: usize,
    last_scan: u64,
    last_watch: u64,
    update: Option<JoinHandle<String>>,
    health: Option<JoinHandle<String>>,
    health_text: String,
    storage_filter: String,
    activity: storage::Activity,
    disk_signature: Option<String>,
    pending_save: bool,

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
    fn save(&mut self) {
        if let Some(path) = &self.config
            && let Err(e) = self.settings.save(path)
        {
            self.message = format!("Could not save preferences — {e}")
        }
        self.pending_save = false;
    }
    fn start(&mut self, files: Vec<Installer>) {
        if self.game_view.busy() {
            return;
        }
        if self.worker.is_some() {
            return;
        }
        self.save();
        if files.is_empty() && matches!(self.tab, Tab::Duplicates | Tab::Storage) {
            self.compare_games();
            return;
        }
        self.games = None;
        self.recycling = !files.is_empty();
        let paths = self.settings.folders.clone();
        let rules = self.settings.rules.clone();
        let compare = self.settings.library.compare;
        self.control = Control::default();
        let ctrl = self.control.clone();
        self.status = if self.recycling {
            "Recycling and rescanning…"
        } else {
            "Scanning folders…"
        }
        .into();
        self.worker = Some(thread::spawn(move || {
            let mut failures = vec![];
            let mut history = vec![];
            let running = if files.is_empty() {
                Ok(vec![])
            } else {
                library::processes()
            };
            for file in &files {
                let result = match &running {
                    Err(e) => Err(format!("Process check failed — {e}")),
                    Ok(active) if active.contains(&path_key(file.path())) => {
                        Err("File is running".to_owned())
                    }
                    Ok(active) if active.iter().any(|exe| shares_install(file, exe)) => {
                        Err("Close the running game before recycling its prerequisites".into())
                    }
                    _ => file.recycle(),
                };
                match result {
                    Ok(()) => history.push((now(), file.path().to_owned(), file.bytes())),
                    Err(e) => failures.push(format!("{} — {e}", file.path().display())),
                }
            }
            let mut report = games_rustodian::inspect(&paths, true, &ctrl);
            let mut extra = extras::scan(&rules, &report.roots, &ctrl);
            report.roots.append(&mut extra.report.roots);
            report.warnings.append(&mut extra.report.warnings);
            let existing = report
                .files
                .iter()
                .map(|f| path_key(f.path()))
                .collect::<std::collections::HashSet<_>>();
            extra
                .report
                .files
                .retain(|f| !existing.contains(&path_key(f.path())));
            report.files.append(&mut extra.report.files);
            if compare {
                report
                    .warnings
                    .extend(extras::compare(&mut report.files, &mut extra.review, &ctrl))
            }
            let status = if files.is_empty() {
                "Scan complete".into()
            } else {
                format!("{} recycled · {} failed", history.len(), failures.len())
            };
            report.warnings.extend(failures);
            Scan::Installers(report, extra.review, status, history)
        }));
    }
    fn compare_games(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.control = Control::default();
        let ctrl = self.control.clone();
        let mut paths = self.settings.folders.clone();
        let mut assigned = self.settings.assigned.clone();
        let mut opts = self.settings.library.clone();
        self.status = "Comparing installations…".into();
        self.worker = Some(thread::spawn(move || {
            let disks = library::drives();
            opts.remap(&mut paths, &mut assigned, &disks);
            let mut games = games_rustodian::inventory(&paths, true, &assigned, &ctrl);
            opts.analyze(&mut games, &disks, &ctrl);
            Scan::Duplicates(games, disks, Box::new(opts), paths, assigned)
        }));
    }
    fn poll(&mut self) {
        if !self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let result = self.worker.take().unwrap().join();
        self.recycling = false;
        self.last_scan = now();
        if self.control.cancelled() {
            self.status = "Scan cancelled".into();
            if self.games.is_none() && matches!(self.tab, Tab::Duplicates | Tab::Storage) {
                self.tab = Tab::Files
            }
            return;
        }
        match result {
            Ok(Scan::Installers(report, review, status, history)) => {
                self.report = report;
                self.applied = self.settings.rules.clone();
                self.review_only = review;
                self.status = status;
                self.settings.history.extend(history);
                if self.settings.history.len() > 2000 {
                    self.settings
                        .history
                        .drain(..self.settings.history.len() - 2000);
                }
                self.selected = vec![false; self.report.files.len()];
                self.filter.clear();
                if !matches!(self.tab, Tab::Pc | Tab::Folders | Tab::Settings) {
                    self.tab = Tab::Files;
                }
            }
            Ok(Scan::Duplicates(report, disks, opts, paths, assigned)) => {
                self.settings.folders = paths;
                self.settings.assigned = assigned;
                if opts.deep || opts.compare {
                    let total = report
                        .games()
                        .filter(|g| !g.info.offline)
                        .filter_map(|g| g.info.bytes)
                        .fold(0u64, u64::saturating_add);
                    self.settings.totals.push((now(), total));
                    if self.settings.totals.len() > 180 {
                        self.settings.totals.remove(0);
                    }
                }
                self.games = Some(report);
                self.disks = disks;
                self.settings.library = *opts;
                self.status = "Scan complete".into();
                self.game_view = game_view::View::default();
            }
            Err(_) => {
                self.status = "Scan interrupted".into();
                self.selected.fill(false);
                self.games = None;
                self.tab = Tab::Files;
            }
        }
        self.save();
    }
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Games Rustodian").size(23.).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Rescan").clicked() {
                    self.start(vec![]);
                }
                if ui.button("+ Add folder").clicked()
                    && let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select a game or library")
                        .pick_folder()
                    && !self.settings.folders.contains(&folder)
                {
                    self.settings.folders.push(folder);
                    self.games = None;
                    self.start(vec![]);
                }
                if appearance::menu(ui, self.theme_path.as_deref()).is_err() {
                    self.status = "Could not save theme".into();
                }
                if ui.available_width() > 115. {
                    ui.add(Label::new(RichText::new(&self.status).weak()).truncate());
                }
            });
        });
        if !self.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Dismiss").clicked() {
                    self.message.clear()
                }
                ui.colored_label(ui.visuals().warn_fg_color, &self.message);
            });
        }
        let previous = self.tab;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 8.;
            for (tab, title) in [
                (Tab::Files, "Installers"),
                (Tab::Pc, "PC cleanup"),
                (Tab::Duplicates, "Duplicate games"),
                (Tab::Storage, "Storage"),
                (Tab::Folders, "Folders"),
                (Tab::Settings, "Settings"),
            ] {
                ui.selectable_value(&mut self.tab, tab, title);
            }
            if !self.report.warnings.is_empty() {
                ui.selectable_value(
                    &mut self.tab,
                    Tab::Issues,
                    RichText::new(format!("Issues {}", self.report.warnings.len()))
                        .color(ui.visuals().warn_fg_color),
                );
            }
        });
        if previous != self.tab {
            self.selected.fill(false);
            self.filter.clear();
            if matches!(self.tab, Tab::Duplicates | Tab::Storage) && self.games.is_none() {
                self.compare_games();
            }
        }
        ui.separator();
    }
    fn files(&mut self, ui: &mut Ui) {
        let pc = self.tab == Tab::Pc;
        if pc && self.pc_options(ui) {
            return;
        }
        let eligible =
            |f: &&Installer| (f.source == "PC") == pc && !self.settings.ignored.contains(f.path());
        let mut items = self.report.files.iter().filter(eligible).peekable();
        if items.peek().is_none() {
            ui.add_space(38.);
            ui.vertical_centered(|ui| {
                ui.heading(if pc {
                    "No matching PC files"
                } else if self.report.roots.is_empty() {
                    "No game folders detected"
                } else {
                    "No matching installers"
                });
                ui.colored_label(
                    ui.visuals().weak_text_color(),
                    if pc {
                        "Change categories or the age limit and scan again."
                    } else {
                        "Use Add folder to scan a game or library in another location."
                    },
                );
            });
            return;
        }
        let total = items.map(Installer::bytes).fold(0u64, u64::saturating_add);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(size(total))
                    .size(21.)
                    .color(ui.visuals().hyperlink_color),
            );
            ui.label(if pc {
                "Review before recycling. Active downloads may still be needed."
            } else {
                "Keep prerequisites needed for first launch or offline repairs."
            });
        });
        let query = self.filter.trim().to_lowercase();
        let mut visible: Vec<_> = self
            .report
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| eligible(file))
            .filter(|(_, file)| {
                query.is_empty()
                    || file
                        .identical
                        .is_some_and(|n| format!("identical #{n}").contains(&query))
                    || file
                        .path()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
                    || file.kind.to_lowercase().contains(&query)
                    || file.source.to_lowercase().contains(&query)
            })
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter files or identical #")
                    .desired_width((ui.available_width() - 355.).clamp(95., 310.)),
            );
            if ui.button("Select visible").clicked() {
                for (i, _) in &visible {
                    self.selected[*i] = true;
                }
            }
            if ui.button("Clear all").clicked() {
                self.selected.fill(false);
            }
            ui.checkbox(&mut self.settings.group_files, "Group by type");
        });
        if self.settings.group_files {
            visible.sort_by_key(|(_, file)| (file.kind, file.identical));
        }
        if visible.is_empty() {
            ui.label("No files match your filter.");
        }
        ScrollArea::vertical()
            .id_salt("results")
            .show_rows(ui, 56., visible.len(), |ui, rows| {
                for row in rows {
                    let (i, file) = visible[row];
                    ui.push_id(i, |ui| {
                        if installer_row(ui, file, &mut self.selected[i], &mut self.message) {
                            self.settings.ignored.insert(file.path().to_owned());
                            self.selected[i] = false;
                            self.pending_save = true;
                        }
                    });
                }
            });
    }

    fn folders(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("folders").show(ui, |ui| {
            self.launcher_picker(ui);
            for path in self.settings.folders.clone() {
                ui.horizontal(|ui| {
                    if ui
                        .button("Forget")
                        .on_hover_text("Stop scanning this folder")
                        .clicked()
                    {
                        self.settings.assigned.retain(|(_, p)| *p != path);
                        self.settings.folders.retain(|p| *p != path);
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
        if !matches!(self.tab, Tab::Files | Tab::Pc)
            || (self.tab == Tab::Pc
                && (self.pc_setup || self.pc_review || self.settings.rules.enabled.is_empty()))
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&self.status).color(ui.visuals().hyperlink_color));
                if self.tab == Tab::Duplicates {
                    ui.label("Verify the launcher location and saves before uninstalling.");
                } else {
                    ui.label("Ctrl+R  Rescan     ·     Ctrl+E  Export report");
                }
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
                ui.set_width((ctx.content_rect().width() - 64.).clamp(260., 535.));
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
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Recycling removes these files from their current folders.",
                );
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 214.).clamp(42., 200.))
                    .show(ui, |ui| {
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
        if self.worker.is_none() {
            self.timers(&ctx);
        }
        if self.worker.is_some() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.add_space(ui.available_height() * 0.33);
                ui.vertical_centered(|ui| {
                    ui.heading(&self.status);
                    let (n, p) = self.control.status();
                    ui.label(format!("{n} locations checked"));
                    ui.add(Label::new(p).truncate());
                    if !self.recycling {
                        if ui
                            .button(if self.control.paused() {
                                "Resume"
                            } else {
                                "Pause"
                            })
                            .clicked()
                        {
                            self.control.pause(!self.control.paused())
                        }
                        if ui.button("Cancel scan").clicked() {
                            self.control.cancel()
                        }
                    }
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
                    Tab::Files | Tab::Pc => self.files(ui),
                    Tab::Settings => self.settings_panel(ui),
                    Tab::Storage => self.storage(ui),
                    Tab::Duplicates => {
                        if let Some(games) = &mut self.games {
                            self.game_view.show(ui, games, &mut self.settings);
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
        if self.pending_save
            || (matches!(
                self.tab,
                Tab::Pc | Tab::Settings | Tab::Duplicates | Tab::Files
            ) && ctx.input(|i| {
                i.pointer.any_released()
                    || i.key_released(egui::Key::Enter)
                    || i.key_released(egui::Key::Space)
            }))
        {
            self.save()
        }
        if !self.review.is_empty() {
            self.confirm(&ctx);
        }
        if self.worker.is_some() {
            ctx.request_repaint();
        }
    }
}

fn shares_install(file: &Installer, exe: &std::path::Path) -> bool {
    if file.source == "PC" {
        return false;
    }
    let Some(game) = file
        .path()
        .ancestors()
        .find(|a| a.parent().is_some_and(|d| d.ends_with("steamapps/common")))
    else {
        return false;
    };
    exe.starts_with(path_key(game))
}
fn installer_row(ui: &mut Ui, file: &Installer, selected: &mut bool, message: &mut String) -> bool {
    let mut ignore = false;
    let path = file.path().display().to_string();
    let name = file
        .path()
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let identical = file
        .identical
        .map(|i| format!("Identical #{i}  ·  "))
        .unwrap_or_default();
    let title = format!(
        "{identical}{name}   ·   {}   ·   {}   ·   {}d",
        file.kind,
        file.source,
        file.age_days()
    );
    let reason = extras::CATEGORIES
        .iter()
        .find(|c| c.name() == file.kind)
        .map(|c| c.reason())
        .unwrap_or(
            "Known prerequisite filename in an installer directory. May be required for setup.",
        );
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
                    egui::vec2(ui.available_width() - 215., 40.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.add(Label::new(RichText::new(&title).strong()).truncate())
                            .on_hover_text(format!("{title}\n{reason}"));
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
                    ignore = ui
                        .small_button("Ignore")
                        .on_hover_text("Hide this path until reset in Settings")
                        .clicked();
                    if ui
                        .small_button("Reveal")
                        .on_hover_text("Open containing folder and highlight this file")
                        .clicked()
                        && let Err(e) = reveal::containing_folder(file.path())
                    {
                        *message = e.to_string();
                    }
                    ui.label(RichText::new(size(file.bytes())).color(ui.visuals().hyperlink_color));
                });
            });
        });
    ignore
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
    fn batch_preview_and_cancel_never_modify_game_folders() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("A/Orbit");
        let b = root.path().join("B/Orbit");
        for path in [&a, &b] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("game.exe"), b"game").unwrap();
        }
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            tab: Tab::Duplicates,
            games: Some(games_rustodian::find_duplicates(
                &[a.parent().unwrap().into(), b.parent().unwrap().into()],
                false,
            )),
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Batch cleanup…");
        click(&ctx, &mut app, "Generate preview");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(
            labels
                .iter()
                .any(|(text, _)| text.contains("Only matching launcher IDs start selected"))
        );
        assert!(app.game_view.confirming());
        assert!(!app.game_view.busy());
        click(&ctx, &mut app, "Close");
        frame(&ctx, &mut app, vec![]);
        assert!(!app.game_view.confirming());
        assert!(a.join("game.exe").exists() && b.join("game.exe").exists());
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
            games: Some(games_rustodian::find_duplicates(
                &[temp.path().into()],
                false,
            )),
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Duplicate games");
        click(&ctx, &mut app, "Related editions");
        let mut labels = frame(&ctx, &mut app, vec![]);
        assert!(
            labels
                .iter()
                .any(|(text, _)| text.starts_with("Folder created"))
        );
        assert!(
            labels
                .iter()
                .any(|(text, _)| text.starts_with("Folder modified"))
        );
        // Additional installation details can put the next game below a short viewport.
        for _ in 0..6 {
            labels.extend(frame(
                &ctx,
                &mut app,
                vec![
                    Event::PointerMoved(Pos2::new(400., 350.)),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        delta: egui::vec2(0., -100.),
                        modifiers: Default::default(),
                    },
                ],
            ));
        }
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
            games: Some(games_rustodian::find_duplicates(
                &[temp.path().into()],
                false,
            )),
            ..Default::default()
        };
        click(&ctx, &mut app, "Duplicate games");
        click(&ctx, &mut app, "All games");
        fs::remove_dir_all(&dir).unwrap();
        click(&ctx, &mut app, "Open containing folder");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(
            labels
                .iter()
                .any(|(t, _)| t.contains("Connect the drive and rescan"))
        );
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
    fn cleanup_categories_persist_and_switching_views_clears_selection() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs/settings.json");
        let redist = tmp.path().join("Redist");
        fs::create_dir(&redist).unwrap();
        fs::write(redist.join("dxsetup.exe"), b"file").unwrap();
        let report = games_rustodian::run(&[redist], false);
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut app = App {
            selected: vec![false],
            report,
            settings: Preferences::load(&path).unwrap(),
            config: Some(path.clone()),
            ..Default::default()
        };
        assert!(app.settings.rules.enabled.is_empty());
        click(&ctx, &mut app, "Select visible");
        assert!(app.selected[0]);
        click(&ctx, &mut app, "PC cleanup");
        assert!(!app.selected[0]);
        click(&ctx, &mut app, "Temporary files");
        let p = Preferences::load(&path).unwrap();
        assert_eq!(p.rules.enabled, vec![extras::Category::Temp]);
        assert_eq!(p.rules.age, 30);
        assert!(app.review.is_empty());
    }
    #[test]
    fn offline_rows_offer_no_live_actions() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Game");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("test.exe"), b"data").unwrap();
        let mut games = games_rustodian::find_duplicates(&[temp.path().into()], false);
        games.unmatched[0].info.offline = true;
        let mut app = App {
            tab: Tab::Duplicates,
            games: Some(games),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        configure(&ctx);
        click(&ctx, &mut app, "All games");
        let labels = frame(&ctx, &mut app, vec![]);
        assert!(labels.iter().any(|(t, _)| t.starts_with("Offline")));
        assert!(
            !labels
                .iter()
                .any(|(t, _)| t.starts_with("Open ") || t.starts_with("Uninstall"))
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
            report: games_rustodian::run(std::slice::from_ref(&dir), false),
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
