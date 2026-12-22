use super::*;
use games_rustodian::{SOURCES, extras::CATEGORIES};
use std::process::Command;
fn command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}
impl App {
    pub(super) fn pc_options(&mut self, ui: &mut Ui) -> bool {
        let enabled = self.settings.rules.enabled.len();
        if enabled == 0 || self.settings.rules != self.applied {
            self.pc_setup = true
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.pc_setup, format!("Categories  {enabled}"))
                .clicked()
            {
                self.pc_setup = true;
                self.pc_review = false
            }
            if ui
                .add_enabled(
                    enabled > 0 && self.settings.rules == self.applied,
                    Button::selectable(!self.pc_setup && !self.pc_review, "Files"),
                )
                .clicked()
            {
                self.pc_setup = false;
                self.pc_review = false
            }
            if self.settings.rules == self.applied
                && enabled > 0
                && ui
                    .selectable_label(
                        self.pc_review,
                        format!("Inspect only  {}", self.review_only.len()),
                    )
                    .clicked()
            {
                self.pc_setup = false;
                self.pc_review = true
            }
            if ui
                .add_enabled(
                    enabled > 0,
                    if self.pc_setup {
                        action(ui, "Scan PC")
                    } else {
                        Button::new("Scan PC")
                    },
                )
                .clicked()
            {
                self.pc_setup = enabled == 0;
                self.pc_review =
                    enabled > 0 && self.settings.rules.enabled.iter().all(|c| c.review());
                self.start(vec![]);
            }
        });
        if self.pc_setup {
            self.selected.fill(false);
            ui.horizontal_wrapped(|ui| {
                ui.label("At least");
                ui.add(
                    egui::DragValue::new(&mut self.settings.rules.age)
                        .range(1..=3650)
                        .suffix(" days old"),
                );
                ui.label("Minimum size");
                ui.add(
                    egui::DragValue::new(&mut self.settings.rules.minimum_mib)
                        .range(0..=100000)
                        .suffix(" MiB"),
                );
            });
            ScrollArea::vertical().id_salt("categories").show(ui, |ui| {
                for review in [false, true] {
                    Frame::NONE
                        .fill(ui.visuals().window_fill)
                        .inner_margin(12)
                        .corner_radius(8)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.;
                            ui.horizontal_wrapped(|ui| {
                                ui.heading(if review {
                                    "Inspect only"
                                } else {
                                    "Files to review"
                                });
                                ui.weak(if review {
                                    "Open in your file manager. No recycling or age limit."
                                } else if enabled == 0 {
                                    "Choose categories, then select Scan PC."
                                } else {
                                    "Age and size limits apply."
                                });
                            });
                            ui.separator();
                            for c in CATEGORIES.into_iter().filter(|c| c.review() == review) {
                                let mut on = self.settings.rules.enabled.contains(&c);
                                ui.horizontal_wrapped(|ui| {
                                    ui.allocate_ui(egui::vec2(188., 30.), |ui| {
                                        ui.set_min_width(188.);
                                        if ui
                                            .checkbox(&mut on, c.name())
                                            .on_hover_text(c.reason())
                                            .changed()
                                        {
                                            self.settings.toggle_category(c, on);
                                        }
                                    });
                                    if self.settings.advanced
                                        && ui
                                            .small_button("+ Folder")
                                            .on_hover_text(
                                                "Also apply this rule inside a dedicated folder",
                                            )
                                            .clicked()
                                        && let Some(p) = rfd::FileDialog::new()
                                            .set_title(
                                                "Choose a dedicated folder for this category",
                                            )
                                            .pick_folder()
                                    {
                                        if !self.settings.rules.custom.contains(&(c, p.clone())) {
                                            self.settings.rules.custom.push((c, p));
                                        }
                                        self.settings.toggle_category(c, true);
                                    }
                                    if ui.available_width() > 180. {
                                        ui.add(
                                            Label::new(RichText::new(c.reason()).weak()).truncate(),
                                        )
                                        .on_hover_text(c.reason());
                                    }
                                });
                                self.settings.rules.custom.retain(|(kind, path)| {
                                    *kind != c
                                        || ui
                                            .horizontal_wrapped(|ui| {
                                                let remove = ui.small_button("Forget").clicked();
                                                ui.label(path.display().to_string());
                                                !remove
                                            })
                                            .inner
                                });
                            }
                        });
                }
            });
            return true;
        }
        if self.pc_review {
            self.selected.fill(false);
            ui.heading("Inspect in your file manager")
                .on_hover_text("Missing records can also mean a disconnected drive.");
            ScrollArea::vertical().show(ui, |ui| {
                if self.review_only.is_empty() {
                    ui.label("No inspection results. Choose categories and scan again.");
                }
                for item in &self.review_only {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(item.kind);
                        ui.label(&item.note);
                        if item.bytes > 0 {
                            ui.label(size(item.bytes));
                        }
                        if ui.small_button("Open containing folder").clicked()
                            && let Err(e) = reveal::containing_folder(&item.path)
                        {
                            self.message = e.to_string()
                        }
                    });
                    ui.weak(item.path.display().to_string());
                    ui.separator();
                }
            });
            return true;
        }
        false
    }
    pub(super) fn launcher_picker(&mut self, ui: &mut Ui) {
        ui.heading("Game libraries");
        ui.weak("Add a library folder. Choose Custom for automatic detection.");
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("launcher")
                .selected_text(SOURCES[self.selected_source])
                .show_ui(ui, |ui| {
                    for (i, name) in SOURCES.iter().enumerate() {
                        ui.selectable_value(&mut self.selected_source, i, *name);
                    }
                });
            if ui.button("Add library").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                if !self.settings.folders.contains(&p) {
                    self.settings.folders.push(p.clone());
                }
                self.settings.assigned.retain(|(_, path)| path != &p);
                if self.selected_source != 0 {
                    self.settings
                        .assigned
                        .push((SOURCES[self.selected_source].into(), p))
                }
                self.start(vec![]);
            }
        });
        if ui.small_button("Add Playnite JSON export").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("Playnite export", &["json"])
                .pick_file()
            && !self.settings.assigned.iter().any(|(_, path)| path == &p)
        {
            self.settings.assigned.push(("Playnite".into(), p));
            self.games = None;
            self.save();
        }
        let before = self.settings.assigned.len();
        self.settings.assigned.retain(|(src, path)| {
            ui.horizontal_wrapped(|ui| {
                let remove = src == "Playnite"
                    && path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    && ui.small_button("Forget export").clicked();
                ui.label(format!("{src}  ·  {}", path.display()));
                !remove
            })
            .inner
        });
        if self.settings.assigned.len() != before {
            self.games = None;
            self.save();
        }
        ui.separator();
    }
    pub(super) fn settings_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("prefs").show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{ui.heading("Game scans");ui.weak("Rescan to apply changes.");});
            let mut export=false;
            Frame::NONE.fill(ui.visuals().window_fill).inner_margin(12).corner_radius(8).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y=4.;
            let cfg=&mut self.settings;
            if ui.checkbox(&mut cfg.library.deep,"Measure game folders and check for saves and mods").on_hover_text("Turn off for faster scans.").changed(){self.games=None;}
            if ui.checkbox(&mut cfg.library.compare,"Compare file contents").on_hover_text("Reads matching games, installers, PC files and screenshots. Large comparisons can read many gigabytes.").changed(){self.games=None;}
            if ui.checkbox(&mut cfg.library.covers,"Show locally cached Steam artwork").changed(){self.games=None;}
            if ui.checkbox(&mut cfg.library.remember,"Remember games on disconnected drives").changed(){
                if !cfg.library.remember{cfg.library.snapshots.clear();}self.games=None;
            }
            if cfg.library.remember {ui.weak(format!("{} saved installations",cfg.library.snapshots.len())).on_hover_text("Requires a volume GUID or filesystem UUID.");}
            if ui.checkbox(&mut cfg.library.observe,"Remember games seen running during scans").changed(){
                if !cfg.library.observe{cfg.library.activity.clear();}self.games=None;
            }
            });
            ui.heading("Automatic scans");
            Frame::NONE.fill(ui.visuals().window_fill).inner_margin(12).corner_radius(8).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            let cfg=&mut self.settings;
            ui.checkbox(&mut cfg.watch,"Rescan when drives change while this window is open");
            ui.horizontal_wrapped(|ui|{
                ui.label("Rescan current view every");
                ui.add(egui::DragValue::new(&mut cfg.interval).range(0..=1440).suffix(" min"));
                ui.weak("0 disables scheduling. Scans never recycle automatically.");
            });
            });
            ui.heading("Display and controls");
            let cfg=&mut self.settings;
            ui.checkbox(&mut cfg.advanced,"Advanced mode · allow custom PC cleanup folders");
            ui.horizontal_wrapped(|ui|{
                ui.label("Display scale");
                if ui.add(egui::Slider::new(&mut cfg.zoom,80..=150).suffix("%")).changed(){ui.ctx().set_zoom_factor(cfg.zoom as f32/100.)}
                if ui.button("Reset scale").clicked(){cfg.zoom=100;ui.ctx().set_zoom_factor(1.)}
            });
            ui.label("Ctrl+R rescan   ·   Ctrl+E export   ·   Ctrl+1–4 switch views");
            ui.separator();
            ui.heading("Reports and history");
            ui.horizontal_wrapped(|ui|{
                export=ui.button("Export report…").clicked();
                if ui.button("Open trash").clicked(){
                    #[cfg(windows)]let result=command("explorer.exe").arg("shell:RecycleBinFolder").spawn();
                    #[cfg(not(windows))]let result=command("gio").args(["open","trash:///"]).spawn();
                    if let Err(e)=result{self.message=e.to_string()}
                }
            });
            ui.weak("Find the original filename in the system trash and choose Restore before emptying it.");
            ui.collapsing(format!("Recycled files  ·  {}",cfg.history.len()),|ui|{
                for (t,p,b) in cfg.history.iter().rev(){ui.label(format!("{} days ago  ·  {}  ·  {}",library::days(*t),size(*b),p.display()));}
            });
            if ui.button("Clear local history and drive snapshots").clicked(){cfg.history.clear();cfg.library.snapshots.clear();cfg.library.activity.clear();cfg.totals.clear();self.games=None;}
            if ui.button(format!("Show ignored files ({}) and matches ({}) again",cfg.ignored.len(),cfg.hidden.len())).clicked(){cfg.hidden.clear();cfg.ignored.clear();}
            ui.separator();
            ui.heading(format!("Games Rustodian  ·  {}",games_rustodian::RELEASE));
            ui.label("Reclaim your space. Keep your games.");
            ui.weak("Built in Rust for Windows and Linux · GPLv3 · Maintained by Chad Smith");
            if ui.link("User guide").clicked() && let Err(e)=open::that_detached("https://github.com/chad78/SteamCleaner/blob/master/GUIDE.md"){
                self.message=format!("Could not open the guide — {e}");
            }
            if let Some(p)=&self.config{ui.weak(p.display().to_string());}
            ui.checkbox(&mut cfg.updates,"Check GitHub releases on startup (uses the network)");
            if ui.button("Check GitHub now").clicked(){self.check_update()}
            if self.update.is_some(){ui.label("Checking releases…");}
            if ui.button("Download Games Rustodian").clicked() && let Err(e)=open::that_detached("https://github.com/chad78/SteamCleaner/releases/latest"){
                self.message=format!("Could not open downloads — {e}");
            }
            if export{self.export_report()}
        });
    }
    pub(super) fn check_update(&mut self) {
        if self.update.is_some() {
            return;
        }
        self.update = Some(thread::spawn(|| {
            let output = command("curl")
                .args([
                    "-q",
                    "-fsS",
                    "--max-time",
                    "12",
                    "--max-filesize",
                    "2000000",
                    "https://api.github.com/repos/chad78/SteamCleaner/releases/latest",
                ])
                .output()
                .ok()
                .filter(|o| o.status.success());
            let Some(release) =
                output.and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
            else {
                return "Release check unavailable. Check curl and your connection.".into();
            };
            let Some((version, latest)) = release["tag_name"]
                .as_str()
                .and_then(|tag| release_version(tag).map(|v| (v, tag)))
            else {
                return "Could not read the latest release version.".into();
            };
            let current = semver::Version::parse(games_rustodian::RELEASE).unwrap();
            if version.cmp_precedence(&current).is_gt() {
                format!("Games Rustodian {latest} available. See Settings for releases.")
            } else {
                format!(
                    "No newer release found. Installed {}.",
                    games_rustodian::RELEASE
                )
            }
        }));
    }
    pub(super) fn check_health(&mut self) {
        self.health = Some(thread::spawn(|| {
            #[cfg(windows)]
            let result=command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","Get-PhysicalDisk | Select-Object FriendlyName,HealthStatus,OperationalStatus | Format-Table -AutoSize | Out-String"]).output();
            #[cfg(not(windows))]
            let result = command("lsblk")
                .args(["-d", "-o", "NAME,MODEL,SIZE,STATE,RO"])
                .output();
            match result {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
                _ => "Drive status unavailable".into(),
            }
        }));
    }
    pub(super) fn timers(&mut self, ctx: &egui::Context) {
        if self.update.as_ref().is_some_and(JoinHandle::is_finished) {
            self.message = self.update.take().unwrap().join().unwrap_or_default()
        }
        if self.health.as_ref().is_some_and(JoinHandle::is_finished) {
            self.health_text = self.health.take().unwrap().join().unwrap_or_default()
        }
        if self.update.is_some() || self.health.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250))
        }
        if !self.review.is_empty() || self.game_view.confirming() {
            return;
        }
        if let Some(tab) = ctx.input(|i| {
            if i.modifiers.command {
                [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                ]
                .iter()
                .position(|k| i.key_pressed(*k))
            } else {
                None
            }
        }) {
            self.tab = [Tab::Files, Tab::Pc, Tab::Duplicates, Tab::Storage][tab];
            self.selected.fill(false);
            if tab >= 2 && self.games.is_none() {
                self.compare_games()
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::E)) {
            self.export_report()
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R)) {
            self.start(vec![]);
            return;
        }
        if self.settings.watch || self.settings.interval != 0 {
            ctx.request_repaint_after(Duration::from_secs(5))
        }
        if self.selected.contains(&true)
            || matches!(self.tab, Tab::Settings | Tab::Folders | Tab::Issues)
            || self.tab == Tab::Pc && self.pc_setup
        {
            return;
        }
        let mut due = self.settings.interval > 0
            && now().saturating_sub(self.last_scan) >= 60 * u64::from(self.settings.interval);
        if self.settings.watch && now().saturating_sub(self.last_watch) >= 5 {
            self.last_watch = now();
            #[cfg(windows)]
            // SAFETY: no pointers, only queries the current drive bitmask.
            let signature =
                unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() }.to_string();
            #[cfg(not(windows))]
            let signature = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
            due |= self
                .disk_signature
                .replace(signature.clone())
                .is_some_and(|old| old != signature);
        }
        if due {
            self.start(vec![])
        }
    }
}

fn release_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

#[test]
fn release_tags_accept_plain_and_v_prefixed_versions() {
    let current = release_version(games_rustodian::RELEASE).unwrap();
    assert_eq!(current.to_string(), env!("CARGO_PKG_VERSION"));
    assert_eq!(release_version("1.0.0"), release_version("v1.0.0"));
    assert!(release_version("1.10.0").unwrap() > release_version("v1.9.0").unwrap());
    assert!(release_version("invalid").is_none());
}
