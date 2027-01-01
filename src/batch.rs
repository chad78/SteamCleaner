//! Reviewed duplicate-folder cleanup. No permanent-delete fallback.
use crate::{Control, DuplicateReport, Game, checked_metadata, path_key};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rule {
    #[default]
    NewestModified,
    NewestCreated,
    Largest,
    HighestSteamBuild,
    LowestPath,
}
impl Rule {
    pub const ALL: [Self; 5] = [
        Self::NewestModified,
        Self::NewestCreated,
        Self::Largest,
        Self::HighestSteamBuild,
        Self::LowestPath,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::NewestModified => "Newest folder modification",
            Self::NewestCreated => "Newest folder creation",
            Self::Largest => "Largest complete measured size",
            Self::HighestSteamBuild => "Highest Steam build",
            Self::LowestPath => "Lowest drive letter / path",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub primary: Rule,
    pub tie: Rule,
    pub keep_launcher: String,
    pub remove_launcher: String,
    pub prefer_steam_record: bool,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            primary: Rule::NewestModified,
            tie: Rule::LowestPath,
            keep_launcher: String::new(),
            remove_launcher: String::new(),
            prefer_steam_record: true,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    id: (u64, u64),
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl Stamp {
    fn scanned(game: &Game) -> Result<Self, String> {
        let stamp = Self::read(&game.path)?;
        if game.info.directory_id != Some(stamp.id)
            || game.info.scanned_modified != Some(stamp.modified)
        {
            return Err("Installation changed since scan. Rescan before cleanup.".into());
        }
        Ok(stamp)
    }
    fn read(path: &Path) -> Result<Self, String> {
        let meta = checked_metadata(path).map_err(|e| e.to_string())?;
        if !meta.is_dir()
            || !matches!(
                std::fs::read_dir(path).map_err(|e| e.to_string())?.next(),
                Some(Ok(_))
            )
        {
            return Err("Installation folder is unavailable".into());
        }
        Ok(Self {
            id: crate::discover::games::physical_id(path)
                .ok_or("Cannot identify this directory")?,
            modified: meta.modified().map_err(|e| e.to_string())?,
            created: meta.created().ok(),
        })
    }
}
#[derive(Clone)]
pub struct Removal {
    pub title: String,
    pub path: PathBuf,
    pub keep: PathBuf,
    pub bytes: Option<u64>,
    pub source: String,
    pub keep_source: String,
    pub reason: &'static str,
    removed: Stamp,
    retained: Stamp,
}
impl Removal {
    pub fn recycle(&self) -> Result<(), String> {
        self.checked_recycle(&crate::library::processes()?, crate::recycle::move_to_trash)
    }
    fn checked_recycle(
        &self,
        active: &[PathBuf],
        trash: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        // Validate both the removal and the promised retained copy immediately
        // before recycling; the preview must not outlive either directory stamp.
        if Stamp::read(&self.path)? != self.removed || Stamp::read(&self.keep)? != self.retained {
            return Err("An installation changed or disconnected. Generate a new preview.".into());
        }
        if active.iter().any(|p| {
            path_key(p).starts_with(path_key(&self.path))
                || path_key(p).starts_with(path_key(&self.keep))
        }) {
            return Err("Close the game and generate a new preview.".into());
        }
        trash(&self.path)
    }
}
pub struct Plan {
    pub removals: Vec<Removal>,
    pub skipped: Vec<String>,
}

fn score(rule: Rule, game: &Game, peers: &[&Game]) -> Option<i128> {
    match rule {
        Rule::NewestModified => game.info.folder_modified.map(i128::from),
        Rule::NewestCreated => game.info.folder_created.map(i128::from),
        Rule::Largest => {
            if game.info.partial {
                None
            } else {
                game.info.bytes.map(i128::from)
            }
        }
        Rule::HighestSteamBuild => {
            if game.source != "Steam"
                || game.id.is_none()
                || peers
                    .iter()
                    .any(|g| g.source != game.source || g.id != game.id)
            {
                return None;
            }
            game.info.version.as_deref()?.parse::<i128>().ok()
        }
        Rule::LowestPath => None,
    }
}
fn narrow(mut games: Vec<&Game>, rule: Rule) -> Vec<&Game> {
    if games.len() < 2 {
        return games;
    }
    if rule == Rule::LowestPath {
        games.sort_by_key(|g| path_key(&g.path));
        games.truncate(1);
        return games;
    }
    // A rule is usable only when every remaining candidate has a comparable
    // value. Otherwise keep the candidates for the configured tie breaker.
    let values: Option<Vec<_>> = games.iter().map(|g| score(rule, g, &games)).collect();
    if let Some(values) = values
        && let Some(best) = values.iter().max()
    {
        games = games
            .iter()
            .zip(&values)
            .filter(|(_, v)| *v == best)
            .map(|(g, _)| *g)
            .collect();
    }
    games
}
pub fn plan(
    report: &DuplicateReport,
    rules: &Rules,
    keep: &BTreeSet<String>,
    hidden: &BTreeSet<Vec<String>>,
) -> Plan {
    let mut result = Plan {
        removals: vec![],
        skipped: vec![],
    };
    for group in &report.groups {
        let key = |g: &Game| {
            if g.info.key.is_empty() {
                g.path.display().to_string()
            } else {
                g.info.key.clone()
            }
        };
        let mut keys: Vec<_> = group.installs.iter().map(key).collect();
        keys.sort();
        if hidden.contains(&keys) {
            continue;
        }
        let build = || -> Result<Vec<Removal>, String> {
            if group.reason == "Related editions" {
                return Err("Related editions require individual review".into());
            }
            let live: Vec<_> = group.installs.iter().filter(|g| !g.info.offline).collect();
            if live.len() < 2 {
                return Err("Fewer than two connected copies".into());
            }
            if live.iter().any(|g| g.info.running) {
                return Err("A game was running at scan time".into());
            }
            let explicit: Vec<_> = live
                .iter()
                .filter(|g| keep.contains(&key(g)))
                .copied()
                .collect();
            let mut candidates = if explicit.is_empty() {
                live.clone()
            } else {
                explicit
            };
            // A manual Keep always wins. Launcher rules never remove the sole remaining copy.
            if !rules.keep_launcher.is_empty()
                && candidates.iter().any(|g| g.source == rules.keep_launcher)
            {
                candidates.retain(|g| g.source == rules.keep_launcher);
            }
            if !rules.remove_launcher.is_empty()
                && candidates.iter().any(|g| g.source != rules.remove_launcher)
            {
                candidates.retain(|g| g.source != rules.remove_launcher);
            }
            if rules.prefer_steam_record && candidates.iter().any(|g| g.info.steam_target) {
                candidates.retain(|g| g.info.steam_target);
            }
            candidates = narrow(candidates, rules.primary);
            candidates = narrow(candidates, rules.tie);
            if candidates.len() != 1 {
                return Err(
                    "Rule values are unknown or tied. Choose a tie breaker or mark Keep.".into(),
                );
            }
            let retained = candidates[0];
            let keeper = Stamp::scanned(retained)?;
            // Build this group's plan locally. If any candidate is unsafe, an
            // error discards the whole group rather than a partial removal plan.
            let mut removals = vec![];
            for game in live {
                if game.path == retained.path || keep.contains(&key(game)) {
                    continue;
                }
                // Reject nested installations, shared physical folders and library roots.
                let path = path_key(&game.path);
                if report.roots.iter().any(|r| {
                    let root = path_key(r);
                    root.starts_with(&path) && (root != path || !game.info.registered_game)
                }) || report.games().any(|other| {
                    other.path != game.path && {
                        let other = path_key(&other.path);
                        other.starts_with(&path) || path.starts_with(&other)
                    }
                }) {
                    return Err(
                        "Overlapping game or library paths require individual review".into(),
                    );
                }
                let removed = Stamp::scanned(game)?;
                if removed.id == keeper.id {
                    return Err("Paths refer to the same directory".into());
                }
                removals.push(Removal {
                    title: game.title.clone(),
                    path: game.path.clone(),
                    keep: retained.path.clone(),
                    bytes: if game.info.partial {
                        None
                    } else {
                        game.info.bytes
                    },
                    source: game.source.into(),
                    keep_source: retained.source.into(),
                    reason: group.reason,
                    removed,
                    retained: keeper.clone(),
                });
            }
            Ok(removals)
        };
        match build() {
            Ok(items) => result.removals.extend(items),
            Err(e) => result.skipped.push(format!("{} — {e}", group.title)),
        }
    }
    result
}
pub type Outcomes = Vec<(PathBuf, Result<(), String>)>;

pub fn execute(items: Vec<Removal>, ctrl: &Control) -> Outcomes {
    let mut outcomes = vec![];
    for item in items {
        if !ctrl.visit(&item.path) {
            break;
        }
        let outcome = item.recycle();
        outcomes.push((item.path, outcome));
    }
    outcomes
}
pub fn remove_completed(report: &mut DuplicateReport, paths: &[PathBuf]) {
    let games = std::mem::take(&mut report.groups)
        .into_iter()
        .flat_map(|g| g.installs)
        .chain(std::mem::take(&mut report.unmatched))
        .filter(|g| !paths.contains(&g.path))
        .collect::<Vec<_>>();
    report.examined = games.iter().filter(|g| !g.info.offline).count();
    (report.groups, report.unmatched) = crate::discover::games::group(games);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, DuplicateReport) {
        let root = tempfile::tempdir().unwrap();
        let mut games = vec![];
        for (i, source) in ["Steam", "GOG Galaxy", "Epic Games"].iter().enumerate() {
            let path = root.path().join(format!("copy-{i}"));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("game.exe"), b"game").unwrap();
            let directory_id = crate::discover::games::physical_id(&path);
            let scanned_modified = std::fs::metadata(&path).unwrap().modified().ok();
            games.push(Game {
                source,
                title: "Example".into(),
                id: Some("100".into()),
                path,
                folder_title: false,
                evidence: None,
                info: crate::library::Info {
                    directory_id,
                    scanned_modified,
                    folder_created: Some(i as i64),
                    folder_modified: Some(i as i64),
                    bytes: Some((i + 1) as u64),
                    version: Some((i + 9).to_string()),
                    ..Default::default()
                },
            });
        }
        (
            root,
            DuplicateReport {
                groups: vec![crate::GameGroup {
                    title: "Example".into(),
                    reason: "Possible match by title",
                    installs: games,
                }],
                examined: 3,
                ..Default::default()
            },
        )
    }
    fn preview(report: &DuplicateReport, rules: &Rules) -> Plan {
        plan(report, rules, &BTreeSet::new(), &BTreeSet::new())
    }
    #[test]
    fn ranks_age_size_drive_and_preserves_at_least_one_copy() {
        let (_root, report) = fixture();
        for primary in [
            Rule::NewestModified,
            Rule::NewestCreated,
            Rule::Largest,
            Rule::LowestPath,
        ] {
            let rules = Rules {
                primary,
                ..Default::default()
            };
            let result = preview(&report, &rules);
            assert_eq!(result.removals.len(), 2);
            let expected =
                &report.groups[0].installs[if primary == Rule::LowestPath { 0 } else { 2 }].path;
            assert!(
                result
                    .removals
                    .iter()
                    .all(|r| &r.keep == expected && r.path != r.keep)
            );
        }
    }
    #[test]
    fn launcher_rules_and_manual_keeps_have_documented_priority() {
        let (_root, mut report) = fixture();
        let rules = Rules {
            keep_launcher: "GOG Galaxy".into(),
            remove_launcher: "GOG Galaxy".into(),
            ..Default::default()
        };
        let result = preview(&report, &rules);
        assert!(result.removals.iter().all(|r| r.source != "GOG Galaxy"));
        let rules = Rules {
            remove_launcher: "Epic Games".into(),
            ..Default::default()
        };
        let result = preview(&report, &rules);
        assert_eq!(result.removals.len(), 2);
        assert!(result.removals.iter().any(|r| r.source == "Epic Games"));
        let keep = BTreeSet::from([report.groups[0].installs[0].path.display().to_string()]);
        let result = plan(&report, &rules, &keep, &BTreeSet::new());
        assert_eq!(result.removals.len(), 2);
        assert!(result.removals.iter().all(|r| r.source != "Steam"));
        report.groups[0].installs[0].info.steam_target = true;
        assert!(
            preview(&report, &Rules::default())
                .removals
                .iter()
                .all(|r| r.source != "Steam")
        );
        let result = preview(
            &report,
            &Rules {
                prefer_steam_record: false,
                ..Default::default()
            },
        );
        assert!(result.removals.iter().any(|r| r.source == "Steam"));
    }
    #[test]
    fn unknown_or_tied_values_require_a_resolving_tie_breaker() {
        let (_root, mut report) = fixture();
        for g in &mut report.groups[0].installs {
            g.info.bytes = None;
            g.info.folder_modified = None;
        }
        let result = preview(
            &report,
            &Rules {
                primary: Rule::Largest,
                tie: Rule::NewestModified,
                ..Default::default()
            },
        );
        assert!(result.removals.is_empty() && !result.skipped.is_empty());
        assert_eq!(
            preview(
                &report,
                &Rules {
                    primary: Rule::Largest,
                    tie: Rule::LowestPath,
                    ..Default::default()
                }
            )
            .removals
            .len(),
            2
        );
        // LowestPath compares the complete normalized path, so it works beyond drive letters.
    }
    #[test]
    fn steam_build_order_is_numeric_and_scoped_to_one_app() {
        let (_root, mut report) = fixture();
        for g in &mut report.groups[0].installs {
            g.source = "Steam";
        }
        let result = preview(
            &report,
            &Rules {
                primary: Rule::HighestSteamBuild,
                ..Default::default()
            },
        );
        assert!(
            result
                .removals
                .iter()
                .all(|r| r.keep == report.groups[0].installs[2].path)
        );
        report.groups[0].installs[2].id = Some("200".into());
        let result = preview(
            &report,
            &Rules {
                primary: Rule::HighestSteamBuild,
                tie: Rule::HighestSteamBuild,
                ..Default::default()
            },
        );
        assert!(result.removals.is_empty());
    }
    #[test]
    fn excludes_editions_offline_running_hidden_and_overlapping_paths() {
        let (_root, mut report) = fixture();
        report.groups[0].reason = "Related editions";
        assert!(preview(&report, &Rules::default()).removals.is_empty());
        report.groups[0].reason = "Possible match by title";
        report.groups[0].installs[0].info.running = true;
        assert!(preview(&report, &Rules::default()).removals.is_empty());
        report.groups[0].installs[0].info.running = false;
        let mut keys: Vec<_> = report
            .games()
            .map(|g| g.path.display().to_string())
            .collect();
        keys.sort();
        assert!(
            plan(
                &report,
                &Rules::default(),
                &BTreeSet::new(),
                &BTreeSet::from([keys])
            )
            .removals
            .is_empty()
        );
        report.groups[0].installs[0].info.offline = true;
        report.groups[0].installs[1].info.offline = true;
        assert!(preview(&report, &Rules::default()).removals.is_empty());
        report.groups[0].installs[0].info.offline = false;
        report.groups[0].installs[1].info.offline = false;
        report.roots.push(report.groups[0].installs[0].path.clone());
        assert!(preview(&report, &Rules::default()).removals.is_empty());
    }
    #[test]
    fn revalidates_both_paths_and_processes_before_touching_trash() {
        let (_root, report) = fixture();
        let result = preview(&report, &Rules::default());
        let item = &result.removals[0];
        let called = std::cell::Cell::new(false);
        assert!(
            item.checked_recycle(&[item.keep.join("game.exe")], |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
        );
        assert!(!called.get());
        let error = item
            .checked_recycle(&[], |_| Err("Trash unavailable".into()))
            .unwrap_err();
        assert_eq!(error, "Trash unavailable");
        assert!(item.path.exists() && item.keep.exists());
        std::fs::remove_file(item.keep.join("game.exe")).unwrap();
        std::fs::remove_dir(&item.keep).unwrap();
        assert!(
            item.checked_recycle(&[], |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
        );
        assert!(!called.get() && item.path.exists());
    }
    #[test]
    fn replacement_before_preview_blocks_the_group() {
        for index in [0, 2] {
            let (_root, report) = fixture();
            let path = &report.groups[0].installs[index].path;
            std::fs::rename(path, path.with_extension("old")).unwrap();
            std::fs::create_dir(path).unwrap();
            std::fs::write(path.join("other.exe"), b"other").unwrap();
            let result = preview(&report, &Rules::default());
            assert!(result.removals.is_empty());
            assert!(result.skipped[0].contains("changed since scan"));
        }
    }
    #[test]
    fn changed_or_replaced_directory_cannot_reach_trash() {
        let (_root, report) = fixture();
        let result = preview(&report, &Rules::default());
        let item = &result.removals[0];
        let moved = item.path.with_extension("saved");
        std::fs::rename(&item.path, &moved).unwrap();
        std::fs::create_dir(&item.path).unwrap();
        assert!(
            item.checked_recycle(&[], |_| panic!("must not recycle"))
                .is_err()
        );
    }
    #[test]
    fn completion_updates_inventory_without_removing_retained_copies() {
        let (_root, mut report) = fixture();
        let result = preview(&report, &Rules::default());
        let paths: Vec<_> = result.removals.iter().map(|r| r.path.clone()).collect();
        remove_completed(&mut report, &paths);
        assert_eq!(report.examined, 1);
        assert!(report.groups.is_empty());
        assert_eq!(report.unmatched.len(), 1);
        assert!(!paths.contains(&report.unmatched[0].path));
        let ctrl = Control::default();
        ctrl.cancel();
        assert!(execute(result.removals, &ctrl).is_empty());
    }
}
