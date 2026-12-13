use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const CDRAGON_BASE: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/zh_tw/v1";
const CDRAGON_ASSET_BASE: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default";
const HAIDOU_BASE: &str = "https://haidou.zhishitft.cn";

pub const UPSTREAM_INCOMPATIBLE_CODE: &str = "UpstreamIncompatible";
pub const UPSTREAM_INCOMPATIBLE_MESSAGE: &str =
    "目前上游 API 格式不相容，已安全停用大混戰即時輔助，請等待更新。";

pub fn upstream_incompatible_error(_detail: &str) -> AppError {
    AppError::new(UPSTREAM_INCOMPATIBLE_CODE, UPSTREAM_INCOMPATIBLE_MESSAGE)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AugmentLocaleEntry {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: Option<String>,
    pub rarity: String,
    pub icon_url: String,
    pub summary_zh_tw: String,
    pub in_haidou_pool: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemLocaleEntry {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: Option<String>,
    pub price_total: u32,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionLocaleEntry {
    pub id: u32,
    pub alias: String,
    pub zh_tw_name: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummonerSpellLocaleEntry {
    pub id: u32,
    pub zh_tw_name: String,
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchedAugment {
    pub id: u32,
    pub zh_tw_name: String,
    pub cn_name: Option<String>,
    pub match_method: String,
    pub score: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AugmentDictionary {
    pub augments_by_id: HashMap<u32, AugmentLocaleEntry>,
    pub items_by_id: HashMap<u32, ItemLocaleEntry>,
    pub champions_by_id: HashMap<u32, ChampionLocaleEntry>,
    #[serde(default)]
    pub summoner_spells_by_id: HashMap<u32, SummonerSpellLocaleEntry>,
    #[serde(skip)]
    tw_name_index: HashMap<String, Vec<u32>>,
    #[serde(skip)]
    cn_name_index: HashMap<String, Vec<u32>>,
    #[serde(skip)]
    item_cn_index: HashMap<String, u32>,
    #[serde(skip)]
    champion_alias_index: HashMap<String, u32>,
}

impl AugmentDictionary {
    pub async fn load_or_fetch(cache_dir: &Path, client: &reqwest::Client) -> AppResult<Self> {
        let cache_file = cache_dir.join("dictionary-zh-tw-v2.json");
        if let Ok(meta) = fs::metadata(&cache_file)
            && let Ok(modified) = meta.modified()
            && modified.elapsed().unwrap_or(Duration::MAX) < Duration::from_secs(60 * 60 * 12)
            && let Ok(raw) = fs::read_to_string(&cache_file)
            && let Ok(mut dict) = serde_json::from_str::<Self>(&raw)
            && !dict.augments_by_id.is_empty()
            && !dict.summoner_spells_by_id.is_empty()
        {
            dict.rebuild_indexes();
            return Ok(dict);
        }

        match Self::fetch_remote(client).await {
            Ok(dict) => {
                let _ = fs::create_dir_all(cache_dir);
                if let Ok(serialized) = serde_json::to_string(&dict) {
                    let _ = fs::write(&cache_file, serialized);
                }
                Ok(dict)
            }
            Err(err) => {
                // Offline, or one source sent an error page or a changed format: the last good
                // dictionary still translates everything it knew, so keep using it. Only without
                // one is the error (incompatible or not) reported.
                if let Ok(raw) = fs::read_to_string(&cache_file)
                    && let Ok(mut dict) = serde_json::from_str::<Self>(&raw)
                    && dict.validate_schema().is_ok()
                {
                    dict.rebuild_indexes();
                    return Ok(dict);
                }
                Err(err)
            }
        }
    }

    pub fn validate_schema(&self) -> AppResult<()> {
        let haidou_pool_count = self
            .augments_by_id
            .values()
            .filter(|e| e.in_haidou_pool)
            .count();
        if self.augments_by_id.len() < 20
            || self.champions_by_id.len() < 50
            || haidou_pool_count < 10
        {
            return Err(upstream_incompatible_error(
                "dictionary schema validation failed",
            ));
        }
        Ok(())
    }

    pub async fn fetch_remote(client: &reqwest::Client) -> AppResult<Self> {
        let u_cd_aug = format!("{CDRAGON_BASE}/cherry-augments.json");
        let u_cd_items = format!("{CDRAGON_BASE}/items.json");
        let u_cd_champs = format!("{CDRAGON_BASE}/champion-summary.json");
        let u_cd_spells = format!("{CDRAGON_BASE}/summoner-spells.json");
        let u_hd_aug = format!("{HAIDOU_BASE}/data/resources/augments.json");
        let u_hd_items = format!("{HAIDOU_BASE}/data/resources/items.json");
        let (cd_augments, cd_items, cd_champs, cd_spells, hd_augments, hd_items) = tokio::try_join!(
            fetch_json(client, &u_cd_aug),
            fetch_json(client, &u_cd_items),
            fetch_json(client, &u_cd_champs),
            fetch_json(client, &u_cd_spells),
            fetch_json(client, &u_hd_aug),
            fetch_json(client, &u_hd_items),
        )?;
        let mut dict =
            Self::from_sources(&cd_augments, &cd_items, &cd_champs, &hd_augments, &hd_items);
        dict.load_summoner_spells(&cd_spells);
        dict.validate_schema()?;
        Ok(dict)
    }

    pub fn load_summoner_spells(&mut self, cd_spells: &Value) {
        if let Some(arr) = cd_spells.as_array() {
            for spell in arr {
                let Some(id) = spell.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let name = spell
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                let icon_url =
                    cdragon_asset_url(spell.get("iconPath").and_then(Value::as_str).unwrap_or(""));
                self.summoner_spells_by_id.insert(
                    id as u32,
                    SummonerSpellLocaleEntry {
                        id: id as u32,
                        zh_tw_name: name,
                        icon_url,
                    },
                );
            }
        }
    }

    pub fn from_sources(
        cd_augments: &Value,
        cd_items: &Value,
        cd_champs: &Value,
        hd_augments: &Value,
        hd_items: &Value,
    ) -> Self {
        let mut dict = Self::default();

        // 1. Index Haidou CN augment catalog first to know exact active ARAM Mayhem (KIWI) IDs.
        let mut haidou_aug_map: HashMap<u32, (String, String, String)> = HashMap::new();
        if let Some(obj) = hd_augments.as_object() {
            for entry in obj.values() {
                if let Some(id) = entry.get("id").and_then(Value::as_u64) {
                    let cn = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let rarity = entry
                        .get("rarity")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase();
                    let icon = entry
                        .get("icon")
                        .and_then(Value::as_str)
                        .map(|p| format!("{HAIDOU_BASE}/{p}"))
                        .unwrap_or_default();
                    haidou_aug_map.insert(id as u32, (cn, rarity, icon));
                }
            }
        }

        // 2. Load CommunityDragon zh_TW cherry-augments (contains both Arena <1000 and KIWI >=1000).
        if let Some(arr) = cd_augments.as_array() {
            for item in arr {
                let Some(id) = item.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let id = id as u32;
                let zh_tw = item
                    .get("nameTRA")
                    .or_else(|| item.get("simpleNameTRA"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if zh_tw.is_empty() {
                    continue;
                }
                let cd_rarity =
                    normalize_rarity(item.get("rarity").and_then(Value::as_str).unwrap_or(""));
                let cd_icon = cdragon_asset_url(
                    item.get("augmentSmallIconPath")
                        .or_else(|| item.get("augmentLargeIconPath"))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                let summary = strip_html_tags(
                    item.get("summaryDescription")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                let haidou = haidou_aug_map.get(&id);
                dict.augments_by_id.insert(
                    id,
                    AugmentLocaleEntry {
                        id,
                        zh_tw_name: zh_tw,
                        cn_name: haidou.map(|(cn, _, _)| cn.clone()),
                        rarity: haidou
                            .map(|(_, r, _)| r.clone())
                            .filter(|r| !r.is_empty())
                            .unwrap_or(cd_rarity),
                        icon_url: if !cd_icon.is_empty() {
                            cd_icon
                        } else {
                            haidou.map(|(_, _, ic)| ic.clone()).unwrap_or_default()
                        },
                        summary_zh_tw: summary,
                        in_haidou_pool: haidou.is_some(),
                    },
                );
            }
        }

        // Add any Haidou-only augment IDs not yet in CommunityDragon (future-proofing).
        for (id, (cn, rarity, icon)) in haidou_aug_map {
            dict.augments_by_id
                .entry(id)
                .or_insert_with(|| AugmentLocaleEntry {
                    id,
                    zh_tw_name: cn.clone(),
                    cn_name: Some(cn),
                    rarity,
                    icon_url: icon,
                    summary_zh_tw: String::new(),
                    in_haidou_pool: true,
                });
        }

        // 3. Index Haidou CN items + CommunityDragon zh_TW items.
        let mut haidou_items_map: HashMap<u32, (String, u32)> = HashMap::new();
        if let Some(obj) = hd_items.as_object() {
            for entry in obj.values() {
                if let Some(id) = entry.get("id").and_then(Value::as_u64) {
                    let cn = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let price = entry.get("priceTotal").and_then(Value::as_u64).unwrap_or(0) as u32;
                    haidou_items_map.insert(id as u32, (cn, price));
                }
            }
        }

        if let Some(arr) = cd_items.as_array() {
            for item in arr {
                let Some(id) = item.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let id = id as u32;
                let zh_tw = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if zh_tw.is_empty() {
                    continue;
                }
                let price = item.get("priceTotal").and_then(Value::as_u64).unwrap_or(0) as u32;
                let icon_url =
                    cdragon_asset_url(item.get("iconPath").and_then(Value::as_str).unwrap_or(""));
                let cn_entry = haidou_items_map.get(&id);
                dict.items_by_id.insert(
                    id,
                    ItemLocaleEntry {
                        id,
                        zh_tw_name: zh_tw,
                        cn_name: cn_entry.map(|(cn, _)| cn.clone()),
                        price_total: if price > 0 {
                            price
                        } else {
                            cn_entry.map(|(_, p)| *p).unwrap_or(0)
                        },
                        icon_url,
                    },
                );
            }
        }

        // 4. CommunityDragon zh_TW champion summary.
        if let Some(arr) = cd_champs.as_array() {
            for champ in arr {
                let Some(id) = champ.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                if id == 0 {
                    continue;
                }
                let id = id as u32;
                let alias = champ
                    .get("alias")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let zh_tw = champ
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let icon_url = cdragon_asset_url(
                    champ
                        .get("squarePortraitPath")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                if !alias.is_empty() {
                    dict.champions_by_id.insert(
                        id,
                        ChampionLocaleEntry {
                            id,
                            alias,
                            zh_tw_name: zh_tw,
                            icon_url,
                        },
                    );
                }
            }
        }

        dict.rebuild_indexes();
        dict
    }

    pub fn rebuild_indexes(&mut self) {
        self.tw_name_index.clear();
        self.cn_name_index.clear();
        self.item_cn_index.clear();
        self.champion_alias_index.clear();

        let mut entries: Vec<&AugmentLocaleEntry> = self.augments_by_id.values().collect();
        // Deterministic ordering: Haidou active pool IDs (>=1000) first, then highest ID.
        entries.sort_by(|a, b| {
            b.in_haidou_pool
                .cmp(&a.in_haidou_pool)
                .then_with(|| b.id.cmp(&a.id))
        });

        for entry in entries {
            let tw_key = normalize_zh(&entry.zh_tw_name);
            if !tw_key.is_empty() {
                self.tw_name_index.entry(tw_key).or_default().push(entry.id);
            }
            if let Some(cn) = &entry.cn_name {
                let cn_key = normalize_zh(cn);
                if !cn_key.is_empty() {
                    self.cn_name_index.entry(cn_key).or_default().push(entry.id);
                }
            }
        }

        let mut items: Vec<&ItemLocaleEntry> = self.items_by_id.values().collect();
        items.sort_by_key(|item| item.id);
        for item in items {
            if let Some(cn) = &item.cn_name {
                let key = normalize_zh(cn);
                if !key.is_empty() {
                    self.item_cn_index.entry(key).or_insert(item.id);
                }
            }
        }

        for champ in self.champions_by_id.values() {
            self.champion_alias_index
                .insert(champ.alias.to_lowercase(), champ.id);
        }
    }

    pub fn augment_name_zh_tw(&self, id: u32, fallback_cn: &str) -> String {
        self.augments_by_id
            .get(&id)
            .map(|e| e.zh_tw_name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback_cn.to_string())
    }

    pub fn augment_by_cn_name(&self, cn_name: &str) -> Option<&AugmentLocaleEntry> {
        let key = normalize_zh(cn_name);
        let ids = self.cn_name_index.get(&key)?;
        let id = pick_best_id(ids, &self.augments_by_id, None)?;
        self.augments_by_id.get(&id)
    }

    pub fn item_locale(&self, id: u32) -> Option<&ItemLocaleEntry> {
        self.items_by_id.get(&id)
    }

    pub fn item_by_cn_name(&self, cn_name: &str) -> Option<&ItemLocaleEntry> {
        let key = normalize_zh(cn_name);
        let id = self.item_cn_index.get(&key)?;
        self.items_by_id.get(id)
    }

    pub fn summoner_spell(&self, id: u32) -> Option<&SummonerSpellLocaleEntry> {
        self.summoner_spells_by_id.get(&id)
    }

    pub fn champion_by_alias(&self, alias: &str) -> Option<&ChampionLocaleEntry> {
        let key = alias.trim().to_lowercase();
        let id = self.champion_alias_index.get(&key)?;
        self.champions_by_id.get(id)
    }

    /// Resolves raw OCR text (Traditional Chinese, possibly with occasional Simplified twin glyph
    /// or 1-2 OCR misreads) to the canonical official numeric augment ID.
    /// When `preferred_ids` (e.g. augments present in the current champion's Haidou dataset) is
    /// provided, IDs in that set win ties over Arena-only duplicate names (like ID 41 vs 1041).
    pub fn match_ocr_text(
        &self,
        raw_text: &str,
        preferred_ids: Option<&std::collections::HashSet<u32>>,
    ) -> Option<MatchedAugment> {
        let query = normalize_zh(raw_text);
        let q_len = query.chars().count();
        if q_len < 2 {
            return None;
        }

        // Tier 1: Exact normalized zh_TW match (handles S->T glyph folds like 终極革新 -> 終極革新).
        if let Some(ids) = self.tw_name_index.get(&query)
            && let Some(id) = pick_best_id(ids, &self.augments_by_id, preferred_ids)
            && let Some(entry) = self.augments_by_id.get(&id)
        {
            return Some(MatchedAugment {
                id,
                zh_tw_name: entry.zh_tw_name.clone(),
                cn_name: entry.cn_name.clone(),
                match_method: "exact".into(),
                score: 1.0,
            });
        }

        // Tier 2: Exact normalized zh_CN match (if client or OCR outputs CN name).
        if let Some(ids) = self.cn_name_index.get(&query)
            && let Some(id) = pick_best_id(ids, &self.augments_by_id, preferred_ids)
            && let Some(entry) = self.augments_by_id.get(&id)
        {
            return Some(MatchedAugment {
                id,
                zh_tw_name: entry.zh_tw_name.clone(),
                cn_name: entry.cn_name.clone(),
                match_method: "exact_cn".into(),
                score: 0.99,
            });
        }

        // Tier 3: Substring / prefix-trimmed match (e.g. stray border glyph at start/end of OCR).
        let mut best_fuzzy: Option<(u32, f32, &'static str)> = None;
        for (norm_name, ids) in &self.tw_name_index {
            let Some(id) = pick_best_id(ids, &self.augments_by_id, preferred_ids) else {
                continue;
            };
            let entry = &self.augments_by_id[&id];
            // Only fuzzy-match against active pool unless pool is empty.
            if !entry.in_haidou_pool && preferred_ids.is_some_and(|s| !s.is_empty()) {
                continue;
            }
            let c_len = norm_name.chars().count();
            if c_len < 2 {
                continue;
            }

            // Containment check when length differs by 1..=2 chars.
            if (q_len.abs_diff(c_len) <= 2)
                && c_len >= 3
                && (query.contains(norm_name.as_str()) || norm_name.contains(query.as_str()))
            {
                let ratio = (q_len.min(c_len) as f32) / (q_len.max(c_len) as f32);
                let score = 0.88 + 0.10 * ratio;
                if best_fuzzy.is_none_or(|(_, s, _)| score > s) {
                    best_fuzzy = Some((id, score, "substring"));
                }
                continue;
            }

            let max_len = q_len.max(c_len);
            let max_dist = match max_len {
                0..=2 => 0,
                3..=4 => 1,
                5..=7 => 2,
                _ => 3,
            };
            if max_dist == 0 || q_len.abs_diff(c_len) > max_dist {
                continue;
            }

            let dist = levenshtein_chars(&query, norm_name);
            if dist <= max_dist {
                let edit_sim = 1.0 - (dist as f32 / max_len as f32);
                let overlap = char_overlap_ratio(&query, norm_name);
                let pool_bonus = if preferred_ids.is_some_and(|s| s.contains(&id)) {
                    0.03
                } else if entry.in_haidou_pool {
                    0.015
                } else {
                    0.0
                };
                let score = 0.72 * edit_sim + 0.28 * overlap + pool_bonus;
                let min_accept = if max_len <= 3 { 0.66 } else { 0.62 };
                if score >= min_accept && best_fuzzy.is_none_or(|(_, s, _)| score > s) {
                    best_fuzzy = Some((id, score.min(0.97), "fuzzy"));
                }
            }
        }

        let (id, score, method) = best_fuzzy?;
        let entry = self.augments_by_id.get(&id)?;
        Some(MatchedAugment {
            id,
            zh_tw_name: entry.zh_tw_name.clone(),
            cn_name: entry.cn_name.clone(),
            match_method: method.into(),
            score,
        })
    }
}

fn pick_best_id(
    ids: &[u32],
    by_id: &HashMap<u32, AugmentLocaleEntry>,
    preferred_ids: Option<&std::collections::HashSet<u32>>,
) -> Option<u32> {
    if let Some(pref) = preferred_ids
        && let Some(&id) = ids.iter().find(|id| pref.contains(id))
    {
        return Some(id);
    }
    if let Some(&id) = ids
        .iter()
        .find(|id| by_id.get(id).is_some_and(|e| e.in_haidou_pool))
    {
        return Some(id);
    }
    ids.first().copied()
}

pub fn normalize_rarity(raw: &str) -> String {
    let low = raw.trim().to_lowercase();
    if low.contains("prismatic") {
        "prismatic".into()
    } else if low.contains("gold") {
        "gold".into()
    } else if low.contains("silver") {
        "silver".into()
    } else {
        low
    }
}

pub fn cdragon_asset_url(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    let lowered = trimmed
        .strip_prefix("/lol-game-data/assets/")
        .unwrap_or(trimmed.trim_start_matches('/'))
        .to_lowercase();
    format!("{CDRAGON_ASSET_BASE}/{lowered}")
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalizes zh_TW/zh_CN OCR strings: removes whitespace & punctuation, lowercases ASCII,
/// and folds Traditional variants + common Simplified twin glyphs into canonical zh_TW characters.
pub fn normalize_zh(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_whitespace()
            || matches!(
                ch,
                '·' | '・'
                    | '：'
                    | ':'
                    | '「'
                    | '」'
                    | '『'
                    | '』'
                    | '！'
                    | '!'
                    | '？'
                    | '?'
                    | '—'
                    | '-'
                    | '_'
                    | '（'
                    | '）'
                    | '('
                    | ')'
                    | '、'
                    | '，'
                    | ','
                    | '。'
                    | '.'
                    | '《'
                    | '》'
                    | '"'
                    | '\''
                    | '“'
                    | '”'
                    | '‘'
                    | '’'
                    | '+'
                    | '/'
                    | '~'
                    | '～'
            )
        {
            continue;
        }
        let folded = fold_cjk_char(ch);
        if folded.is_ascii() {
            out.push(folded.to_ascii_lowercase());
        } else {
            out.push(folded);
        }
    }
    out
}

/// Converts upstream Simplified Chinese labels (build and special-play names) to zh_TW for
/// display, keeping ASCII and case as-is. Character-level only; covers the glyphs used in
/// haidou build titles.
pub fn to_zh_tw_display(input: &str) -> String {
    input
        .chars()
        .map(|ch| match ch {
            // Correct in Traditional already: the OCR fold would turn 小丑 into 小醜.
            '丑' => '丑',
            '们' => '們',
            '泪' => '淚',
            '晕' => '暈',
            '亚' => '亞',
            _ => fold_cjk_char(ch),
        })
        .collect()
}

/// Folds common Traditional variants and Simplified twin glyphs (frequently emitted by
/// bilingual PP-OCRv5 models on stylized game fonts) to standard zh_TW forms.
fn fold_cjk_char(ch: char) -> char {
    match ch {
        // Traditional variant normalization
        '臺' => '台',
        '裏' => '裡',
        '爲' => '為',
        '峯' => '峰',
        '綫' => '線',
        '着' => '著',
        '羣' => '群',
        '衆' => '眾',
        '衞' => '衛',
        '啓' => '啟',
        '眞' => '真',
        '躰' => '體',
        '强' => '強',
        '温' => '溫',
        '汙' => '污',
        // High-frequency Simplified -> Traditional twin glyphs in LoL augment names
        '终' => '終',
        '触' => '觸',
        '发' => '發',
        '袭' => '襲',
        '狱' => '獄',
        '击' => '擊',
        '护' => '護',
        '术' => '術',
        '冲' => '衝',
        '剑' => '劍',
        '战' => '戰',
        '龙' => '龍',
        '灵' => '靈',
        '风' => '風',
        '电' => '電',
        '闪' => '閃',
        '跃' => '躍',
        '斩' => '斬',
        '杀' => '殺',
        '伤' => '傷',
        '无' => '無',
        '极' => '極',
        '变' => '變',
        '质' => '質',
        '转' => '轉',
        '换' => '換',
        '进' => '進',
        '飞' => '飛',
        '机' => '機',
        '关' => '關',
        '开' => '開',
        '门' => '門',
        '时' => '時',
        '间' => '間',
        '实' => '實',
        '体' => '體',
        '气' => '氣',
        '劲' => '勁',
        '势' => '勢',
        '节' => '節',
        '点' => '點',
        '线' => '線',
        '头' => '頭',
        '顶' => '頂',
        '双' => '雙',
        '单' => '單',
        '对' => '對',
        '专' => '專',
        '业' => '業',
        '师' => '師',
        '军' => '軍',
        '团' => '團',
        '队' => '隊',
        '阵' => '陣',
        '营' => '營',
        '卫' => '衛',
        '铠' => '鎧',
        '枪' => '槍',
        '弹' => '彈',
        '药' => '藥',
        '剂' => '劑',
        '疗' => '療',
        '复' => '復',
        '苏' => '蘇',
        '梦' => '夢',
        '辉' => '輝',
        '炽' => '熾',
        '烧' => '燒',
        '冻' => '凍',
        '铁' => '鐵',
        '钢' => '鋼',
        '银' => '銀',
        '钻' => '鑽',
        '宝' => '寶',
        '环' => '環',
        '链' => '鏈',
        '锁' => '鎖',
        '缚' => '縛',
        '网' => '網',
        '丝' => '絲',
        '织' => '織',
        '绘' => '繪',
        '画' => '畫',
        '书' => '書',
        '录' => '錄',
        '记' => '記',
        '语' => '語',
        '声' => '聲',
        '乐' => '樂',
        '迈' => '邁',
        '驱' => '驅',
        '骑' => '騎',
        '驾' => '駕',
        '鹰' => '鷹',
        '鸦' => '鴉',
        '凤' => '鳳',
        '兽' => '獸',
        '猫' => '貓',
        '狮' => '獅',
        '鱼' => '魚',
        '鲸' => '鯨',
        '龟' => '龜',
        '虫' => '蟲',
        '蚁' => '蟻',
        '马' => '馬',
        '猪' => '豬',
        '鸡' => '雞',
        '鸟' => '鳥',
        '树' => '樹',
        '叶' => '葉',
        '种' => '種',
        '华' => '華',
        '丽' => '麗',
        '绚' => '絢',
        '烂' => '爛',
        '夺' => '奪',
        '抢' => '搶',
        '窃' => '竊',
        '诈' => '詐',
        '骗' => '騙',
        '诡' => '詭',
        '计' => '計',
        '谋' => '謀',
        '胜' => '勝',
        '败' => '敗',
        '赢' => '贏',
        '输' => '輸',
        '赌' => '賭',
        '掷' => '擲',
        '签' => '簽',
        '运' => '運',
        '缘' => '緣',
        '祸' => '禍',
        '灾' => '災',
        '难' => '難',
        '罚' => '罰',
        '赏' => '賞',
        '赐' => '賜',
        '赠' => '贈',
        '礼' => '禮',
        '仪' => '儀',
        '规' => '規',
        '则' => '則',
        '圣' => '聖',
        '恶' => '惡',
        '愤' => '憤',
        '欢' => '歡',
        '爱' => '愛',
        '恋' => '戀',
        '惊' => '驚',
        '惧' => '懼',
        '胆' => '膽',
        '脑' => '腦',
        '齿' => '齒',
        '颈' => '頸',
        '脚' => '腳',
        '脉' => '脈',
        '肤' => '膚',
        '须' => '鬚',
        '脸' => '臉',
        '颜' => '顏',
        '态' => '態',
        '响' => '響',
        '应' => '應',
        '验' => '驗',
        '试' => '試',
        '测' => '測',
        '寻' => '尋',
        '觅' => '覓',
        '猎' => '獵',
        '获' => '獲',
        '储' => '儲',
        '积' => '積',
        '叠' => '疊',
        '层' => '層',
        '级' => '級',
        '阶' => '階',
        '数' => '數',
        '额' => '額',
        '价' => '價',
        '费' => '費',
        '钱' => '錢',
        '币' => '幣',
        '财' => '財',
        '贵' => '貴',
        '贫' => '貧',
        '穷' => '窮',
        '买' => '買',
        '卖' => '賣',
        '购' => '購',
        '铺' => '鋪',
        '场' => '場',
        '馆' => '館',
        '墙' => '牆',
        '桥' => '橋',
        '径' => '徑',
        '轨' => '軌',
        '迹' => '跡',
        '标' => '標',
        '纹' => '紋',
        '饰' => '飾',
        '装' => '裝',
        '备' => '備',
        '锤' => '錘',
        '镰' => '鐮',
        '锋' => '鋒',
        '针' => '針',
        '钉' => '釘',
        '钩' => '鉤',
        '绳' => '繩',
        '炉' => '爐',
        '钟' => '鐘',
        '铃' => '鈴',
        '镜' => '鏡',
        '灯' => '燈',
        '烛' => '燭',
        '热' => '熱',
        '凉' => '涼',
        '湿' => '濕',
        '净' => '淨',
        '洁' => '潔',
        '浊' => '濁',
        '纯' => '純',
        '细' => '細',
        '长' => '長',
        '宽' => '寬',
        '浅' => '淺',
        '远' => '遠',
        '缓' => '緩',
        '轻' => '輕',
        '软' => '軟',
        '坚' => '堅',
        '剧' => '劇',
        '惨' => '慘',
        '咸' => '鹹',
        '鲜' => '鮮',
        '红' => '紅',
        '黄' => '黃',
        '绿' => '綠',
        '蓝' => '藍',
        '云' => '雲',
        '雾' => '霧',
        '尘' => '塵',
        '岭' => '嶺',
        '峡' => '峽',
        '涛' => '濤',
        '湾' => '灣',
        '岛' => '島',
        '屿' => '嶼',
        '陆' => '陸',
        '滩' => '灘',
        '阳' => '陽',
        '阴' => '陰',
        '昼' => '晝',
        '晓' => '曉',
        '岁' => '歲',
        '纪' => '紀',
        '历' => '歷',
        '传' => '傳',
        '说' => '說',
        '话' => '話',
        '词' => '詞',
        '题' => '題',
        '号' => '號',
        '称' => '稱',
        '赞' => '讚',
        '誉' => '譽',
        '荣' => '榮',
        '勋' => '勳',
        '绩' => '績',
        '权' => '權',
        '严' => '嚴',
        '肃' => '肅',
        '庄' => '莊',
        '识' => '識',
        '聪' => '聰',
        '义' => '義',
        '诚' => '誠',
        '谦' => '謙',
        '逊' => '遜',
        '恒' => '恆',
        '续' => '續',
        '扩' => '擴',
        '张' => '張',
        '缩' => '縮',
        '减' => '減',
        '涨' => '漲',
        '御' => '禦',
        '挡' => '擋',
        '隐' => '隱',
        '潜' => '潛',
        '毁' => '毀',
        '灭' => '滅',
        '绝' => '絕',
        '断' => '斷',
        '弯' => '彎',
        '牵' => '牽',
        '导' => '導',
        '领' => '領',
        '带' => '帶',
        '携' => '攜',
        '夹' => '夾',
        '拥' => '擁',
        '压' => '壓',
        '挤' => '擠',
        '扫' => '掃',
        '涤' => '滌',
        '滤' => '濾',
        '炼' => '煉',
        '铸' => '鑄',
        '锻' => '鍛',
        '酿' => '釀',
        '调' => '調',
        '组' => '組',
        '汇' => '匯',
        '结' => '結',
        '绑' => '綁',
        '连' => '連',
        '达' => '達',
        '联' => '聯',
        '络' => '絡',
        '编' => '編',
        '顺' => '順',
        '乱' => '亂',
        '杂' => '雜',
        '错' => '錯',
        '误' => '誤',
        '异' => '異',
        '齐' => '齊',
        '匀' => '勻',
        '稳' => '穩',
        '静' => '靜',
        '宁' => '寧',
        '闹' => '鬧',
        '啸' => '嘯',
        '鸣' => '鳴',
        '咏' => '詠',
        '叹' => '嘆',
        '尝' => '嘗',
        '饮' => '飲',
        '饱' => '飽',
        '饿' => '餓',
        '饥' => '飢',
        '养' => '養',
        '帮' => '幫',
        '撑' => '撐',
        '举' => '舉',
        '负' => '負',
        '担' => '擔',
        '选' => '選',
        '择' => '擇',
        '决' => '決',
        '审' => '審',
        '观' => '觀',
        '视' => '視',
        '准' => '準',
        '确' => '確',
        '认' => '認',
        '证' => '證',
        '显' => '顯',
        '现' => '現',
        '觉' => '覺',
        '释' => '釋',
        '读' => '讀',
        '写' => '寫',
        '筑' => '築',
        '构' => '構',
        '设' => '設',
        '创' => '創',
        '毕' => '畢',
        '闲' => '閒',
        '劳' => '勞',
        '动' => '動',
        '为' => '為',
        '坠' => '墜',
        '丢' => '丟',
        '弃' => '棄',
        '洒' => '灑',
        '泼' => '潑',
        '浇' => '澆',
        '倾' => '傾',
        '泻' => '瀉',
        '涌' => '湧',
        '喷' => '噴',
        '溅' => '濺',
        '渗' => '滲',
        '涂' => '塗',
        '盖' => '蓋',
        '凿' => '鑿',
        '贯' => '貫',
        '过' => '過',
        '经' => '經',
        '临' => '臨',
        '来' => '來',
        '归' => '歸',
        '还' => '還',
        '频' => '頻',
        '众' => '眾',
        '万' => '萬',
        '亿' => '億',
        '两' => '兩',
        '总' => '總',
        '满' => '滿',
        '丰' => '豐',
        '兴' => '興',
        '残' => '殘',
        '损' => '損',
        '废' => '廢',
        '坏' => '壞',
        '优' => '優',
        '巅' => '巔',
        '旧' => '舊',
        '丧' => '喪',
        '陨' => '隕',
        '虚' => '虛',
        '伪' => '偽',
        '丑' => '醜',
        '敌' => '敵',
        '亲' => '親',
        '内' => '內',
        '里' => '裡',
        '个' => '個',
        '从' => '從',
        '会' => '會',
        '与' => '與',
        '仅' => '僅',
        '儿' => '兒',
        '党' => '黨',
        '兰' => '蘭',
        '农' => '農',
        '几' => '幾',
        '凭' => '憑',
        '凯' => '凱',
        '别' => '別',
        '办' => '辦',
        '务' => '務',
        '励' => '勵',
        '区' => '區',
        '医' => '醫',
        '协' => '協',
        '却' => '卻',
        '厂' => '廠',
        '厅' => '廳',
        '厉' => '厲',
        '厌' => '厭',
        '县' => '縣',
        '参' => '參',
        '听' => '聽',
        '启' => '啟',
        '员' => '員',
        '唤' => '喚',
        '围' => '圍',
        '国' => '國',
        '图' => '圖',
        '圆' => '圓',
        '块' => '塊',
        '坛' => '壇',
        '堕' => '墮',
        '壮' => '壯',
        '寿' => '壽',
        '够' => '夠',
        '奋' => '奮',
        '奖' => '獎',
        '奥' => '奧',
        '学' => '學',
        '宠' => '寵',
        '宪' => '憲',
        '宾' => '賓',
        '将' => '將',
        '尔' => '爾',
        '属' => '屬',
        '帅' => '帥',
        '帐' => '帳',
        '帧' => '幀',
        '并' => '並',
        '广' => '廣',
        '庆' => '慶',
        '库' => '庫',
        '庙' => '廟',
        '庞' => '龐',
        '弥' => '彌',
        '当' => '當',
        '彻' => '徹',
        '后' => '後',
        '征' => '徵',
        '忆' => '憶',
        '忧' => '憂',
        '怀' => '懷',
        '耻' => '恥',
        '悦' => '悅',
        '闷' => '悶',
        '恼' => '惱',
        '惯' => '慣',
        '虑' => '慮',
        '怜' => '憐',
        '懒' => '懶',
        '悬' => '懸',
        '戏' => '戲',
        '户' => '戶',
        '扑' => '撲',
        '扬' => '揚',
        '挥' => '揮',
        '摇' => '搖',
        '拨' => '撥',
        '抚' => '撫',
        '据' => '據',
        '拟' => '擬',
        '摆' => '擺',
        '扰' => '擾',
        '拢' => '攏',
        '拦' => '攔',
        '摄' => '攝',
        '摊' => '攤',
        '搅' => '攪',
        '揽' => '攬',
        '敛' => '斂',
        '毙' => '斃',
        '暂' => '暫',
        '畅' => '暢',
        '条' => '條',
        '样' => '樣',
        '档' => '檔',
        '检' => '檢',
        '柜' => '櫃',
        '栏' => '欄',
        '欧' => '歐',
        '歼' => '殲',
        '汉' => '漢',
        '沟' => '溝',
        '沧' => '滄',
        '滞' => '滯',
        '渔' => '漁',
        '渐' => '漸',
        '润' => '潤',
        '溃' => '潰',
        '浓' => '濃',
        '济' => '濟',
        '滥' => '濫',
        '滨' => '濱',
        '浏' => '瀏',
        '澜' => '瀾',
        '烁' => '爍',
        '烟' => '煙',
        '烦' => '煩',
        '灿' => '燦',
        '爷' => '爺',
        '牺' => '犧',
        '状' => '狀',
        '犹' => '猶',
        '独' => '獨',
        '狭' => '狹',
        '献' => '獻',
        '玛' => '瑪',
        '琐' => '瑣',
        '瑶' => '瑤',
        '琼' => '瓊',
        '疯' => '瘋',
        '监' => '監',
        '盘' => '盤',
        '睁' => '睜',
        '瞒' => '瞞',
        '瞩' => '矚',
        '矫' => '矯',
        '码' => '碼',
        '矿' => '礦',
        '禅' => '禪',
        '离' => '離',
        '竞' => '競',
        '笔' => '筆',
        '范' => '範',
        '筛' => '篩',
        '简' => '簡',
        '筹' => '籌',
        '篮' => '籃',
        '笼' => '籠',
        '类' => '類',
        '粮' => '糧',
        '纠' => '糾',
        '约' => '約',
        '纳' => '納',
        '纽' => '紐',
        '纸' => '紙',
        '纷' => '紛',
        '纺' => '紡',
        '绅' => '紳',
        '绍' => '紹',
        '绞' => '絞',
        '给' => '給',
        '统' => '統',
        '综' => '綜',
        '维' => '維',
        '纲' => '綱',
        '缀' => '綴',
        '绽' => '綻',
        '紧' => '緊',
        '绪' => '緒',
        '缔' => '締',
        '缅' => '緬',
        '纬' => '緯',
        '练' => '練',
        '缝' => '縫',
        '纵' => '縱',
        '绷' => '繃',
        '绕' => '繞',
        '缴' => '繳',
        '继' => '繼',
        '缠' => '纏',
        '纤' => '纖',
        '缆' => '纜',
        '罗' => '羅',
        '罢' => '罷',
        '羁' => '羈',
        '羡' => '羨',
        '闻' => '聞',
        '职' => '職',
        '脱' => '脫',
        '胀' => '脹',
        '肾' => '腎',
        '肿' => '腫',
        '胶' => '膠',
        '腻' => '膩',
        '腊' => '臘',
        '脏' => '臟',
        '舰' => '艦',
        '艰' => '艱',
        '艳' => '豔',
        '艺' => '藝',
        '苍' => '蒼',
        '茎' => '莖',
        '莱' => '萊',
        '莲' => '蓮',
        '葱' => '蔥',
        '萨' => '薩',
        '蕴' => '蘊',
        '处' => '處',
        '虽' => '雖',
        '虾' => '蝦',
        '蚀' => '蝕',
        '萤' => '螢',
        '蝇' => '蠅',
        '蝎' => '蠍',
        '补' => '補',
        '裤' => '褲',
        '袜' => '襪',
        '衬' => '襯',
        '见' => '見',
        '览' => '覽',
        '订' => '訂',
        '讯' => '訊',
        '讨' => '討',
        '训' => '訓',
        '访' => '訪',
        '许' => '許',
        '诉' => '訴',
        '诊' => '診',
        '评' => '評',
        '诅' => '詛',
        '询' => '詢',
        '诗' => '詩',
        '该' => '該',
        '详' => '詳',
        '夸' => '誇',
        '诞' => '誕',
        '诱' => '誘',
        '谁' => '誰',
        '课' => '課',
        '谈' => '談',
        '请' => '請',
        '论' => '論',
        '谛' => '諦',
        '谐' => '諧',
        '谍' => '諜',
        '谎' => '謊',
        '谜' => '謎',
        '讲' => '講',
        '谢' => '謝',
        '谣' => '謠',
        '谨' => '謹',
        '谱' => '譜',
        '译' => '譯',
        '议' => '議',
        '让' => '讓',
        '竖' => '豎',
        '贝' => '貝',
        '贞' => '貞',
        '贡' => '貢',
        '货' => '貨',
        '贩' => '販',
        '贪' => '貪',
        '责' => '責',
        '贮' => '貯',
        '贬' => '貶',
        '贷' => '貸',
        '贴' => '貼',
        '贸' => '貿',
        '贺' => '賀',
        '资' => '資',
        '贾' => '賈',
        '贼' => '賊',
        '赁' => '賃',
        '贿' => '賄',
        '赔' => '賠',
        '贤' => '賢',
        '赋' => '賦',
        '赖' => '賴',
        '赚' => '賺',
        '赛' => '賽',
        '赘' => '贅',
        '赶' => '趕',
        '赵' => '趙',
        '趋' => '趨',
        '践' => '踐',
        '踪' => '蹤',
        '躯' => '軀',
        '车' => '車',
        '轩' => '軒',
        '较' => '較',
        '载' => '載',
        '辅' => '輔',
        '辆' => '輛',
        '轮' => '輪',
        '辑' => '輯',
        '轰' => '轟',
        '辞' => '辭',
        '辩' => '辯',
        '边' => '邊',
        '迁' => '遷',
        '这' => '這',
        '违' => '違',
        '迟' => '遲',
        '遥' => '遙',
        '适' => '適',
        '遗' => '遺',
        '逻' => '邏',
        '邮' => '郵',
        '邻' => '鄰',
        '酱' => '醬',
        '钓' => '釣',
        '钙' => '鈣',
        '钝' => '鈍',
        '铜' => '銅',
        '铭' => '銘',
        '衔' => '銜',
        '销' => '銷',
        '铝' => '鋁',
        '锦' => '錦',
        '锡' => '錫',
        '锅' => '鍋',
        '键' => '鍵',
        '镇' => '鎮',
        '鉴' => '鑑',
        '闭' => '閉',
        '闸' => '閘',
        '阁' => '閣',
        '阀' => '閥',
        '阅' => '閱',
        '阔' => '闊',
        '闯' => '闖',
        '阐' => '闡',
        '陈' => '陳',
        '际' => '際',
        '随' => '隨',
        '险' => '險',
        '雳' => '靂',
        '巩' => '鞏',
        '韦' => '韋',
        '韩' => '韓',
        '韵' => '韻',
        '页' => '頁',
        '顷' => '頃',
        '项' => '項',
        '颂' => '頌',
        '预' => '預',
        '顽' => '頑',
        '颁' => '頒',
        '顿' => '頓',
        '颇' => '頗',
        '颊' => '頰',
        '颗' => '顆',
        '愿' => '願',
        '颠' => '顛',
        '顾' => '顧',
        '颤' => '顫',
        '飘' => '飄',
        '飙' => '飆',
        '饭' => '飯',
        '饼' => '餅',
        '驻' => '駐',
        '驶' => '駛',
        '驼' => '駝',
        '骇' => '駭',
        '骚' => '騷',
        '骄' => '驕',
        '骤' => '驟',
        '斗' => '鬥',
        '鲁' => '魯',
        '鳄' => '鱷',
        '鸭' => '鴨',
        '鸿' => '鴻',
        '鹅' => '鵝',
        '鹤' => '鶴',
        '盐' => '鹽',
        '麦' => '麥',
        '么' => '麼',
        '龄' => '齡',
        other => other,
    }
}

fn levenshtein_chars(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let m = a.len();
    let n = b.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0; n + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn char_overlap_ratio(a: &str, b: &str) -> f32 {
    let a_chars: Vec<char> = a.chars().collect();
    let mut b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() || b_chars.is_empty() {
        return 0.0;
    }
    let mut common = 0usize;
    for ch in &a_chars {
        if let Some(pos) = b_chars.iter().position(|c| c == ch) {
            common += 1;
            b_chars.swap_remove(pos);
        }
    }
    (2.0 * common as f32) / (a_chars.len() + b.chars().count()) as f32
}

async fn fetch_json(client: &reqwest::Client, url: &str) -> AppResult<Value> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::new("Network", &format!("Failed to fetch {url}: {e}")))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
        return Err(upstream_incompatible_error(&format!(
            "HTTP {status} fetching {url}"
        )));
    }
    if !status.is_success() {
        return Err(AppError::new(
            "Network",
            &format!("HTTP {status} fetching {url}"),
        ));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| upstream_incompatible_error(&format!("Invalid JSON from {url}: {e}")))
}

pub fn dictionary_cache_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("dictionary-zh-tw-v1.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_zh_tw_and_simplified_ocr_twin_to_kiwi_haidou_ids() {
        let cd_aug = json!([
            {"id": 41, "nameTRA": "巨人", "rarity": "kPrismatic", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Goliath_small.png"},
            {"id": 1041, "nameTRA": "巨人", "rarity": "kPrismatic", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Goliath_small.png"},
            {"id": 88, "nameTRA": "終極革新", "rarity": "kPrismatic", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/UltimateRevolution_small.png"},
            {"id": 1088, "nameTRA": "終極革新", "rarity": "kPrismatic", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/UltimateRevolution_small.png"},
            {"id": 2005, "nameTRA": "觸發地獄火狂襲", "rarity": "kPrismatic", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/MadScientist_small.png"}
        ]);
        let hd_aug = json!({
            "1041": {"id": 1041, "name": "歌利亚巨人", "rarity": "prismatic", "icon": "assets/1041.webp"},
            "1088": {"id": 1088, "name": "终极刷新", "rarity": "prismatic", "icon": "assets/1088.webp"},
            "2005": {"id": 2005, "name": "扳机炼狱", "rarity": "prismatic", "icon": "assets/2005.webp"}
        });
        let dict =
            AugmentDictionary::from_sources(&cd_aug, &json!([]), &json!([]), &hd_aug, &json!({}));

        let m0 = dict.match_ocr_text("觸發地獄火狂襲", None).unwrap();
        assert_eq!(m0.id, 2005);
        assert_eq!(m0.zh_tw_name, "觸發地獄火狂襲");
        assert_eq!(m0.cn_name.as_deref(), Some("扳机炼狱"));

        // Must pick KIWI ID 1041 instead of Arena ID 41!
        let m1 = dict.match_ocr_text("巨人", None).unwrap();
        assert_eq!(m1.id, 1041);
        assert_eq!(m1.cn_name.as_deref(), Some("歌利亚巨人"));

        // Real PP-OCRv5 output: "终極革新" (1 simplified twin glyph) -> exact match ID 1088!
        let m2 = dict.match_ocr_text("终極革新", None).unwrap();
        assert_eq!(m2.id, 1088);
        assert_eq!(m2.zh_tw_name, "終極革新");
        assert_eq!(m2.match_method, "exact");

        // 1-char OCR typo on longer zh_TW name still fuzzy-matches ID 2005.
        let m3 = dict.match_ocr_text("觸發地獄火狂裏", None).unwrap();
        assert_eq!(m3.id, 2005);
        assert_eq!(m3.match_method, "fuzzy");
    }

    #[test]
    fn rejects_empty_or_renamed_upstream_dictionary_schema() {
        let broken = AugmentDictionary::from_sources(
            &json!({"unexpected": []}),
            &json!([]),
            &json!([]),
            &json!({"renamed": []}),
            &json!({}),
        );
        let err = broken.validate_schema().unwrap_err();
        assert_eq!(err.code, UPSTREAM_INCOMPATIBLE_CODE);
    }
}
