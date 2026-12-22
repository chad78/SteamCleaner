use super::*;
use games_rustodian::Game;
use std::collections::BTreeMap;

#[derive(PartialEq, Default)]
pub(super) enum Activity {
    #[default]
    All,
    Old,
    Never,
    Unknown,
    Unlisted,
}
fn map(ui: &mut Ui, rect: egui::Rect, items: &[&Game], total: f32, filter: &mut String) {
    if items.is_empty() || rect.width() < 2. || rect.height() < 2. || total <= 0. {
        return;
    }
    if items.len() == 1 {
        let game = items[0];
        let color = match game.source {
            "Steam" => egui::Color32::from_rgb(32, 90, 138),
            "Epic Games" => egui::Color32::from_rgb(119, 76, 151),
            "itch.io" => egui::Color32::from_rgb(164, 63, 73),
            "GOG Galaxy" => egui::Color32::from_rgb(123, 64, 110),
            _ => egui::Color32::from_rgb(23, 105, 96),
        };
        let tile = rect.shrink(1.);
        let painter = ui.painter_at(tile);
        painter.rect_filled(tile, 4, color);
        if tile.width() > 45. && tile.height() > 20. {
            painter.text(
                tile.left_center() + egui::vec2(6., 0.),
                egui::Align2::LEFT_CENTER,
                format!(
                    "{}  ·  {}  ·  {}",
                    game.title,
                    game.source,
                    size(game.info.bytes.unwrap_or_default())
                ),
                egui::FontId::proportional(13.),
                egui::Color32::WHITE,
            );
        }
        if ui
            .interact(tile, ui.scope_id().with(&game.path), egui::Sense::click())
            .on_hover_text(format!(
                "{} · {}\n{}",
                game.title,
                size(game.info.bytes.unwrap_or_default()),
                game.path.display()
            ))
            .clicked()
        {
            *filter = game.title.clone();
        }
        return;
    }
    let mut sum = 0.;
    let mut split = 0;
    for item in &items[..items.len() - 1] {
        sum += item.info.bytes.unwrap_or_default() as f32;
        split += 1;
        if sum >= total * 0.5 {
            break;
        }
    }
    let (mut a, mut b) = (rect, rect);
    if rect.width() > rect.height() {
        a.max.x += rect.width() * (sum / total - 1.);
        b.min.x = a.max.x;
    } else {
        a.max.y += rect.height() * (sum / total - 1.);
        b.min.y = a.max.y;
    }
    map(ui, a, &items[..split], sum, filter);
    map(ui, b, &items[split..], total - sum, filter);
}
impl App {
    pub(super) fn storage(&mut self, ui: &mut Ui) {
        let mut health = false;
        let Some(report) = self.games.as_ref() else {
            return;
        };
        let mut games: Vec<_> = report.games().filter(|g| !g.info.offline).collect();
        games.sort_by_key(|g| std::cmp::Reverse(g.info.bytes));
        let mut by_source = BTreeMap::new();
        let mut by_volume = BTreeMap::new();
        let mut total = 0u64;
        for g in &games {
            let b = g.info.bytes.unwrap_or_default();
            total = total.saturating_add(b);
            *by_source.entry(g.source).or_insert(0u64) += b;
            *by_volume.entry(&g.info.volume).or_insert(0u64) += b;
        }
        ScrollArea::vertical().id_salt("storage").show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                appearance::metric(ui,games.len().to_string(),"connected");
                ui.separator();
                appearance::metric(ui,size(total),"measured");
                ui.separator();
                if ui.small_button("Drive status").clicked()&&self.health.is_none(){health=true}
                if ui.small_button("Move games").on_hover_text("Open Steam storage settings").clicked()
                    && let Err(e)=open::that_detached("steam://open/settings/storage"){self.message=e.to_string()}
            });
            if !self.disks.is_empty(){ui.heading("Drive space").on_hover_text("Connected folders only. Shared files may count twice.");}
            if !self.health_text.is_empty(){ui.monospace(&self.health_text);}
            for drive in &self.disks{
                let used=1.-drive.free as f32/drive.total as f32;
                let key=drive.root.display().to_string();
                ui.horizontal_wrapped(|ui|{
                    ui.strong(&drive.label);
                    ui.label(format!("{} free of {}",size(drive.free),size(drive.total)));
                    ui.weak(format!("{} in games",size(*by_volume.get(&key).unwrap_or(&0))));
                    if used>0.9{ui.colored_label(ui.visuals().warn_fg_color,"Low space");}
                });
                ui.add(egui::ProgressBar::new(used).desired_height(7.).fill(if used>0.9{ui.visuals().warn_fg_color}else{ui.visuals().hyperlink_color}));
            }
            if !report.warnings.is_empty(){ui.colored_label(ui.visuals().warn_fg_color,"Scan incomplete. See Duplicate games for details.");}
            if total>0{
                ui.heading("Games by launcher");
                ui.horizontal_wrapped(|ui|{
                    for (name,bytes) in by_source{if ui.small_button(format!("{name}  {}",size(bytes))).clicked(){self.storage_filter=name.into();}}
                });
                let tiles:Vec<_>=games.iter().copied().filter(|g|g.info.bytes.unwrap_or_default()>0).take(100).collect();
                let (rect,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),155.),egui::Sense::hover());
                map(ui,rect,&tiles,tiles.iter().map(|g|g.info.bytes.unwrap_or_default() as f32).sum(),&mut self.storage_filter);
                ui.weak("Select a tile to filter the list.").on_hover_text("The map shows up to 100 installations. The list includes all matching games.");
            }else{ui.label("Enable folder measurement in Settings and rescan for the size map.");}
            ui.collapsing("Size history for connected libraries",|ui|{
                for (t,b) in self.settings.totals.iter().rev(){ui.label(format!("{} days ago  ·  {}",library::days(*t),size(*b)));}
            });
            ui.horizontal_wrapped(|ui|{
                ui.add(egui::TextEdit::singleline(&mut self.storage_filter).hint_text("Title, path or launcher").desired_width(160.));
                if ui.small_button("Reset").clicked(){self.storage_filter.clear();self.activity=Activity::All}
                for (v,label) in [(Activity::Old,"180+ days"),(Activity::Never,"No play recorded"),(Activity::Unknown,"Playtime unknown"),(Activity::Unlisted,"Possible leftovers")]{
                    ui.selectable_value(&mut self.activity,v,label);
                }
            });
            if self.activity==Activity::Unlisted{ui.label("Steam folders without a matching manifest may contain manually installed games or mods.");}
            let query=self.storage_filter.to_lowercase();
            for game in games{
                if !format!("{} {} {}",game.title,game.source,game.path.display()).to_lowercase().contains(&query){continue}
                let played=game.info.last_played;
                if !match self.activity{
                    Activity::All=>true,Activity::Never=>played==Some(0),Activity::Unknown=>played.is_none(),
                    Activity::Old=>played.is_some_and(|t|t>0&&library::days(t)>=180),
                    Activity::Unlisted=>game.source=="Steam"&&game.evidence.is_none()
                }{continue}
                ui.horizontal_wrapped(|ui|{
                    ui.strong(game.info.bytes.map(size).unwrap_or_else(||"—".into()));
                    ui.label(&game.title);ui.weak(game.source);
                    if ui.small_button("Open containing folder").clicked()&&let Err(e)=reveal::containing_folder(&game.path){self.message=e.to_string()}
                    if ui.small_button("Open folder").clicked()&&let Err(e)=game_view::open_folder(&game.path){self.message=e.to_string()}
                });
                ui.weak(game.path.display().to_string());
            }
        });
        if health {
            self.check_health()
        }
    }
}
