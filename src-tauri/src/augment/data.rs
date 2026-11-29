use crate::{
    augment::{
        dictionary::{
            AugmentDictionary, MatchedAugment, UPSTREAM_INCOMPATIBLE_CODE, cdragon_asset_url,
            upstream_incompatible_error,
        },
        geometry::NormalizedBox,
    },
    error::{AppError, AppResult},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const HAIDOU_BASE: &str = "https://haidou.zhishitft.cn";
const CDRAGON_CHAMP_BASE: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/zh_tw/v1/champions";
const WEAPON_OF_DESTINY_ID: u32 = 3081;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroIndexSummary {
    pub id: u32,
    pub slug: String,
    pub riot_id: String,
    pub cn_name: String,
    pub zh_tw_name: String,
    pub tier: String,
    pub rank: u32,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedItem {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: Option<String>,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedBuild {
    pub key: String,
    pub name: String,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub sample_count: u64,
    pub skill_order: String,
    pub core_items: Vec<LocalizedItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildAugmentScore {
    pub build_key: String,
    pub build_name: String,
    pub rank: u32,
    pub win_rate: f64,
    pub flow_delta: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynergyMatch {
    pub partner_id: u32,
    pub partner_zh_tw_name: String,
    pub partner_cn_name: String,
    pub win_rate: f64,
    pub sample_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecialPlayTag {
    pub title: String,
    pub role: String, // "required" | "priority"
    pub summary: String,
    pub partner_augments: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponOfDestinyTip {
    pub item_id: u32,
    pub item_zh_tw_name: String,
    pub item_icon_url: String,
    pub win_rate: f64,
    pub sample_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardRecommendation {
    pub slot_index: usize,
    pub raw_ocr_text: String,
    pub ocr_confidence: f32,
    pub matched: Option<MatchedAugment>,
    pub rarity: String,
    pub tier: String,
    pub rank: Option<u32>,
    pub win_rate: Option<f64>,
    pub pick_rate: Option<f64>,
    pub sample_count: Option<u64>,
    pub icon_url: String,
    pub is_best_pick: bool,
    pub is_removed_from_pool: bool,
    pub build_scores: Vec<BuildAugmentScore>,
    pub special_plays: Vec<SpecialPlayTag>,
    pub synergies: Vec<SynergyMatch>,
    pub hero_tips: Vec<String>,
    pub weapon_of_destiny: Option<WeaponOfDestinyTip>,
    pub box_norm: Option<CardBoxDto>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardBoxDto {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl From<NormalizedBox> for CardBoxDto {
    fn from(b: NormalizedBox) -> Self {
        Self {
            left: b.left,
            top: b.top,
            width: b.width,
            height: b.height,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingInfo {
    pub capture_ms: f64,
    pub ocr_ms: f64,
    pub match_ms: f64,
    pub total_ms: f64,
    pub model_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedSummonerSpell {
    pub id: u32,
    pub zh_tw_name: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideAugmentRow {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: String,
    pub rarity: String,
    pub rank: u32,
    pub tier: String,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub sample_count: u64,
    pub icon_url: String,
    pub weapon_of_destiny: Option<WeaponOfDestinyTip>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideBuildDto {
    pub key: String,
    pub name: String,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub sample_count: u64,
    pub skill_order: String,
    pub starter_items: Vec<LocalizedItem>,
    pub core_items: Vec<LocalizedItem>,
    pub recommended_items: Vec<LocalizedItem>,
    pub augments: Vec<GuideAugmentRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideAugmentBadge {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: String,
    pub rarity: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroSkillDto {
    pub slot: String,
    pub zh_tw_name: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroTipElementDto {
    pub kind: String,
    pub badge: String,
    pub name: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroTipDto {
    pub text: String,
    pub elements: Vec<HeroTipElementDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchmageLoopInfo {
    pub first_slot: String,
    pub first_name: String,
    pub first_icon_url: String,
    pub second_slot: String,
    pub second_name: String,
    pub second_icon_url: String,
    pub haste_needed: u32,
    pub haste_with_pure_mage: u32,
    pub level_note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedSpecialPlay {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub skill_order: String,
    pub skill_level_caps: HashMap<String, u32>,
    pub archmage_loop: Option<ArchmageLoopInfo>,
    pub required_augments: Vec<GuideAugmentBadge>,
    pub priority_augments: Vec<GuideAugmentBadge>,
    pub recommended_items: Vec<LocalizedItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideCombinationRow {
    pub rank: u32,
    pub first_id: u32,
    pub first_zh_tw_name: String,
    pub first_icon_url: String,
    pub first_rarity: String,
    pub second_id: u32,
    pub second_zh_tw_name: String,
    pub second_icon_url: String,
    pub second_rarity: String,
    pub win_rate: f64,
    pub sample_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroGuidePayload {
    pub data_version: String,
    pub data_date: String,
    pub hero: HeroIndexSummary,
    pub hero_title: String,
    pub summoner_spells: Vec<LocalizedSummonerSpell>,
    pub skills: HashMap<String, HeroSkillDto>,
    pub skill_order: String,
    pub hero_tips: Vec<HeroTipDto>,
    pub default_build_key: String,
    pub selected_build_key: String,
    pub builds: Vec<GuideBuildDto>,
    pub overall_augments: Vec<GuideAugmentRow>,
    pub special_play_subtitle: String,
    pub special_plays: Vec<LocalizedSpecialPlay>,
    pub combinations: Vec<GuideCombinationRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AugmentRecommendationSnapshot {
    pub active: bool,
    pub data_version: String,
    pub data_date: String,
    pub hero: Option<HeroIndexSummary>,
    pub default_build_key: String,
    pub selected_build_key: String,
    pub builds: Vec<LocalizedBuild>,
    pub cards: Vec<CardRecommendation>,
    pub timing: TimingInfo,
    pub source_note: String,
    pub preview_image_url: Option<String>,
    pub preview_width: Option<u32>,
    pub preview_height: Option<u32>,
}

pub struct HaidouDataStore {
    cache_dir: PathBuf,
    client: reqwest::Client,
    index_json: Option<Value>,
    special_index: Option<Value>,
    hero_tips: Option<Value>,
    weapon_ranking: Option<Value>,
    pool_notices: Option<Value>,
    archmage_skills: Option<Value>,
    hero_cache: HashMap<String, Value>,
    special_hero_cache: HashMap<String, Option<Value>>,
    cd_champ_skills_cache: HashMap<u32, HashMap<String, HeroSkillDto>>,
}

impl HaidouDataStore {
    pub fn new(cache_dir: PathBuf, client: reqwest::Client) -> Self {
        Self {
            cache_dir,
            client,
            index_json: None,
            special_index: None,
            hero_tips: None,
            weapon_ranking: None,
            pool_notices: None,
            archmage_skills: None,
            hero_cache: HashMap::new(),
            special_hero_cache: HashMap::new(),
            cd_champ_skills_cache: HashMap::new(),
        }
    }

    pub async fn ensure_global_data(&mut self) -> AppResult<()> {
        if std::env::var("LOL_AUGMENT_SIMULATE_INCOMPATIBLE").as_deref() == Ok("1") {
            return Err(upstream_incompatible_error(
                "simulated incompatible upstream API",
            ));
        }
        if self.index_json.is_some() {
            return Ok(());
        }
        let idx = self
            .load_or_fetch_json(
                "index.json",
                &format!("{HAIDOU_BASE}/data/index.json"),
                1800,
            )
            .await?;
        if let Err(err) = validate_haidou_index(&idx) {
            let _ = fs::remove_file(self.cache_dir.join("index.json"));
            return Err(err);
        }
        let version_key = format!(
            "{}_{}",
            idx.pointer("/site/version")
                .and_then(Value::as_str)
                .unwrap_or("0"),
            idx.pointer("/site/dataDate")
                .and_then(Value::as_str)
                .unwrap_or("0")
        );
        self.index_json = Some(idx);

        // Fetch lightweight supplementary files in parallel (best-effort so one failing optional file never breaks recommendations).
        let sp_file = format!("special-index-{version_key}.json");
        let sp_url = format!("{HAIDOU_BASE}/data/special-plays/index.json");
        let tips_file = format!("hero-tips-{version_key}.json");
        let tips_url = format!("{HAIDOU_BASE}/data/hero-tips.json");
        let wod_file = format!("wod-{version_key}.json");
        let wod_url = format!("{HAIDOU_BASE}/data/weapon-of-destiny-ranking.json");
        let notices_file = format!("notices-{version_key}.json");
        let notices_url = format!("{HAIDOU_BASE}/data/augment-adjustments/hero-pool-notices.json");
        let am_file = format!("archmage-{version_key}.json");
        let am_url = format!("{HAIDOU_BASE}/data/archmage-skills-v1.json");
        let (sp, tips, wod, notices, am) = tokio::join!(
            self.load_or_fetch_json(&sp_file, &sp_url, 86400),
            self.load_or_fetch_json(&tips_file, &tips_url, 86400),
            self.load_or_fetch_json(&wod_file, &wod_url, 86400),
            self.load_or_fetch_json(&notices_file, &notices_url, 86400),
            self.load_or_fetch_json(&am_file, &am_url, 86400),
        );
        self.special_index = sp.ok();
        self.hero_tips = tips.ok();
        self.weapon_ranking = wod.ok();
        self.pool_notices = notices.ok();
        self.archmage_skills = am.ok();
        Ok(())
    }

    pub fn version_info(&self) -> (String, String) {
        let ver = self
            .index_json
            .as_ref()
            .and_then(|v| v.pointer("/site/version"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let date = self
            .index_json
            .as_ref()
            .and_then(|v| v.pointer("/site/dataDate"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        (ver, date)
    }

    pub fn list_heroes(&self, dict: &AugmentDictionary) -> Vec<HeroIndexSummary> {
        let Some(guides) = self
            .index_json
            .as_ref()
            .and_then(|v| v.get("guides"))
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };
        let mut list: Vec<HeroIndexSummary> = guides
            .iter()
            .filter_map(|g| parse_hero_summary(g, dict))
            .collect();
        list.sort_by(|a, b| {
            tier_sort_rank(&a.tier)
                .cmp(&tier_sort_rank(&b.tier))
                .then_with(|| b.win_rate.total_cmp(&a.win_rate))
                .then_with(|| a.rank.cmp(&b.rank))
        });
        list
    }

    pub fn resolve_hero_slug(
        &self,
        query: &str,
        dict: &AugmentDictionary,
    ) -> Option<HeroIndexSummary> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return None;
        }
        let guides = self.index_json.as_ref()?.get("guides")?.as_array()?;
        for g in guides {
            let slug = g.get("slug").and_then(Value::as_str).unwrap_or("");
            let riot_id = g.get("riotId").and_then(Value::as_str).unwrap_or("");
            let id_str = g
                .get("id")
                .and_then(Value::as_u64)
                .map(|n| n.to_string())
                .unwrap_or_default();
            let cn_name = g.get("name").and_then(Value::as_str).unwrap_or("");
            let tw_name = g
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|id| dict.champions_by_id.get(&(id as u32)))
                .map(|c| c.zh_tw_name.as_str())
                .unwrap_or("");
            if slug.eq_ignore_ascii_case(&q)
                || riot_id.eq_ignore_ascii_case(&q)
                || id_str == q
                || cn_name.to_lowercase() == q
                || tw_name.to_lowercase() == q
            {
                return parse_hero_summary(g, dict);
            }
        }
        None
    }

    pub async fn get_hero_data(&mut self, slug: &str) -> AppResult<Value> {
        let key = slug.to_lowercase();
        if let Some(cached) = self.hero_cache.get(&key) {
            return Ok(cached.clone());
        }
        let (ver, date) = self.version_info();
        let file = format!("hero-{key}-{ver}_{date}.json");
        let url = format!("{HAIDOU_BASE}/data/heroes/{key}.json");
        let val = self.load_or_fetch_json(&file, &url, 86400).await?;
        if let Err(err) = validate_haidou_hero(&val) {
            let _ = fs::remove_file(self.cache_dir.join(&file));
            return Err(err);
        }
        self.hero_cache.insert(key, val.clone());
        Ok(val)
    }

    pub async fn get_special_play_data(&mut self, slug: &str) -> Option<Value> {
        let key = slug.to_lowercase();
        if let Some(cached) = self.special_hero_cache.get(&key) {
            return cached.clone();
        }
        let has_special = self
            .special_index
            .as_ref()
            .and_then(|v| {
                v.get("heroes")
                    .or_else(|| v.get("items"))
                    .or_else(|| v.get("guides"))
            })
            .map(|h| match h {
                Value::Array(arr) => arr.iter().any(|x| {
                    x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&key))
                        || x.get("slug")
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.eq_ignore_ascii_case(&key))
                }),
                Value::Object(map) => map.contains_key(&key),
                _ => true,
            })
            .unwrap_or(true);

        if !has_special {
            self.special_hero_cache.insert(key, None);
            return None;
        }

        let (ver, date) = self.version_info();
        let file = format!("special-{key}-{ver}_{date}.json");
        let url = format!("{HAIDOU_BASE}/data/special-plays/{key}.json");
        let loaded = self.load_or_fetch_json(&file, &url, 86400).await.ok();
        self.special_hero_cache.insert(key, loaded.clone());
        loaded
    }

    pub async fn build_hero_guide(
        &mut self,
        hero_query: &str,
        selected_build: Option<&str>,
        dict: &AugmentDictionary,
    ) -> AppResult<HeroGuidePayload> {
        self.ensure_global_data().await?;
        let (data_version, data_date) = self.version_info();
        let hero = self
            .resolve_hero_slug(hero_query, dict)
            .ok_or_else(|| AppError::new("InvalidInput", "Unknown champion"))?;
        let hero_json = self.get_hero_data(&hero.slug).await?;
        let special_json = self.get_special_play_data(&hero.slug).await;
        let skills = self.get_champion_skills(hero.id).await;
        let wod_tip = extract_weapon_of_destiny(self.weapon_ranking.as_ref(), &hero.slug, dict);

        let hero_title = hero_json
            .pointer("/hero/title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let summoner_spells: Vec<LocalizedSummonerSpell> = hero_json
            .get("summonerSpells")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let id = s.get("id").and_then(Value::as_u64)? as u32;
                        let cn = s.get("name").and_then(Value::as_str).unwrap_or("");
                        let loc = dict.summoner_spell(id);
                        let icon = loc
                            .map(|l| l.icon_url.clone())
                            .filter(|u| !u.is_empty())
                            .unwrap_or_else(|| {
                                s.get("icon")
                                    .and_then(Value::as_str)
                                    .map(|p| format!("{HAIDOU_BASE}/{p}"))
                                    .unwrap_or_default()
                            });
                        Some(LocalizedSummonerSpell {
                            id,
                            zh_tw_name: loc
                                .map(|l| l.zh_tw_name.clone())
                                .unwrap_or_else(|| cn.to_string()),
                            icon_url: icon,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let skill_order = hero_json
            .get("skillOrder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        // Collect all base augment entries across rarities for overall ranking & metadata lookup.
        let mut base_aug_by_id: HashMap<u32, GuideAugmentRow> = HashMap::new();
        for rarity in ["prismatic", "gold", "silver"] {
            if let Some(arr) = hero_json
                .pointer(&format!("/augments/{rarity}"))
                .and_then(Value::as_array)
            {
                for entry in arr {
                    let Some(id) = entry.get("id").and_then(Value::as_u64) else {
                        continue;
                    };
                    let id = id as u32;
                    let cn_name = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let dict_entry = dict.augments_by_id.get(&id);
                    let zh_tw_name = dict_entry
                        .map(|d| d.zh_tw_name.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| cn_name.clone());
                    let icon_url = dict_entry
                        .map(|d| d.icon_url.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            entry
                                .get("icon")
                                .and_then(Value::as_str)
                                .map(|p| format!("{HAIDOU_BASE}/{p}"))
                                .unwrap_or_default()
                        });
                    base_aug_by_id.insert(
                        id,
                        GuideAugmentRow {
                            id,
                            zh_tw_name,
                            cn_name,
                            rarity: rarity.to_string(),
                            rank: entry.get("rank").and_then(Value::as_u64).unwrap_or(0) as u32,
                            tier: entry
                                .get("tier")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            win_rate: entry.get("winRate").and_then(Value::as_f64).unwrap_or(0.0),
                            pick_rate: entry.get("pickRate").and_then(Value::as_f64).unwrap_or(0.0),
                            sample_count: entry
                                .get("sampleCount")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            icon_url,
                            weapon_of_destiny: if id == WEAPON_OF_DESTINY_ID {
                                wod_tip.clone()
                            } else {
                                None
                            },
                        },
                    );
                }
            }
        }

        let mut overall_augments: Vec<GuideAugmentRow> = base_aug_by_id.values().cloned().collect();
        overall_augments.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
        for (i, row) in overall_augments.iter_mut().enumerate() {
            row.rank = (i + 1) as u32;
        }

        let default_build_key = hero_json
            .get("defaultBuildKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let mut builds: Vec<GuideBuildDto> = Vec::new();
        if let Some(arr) = hero_json.get("builds").and_then(Value::as_array) {
            for b in arr {
                let key = b
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let name = b
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let win_rate = b.get("winRate").and_then(Value::as_f64).unwrap_or(0.0);
                let pick_rate = b.get("pickRate").and_then(Value::as_f64).unwrap_or(0.0);
                let sample_count = b.get("sampleCount").and_then(Value::as_u64).unwrap_or(0);
                let b_skill = b
                    .get("skillOrder")
                    .and_then(Value::as_str)
                    .unwrap_or(&skill_order)
                    .to_string();

                let starter_items = parse_item_array(b.pointer("/items/starter"), dict);
                let core_items = parse_item_array(b.pointer("/items/core"), dict);
                let recommended_items = parse_item_array(b.pointer("/items/recommended"), dict);

                let mut build_augs: Vec<GuideAugmentRow> = Vec::new();
                for rarity in ["prismatic", "gold", "silver"] {
                    if let Some(scores) = b
                        .pointer(&format!("/augmentScores/{rarity}"))
                        .and_then(Value::as_array)
                    {
                        for sc in scores {
                            let Some(id) = sc.get("id").and_then(Value::as_u64) else {
                                continue;
                            };
                            let id = id as u32;
                            let base = base_aug_by_id.get(&id);
                            let dict_entry = dict.augments_by_id.get(&id);
                            let zh_tw_name = base
                                .map(|r| r.zh_tw_name.clone())
                                .or_else(|| dict_entry.map(|d| d.zh_tw_name.clone()))
                                .unwrap_or_else(|| format!("#{id}"));
                            let cn_name = base
                                .map(|r| r.cn_name.clone())
                                .or_else(|| dict_entry.and_then(|d| d.cn_name.clone()))
                                .unwrap_or_default();
                            let icon_url = base
                                .map(|r| r.icon_url.clone())
                                .or_else(|| dict_entry.map(|d| d.icon_url.clone()))
                                .unwrap_or_default();
                            build_augs.push(GuideAugmentRow {
                                id,
                                zh_tw_name,
                                cn_name,
                                rarity: rarity.to_string(),
                                rank: sc.get("rank").and_then(Value::as_u64).unwrap_or(0) as u32,
                                tier: base.map(|r| r.tier.clone()).unwrap_or_default(),
                                win_rate: sc.get("winRate").and_then(Value::as_f64).unwrap_or(0.0),
                                pick_rate: sc
                                    .get("pickRate")
                                    .and_then(Value::as_f64)
                                    .unwrap_or_else(|| base.map(|r| r.pick_rate).unwrap_or(0.0)),
                                sample_count: sc
                                    .get("sampleCount")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0),
                                icon_url,
                                weapon_of_destiny: if id == WEAPON_OF_DESTINY_ID {
                                    wod_tip.clone()
                                } else {
                                    None
                                },
                            });
                        }
                    }
                }
                if build_augs.is_empty() {
                    build_augs = overall_augments.clone();
                } else {
                    build_augs.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
                    for (i, row) in build_augs.iter_mut().enumerate() {
                        row.rank = (i + 1) as u32;
                    }
                }

                builds.push(GuideBuildDto {
                    key,
                    name,
                    win_rate,
                    pick_rate,
                    sample_count,
                    skill_order: b_skill,
                    starter_items,
                    core_items,
                    recommended_items,
                    augments: build_augs,
                });
            }
        }

        let selected_build_key = selected_build
            .filter(|k| builds.iter().any(|b| b.key == *k))
            .map(String::from)
            .unwrap_or_else(|| {
                if !default_build_key.is_empty() {
                    default_build_key.clone()
                } else {
                    builds.first().map(|b| b.key.clone()).unwrap_or_default()
                }
            });

        let hero_tips = parse_hero_tip_dtos(self.hero_tips.as_ref(), &hero.slug, dict, &skills);

        let (special_play_subtitle, special_plays) = parse_localized_special_plays(
            special_json.as_ref(),
            dict,
            Some(&hero.slug),
            self.archmage_skills.as_ref(),
            Some(&skills),
        );

        let combinations: Vec<GuideCombinationRow> = hero_json
            .pointer("/augments/combinations")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .take(12)
                    .enumerate()
                    .filter_map(|(idx, c)| {
                        let ids: Vec<u32> = c
                            .get("augmentIds")
                            .or_else(|| c.get("ids"))
                            .and_then(Value::as_array)?
                            .iter()
                            .filter_map(|v| v.as_u64().map(|n| n as u32))
                            .collect();
                        if ids.len() < 2 {
                            return None;
                        }
                        let names: Vec<&str> = c
                            .get("names")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_str).collect())
                            .unwrap_or_default();
                        let a_id = ids[0];
                        let b_id = ids[1];
                        let a_dict = dict.augments_by_id.get(&a_id);
                        let b_dict = dict.augments_by_id.get(&b_id);
                        Some(GuideCombinationRow {
                            rank: c
                                .get("rank")
                                .and_then(Value::as_u64)
                                .unwrap_or((idx + 1) as u64)
                                as u32,
                            first_id: a_id,
                            first_zh_tw_name: dict
                                .augment_name_zh_tw(a_id, names.first().copied().unwrap_or("")),
                            first_icon_url: a_dict.map(|d| d.icon_url.clone()).unwrap_or_default(),
                            first_rarity: a_dict.map(|d| d.rarity.clone()).unwrap_or_default(),
                            second_id: b_id,
                            second_zh_tw_name: dict
                                .augment_name_zh_tw(b_id, names.get(1).copied().unwrap_or("")),
                            second_icon_url: b_dict.map(|d| d.icon_url.clone()).unwrap_or_default(),
                            second_rarity: b_dict.map(|d| d.rarity.clone()).unwrap_or_default(),
                            win_rate: c.get("winRate").and_then(Value::as_f64).unwrap_or(0.0),
                            sample_count: c.get("sampleCount").and_then(Value::as_u64).unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(HeroGuidePayload {
            data_version,
            data_date,
            hero,
            hero_title,
            summoner_spells,
            skills,
            skill_order,
            hero_tips,
            default_build_key,
            selected_build_key,
            builds,
            overall_augments,
            special_play_subtitle,
            special_plays,
            combinations,
        })
    }

    async fn get_champion_skills(&mut self, hero_id: u32) -> HashMap<String, HeroSkillDto> {
        if let Some(cached) = self.cd_champ_skills_cache.get(&hero_id) {
            return cached.clone();
        }
        let file = format!("cd-champ-{hero_id}-zh-tw.json");
        let url = format!("{CDRAGON_CHAMP_BASE}/{hero_id}.json");
        let mut map = HashMap::new();
        if let Ok(val) = self.load_or_fetch_json(&file, &url, 86400 * 7).await {
            if let Some(passive) = val.get("passive") {
                let name = passive
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("被動")
                    .to_string();
                let icon_url = cdragon_asset_url(
                    passive
                        .get("abilityIconPath")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                map.insert(
                    "P".into(),
                    HeroSkillDto {
                        slot: "P".into(),
                        zh_tw_name: name,
                        icon_url,
                    },
                );
            }
            if let Some(spells) = val.get("spells").and_then(Value::as_array) {
                for sp in spells {
                    let slot = sp
                        .get("spellKey")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_uppercase();
                    if slot.is_empty() {
                        continue;
                    }
                    let name = sp
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let icon_url = cdragon_asset_url(
                        sp.get("abilityIconPath")
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                    );
                    map.insert(
                        slot.clone(),
                        HeroSkillDto {
                            slot,
                            zh_tw_name: name,
                            icon_url,
                        },
                    );
                }
            }
        }
        self.cd_champ_skills_cache.insert(hero_id, map.clone());
        map
    }

    pub async fn build_recommendations(
        &mut self,
        hero_query: Option<&str>,
        selected_build: Option<&str>,
        ocr_cards: &[(String, f32)],
        boxes: &[NormalizedBox],
        dict: &AugmentDictionary,
        timing: TimingInfo,
    ) -> AppResult<AugmentRecommendationSnapshot> {
        self.ensure_global_data().await?;
        let (data_version, data_date) = self.version_info();

        let hero_summary = hero_query.and_then(|q| self.resolve_hero_slug(q, dict));
        let hero_json = if let Some(h) = &hero_summary {
            match self.get_hero_data(&h.slug).await {
                Ok(val) => Some(val),
                Err(err) if err.code == UPSTREAM_INCOMPATIBLE_CODE => return Err(err),
                Err(_) => None,
            }
        } else {
            None
        };
        let special_json = if let Some(h) = &hero_summary {
            self.get_special_play_data(&h.slug).await
        } else {
            None
        };

        // Collect all augment IDs present in this champion's Haidou data so duplicate names prefer them.
        let mut preferred_ids: HashSet<u32> = HashSet::new();
        let mut aug_stats_by_id: HashMap<u32, &Value> = HashMap::new();
        let mut overall_wr_pairs: Vec<(u32, f64)> = Vec::new();
        if let Some(hj) = &hero_json {
            for rarity in ["prismatic", "gold", "silver"] {
                if let Some(arr) = hj
                    .pointer(&format!("/augments/{rarity}"))
                    .and_then(Value::as_array)
                {
                    for entry in arr {
                        if let Some(id) = entry.get("id").and_then(Value::as_u64) {
                            let id = id as u32;
                            preferred_ids.insert(id);
                            aug_stats_by_id.insert(id, entry);
                            let wr = entry.get("winRate").and_then(Value::as_f64).unwrap_or(0.0);
                            overall_wr_pairs.push((id, wr));
                        }
                    }
                }
            }
        }
        overall_wr_pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
        let overall_merged_rank: HashMap<u32, u32> = overall_wr_pairs
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, (i + 1) as u32))
            .collect();

        // Parse builds with localized Traditional Chinese item names.
        let default_build_key = hero_json
            .as_ref()
            .and_then(|v| v.get("defaultBuildKey"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        struct RawBuildAugEntry {
            id: u32,
            win_rate: f64,
            pick_rate: Option<f64>,
            sample_count: Option<u64>,
            flow_delta: f64,
        }

        struct ActiveBuildAugMetric {
            rank: u32,
            win_rate: f64,
            pick_rate: Option<f64>,
            sample_count: Option<u64>,
        }

        let mut builds: Vec<LocalizedBuild> = Vec::new();
        let mut build_scores_by_aug: HashMap<u32, Vec<BuildAugmentScore>> = HashMap::new();
        let mut build_metrics_by_key: HashMap<String, HashMap<u32, ActiveBuildAugMetric>> =
            HashMap::new();
        if let Some(arr) = hero_json
            .as_ref()
            .and_then(|v| v.get("builds"))
            .and_then(Value::as_array)
        {
            for b in arr {
                let key = b
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let name = b
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let win_rate = b.get("winRate").and_then(Value::as_f64).unwrap_or(0.0);
                let pick_rate = b.get("pickRate").and_then(Value::as_f64).unwrap_or(0.0);
                let sample_count = b.get("sampleCount").and_then(Value::as_u64).unwrap_or(0);
                let skill_order = b
                    .get("skillOrder")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let core_ids: Vec<u32> = b
                    .pointer("/coreProfile/itemIds")
                    .and_then(Value::as_array)
                    .map(|ids| {
                        ids.iter()
                            .filter_map(|v| v.as_u64().map(|n| n as u32))
                            .collect()
                    })
                    .unwrap_or_default();
                let core_items: Vec<LocalizedItem> = core_ids
                    .into_iter()
                    .map(|item_id| {
                        if let Some(loc) = dict.item_locale(item_id) {
                            LocalizedItem {
                                id: item_id,
                                zh_tw_name: loc.zh_tw_name.clone(),
                                cn_name: loc.cn_name.clone(),
                                icon_url: loc.icon_url.clone(),
                            }
                        } else {
                            LocalizedItem {
                                id: item_id,
                                zh_tw_name: format!("#{item_id}"),
                                cn_name: None,
                                icon_url: String::new(),
                            }
                        }
                    })
                    .collect();

                // Collect per-build augment scores and compute the exact same merged win-rate rank
                // used by the left hero guide window so card overlay & guide ranks always match 1:1.
                let mut raw_build_entries: Vec<RawBuildAugEntry> = Vec::new();
                for rarity in ["prismatic", "gold", "silver"] {
                    if let Some(scores) = b
                        .pointer(&format!("/augmentScores/{rarity}"))
                        .and_then(Value::as_array)
                    {
                        for sc in scores {
                            if let Some(aid) = sc.get("id").and_then(Value::as_u64) {
                                let aid = aid as u32;
                                preferred_ids.insert(aid);
                                raw_build_entries.push(RawBuildAugEntry {
                                    id: aid,
                                    win_rate: sc
                                        .get("winRate")
                                        .and_then(Value::as_f64)
                                        .unwrap_or(0.0),
                                    pick_rate: sc.get("pickRate").and_then(Value::as_f64),
                                    sample_count: sc.get("sampleCount").and_then(Value::as_u64),
                                    flow_delta: sc
                                        .get("flowDelta")
                                        .and_then(Value::as_f64)
                                        .unwrap_or(0.0),
                                });
                            }
                        }
                    }
                }
                raw_build_entries.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
                let mut per_build_map: HashMap<u32, ActiveBuildAugMetric> = HashMap::new();
                for (idx, entry) in raw_build_entries.into_iter().enumerate() {
                    let merged_rank = (idx + 1) as u32;
                    build_scores_by_aug
                        .entry(entry.id)
                        .or_default()
                        .push(BuildAugmentScore {
                            build_key: key.clone(),
                            build_name: name.clone(),
                            rank: merged_rank,
                            win_rate: entry.win_rate,
                            flow_delta: entry.flow_delta,
                        });
                    per_build_map.insert(
                        entry.id,
                        ActiveBuildAugMetric {
                            rank: merged_rank,
                            win_rate: entry.win_rate,
                            pick_rate: entry.pick_rate,
                            sample_count: entry.sample_count,
                        },
                    );
                }
                build_metrics_by_key.insert(key.clone(), per_build_map);

                builds.push(LocalizedBuild {
                    key,
                    name,
                    win_rate,
                    pick_rate,
                    sample_count,
                    skill_order,
                    core_items,
                });
            }
        }

        // Index two-augment combinations.
        let mut combos_by_aug: HashMap<u32, Vec<SynergyMatch>> = HashMap::new();
        if let Some(arr) = hero_json
            .as_ref()
            .and_then(|v| v.pointer("/augments/combinations"))
            .and_then(Value::as_array)
        {
            for combo in arr {
                let ids: Vec<u32> = combo
                    .get("augmentIds")
                    .or_else(|| combo.get("ids"))
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_u64().map(|n| n as u32))
                            .collect()
                    })
                    .unwrap_or_default();
                let names: Vec<String> = combo
                    .get("names")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.len() == 2 {
                    let wr = combo.get("winRate").and_then(Value::as_f64).unwrap_or(0.0);
                    let sc = combo
                        .get("sampleCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    for (idx, &aid) in ids.iter().enumerate() {
                        let pid = ids[1 - idx];
                        let p_cn = names.get(1 - idx).cloned().unwrap_or_default();
                        let p_tw = dict.augment_name_zh_tw(pid, &p_cn);
                        combos_by_aug.entry(aid).or_default().push(SynergyMatch {
                            partner_id: pid,
                            partner_zh_tw_name: p_tw,
                            partner_cn_name: p_cn,
                            win_rate: wr,
                            sample_count: sc,
                        });
                    }
                }
            }
        }
        for list in combos_by_aug.values_mut() {
            list.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
            list.truncate(3);
        }

        // Index special plays for this hero.
        let special_tags_by_aug = extract_special_plays(special_json.as_ref(), dict);

        // Index hero tips for this hero.
        let tips_by_aug = hero_summary
            .as_ref()
            .map(|h| extract_hero_tips(self.hero_tips.as_ref(), &h.slug))
            .unwrap_or_default();

        // Weapon of Destiny recommendation for this hero.
        let wod_tip = hero_summary
            .as_ref()
            .and_then(|h| extract_weapon_of_destiny(self.weapon_ranking.as_ref(), &h.slug, dict));

        // Removed augments notice set.
        let removed_ids = extract_removed_augment_ids(
            self.pool_notices.as_ref(),
            hero_summary.as_ref().map(|h| h.slug.as_str()),
        );

        let pref_opt = (!preferred_ids.is_empty()).then_some(&preferred_ids);
        let mut cards: Vec<CardRecommendation> = Vec::with_capacity(ocr_cards.len());
        let mut best_slot: Option<(usize, f64)> = None;

        for (slot_index, (raw_text, conf)) in ocr_cards.iter().enumerate() {
            let matched = dict.match_ocr_text(raw_text, pref_opt);
            let box_norm = boxes.get(slot_index).copied().map(CardBoxDto::from);

            if let Some(m) = matched {
                let stats = aug_stats_by_id.get(&m.id).copied();
                let dict_entry = dict.augments_by_id.get(&m.id);
                let rarity = stats
                    .and_then(|s| s.get("rarity"))
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| dict_entry.map(|d| d.rarity.clone()))
                    .unwrap_or_default();
                let tier = stats
                    .and_then(|s| s.get("tier"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let rank = stats
                    .and_then(|s| s.get("rank"))
                    .and_then(Value::as_u64)
                    .map(|n| n as u32);
                let win_rate = stats.and_then(|s| s.get("winRate")).and_then(Value::as_f64);
                let pick_rate = stats
                    .and_then(|s| s.get("pickRate"))
                    .and_then(Value::as_f64);
                let sample_count = stats
                    .and_then(|s| s.get("sampleCount"))
                    .and_then(Value::as_u64);
                let icon_url = dict_entry.map(|d| d.icon_url.clone()).unwrap_or_default();
                let special_plays = special_tags_by_aug.get(&m.id).cloned().unwrap_or_default();
                let synergies = combos_by_aug.get(&m.id).cloned().unwrap_or_default();
                let hero_tips = tips_by_aug.get(&m.id).cloned().unwrap_or_default();
                let build_scores = build_scores_by_aug.get(&m.id).cloned().unwrap_or_default();
                let weapon_of_destiny = if m.id == WEAPON_OF_DESTINY_ID {
                    wod_tip.clone()
                } else {
                    None
                };
                let is_removed = removed_ids.contains(&m.id);

                let active_build_key = selected_build
                    .filter(|k| !k.is_empty() && build_metrics_by_key.contains_key(*k))
                    .unwrap_or(&default_build_key);
                let active_metric = build_metrics_by_key
                    .get(active_build_key)
                    .and_then(|map| map.get(&m.id));
                let effective_rank = active_metric
                    .map(|bm| bm.rank)
                    .or_else(|| overall_merged_rank.get(&m.id).copied())
                    .or(rank);
                let effective_wr = active_metric.map(|bm| bm.win_rate).or(win_rate);
                let effective_pr = active_metric.and_then(|bm| bm.pick_rate).or(pick_rate);
                let effective_samples = active_metric
                    .and_then(|bm| bm.sample_count)
                    .or(sample_count);

                if let Some(wr) = effective_wr
                    && !is_removed
                {
                    let special_bonus = if special_plays.iter().any(|s| s.role == "required") {
                        0.025
                    } else {
                        0.0
                    };
                    let score = wr + special_bonus;
                    if best_slot.is_none_or(|(_, s)| score > s) {
                        best_slot = Some((slot_index, score));
                    }
                }

                cards.push(CardRecommendation {
                    slot_index,
                    raw_ocr_text: raw_text.clone(),
                    ocr_confidence: *conf,
                    matched: Some(m),
                    rarity,
                    tier,
                    rank: effective_rank,
                    win_rate: effective_wr,
                    pick_rate: effective_pr,
                    sample_count: effective_samples,
                    icon_url,
                    is_best_pick: false,
                    is_removed_from_pool: is_removed,
                    build_scores,
                    special_plays,
                    synergies,
                    hero_tips,
                    weapon_of_destiny,
                    box_norm,
                });
            } else {
                cards.push(CardRecommendation {
                    slot_index,
                    raw_ocr_text: raw_text.clone(),
                    ocr_confidence: *conf,
                    matched: None,
                    rarity: String::new(),
                    tier: String::new(),
                    rank: None,
                    win_rate: None,
                    pick_rate: None,
                    sample_count: None,
                    icon_url: String::new(),
                    is_best_pick: false,
                    is_removed_from_pool: false,
                    build_scores: Vec::new(),
                    special_plays: Vec::new(),
                    synergies: Vec::new(),
                    hero_tips: Vec::new(),
                    weapon_of_destiny: None,
                    box_norm,
                });
            }
        }

        if let Some((idx, _)) = best_slot
            && let Some(card) = cards.get_mut(idx)
        {
            card.is_best_pick = true;
        }

        let matched_count = cards.iter().filter(|c| c.matched.is_some()).count();

        let active_build_key = selected_build
            .filter(|k| !k.is_empty())
            .map(String::from)
            .unwrap_or_else(|| default_build_key.clone());

        Ok(AugmentRecommendationSnapshot {
            active: matched_count >= 2,
            data_version,
            data_date,
            hero: hero_summary,
            default_build_key,
            selected_build_key: active_build_key,
            builds,
            cards,
            timing,
            source_note: "資料來源：haidou.zhishitft.cn + CommunityDragon zh_TW 官方 ID 映射"
                .into(),
            preview_image_url: None,
            preview_width: None,
            preview_height: None,
        })
    }

    async fn load_or_fetch_json(
        &self,
        cache_name: &str,
        url: &str,
        ttl_secs: u64,
    ) -> AppResult<Value> {
        let path = self.cache_dir.join(cache_name);
        if let Ok(meta) = fs::metadata(&path)
            && let Ok(modified) = meta.modified()
            && modified.elapsed().unwrap_or(Duration::MAX) < Duration::from_secs(ttl_secs)
            && let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        {
            return Ok(parsed);
        }

        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| AppError::new("Network", &format!("Failed to fetch {url}: {e}")));
        match resp {
            Ok(r) if r.status().is_success() => {
                let text = r
                    .text()
                    .await
                    .map_err(|e| AppError::new("Network", &format!("Read error {url}: {e}")))?;
                let parsed: Value = serde_json::from_str(&text).map_err(|e| {
                    upstream_incompatible_error(&format!("Invalid JSON {url}: {e}"))
                })?;
                let _ = fs::create_dir_all(&self.cache_dir);
                let _ = fs::write(&path, &text);
                Ok(parsed)
            }
            Ok(r) => {
                let status = r.status();
                if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
                    return Err(upstream_incompatible_error(&format!(
                        "HTTP {status} fetching {url}"
                    )));
                }
                if let Some(stale) = read_stale_json(&path) {
                    return Ok(stale);
                }
                Err(AppError::new(
                    "Network",
                    &format!("HTTP {status} fetching {url}"),
                ))
            }
            Err(err) => {
                if let Some(stale) = read_stale_json(&path) {
                    return Ok(stale);
                }
                Err(err)
            }
        }
    }
}

pub(crate) fn validate_haidou_index(val: &Value) -> AppResult<()> {
    let Some(guides) = val.get("guides").and_then(Value::as_array) else {
        return Err(upstream_incompatible_error("missing guides array in index"));
    };
    if guides.len() < 50 {
        return Err(upstream_incompatible_error("too few hero guides in index"));
    }
    let has_valid_hero = guides.iter().any(|g| {
        g.get("id").and_then(Value::as_u64).is_some()
            && g.get("slug")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
    });
    if !has_valid_hero {
        return Err(upstream_incompatible_error(
            "hero entries missing id or slug",
        ));
    }
    Ok(())
}

pub(crate) fn validate_haidou_hero(val: &Value) -> AppResult<()> {
    if !val.is_object() {
        return Err(upstream_incompatible_error("hero payload is not an object"));
    }
    let has_builds = val
        .get("builds")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty());
    let has_augments = ["prismatic", "gold", "silver"].iter().any(|rarity| {
        val.pointer(&format!("/augments/{rarity}"))
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter()
                    .any(|e| e.get("id").and_then(Value::as_u64).is_some())
            })
    });
    if !has_builds && !has_augments {
        return Err(upstream_incompatible_error(
            "hero payload missing builds and augments",
        ));
    }
    Ok(())
}

fn tier_sort_rank(tier: &str) -> u8 {
    match tier.trim().to_ascii_uppercase().as_str() {
        "S+" => 0,
        "S" => 1,
        "A+" => 2,
        "A" => 3,
        "B+" => 4,
        "B" => 5,
        "C+" => 6,
        "C" => 7,
        "D+" => 8,
        "D" => 9,
        _ => 99,
    }
}

fn read_stale_json(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn parse_hero_summary(g: &Value, dict: &AugmentDictionary) -> Option<HeroIndexSummary> {
    let id = g.get("id").and_then(Value::as_u64)? as u32;
    let slug = g.get("slug").and_then(Value::as_str)?.to_string();
    let riot_id = g
        .get("riotId")
        .and_then(Value::as_str)
        .unwrap_or(&slug)
        .to_string();
    let cn_name = g
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let cd_champ = dict.champions_by_id.get(&id);
    let zh_tw_name = cd_champ
        .map(|c| c.zh_tw_name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| cn_name.clone());
    let icon_url = cd_champ
        .map(|c| c.icon_url.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            g.get("icon")
                .and_then(Value::as_str)
                .map(|p| format!("{HAIDOU_BASE}/{p}"))
                .unwrap_or_default()
        });
    Some(HeroIndexSummary {
        id,
        slug,
        riot_id,
        cn_name,
        zh_tw_name,
        tier: g
            .get("tier")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        rank: g.get("rank").and_then(Value::as_u64).unwrap_or(0) as u32,
        win_rate: g.get("winRate").and_then(Value::as_f64).unwrap_or(0.0),
        pick_rate: g.get("pickRate").and_then(Value::as_f64).unwrap_or(0.0),
        icon_url,
    })
}

fn parse_item_array(val: Option<&Value>, dict: &AugmentDictionary) -> Vec<LocalizedItem> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_u64)? as u32;
            let cn = item.get("name").and_then(Value::as_str).unwrap_or("");
            let loc = dict.item_locale(id);
            let icon_url = loc
                .map(|l| l.icon_url.clone())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| {
                    item.get("icon")
                        .and_then(Value::as_str)
                        .map(|p| format!("{HAIDOU_BASE}/{p}"))
                        .unwrap_or_default()
                });
            Some(LocalizedItem {
                id,
                zh_tw_name: loc
                    .map(|l| l.zh_tw_name.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| cn.to_string()),
                cn_name: (!cn.is_empty()).then(|| cn.to_string()),
                icon_url,
            })
        })
        .collect()
}

fn resolve_special_augment_badge(
    cn_name: &str,
    assets_augments: Option<&serde_json::Map<String, Value>>,
    dict: &AugmentDictionary,
) -> Option<GuideAugmentBadge> {
    if let Some(asset_id) = assets_augments
        .and_then(|m| m.get(cn_name))
        .and_then(|v| v.get("id"))
        .and_then(Value::as_u64)
    {
        let id = asset_id as u32;
        let entry = dict.augments_by_id.get(&id);
        let rarity = assets_augments
            .and_then(|m| m.get(cn_name))
            .and_then(|v| v.get("rarity"))
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| entry.map(|e| e.rarity.clone()))
            .unwrap_or_default();
        return Some(GuideAugmentBadge {
            id,
            zh_tw_name: entry
                .map(|e| e.zh_tw_name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| cn_name.to_string()),
            cn_name: cn_name.to_string(),
            rarity,
            icon_url: entry.map(|e| e.icon_url.clone()).unwrap_or_default(),
        });
    }
    if let Some(entry) = dict.augment_by_cn_name(cn_name) {
        return Some(GuideAugmentBadge {
            id: entry.id,
            zh_tw_name: entry.zh_tw_name.clone(),
            cn_name: cn_name.to_string(),
            rarity: entry.rarity.clone(),
            icon_url: entry.icon_url.clone(),
        });
    }
    Some(GuideAugmentBadge {
        id: 0,
        zh_tw_name: cn_name.to_string(),
        cn_name: cn_name.to_string(),
        rarity: String::new(),
        icon_url: String::new(),
    })
}

fn parse_hero_tip_dtos(
    hero_tips: Option<&Value>,
    slug: &str,
    dict: &AugmentDictionary,
    skills: &HashMap<String, HeroSkillDto>,
) -> Vec<HeroTipDto> {
    let Some(arr) = hero_tips
        .and_then(|v| v.pointer(&format!("/heroes/{slug}")))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|t| {
            let text = t.get("text").and_then(Value::as_str)?.trim().to_string();
            if text.is_empty() {
                return None;
            }
            let elements: Vec<HeroTipElementDto> = t
                .get("elements")
                .and_then(Value::as_array)
                .map(|els| {
                    els.iter()
                        .filter_map(|el| {
                            let kind = el.get("type").and_then(Value::as_str).unwrap_or("");
                            let raw_id = el.get("id").and_then(Value::as_str).unwrap_or("");
                            let raw_name = el.get("name").and_then(Value::as_str).unwrap_or("");
                            let raw_icon = el
                                .get("icon")
                                .and_then(Value::as_str)
                                .map(|p| format!("{HAIDOU_BASE}/{p}"))
                                .unwrap_or_default();

                            match kind {
                                "augment" => {
                                    let aid = raw_id.parse::<u32>().ok().or_else(|| {
                                        el.get("id").and_then(Value::as_u64).map(|n| n as u32)
                                    });
                                    let entry = aid.and_then(|id| dict.augments_by_id.get(&id));
                                    Some(HeroTipElementDto {
                                        kind: "augment".into(),
                                        badge: String::new(),
                                        name: entry
                                            .map(|e| e.zh_tw_name.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or_else(|| raw_name.to_string()),
                                        icon_url: entry
                                            .map(|e| e.icon_url.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(raw_icon),
                                    })
                                }
                                "skill" => {
                                    let slot_raw = raw_id
                                        .split(':')
                                        .nth(1)
                                        .unwrap_or(raw_id)
                                        .to_ascii_uppercase();
                                    let slot = if slot_raw.starts_with("PASSIVE") || slot_raw == "P"
                                    {
                                        "P".to_string()
                                    } else {
                                        slot_raw
                                    };
                                    let badge = if slot == "P" {
                                        "被動".to_string()
                                    } else {
                                        slot.clone()
                                    };
                                    let sk = skills.get(&slot);
                                    Some(HeroTipElementDto {
                                        kind: "skill".into(),
                                        badge,
                                        name: sk
                                            .map(|s| s.zh_tw_name.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or_else(|| raw_name.to_string()),
                                        icon_url: sk
                                            .map(|s| s.icon_url.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(raw_icon),
                                    })
                                }
                                "item" => {
                                    let iid = raw_id.parse::<u32>().ok().or_else(|| {
                                        el.get("id").and_then(Value::as_u64).map(|n| n as u32)
                                    });
                                    let loc = iid.and_then(|id| dict.item_locale(id));
                                    Some(HeroTipElementDto {
                                        kind: "item".into(),
                                        badge: String::new(),
                                        name: loc
                                            .map(|l| l.zh_tw_name.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or_else(|| raw_name.to_string()),
                                        icon_url: loc
                                            .map(|l| l.icon_url.clone())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(raw_icon),
                                    })
                                }
                                _ => {
                                    if raw_icon.is_empty() && raw_name.is_empty() {
                                        None
                                    } else {
                                        Some(HeroTipElementDto {
                                            kind: kind.to_string(),
                                            badge: String::new(),
                                            name: raw_name.to_string(),
                                            icon_url: raw_icon,
                                        })
                                    }
                                }
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();

            Some(HeroTipDto { text, elements })
        })
        .collect()
}

fn compute_archmage_loop(
    method: &Value,
    hero_slug: Option<&str>,
    archmage_skills: Option<&Value>,
    skills: Option<&HashMap<String, HeroSkillDto>>,
    skill_level_caps: &HashMap<String, u32>,
) -> Option<ArchmageLoopInfo> {
    let loop_skills: Vec<String> = method
        .pointer("/archmageLoop/skills")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_ascii_uppercase()))
        .collect();
    if loop_skills.len() < 2 {
        return None;
    }
    let s1 = &loop_skills[0];
    let s2 = &loop_skills[1];

    let slug = hero_slug?;
    let am_root = archmage_skills?;
    let refund_ratio = am_root
        .pointer("/rules/refundRatio")
        .and_then(Value::as_f64)
        .unwrap_or(0.3);
    let cast_delay = am_root
        .pointer("/rules/castDelay")
        .and_then(Value::as_f64)
        .unwrap_or(0.25);

    let spells = am_root
        .pointer(&format!("/heroes/{slug}/spells"))
        .and_then(Value::as_array)?;
    let find_spell = |slot: &str| {
        spells.iter().find(|sp| {
            sp.get("slot")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case(slot))
        })
    };
    let sp1 = find_spell(s1)?;
    let sp2 = find_spell(s2)?;

    let spell_params = |sp: &Value, slot: &str| -> (f64, usize, f64, usize) {
        let cds: Vec<f64> = sp
            .get("cds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let max_rank = cds.len().max(1);
        let rank = skill_level_caps
            .get(slot)
            .map(|&r| (r as usize).clamp(1, max_rank))
            .unwrap_or(max_rank);
        let base_cd = cds.get(rank - 1).copied().unwrap_or(10.0);
        let casts: usize = sp
            .get("casts")
            .and_then(Value::as_array)
            .and_then(|a| a.get(rank - 1).or_else(|| a.last()))
            .and_then(Value::as_u64)
            .unwrap_or(1) as usize;
        let cast_gap = sp
            .get("castGap")
            .and_then(Value::as_f64)
            .unwrap_or(cast_delay);
        (base_cd, casts.max(1), cast_gap, rank)
    };

    let (cd1, casts1, gap1, rank1) = spell_params(sp1, s1);
    let (cd2, casts2, gap2, rank2) = spell_params(sp2, s2);

    // Minimum Ability Haste H so each spell's effective CD is cleared by the other spell's
    // Archmage refunds + cast elapsed time during a full alternating cycle.
    let needed_for = |target_cd: f64,
                      target_casts: usize,
                      other_cd: f64,
                      other_casts: usize,
                      other_gap: f64|
     -> f64 {
        let total_refund = (other_casts as f64) * refund_ratio * other_cd;
        let elapsed = if other_casts > 1 {
            ((other_casts - 1) as f64) * other_gap
        } else {
            cast_delay
        };
        let budget = (total_refund + elapsed).max(0.1);
        let required_cd = target_cd * (target_casts as f64);
        ((required_cd / budget) - 1.0).max(0.0) * 100.0
    };

    let h1 = needed_for(cd1, casts1, cd2, casts2, gap2);
    let h2 = needed_for(cd2, casts2, cd1, casts1, gap1);
    let haste_needed = h1.max(h2).ceil() as u32;
    let haste_with_pure_mage = haste_needed.saturating_sub(100);

    let skill_info = |slot: &str, sp: &Value| -> (String, String) {
        if let Some(dto) = skills.and_then(|m| m.get(slot)) {
            return (dto.zh_tw_name.clone(), dto.icon_url.clone());
        }
        let fallback = sp
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(slot)
            .to_string();
        (fallback, String::new())
    };
    let (first_name, first_icon_url) = skill_info(s1, sp1);
    let (second_name, second_icon_url) = skill_info(s2, sp2);

    Some(ArchmageLoopInfo {
        first_slot: s1.clone(),
        first_name,
        first_icon_url,
        second_slot: s2.clone(),
        second_name,
        second_icon_url,
        haste_needed,
        haste_with_pure_mage,
        level_note: format!("{rank1} 級 {s1}，{rank2} 級 {s2}"),
    })
}

fn parse_localized_special_plays(
    special_json: Option<&Value>,
    dict: &AugmentDictionary,
    hero_slug: Option<&str>,
    archmage_skills: Option<&Value>,
    skills: Option<&HashMap<String, HeroSkillDto>>,
) -> (String, Vec<LocalizedSpecialPlay>) {
    let Some(root) = special_json else {
        return (String::new(), Vec::new());
    };
    let subtitle = root
        .get("entrySubtitle")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let assets_augments = root.pointer("/assets/augments").and_then(Value::as_object);
    let assets_items = root.pointer("/assets/items").and_then(Value::as_object);

    let mut methods: Vec<&Value> = Vec::new();
    if let Some(cats) = root.get("categories").and_then(Value::as_array) {
        for cat in cats {
            if let Some(ms) = cat.get("methods").and_then(Value::as_array) {
                methods.extend(ms.iter());
            }
        }
    } else if let Some(plays) = root
        .get("plays")
        .or_else(|| root.get("specialPlays"))
        .and_then(Value::as_array)
    {
        methods.extend(plays.iter());
    }

    let mut out = Vec::new();
    for (idx, m) in methods.into_iter().enumerate() {
        let name = m
            .get("name")
            .or_else(|| m.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            continue;
        }
        let id = m
            .get("id")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| format!("sp-{idx}"));
        let summary = m
            .get("summary")
            .or_else(|| m.get("description"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let skill_order = m
            .get("skillOrder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let map_aug_list = |field: &str| -> Vec<GuideAugmentBadge> {
            m.get(field)
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            if let Some(cn) = v.as_str() {
                                resolve_special_augment_badge(cn, assets_augments, dict)
                            } else if let Some(aid) = v.as_u64() {
                                let aid = aid as u32;
                                let entry = dict.augments_by_id.get(&aid);
                                Some(GuideAugmentBadge {
                                    id: aid,
                                    zh_tw_name: entry
                                        .map(|e| e.zh_tw_name.clone())
                                        .unwrap_or_else(|| format!("#{aid}")),
                                    cn_name: entry
                                        .and_then(|e| e.cn_name.clone())
                                        .unwrap_or_default(),
                                    rarity: entry.map(|e| e.rarity.clone()).unwrap_or_default(),
                                    icon_url: entry.map(|e| e.icon_url.clone()).unwrap_or_default(),
                                })
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        let recommended_items: Vec<LocalizedItem> = m
            .get("recommendedItems")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let cn = v.as_str()?;
                        if let Some(asset_id) = assets_items
                            .and_then(|map| map.get(cn))
                            .and_then(|x| x.get("id"))
                            .and_then(Value::as_u64)
                            && let Some(loc) = dict.item_locale(asset_id as u32)
                        {
                            return Some(LocalizedItem {
                                id: loc.id,
                                zh_tw_name: loc.zh_tw_name.clone(),
                                cn_name: Some(cn.to_string()),
                                icon_url: loc.icon_url.clone(),
                            });
                        }
                        if let Some(loc) = dict.item_by_cn_name(cn) {
                            return Some(LocalizedItem {
                                id: loc.id,
                                zh_tw_name: loc.zh_tw_name.clone(),
                                cn_name: Some(cn.to_string()),
                                icon_url: loc.icon_url.clone(),
                            });
                        }
                        Some(LocalizedItem {
                            id: 0,
                            zh_tw_name: cn.to_string(),
                            cn_name: Some(cn.to_string()),
                            icon_url: String::new(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let skill_level_caps: HashMap<String, u32> = m
            .get("skillLevelCaps")
            .and_then(Value::as_object)
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_u64().map(|n| (k.to_ascii_uppercase(), n as u32)))
                    .collect()
            })
            .unwrap_or_default();

        let archmage_loop =
            compute_archmage_loop(m, hero_slug, archmage_skills, skills, &skill_level_caps);

        out.push(LocalizedSpecialPlay {
            id,
            name,
            summary,
            skill_order,
            skill_level_caps,
            archmage_loop,
            required_augments: map_aug_list("requiredAugments"),
            priority_augments: map_aug_list("priorityAugments"),
            recommended_items,
        });
    }
    (subtitle, out)
}

fn extract_special_plays(
    special_json: Option<&Value>,
    dict: &AugmentDictionary,
) -> HashMap<u32, Vec<SpecialPlayTag>> {
    let mut out: HashMap<u32, Vec<SpecialPlayTag>> = HashMap::new();
    let (_, plays) = parse_localized_special_plays(special_json, dict, None, None, None);
    for play in plays {
        let all_names: Vec<String> = play
            .required_augments
            .iter()
            .chain(play.priority_augments.iter())
            .map(|a| a.zh_tw_name.clone())
            .collect();
        let mut seen = HashSet::new();
        for aug in &play.required_augments {
            if aug.id > 0 && seen.insert(aug.id) {
                out.entry(aug.id).or_default().push(SpecialPlayTag {
                    title: play.name.clone(),
                    role: "required".into(),
                    summary: play.summary.clone(),
                    partner_augments: all_names.clone(),
                });
            }
        }
        for aug in &play.priority_augments {
            if aug.id > 0 && seen.insert(aug.id) {
                out.entry(aug.id).or_default().push(SpecialPlayTag {
                    title: play.name.clone(),
                    role: "priority".into(),
                    summary: play.summary.clone(),
                    partner_augments: all_names.clone(),
                });
            }
        }
    }
    out
}

fn extract_id_list(val: Option<&Value>) -> Vec<u32> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            item.as_u64()
                .map(|n| n as u32)
                .or_else(|| item.get("id").and_then(Value::as_u64).map(|n| n as u32))
                .or_else(|| {
                    item.get("id")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<u32>().ok())
                })
        })
        .collect()
}

fn extract_hero_tips(hero_tips: Option<&Value>, slug: &str) -> HashMap<u32, Vec<String>> {
    let mut out: HashMap<u32, Vec<String>> = HashMap::new();
    let Some(arr) = hero_tips
        .and_then(|v| v.pointer(&format!("/heroes/{slug}")))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for tip in arr {
        let Some(text) = tip.get("text").and_then(Value::as_str) else {
            continue;
        };
        if let Some(elements) = tip.get("elements").and_then(Value::as_array) {
            for el in elements {
                if el.get("type").and_then(Value::as_str) != Some("augment") {
                    continue;
                }
                let id_opt = el
                    .get("id")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32)
                    .or_else(|| {
                        el.get("id")
                            .and_then(Value::as_str)
                            .and_then(|s| s.parse::<u32>().ok())
                    });
                if let Some(id) = id_opt {
                    out.entry(id).or_default().push(text.to_string());
                }
            }
        }
    }
    out
}

fn extract_weapon_of_destiny(
    wod: Option<&Value>,
    slug: &str,
    dict: &AugmentDictionary,
) -> Option<WeaponOfDestinyTip> {
    let entries = wod?.get("entries")?.as_array()?;
    let hit = entries.iter().find(|e| {
        e.get("slug")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(slug))
    })?;
    let item_id = hit.pointer("/item/id").and_then(Value::as_u64)? as u32;
    let item_cn = hit
        .pointer("/item/name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let loc = dict.item_locale(item_id);
    Some(WeaponOfDestinyTip {
        item_id,
        item_zh_tw_name: loc
            .map(|l| l.zh_tw_name.clone())
            .unwrap_or_else(|| item_cn.to_string()),
        item_icon_url: loc.map(|l| l.icon_url.clone()).unwrap_or_default(),
        win_rate: hit.get("winRate").and_then(Value::as_f64).unwrap_or(0.0),
        sample_count: hit.get("sampleCount").and_then(Value::as_u64).unwrap_or(0),
    })
}

fn extract_removed_augment_ids(notices: Option<&Value>, slug: Option<&str>) -> HashSet<u32> {
    let mut set = HashSet::new();
    let Some(root) = notices else {
        return set;
    };
    let collect_ids = |val: &Value, dst: &mut HashSet<u32>| {
        for field in ["removedAugmentIds", "removedAugments", "disabledAugments"] {
            for id in extract_id_list(val.get(field)) {
                dst.insert(id);
            }
        }
    };
    collect_ids(root, &mut set);
    if let Some(slug) = slug
        && let Some(hero_entry) = root.pointer(&format!("/heroes/{slug}"))
    {
        collect_ids(hero_entry, &mut set);
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn upstream_schema_validators_catch_breaking_changes() {
        let missing_guides = json!({"heroes": []});
        assert_eq!(
            validate_haidou_index(&missing_guides).unwrap_err().code,
            UPSTREAM_INCOMPATIBLE_CODE
        );

        let too_few = json!({"guides": [{"id": 1, "slug": "annie"}]});
        assert_eq!(
            validate_haidou_index(&too_few).unwrap_err().code,
            UPSTREAM_INCOMPATIBLE_CODE
        );

        let valid_guides: Vec<Value> = (1..=60)
            .map(|i| json!({"id": i, "slug": format!("champ{i}")}))
            .collect();
        assert!(validate_haidou_index(&json!({"guides": valid_guides})).is_ok());

        let broken_hero = json!({"data": {"renamed": true}});
        assert_eq!(
            validate_haidou_hero(&broken_hero).unwrap_err().code,
            UPSTREAM_INCOMPATIBLE_CODE
        );

        let valid_hero = json!({
            "builds": [{"key": "ap", "name": "法術流"}],
            "augments": {"prismatic": [{"id": 1041, "winRate": 0.55}]}
        });
        assert!(validate_haidou_hero(&valid_hero).is_ok());
    }
}
