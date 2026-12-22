use eframe::egui::{self, Color32, ThemePreference, Ui};
use std::{env, fs, io, path::PathBuf};

const MODES: [(ThemePreference, &str); 3] = [
    (ThemePreference::System, "System"),
    (ThemePreference::Light, "Light"),
    (ThemePreference::Dark, "Dark"),
];

pub fn settings_path() -> Option<PathBuf> {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
        && (dir.join("portable.txt").is_file() || env::args_os().any(|v| v == "--portable"))
    {
        return Some(theme_file(dir, "-data"));
    }
    #[cfg(windows)]
    let base = env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    base.filter(|p| p.is_absolute()).map(|p| theme_file(&p, ""))
}

pub fn load(path: Option<&std::path::Path>) -> ThemePreference {
    let saved = path.and_then(|p| fs::read_to_string(p).ok());
    MODES
        .into_iter()
        .find(|(_, name)| Some(*name) == saved.as_deref().map(str::trim))
        .map(|(mode, _)| mode)
        .unwrap_or_default()
}

fn label(mode: ThemePreference) -> &'static str {
    MODES.iter().find(|(key, _)| *key == mode).unwrap().1
}

pub fn menu(ui: &mut Ui, path: Option<&std::path::Path>) -> io::Result<()> {
    let current = ui.ctx().options(|o| o.theme_preference);
    let mut selected = current;
    egui::ComboBox::from_id_salt("appearance")
        .selected_text(format!("Theme · {}", label(current)))
        .width(142.)
        .show_ui(ui, |ui| {
            for (mode, name) in MODES {
                ui.selectable_value(&mut selected, mode, name);
            }
        });
    if selected != current {
        ui.ctx().set_theme(selected);
        ui.ctx().request_repaint();
        let path = path.ok_or_else(|| io::Error::other("Missing settings directory"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, label(selected))?;
    }
    Ok(())
}

pub fn configure(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let rgb = Color32::from_rgb;
        let v = &mut style.visuals;
        let button = if v.dark_mode {
            v.panel_fill = rgb(15, 23, 36);
            v.window_fill = rgb(25, 37, 54);
            v.hyperlink_color = rgb(100, 226, 196);
            v.override_text_color = Some(rgb(234, 241, 250));
            v.weak_text_color = Some(rgb(166, 187, 210));
            v.error_fg_color = rgb(255, 140, 137);
            v.warn_fg_color = rgb(255, 197, 116);
            v.selection.bg_fill = rgb(23, 109, 110);
            rgb(36, 51, 71)
        } else {
            v.panel_fill = rgb(240, 245, 249);
            v.window_fill = Color32::WHITE;
            v.hyperlink_color = rgb(0, 102, 92);
            v.override_text_color = Some(rgb(23, 37, 56));
            v.weak_text_color = Some(rgb(68, 89, 111));
            v.error_fg_color = rgb(164, 31, 41);
            v.warn_fg_color = rgb(142, 70, 0);
            v.selection.bg_fill = rgb(156, 230, 215);
            rgb(229, 237, 244)
        };
        v.widgets.inactive.bg_fill = button;
        v.widgets.inactive.weak_bg_fill = button;
        v.widgets.inactive.bg_stroke =
            egui::Stroke::new(1., button.lerp_to_gamma(v.weak_text_color(), 0.38));
        v.widgets.inactive.corner_radius = 6.into();
        v.widgets.hovered.corner_radius = 6.into();
        v.widgets.active.corner_radius = 6.into();
        v.widgets.hovered.weak_bg_fill = button.lerp_to_gamma(v.hyperlink_color, 0.16);
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1., v.hyperlink_color);
        v.extreme_bg_color = if v.dark_mode {
            rgb(11, 18, 30)
        } else {
            Color32::WHITE
        };
        style.spacing.button_padding = egui::vec2(11., 6.);
        style.spacing.item_spacing = egui::vec2(10., 8.);
        style.spacing.interact_size.y = 30.;
        style.spacing.icon_width = 18.;
        for font in style.text_styles.values_mut() {
            font.size += 1.;
        }
    });
}

// Keep existing preferences without making new installations use the old name.
fn theme_file(base: &std::path::Path, suffix: &str) -> PathBuf {
    let target = base.join(format!("GamesRustodian{suffix}"));
    let old = base.join(format!("SteamCleaner{suffix}"));
    if !target.exists() && old.is_dir() && std::fs::create_dir(&target).is_ok() {
        for file in ["theme", "settings.json"] {
            let source = old.join(file);
            if source.symlink_metadata().is_ok_and(|m| m.is_file()) {
                let _ = fs::copy(source, target.join(file));
            }
        }
    }
    target.join("theme")
}

#[test]
fn upgrade_preserves_preferences_without_overwriting_new_choices() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("SteamCleaner-data");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("theme"), "Dark").unwrap();
    fs::write(old.join("settings.json"), "{}").unwrap();
    let path = theme_file(tmp.path(), "-data");
    assert_eq!(load(Some(&path)), ThemePreference::Dark);
    assert!(path.with_file_name("settings.json").is_file());
    fs::write(&path, "Light").unwrap();
    assert_eq!(
        load(Some(&theme_file(tmp.path(), "-data"))),
        ThemePreference::Light
    );
    assert_eq!(fs::read_to_string(old.join("theme")).unwrap(), "Dark");
}

pub fn metric(ui: &mut Ui, value: String, caption: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.label(egui::RichText::new(value).size(20.).strong());
        ui.weak(caption);
    });
}

pub fn brand(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(31., 31.), egui::Sense::hover());
    let accent = ui.visuals().hyperlink_color;
    let paint = ui.painter();
    for (offset, alpha) in [(6., 0.52), (0., 0.76), (-6., 1.)] {
        let center = rect.center() + egui::vec2(0., offset);
        let vertices =
            [(0., -7.), (14., 0.), (0., 7.), (-14., 0.)].map(|(x, y)| center + egui::vec2(x, y));
        paint.add(egui::Shape::convex_polygon(
            vertices.to_vec(),
            accent.gamma_multiply(alpha),
            egui::Stroke::new(1.5, ui.visuals().panel_fill),
        ));
    }
}
