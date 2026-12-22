//! The last cleanup is independent of the latest scan. Rescans must not erase failure details.
use eframe::egui::{self, Color32, Frame, RichText, ScrollArea, Ui};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Default)]
pub(super) struct Outcome {
    pub moved: Vec<PathBuf>,
    pub failed: BTreeMap<String, Vec<PathBuf>>,
    pub unattempted: usize,
    pub interrupted: bool,
}

fn advice(reason: &str) -> &'static str {
    if reason.contains("0x80070057") {
        "Windows rejected the recycle request. Check the path in File Explorer before retrying."
    } else if reason.contains("0x80070020")
        || reason.contains("0x80070021")
        || reason.contains("running")
    {
        "Close the app using these items, then rescan before trying again."
    } else if reason.contains("0x80070005") || reason.contains("Permission denied") {
        "Check whether your account has permission to move these items."
    } else {
        "Check the affected paths and connected drives, then rescan before trying again."
    }
}

impl Outcome {
    pub fn failures(&self) -> usize {
        self.failed.values().map(Vec::len).sum()
    }

    pub fn needs_attention(&self) -> bool {
        self.interrupted || !self.failed.is_empty() || self.unattempted > 0
    }

    fn title(&self) -> &'static str {
        if self.interrupted {
            "Cleanup interrupted"
        } else if self.unattempted > 0 {
            "Cleanup stopped"
        } else if self.failed.is_empty() {
            "Cleanup complete"
        } else if self.moved.is_empty() {
            "Cleanup failed"
        } else {
            "Cleanup partially completed"
        }
    }

    fn color(&self, ui: &Ui) -> Color32 {
        if self.interrupted || (!self.failed.is_empty() && self.moved.is_empty()) {
            ui.visuals().error_fg_color
        } else if self.needs_attention() {
            ui.visuals().warn_fg_color
        } else {
            ui.visuals().hyperlink_color
        }
    }

    pub fn summary(&self) -> String {
        if self.interrupted {
            return "Results unknown. Check the trash and rescan before continuing.".into();
        }
        let mut line = format!("{} moved to trash", self.moved.len());
        if !self.failed.is_empty() {
            line.push_str(&format!("   ·   {} failed", self.failures()));
        }
        if self.unattempted > 0 {
            line.push_str(&format!("   ·   {} not attempted", self.unattempted));
        }
        line
    }

    pub fn banner(&self, ui: &mut Ui, controls: impl FnOnce(&mut Ui)) {
        let accent = self.color(ui);
        Frame::NONE
            .fill(ui.visuals().panel_fill.lerp_to_gamma(accent, 0.105))
            .stroke(egui::Stroke::new(1., accent.gamma_multiply(0.55)))
            .inner_margin(10)
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(24., 24.), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 11., accent);
                    let ink = ui.visuals().panel_fill;
                    if self.needs_attention() {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "!",
                            egui::FontId::proportional(17.),
                            ink,
                        );
                    } else {
                        let tick = [(-5., 0.), (-1., 4.), (6., -4.)]
                            .map(|(x, y)| rect.center() + egui::vec2(x, y));
                        ui.painter()
                            .add(egui::Shape::line(tick.to_vec(), egui::Stroke::new(2., ink)));
                    }
                    ui.label(RichText::new(self.title()).size(19.).strong().color(accent));
                    ui.label(RichText::new(self.summary()).size(15.).strong());
                    controls(ui);
                });
            });
    }

    pub fn notice(result: &mut Option<Self>, ui: &mut Ui, open: &mut bool) {
        let Some(outcome) = result else { return };
        let mut dismiss = false;
        outcome.banner(ui, |ui| {
            if ui
                .button("View details")
                .on_hover_text("Review the last cleanup, even after a rescan")
                .clicked()
            {
                *open = true;
            }
            dismiss = ui
                .button("Dismiss")
                .on_hover_text("Clear this cleanup summary")
                .clicked();
        });
        if dismiss {
            *result = None;
        }
    }

    pub fn details(&self, ui: &mut Ui) {
        let mut reasons = self.failed.iter().collect::<Vec<_>>();
        reasons.sort_by_key(|(_, paths)| std::cmp::Reverse(paths.len()));
        for (reason, paths) in reasons {
            ui.push_id(reason, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{} affected", paths.len()))
                            .strong()
                            .color(self.color(ui)),
                    );
                    ui.label(RichText::new(reason).size(15.).strong());
                });
                ui.label(advice(reason));
                if let Some(first) = paths.first() {
                    ui.weak(first.display().to_string());
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button("Copy error")
                        .on_hover_text("Copy the message and count without file paths")
                        .clicked()
                    {
                        ui.ctx()
                            .copy_text(format!("{} affected — {reason}", paths.len()));
                    }
                    if ui
                        .small_button("Copy paths")
                        .on_hover_text("Copy all affected paths, including local folder names")
                        .clicked()
                    {
                        ui.ctx().copy_text(
                            paths
                                .iter()
                                .map(|p| p.display().to_string())
                                .collect::<Vec<_>>()
                                .join("\n"),
                        );
                    }
                });
                if paths.len() > 1 {
                    path_list(ui, "Affected paths", paths);
                }
                ui.separator();
            });
        }
        if !self.moved.is_empty() {
            ui.label("Restore items from the trash before emptying it. Space is freed when the trash is emptied.");
            path_list(ui, "Moved to trash", &self.moved);
        }
    }
}

fn path_list(ui: &mut Ui, title: &str, paths: &[PathBuf]) {
    ui.collapsing(format!("{title}  ({})", paths.len()), |ui| {
        ScrollArea::vertical().max_height(170.).show_rows(
            ui,
            ui.text_style_height(&egui::TextStyle::Body),
            paths.len(),
            |ui, rows| {
                for path in &paths[rows] {
                    let text = path.display().to_string();
                    ui.add(egui::Label::new(&text).truncate())
                        .on_hover_text(&text);
                }
            },
        );
    });
}
