use crate::preferences::Preferences;
use eframe::egui::{self, Frame, RichText, ScrollArea, Ui};
use games_rustodian::{DuplicateReport, Game, GameGroup, library::days, size};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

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
    covers: HashMap<PathBuf, Option<egui::TextureHandle>>,
    pending: Option<(u32, String, PathBuf)>,
    batch_open: bool,
    batch_plan: Option<games_rustodian::batch::Plan>,
    batch_selected: Vec<bool>,
    batch_ready: Option<std::time::Instant>,
    batch_worker: Option<std::thread::JoinHandle<games_rustodian::batch::Outcomes>>,
    batch_control: games_rustodian::Control,
    batch_results: Option<crate::Outcome>,
}

impl View {
    pub(super) fn reset_after_scan(&mut self) {
        *self = Self {
            batch_results: self.batch_results.take(),
            ..Default::default()
        };
    }

    pub(super) fn confirming(&self) -> bool {
        self.pending.is_some() || self.batch_open || self.batch_worker.is_some()
    }
    pub(super) fn busy(&self) -> bool {
        self.batch_worker.is_some()
    }

    fn batch_dialog(&mut self, ui: &mut Ui, report: &mut DuplicateReport, prefs: &mut Preferences) {
        use games_rustodian::batch;
        if self
            .batch_worker
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            match self.batch_worker.take().unwrap().join() {
                Ok(results) => {
                    let mut outcome = crate::Outcome {
                        unattempted: self
                            .batch_selected
                            .iter()
                            .filter(|v| **v)
                            .count()
                            .saturating_sub(results.len()),
                        ..Default::default()
                    };
                    for (path, result) in results {
                        match result {
                            Ok(()) => outcome.moved.push(path),
                            Err(reason) => outcome.failed.entry(reason).or_default().push(path),
                        }
                    }
                    batch::remove_completed(report, &outcome.moved);
                    prefs
                        .library
                        .snapshots
                        .retain(|s| !outcome.moved.contains(&s.path));
                    self.batch_results = Some(outcome);
                }
                Err(_) => {
                    self.batch_results = Some(crate::Outcome {
                        interrupted: true,
                        ..Default::default()
                    });
                }
            }
            self.batch_plan = None;
            self.batch_selected.clear();
        }
        if !self.batch_open && self.batch_worker.is_none() {
            return;
        }
        let response=egui::Modal::new(egui::Id::unique("batch-cleanup")).show(ui.ctx(),|ui|{
            ui.set_width((ui.ctx().viewport_rect().width()-60.).clamp(250.,790.));
            if let Some(result) = &self.batch_results {
                result.banner(ui, |_|{});
                ScrollArea::vertical().id_salt("batch-outcome")
                    .max_height((ui.ctx().content_rect().height()-180.).clamp(50.,350.))
                    .show(ui,|ui|result.details(ui));
                if ui.add(crate::action(ui, "Back to games")).clicked(){ui.close();}
                return;
            }
            ScrollArea::vertical().id_salt("batch-dialog-scroll")
                .max_height((ui.ctx().viewport_rect().height()-100.).max(200.)).show(ui,|ui|{
            ui.heading("Batch duplicate cleanup");
            if self.batch_worker.is_some(){
                let (n,path)=self.batch_control.status();
                ui.label(format!("Processing installation {n}"));
                ui.label(path);
                ui.spinner();
                if ui.button("Stop after current folder").clicked(){self.batch_control.cancel()}
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            ui.colored_label(ui.visuals().warn_fg_color,"Includes all non-ignored groups, even those outside your filter.");
            ui.strong("Choose which copy to keep");
            let mut changed=false;
            for (id,label,rule) in [
                ("batch-primary","Keep by",&mut prefs.batch.primary),
                ("batch-tie","If tied or unknown",&mut prefs.batch.tie),
            ] {
                ui.horizontal(|ui|{
                    ui.label(label);
                    egui::ComboBox::from_id_salt(id).selected_text(rule.label()).show_ui(ui,|ui|{
                        for value in batch::Rule::ALL { changed|=ui.selectable_value(rule,value,value.label()).changed(); }
                    });
                });
            }
            for (id,label,value) in [
                ("batch-keep-launcher","Always prefer keeping launcher",&mut prefs.batch.keep_launcher),
                ("batch-remove-launcher","Always prefer removing launcher",&mut prefs.batch.remove_launcher),
            ]{
                ui.horizontal(|ui|{
                    ui.label(label);
                    egui::ComboBox::from_id_salt(id).selected_text(if value.is_empty(){"No preference"}else{value.as_str()}).show_ui(ui,|ui|{
                        changed|=ui.selectable_value(value,String::new(),"No preference").changed();
                        for source in games_rustodian::SOURCES {changed|=ui.selectable_value(value,source.to_string(),*source).changed();}
                    });
                });
            }
            changed|=ui.checkbox(&mut prefs.batch.prefer_steam_record,"Prefer keeping the copy Steam lists").changed();
            ui.collapsing("How preferences work",|ui|{
                ui.label("Manual Keep marks take priority. Next come launcher preferences, Steam’s listed copy, the main rule and the tie breaker.");
                ui.label("The only connected copy is protected. Related editions, running games and overlapping paths are skipped.");
            });
            if changed {self.batch_plan=None;self.batch_ready=None;}
            if ui.add(crate::action(ui,"Generate preview")).clicked(){
                let plan=batch::plan(report,&prefs.batch,&prefs.keep,&prefs.hidden);
                self.batch_selected=plan.removals.iter().map(|r|r.reason=="Same launcher ID").collect();
                self.batch_plan=Some(plan);

                self.batch_ready=Some(std::time::Instant::now()+std::time::Duration::from_secs(3));
            }
            if let Some(plan)=&self.batch_plan {
                ui.label("Only matching launcher IDs start selected. Check title and folder matches carefully.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Select all proposals").clicked(){ self.batch_selected.fill(true); }
                    if ui.button("Clear selection").clicked(){ self.batch_selected.fill(false); }
                });
                let selected=self.batch_selected.iter().filter(|v|**v).count();
                let bytes=plan.removals.iter().zip(&self.batch_selected).filter(|(_,s)|**s).filter_map(|(r,_)|r.bytes).fold(0u64,u64::saturating_add);
                let unknown=plan.removals.iter().zip(&self.batch_selected).filter(|(r,s)|**s && r.bytes.is_none()).count();
                ui.strong(format!("Selected {selected} of {} · {} measured · {unknown} sizes unknown", plan.removals.len(), size(bytes)));
                ui.colored_label(ui.visuals().warn_fg_color,"Entire folders will move to trash, including any saves and mods inside.");
                ui.label("Back up saves and mods. Close games and launchers. You may need to repair launcher records afterward.");
                ScrollArea::vertical().id_salt("batch-preview").max_height(230.).show(ui,|ui|{
                    for (item,selected) in plan.removals.iter().zip(&mut self.batch_selected){
                        ui.checkbox(selected,format!("{} · {} · {}",item.title,item.reason,item.bytes.map(size).unwrap_or_else(||"Size unknown".into())));
                        ui.label(format!("Remove from {} · {}",item.source,item.path.display()));
                        ui.weak(format!("Keep on {} · {}",item.keep_source,item.keep.display()));
                        ui.separator();
                    }
                    for issue in &plan.skipped{ui.weak(format!("Skipped — {issue}"));}
                });
                let ready=self.batch_ready.is_some_and(|time|std::time::Instant::now()>=time);
                if !ready {ui.label("Confirmation becomes available after 3 seconds.");ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
                if ui.add_enabled(ready&&selected>0,egui::Button::new("Move selected game folders to trash")).clicked(){
                    let items=plan.removals.iter().zip(&self.batch_selected).filter(|(_,s)|**s).map(|(r,_)|r.clone()).collect();
                    self.batch_control=games_rustodian::Control::default();
                    let ctrl=self.batch_control.clone();
                    self.batch_worker=Some(std::thread::spawn(move||batch::execute(items,&ctrl)));
                }
            }
            });
            if self.batch_worker.is_none() && ui.button("Close").clicked(){ui.close();}
        });
        if response.should_close() && self.batch_worker.is_none() {
            self.batch_open = false;
            self.batch_plan = None;
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        report: &mut DuplicateReport,
        prefs: &mut Preferences,
    ) {
        if !self.batch_open {
            crate::Outcome::notice(&mut self.batch_results, ui, &mut self.batch_open);
        }
        let offline = report.games().filter(|g| g.info.offline).count();
        ui.horizontal_wrapped(|ui| {
            crate::appearance::metric(ui, report.groups.len().to_string(), "match groups");
            crate::appearance::metric(ui, report.examined.to_string(), "connected");
            if offline > 0 {
                crate::appearance::metric(ui, offline.to_string(), "offline");
            }
            if ui.add(crate::action(ui, "Batch cleanup…")).clicked() {
                self.batch_open = true;
                self.batch_results = None;
                self.batch_plan = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Matches, "All matches");
            ui.selectable_value(&mut self.mode, Mode::Editions, "Related editions");
            ui.selectable_value(&mut self.mode, Mode::Inventory, "All games")
                .on_hover_text("Include single installations and sequels");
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
                    .desired_width((ui.available_width() - 40.).clamp(98., 340.))
                    .hint_text("Game, drive or launcher"),
            );
        });
        if let Some(error) = &self.open_error {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
        if let Some((id, title, path)) = self.pending.clone() {
            let response=egui::Modal::new(egui::Id::unique("uninstall")).show(ui.ctx(),|ui|{
                ui.set_max_width(470.);
                ui.heading(format!("Open Steam uninstall for {title}?"));
                ui.label(format!("Steam receives app ID {id}. Steam chooses the installation. Check the folder in Steam and back up saves and mods first."));
                ui.label(path.display().to_string());
                ui.horizontal(|ui|{
                    if ui.button("Cancel").clicked(){ui.close()}
                    if ui.button("Continue to Steam").clicked(){
                        self.open_error=steam_uninstall(id,&path).err();ui.close();
                    }
                });
            });
            if response.should_close() {
                self.pending = None
            }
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
                    self.row(ui,game,prefs, &[]);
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
                let mut keys=group.installs.iter().map(game_key).collect::<Vec<_>>();
                keys.sort();
                if prefs.hidden.contains(&keys){continue}
                shown += 1;
                Frame::NONE
                    .fill(ui.visuals().window_fill)
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&group.title).strong().size(18.));
                            ui.colored_label(if group.reason=="Same launcher ID"{ui.visuals().hyperlink_color}else{ui.visuals().warn_fg_color}, group.reason);
                            if ui.small_button("Ignore match").on_hover_text("Hide this combination until reset in Settings").clicked(){prefs.hidden.insert(keys);}
                        });
                        ui.horizontal_wrapped(|ui|{
                            let kept=group.installs.iter().any(|g|prefs.keep.contains(&game_key(g))&&!g.info.offline);
                            if kept && group.installs.iter().filter(|g|!g.info.offline).all(|g|g.info.bytes.is_some()&&!g.info.partial){
                                let other=group.installs.iter().filter(|g|!g.info.offline&&!prefs.keep.contains(&game_key(g))).filter_map(|g|g.info.bytes).fold(0u64,u64::saturating_add);
                                ui.label(format!("Other connected copies · up to {} if removed",size(other))).on_hover_text("Folder sizes only. Check for shared data and different editions.");
                            }
                            if let Some(first)=group.installs[0].info.fingerprint && group.installs.iter().all(|g|g.info.fingerprint.is_some()){
                                ui.label(if group.installs.iter().all(|g|g.info.fingerprint==Some(first)){"Same file paths and content"}else{"File contents or paths differ"});
                            }
                        });
                        for game in &group.installs {
                            ui.separator();
                            self.row(ui,game,prefs, &group.installs);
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
        self.batch_dialog(ui, report, prefs);
    }
    fn row(&mut self, ui: &mut Ui, game: &Game, prefs: &mut Preferences, peers: &[Game]) {
        let path = game.path.display().to_string();
        let info = &game.info;
        let key = game_key(game);
        ui.horizontal_wrapped(|ui| {
            if prefs.library.covers
                && let Some(p) = &info.cover
                && self.covers.len() < 256
            {
                let texture = self
                    .covers
                    .entry(p.clone())
                    .or_insert_with(|| load_cover(ui, p));
                if let Some(tex) = texture {
                    ui.image((tex.id(), egui::vec2(32., 46.)));
                }
            }
            ui.label(RichText::new(&game.title).size(16.).strong());
            ui.colored_label(ui.visuals().hyperlink_color, game.source);
            if let Some(bytes) = info.bytes {
                ui.strong(format!(
                    "{}{}",
                    if info.partial { "≥ " } else { "" },
                    size(bytes)
                ));
            }
            if let Some(id) = &game.id {
                ui.weak(format!("ID {id}"));
            }
            if let Some(build) = &info.version {
                ui.weak(format!("Build {build}"));
            }
            if game.folder_title {
                ui.weak("Folder name");
            }
            if info.offline {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Offline · seen {} days ago", days(info.last_seen)),
                );
            } else if let Some(label) = game.evidence {
                ui.colored_label(
                    if info.steam_target {
                        ui.visuals().hyperlink_color
                    } else {
                        ui.visuals().text_color()
                    },
                    label,
                )
                .on_hover_text("Records may be stale. Verify in the launcher.");
            } else {
                ui.weak("Unverified")
                    .on_hover_text("No launcher record confirms which copy is active.");
            }
            if info.running {
                ui.colored_label(ui.visuals().warn_fg_color, "Running at scan");
            } else if info.observed > 0 {
                ui.label(format!("Seen running {} days ago", days(info.observed)));
            }
            if let Some(t) = info.last_played {
                ui.label(if t == 0 {
                    "No play recorded".into()
                } else {
                    format!("Played {} days ago", days(t))
                });
            }
            if !info.locales.is_empty() {
                ui.weak(format!("Possible languages · {}", info.locales.join(", ")))
                    .on_hover_text(
                        "Check language options in the launcher before changing installed content.",
                    );
            }
            if info.saves {
                ui.colored_label(ui.visuals().warn_fg_color, "Possible local saves");
            }
            if info.mods {
                ui.colored_label(ui.visuals().warn_fg_color, "Possible mods");
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, timestamp) in [
                ("Folder created", info.folder_created),
                ("Folder modified", info.folder_modified),
            ] {
                let date = games_rustodian::library::format_timestamp(timestamp)
                    .unwrap_or_else(|| "Unknown".into());
                ui.label(RichText::new(format!("{label} · {date}")).size(13.).weak()).on_hover_text(
                    "Filesystem folder dates, recorded at scan time. Copying or restoring can change them. Folder modification is not the game's last update date. Offline entries show the last recorded dates.",
                );
            }
        });
        let hints = comparison_hints(game, peers);
        if !hints.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (label, explanation) in hints {
                    ui.colored_label(ui.visuals().hyperlink_color, RichText::new(label).strong())
                        .on_hover_text(explanation);
                }
            });
        }
        ui.weak(&path);
        ui.horizontal_wrapped(|ui| {
            if !info.offline
                && ui
                    .small_button("Open containing folder")
                    .on_hover_text("Select this game folder in its parent directory")
                    .clicked()
            {
                self.open_error = crate::reveal::containing_folder(&game.path)
                    .err()
                    .map(|e| format!("Could not reveal {path} — {e}"));
            }
            if !info.offline && ui.small_button("Open folder").clicked() {
                self.open_error = open_folder(&game.path)
                    .err()
                    .map(|e| format!("Could not open {path} — {e}"));
            }
            if ui.small_button("Copy path").clicked() {
                ui.ctx().copy_text(path)
            }
            let mut keep = prefs.keep.contains(&key);
            if ui
                .checkbox(&mut keep, "Keep")
                .on_hover_text(
                    "Protect this copy from batch cleanup and hide its uninstall shortcut.",
                )
                .changed()
            {
                if keep {
                    prefs.keep.insert(key);
                } else {
                    prefs.keep.remove(&key);
                }
            }
            if !info.offline
                && game.source == "Steam"
                && let Some(id) = game.id.as_deref().and_then(|id| id.parse::<u32>().ok())
            {
                if ui.small_button("View in Steam").clicked() {
                    self.open_error =
                        open::that_detached(format!("steam://nav/games/details/{id}"))
                            .err()
                            .map(|e| e.to_string());
                }
                if !keep
                    && !info.running
                    && info.steam_target
                    && ui.small_button("Uninstall via Steam…").clicked()
                {
                    self.pending = Some((id, game.title.clone(), game.path.clone()))
                }
            }
        });
    }
}

// Compare only known, connected values. Ties and identical values need no highlight.
fn leads<T: Ord + Copy>(value: Option<T>, candidates: impl Iterator<Item = Option<T>>) -> bool {
    let known: Vec<_> = candidates.flatten().collect();
    value.is_some_and(|value| {
        known.len() >= 2
            && known.iter().all(|other| value >= *other)
            && known.iter().any(|other| value > *other)
    })
}

fn comparison_hints(game: &Game, peers: &[Game]) -> Vec<(&'static str, &'static str)> {
    if game.info.offline {
        return vec![];
    }
    let live = || peers.iter().filter(|g| !g.info.offline);
    let mut hints = vec![];
    if leads(
        game.info.folder_created,
        live().map(|g| g.info.folder_created),
    ) {
        hints.push(("Newest folder", "Newest known folder creation date among connected copies. A recent copy or restore can change this date."));
    }
    if leads(
        game.info.folder_modified,
        live().map(|g| g.info.folder_modified),
    ) {
        hints.push(("Most recently modified folder", "Latest known directory modification date among connected copies. This does not establish the game's update date."));
    }
    let measured = |g: &Game| if g.info.partial { None } else { g.info.bytes };
    if leads(measured(game), live().map(measured)) {
        hints.push(("Largest measured copy", "Largest complete measured folder size among connected copies. Extra languages, DLC or mods can increase size."));
    }
    // Steam build IDs are ordered within the same app, never across stores or editions.
    if game.source == "Steam" && game.id.is_some() {
        let build = |g: &Game| g.info.version.as_deref()?.parse::<u128>().ok();
        if leads(
            build(game),
            live()
                .filter(|g| g.source == "Steam" && g.id == game.id)
                .map(build),
        ) {
            hints.push(("Highest Steam build", "Highest numeric Steam build ID among connected copies with the same app ID. Branches can differ, so check your preferred branch and content."));
        }
    }
    hints
}

// A Steam uninstall link refers to an app ID, never a particular directory.
// Re-read the automatic library list after confirmation in case a drive changed.
fn steam_uninstall(id: u32, path: &Path) -> Result<(), String> {
    let app_id = id.to_string();
    let inventory = games_rustodian::find_duplicates(&[], true);
    if !inventory.games().any(|game| {
        game.info.steam_target && game.path == path && game.id.as_ref() == Some(&app_id)
    }) {
        return Err("Steam registration changed. Rescan before continuing.".into());
    }
    if games_rustodian::library::processes()?
        .iter()
        .any(|p| p.starts_with(games_rustodian::path_key(path)))
    {
        return Err("Close the running game before uninstalling.".into());
    }
    open::that_detached(format!("steam://uninstall/{id}")).map_err(|e| e.to_string())
}

fn game_key(g: &Game) -> String {
    if g.info.key.is_empty() {
        g.path.display().to_string()
    } else {
        g.info.key.clone()
    }
}
fn load_cover(ui: &Ui, path: &Path) -> Option<egui::TextureHandle> {
    let mut reader = image::ImageReader::open(path).ok()?;
    let mut limit = image::Limits::default();
    limit.max_image_width = Some(2400);
    limit.max_image_height = Some(3200);
    limit.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limit);
    let img = reader.decode().ok()?.thumbnail(96, 144).into_rgba8();
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    Some(ui.ctx().load_texture(
        path.display().to_string(),
        color,
        egui::TextureOptions::LINEAR,
    ))
}
pub(super) fn open_folder(path: &Path) -> std::io::Result<()> {
    if !games_rustodian::checked_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Folder is unavailable",
        ));
    }
    open::that_detached(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_hints_handle_ties_missing_values_and_incomparable_builds() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a", "b"] {
            let folder = root.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("game.exe"), b"game").unwrap();
        }
        let mut report = games_rustodian::find_duplicates(&[root.path().into()], false);
        let mut games = std::mem::take(&mut report.unmatched);
        for (i, g) in games.iter_mut().enumerate() {
            g.source = "Steam";
            g.id = Some("100".into());
            g.info.folder_created = Some(i as i64);
            g.info.folder_modified = Some(i as i64);
            g.info.bytes = Some(i as u64 + 1);
            g.info.version = Some(if i == 0 { "9" } else { "10" }.into());
        }
        assert!(comparison_hints(&games[0], &games).is_empty());
        assert_eq!(comparison_hints(&games[1], &games).len(), 4);
        games[0].info.folder_created = games[1].info.folder_created;
        games[0].info.folder_modified = None;
        games[1].info.partial = true;
        games[0].source = "GOG Galaxy";
        assert!(comparison_hints(&games[1], &games).is_empty());
        games[0].source = "Steam";
        games[0].id = Some("200".into());
        assert!(comparison_hints(&games[1], &games).is_empty());
        games[0].id = Some("100".into());
        games[0].info.version = Some("unknown".into());
        assert!(comparison_hints(&games[1], &games).is_empty());
        games[0].info.version = Some("9".into());
        games[0].info.offline = true;
        assert!(comparison_hints(&games[1], &games).is_empty());
        assert!(comparison_hints(&games[0], &games).is_empty());
    }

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
                info: Default::default(),
            });
            assert!(Scope::All.matches(&group));
            assert_eq!(Scope::Same.matches(&group), same);
            assert_eq!(Scope::Across.matches(&group), across);
        }
    }
}
