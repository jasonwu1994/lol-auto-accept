//! Writes the current champion's builds as League "Recommended" item sets so they show up in
//! the in-game shop. The files live in `<League>/Config/Global/Recommended/` and are named with
//! [`FILE_PREFIX`], so only our own files are ever overwritten or removed.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::augment::{
    data::{GuideBuildDto, HeroGuidePayload, LocalizedItem},
    dictionary::to_zh_tw_display,
};

/// Four `!` so our files sort ahead of other apps' (Blitz writes `!!!blitz-*.json`) when the
/// game breaks a sortrank tie by file name.
pub const FILE_PREFIX: &str = "!!!!lolaa-";
/// The prefix earlier versions wrote; such files are always removed.
const LEGACY_FILE_PREFIX: &str = "lolaa-";
/// Howling Abyss; the haidou data only covers this map's modes.
pub const ITEM_SET_MAP_ID: u64 = 12;
/// The largest 32-bit value, above the 1_000_000_000 other apps use for their top set.
const SORTRANK_TOP: i64 = i32::MAX as i64;
const FINAL_BUILD_ITEMS: usize = 6;

pub fn recommended_dir(install_dir: &Path) -> PathBuf {
    install_dir
        .join("Config")
        .join("Global")
        .join("Recommended")
}

/// One item set for the champion, titled with its zh_TW name. Each build becomes a block
/// ("穿甲流 49.4% · 7640場": default build first, then by win rate) holding its final items, followed by
/// one block per special play ("特殊-大法師WE蒼蠅流").
pub fn build_item_sets(guide: &HeroGuidePayload) -> Vec<Value> {
    let mut builds: Vec<&GuideBuildDto> = guide.builds.iter().collect();
    builds.sort_by(|a, b| {
        let a_default = a.key == guide.default_build_key;
        let b_default = b.key == guide.default_build_key;
        b_default
            .cmp(&a_default)
            .then_with(|| b.win_rate.total_cmp(&a.win_rate))
    });

    let mut blocks: Vec<Value> = Vec::new();
    for build in builds {
        let name = to_zh_tw_display(build.name.trim());
        let mut label = name;
        if build.win_rate > 0.0 {
            label.push_str(&format!(" {:.1}%", build.win_rate * 100.0));
        }
        if build.sample_count > 0 {
            label.push_str(&format!(" · {}場", build.sample_count));
        }
        // A build the upstream sent without its final items still gets its core items.
        let items = if build.recommended_items.iter().any(|item| item.id > 0) {
            &build.recommended_items
        } else {
            &build.core_items
        };
        blocks.extend(block(label, items));
    }
    for play in &guide.special_plays {
        let label = format!("特殊-{}", to_zh_tw_display(play.name.trim()));
        blocks.extend(block(label, &play.recommended_items));
    }
    if blocks.is_empty() {
        return Vec::new();
    }

    let champion = guide.hero.zh_tw_name.trim();
    vec![json!({
        "title": if champion.is_empty() { guide.hero.riot_id.as_str() } else { champion },
        "championKey": guide.hero.riot_id,
        "map": "any",
        "mode": "any",
        "type": "custom",
        "priority": true,
        "sortrank": SORTRANK_TOP,
        "blocks": blocks,
    })]
}

/// The final build, i.e. the first six distinct items.
fn block(label: String, items: &[LocalizedItem]) -> Option<Value> {
    let mut seen = HashSet::new();
    let items: Vec<Value> = items
        .iter()
        .filter(|item| item.id > 0 && seen.insert(item.id))
        .take(FINAL_BUILD_ITEMS)
        .map(|item| json!({"id": item.id.to_string(), "count": 1}))
        .collect();
    (!items.is_empty()).then(|| {
        json!({
            "type": label,
            "recMath": false,
            "minSummonerLevel": -1,
            "maxSummonerLevel": -1,
            "showIfSummonerSpell": "",
            "hideIfSummonerSpell": "",
            "items": items,
        })
    })
}

/// Writes `!!!!lolaa-0.json`, `!!!!lolaa-1.json`, ... (replacing our previous files) and removes
/// any of our files beyond them, such as those from older versions that wrote one file per build
/// or used the `lolaa-` prefix.
/// Other apps' files are never touched.
pub fn write_item_sets(dir: &Path, sets: &[Value]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for (index, set) in sets.iter().enumerate() {
        let bytes = serde_json::to_vec(set).map_err(io::Error::other)?;
        let path = dir.join(format!("{FILE_PREFIX}{index}.json"));
        let tmp = dir.join(format!("{FILE_PREFIX}{index}.json.tmp"));
        fs::write(&tmp, &bytes)?;
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
    }
    remove_own_files(dir, sets.len())
}

/// Removes all of our item set files.
pub fn clear_item_sets(dir: &Path) -> io::Result<()> {
    remove_own_files(dir, 0)
}

fn remove_own_files(dir: &Path, keep: usize) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let stale = if let Some(rest) = name.strip_prefix(FILE_PREFIX) {
            is_stale(rest, keep)
        } else if let Some(rest) = name.strip_prefix(LEGACY_FILE_PREFIX) {
            is_stale(rest, 0)
        } else {
            continue;
        };
        if stale && entry.file_type().is_ok_and(|t| t.is_file()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// `rest` is a file name after our prefix: `<index>.json` beyond `keep`, or a leftover temp file.
fn is_stale(rest: &str, keep: usize) -> bool {
    match rest
        .strip_suffix(".json")
        .and_then(|n| n.parse::<usize>().ok())
    {
        Some(index) => index >= keep,
        None => rest.ends_with(".json.tmp"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide() -> HeroGuidePayload {
        let item = |id: u32| json!({"id": id, "zhTwName": "", "cnName": null, "iconUrl": ""});
        let build = |key: &str, name: &str, win: f64, items: Vec<Value>| {
            json!({
                "key": key, "name": name, "winRate": win, "pickRate": 0.1,
                "sampleCount": if key == "ap" { 7640 } else { 10 },
                "skillOrder": "E>Q>W", "starterItems": [item(3802)], "coreItems": items,
                "recommendedItems": [item(2503), item(2503), item(3089)], "augments": []
            })
        };
        serde_json::from_value(json!({
            "dataVersion": "16.24", "dataDate": "2026-12-11",
            "hero": {"id": 96, "slug": "kogmaw", "riotId": "KogMaw", "cnName": "克格莫",
                     "zhTwName": "寇格魔", "tier": "T1", "rank": 1, "winRate": 0.5,
                     "pickRate": 0.1, "iconUrl": ""},
            "heroTitle": "", "summonerSpells": [], "skills": {}, "skillOrder": "E>Q>W",
            "heroTips": [], "defaultBuildKey": "ap", "selectedBuildKey": "ap",
            "builds": [
                build("on_hit", "攻速特效流", 0.452, vec![item(3153)]),
                build("crit", "暴击流", 0.51, vec![item(3031)]),
                build("ap", "法术流", 0.479, vec![item(6653)]),
            ],
            "overallAugments": [], "specialPlaySubtitle": "",
            "specialPlays": [{
                "id": "method-01", "name": "虚幻武器AP大嘴", "summary": "", "skillOrder": "W>Q>E",
                "skillLevelCaps": {}, "requiredAugments": [
                    {"id": 1029, "zhTwName": "虛幻武器", "cnName": "虚幻武器", "rarity": "gold", "iconUrl": ""}
                ],
                "priorityAugments": [], "recommendedItems": [item(2503), item(4645)]
            }],
            "combinations": []
        }))
        .unwrap()
    }

    #[test]
    fn one_set_per_champion_with_a_block_per_build_and_special_play() {
        let sets = build_item_sets(&guide());
        assert_eq!(sets.len(), 1);
        let set = &sets[0];
        assert_eq!(set["title"], "寇格魔");
        assert_eq!(set["championKey"], "KogMaw");
        assert_eq!(set["priority"], true);
        assert_eq!(set["sortrank"], 2_147_483_647);
        let labels: Vec<&str> = set["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            labels,
            [
                "法術流 47.9% · 7640場",
                "暴擊流 51.0% · 10場",
                "攻速特效流 45.2% · 10場",
                "特殊-虛幻武器AP大嘴"
            ]
        );
        // Only the final build: duplicates written once, as string ids; no starter/core items.
        let items = set["blocks"][0]["items"].as_array().unwrap();
        let ids: Vec<&str> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["2503", "3089"]);
    }

    #[test]
    fn final_build_is_capped_at_six_items() {
        let mut g = guide();
        let item = g.builds[0].recommended_items[0].clone();
        g.builds[0].recommended_items = (1..=8)
            .map(|id| LocalizedItem { id, ..item.clone() })
            .collect();
        let set = &build_item_sets(&g)[0];
        // builds[0] is on_hit, the third block after the default and the higher win rate.
        assert_eq!(set["blocks"][2]["items"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn skips_empty_blocks_and_writes_nothing_without_items() {
        let mut g = guide();
        g.special_plays[0].recommended_items.clear();
        assert_eq!(
            build_item_sets(&g)[0]["blocks"].as_array().unwrap().len(),
            3
        );
        for build in &mut g.builds {
            build.recommended_items.clear();
            build.core_items.clear();
        }
        assert!(build_item_sets(&g).is_empty());
    }

    #[test]
    fn falls_back_to_core_items_and_skips_unknown_ids() {
        let mut g = guide();
        g.special_plays.clear();
        // The default build lost its final items upstream; another lists only unknown ids.
        g.builds[2].recommended_items.clear();
        for item in &mut g.builds[1].recommended_items {
            item.id = 0;
        }
        g.builds[1].core_items.clear();
        let set = &build_item_sets(&g)[0];
        let blocks = set["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["items"][0]["id"], "6653");
        assert_eq!(blocks[1]["type"], "攻速特效流 45.2% · 10場");
    }

    #[test]
    fn rewrites_own_files_and_removes_only_own_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let rec = dir.path();
        fs::write(rec.join("!!!blitz-0.json"), "{}").unwrap();
        // Left by the previous one-file-per-build version.
        fs::write(rec.join("!!!!lolaa-1.json"), "{}").unwrap();
        fs::write(rec.join("!!!!lolaa-3.json"), "{}").unwrap();
        fs::write(rec.join("!!!!lolaa-1.json.tmp"), "{}").unwrap();
        fs::write(rec.join("!!!!lolaa-notes.txt"), "keep").unwrap();
        // Left by versions that used the old prefix, including its first file.
        fs::write(rec.join("lolaa-0.json"), "{}").unwrap();
        fs::write(rec.join("lolaa-2.json"), "{}").unwrap();
        fs::write(rec.join("lolaa-0.json.tmp"), "{}").unwrap();
        fs::write(rec.join("lolaa-notes.txt"), "keep").unwrap();

        let sets = build_item_sets(&guide());
        write_item_sets(rec, &sets).unwrap();
        let mut names: Vec<String> = fs::read_dir(rec)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "!!!!lolaa-0.json",
                "!!!!lolaa-notes.txt",
                "!!!blitz-0.json",
                "lolaa-notes.txt"
            ]
        );
        let first: Value =
            serde_json::from_slice(&fs::read(rec.join("!!!!lolaa-0.json")).unwrap()).unwrap();
        assert_eq!(first["title"], "寇格魔");

        clear_item_sets(rec).unwrap();
        assert!(!rec.join("!!!!lolaa-0.json").exists());
        assert!(rec.join("!!!blitz-0.json").exists());
        assert!(rec.join("!!!!lolaa-notes.txt").exists());
        assert!(rec.join("lolaa-notes.txt").exists());
        clear_item_sets(&rec.join("missing")).unwrap();
    }
}
