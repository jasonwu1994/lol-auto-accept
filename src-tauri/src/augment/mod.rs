pub mod capture;
pub mod data;
pub mod dictionary;
pub mod geometry;
pub mod item_sets;
pub mod ocr;

use crate::{
    AppState,
    augment::{
        capture::{
            ForegroundWindowKind, GameWindowRect, capture_game_card_band, configure_overlay_hwnd,
            find_game_window, foreground_window_kind, pick_image_file_dialog,
        },
        data::{
            AugmentRecommendationSnapshot, HaidouDataStore, HeroGuidePayload, HeroIndexSummary,
            TimingInfo,
        },
        dictionary::{AugmentDictionary, UPSTREAM_INCOMPATIBLE_CODE},
        geometry::{
            CardLayout, card_boxes, crop_rgb, detect_card_layout_gate, signature_mean_diff,
            title_rects, title_strip_signature,
        },
        ocr::OnnxRecEngine,
    },
    error::{AppError, AppResult},
    overlay::{self, OverlayContext},
};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use tokio::sync::Mutex;

#[cfg(windows)]
use crate::augment::capture::{hide_window_native, show_window_no_activate};
use tokio_util::sync::CancellationToken;

pub const OVERLAY_WINDOW_LABEL: &str = "augment-overlay";
pub const GUIDE_WINDOW_LABEL: &str = "augment-guide";
/// How long League may lose the foreground before the auto-managed guide / overlay are hidden.
/// Absorbs transient focus changes (e.g. while a match is loading) so the windows do not flicker.
const FOREGROUND_LOSS_GRACE: Duration = Duration::from_millis(600);
/// Consecutive failed Live Client polls (~1.5s apart) tolerated before leaving the in-game state.
/// The Live Client API is often slow or briefly unavailable right after a match starts.
const LIVE_POLL_MISS_TOLERANCE: u32 = 3;
const MODEL_ONNX_FILE: &str = "ppocrv5_mobile_rec.onnx";
const MODEL_YML_FILE: &str = "ppocrv5_mobile_rec.yml";
const MODEL_ONNX_URL: &str =
    "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/resolve/main/inference.onnx";
const MODEL_YML_URL: &str =
    "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/resolve/main/inference.yml";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AugmentServiceStatus {
    pub enabled: bool,
    pub model_ready: bool,
    pub model_path: String,
    pub dictionary_count: usize,
    pub live_in_game: bool,
    pub in_champ_select: bool,
    pub detected_champion: Option<String>,
    pub live_ally_champions: Vec<String>,
    pub live_enemy_champions: Vec<String>,
    pub manual_champion: Option<String>,
    pub selected_build_key: Option<String>,
    pub overlay_visible: bool,
    pub guide_visible: bool,
    /// Opened from the main window: stays up regardless of the game, showing every enabled panel.
    pub guide_manual_open: bool,
    pub guide_collapsed: bool,
    pub guide_opacity: f32,
    pub click_through: bool,
    pub exclude_from_capture: bool,
    pub show_guide_in_champ_select: bool,
    pub auto_item_sets: bool,
    /// Floating-window panels that have content right now (see `overlay::panel_available`).
    pub overlay_available_panels: Vec<String>,
    pub is_dark_mode: bool,
    pub design_theme: String,
    pub appearance_mode: Option<String>,
    pub api_incompatible: bool,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub file: String,
    pub downloaded: u64,
    pub total: u64,
}

/// Heavy data & OCR runtime (locked during network fetches / ONNX inference).
struct DataRuntime {
    ocr: Option<OnnxRecEngine>,
    dict: Option<AugmentDictionary>,
    store: HaidouDataStore,
}

/// Lightweight UI & session state (NEVER held across `.await`, so window collapse/expand
/// and opacity controls stay instant even while hero data is loading over the network).
struct UiRuntime {
    dictionary_count: usize,
    last_snapshot: Option<AugmentRecommendationSnapshot>,
    live_in_game: bool,
    in_champ_select: bool,
    /// From the LCU gameflow: the game is loading or running, even before the game window exists.
    lcu_in_game: bool,
    map_id: Option<u64>,
    detected_champion: Option<String>,
    live_ally_champions: Vec<String>,
    live_enemy_champions: Vec<String>,
    manual_champion: Option<String>,
    selected_build_key: Option<String>,
    guide_collapsed: bool,
    guide_manual_open: bool,
    guide_opacity: f32,
    guide_collapsed_pos: Option<(i32, i32)>,
    api_incompatible: bool,
    last_error: Option<String>,
    click_through: bool,
    exclude_from_capture: bool,
    show_guide_in_champ_select: bool,
    auto_item_sets: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AugmentPreferences {
    enabled: bool,
    click_through: bool,
    exclude_from_capture: bool,
    show_guide_in_champ_select: bool,
    auto_item_sets: bool,
    guide_opacity: f32,
}

impl Default for AugmentPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            click_through: true,
            exclude_from_capture: false,
            show_guide_in_champ_select: true,
            auto_item_sets: true,
            guide_opacity: 0.85,
        }
    }
}

fn load_preferences(path: &Path) -> AugmentPreferences {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AugmentPreferences>(&bytes).ok())
        .map(|mut p| {
            p.guide_opacity = p.guide_opacity.clamp(0.25, 1.0);
            p
        })
        .unwrap_or_default()
}

fn write_preferences(path: &Path, prefs: &AugmentPreferences) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(prefs) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, path).is_err() {
            let _ = fs::write(path, &bytes);
            let _ = fs::remove_file(&tmp);
        }
    }
}

pub struct AugmentService {
    models_dir: PathBuf,
    cache_dir: PathBuf,
    prefs_path: PathBuf,
    initial_auto_enable: bool,
    client: reqwest::Client,
    download_client: reqwest::Client,
    live_client: reqwest::Client,
    enabled: AtomicBool,
    data: Mutex<DataRuntime>,
    ui: Mutex<UiRuntime>,
    guide_last_expanded_pos: Arc<std::sync::Mutex<Option<(i32, i32)>>>,
    item_sets_busy: AtomicBool,
    item_sets_failed: AtomicBool,
}

impl AugmentService {
    pub fn new(config_dir: &Path) -> AppResult<Self> {
        let models_dir = config_dir.join("models/augment-ocr");
        let cache_dir = config_dir.join("cache/augment");
        let prefs_path = config_dir.join("augment/preferences.json");
        let prefs = load_preferences(&prefs_path);
        let client = reqwest::Client::builder()
            .user_agent("lol-auto-accept-augment-ocr/1.0")
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| AppError::new("Internal", "Cannot initialize HTTP client"))?;
        let download_client = reqwest::Client::builder()
            .user_agent("lol-auto-accept-augment-ocr/1.0")
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| AppError::new("Internal", "Cannot initialize download HTTP client"))?;
        let live_client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .tls_danger_accept_invalid_certs(true)
            .timeout(Duration::from_millis(800))
            .build()
            .map_err(|_| AppError::new("Internal", "Cannot initialize Live API client"))?;

        Ok(Self {
            models_dir,
            cache_dir: cache_dir.clone(),
            prefs_path,
            initial_auto_enable: prefs.enabled,
            client: client.clone(),
            download_client,
            live_client,
            enabled: AtomicBool::new(false),
            data: Mutex::new(DataRuntime {
                ocr: None,
                dict: None,
                store: HaidouDataStore::new(cache_dir.join("haidou"), client),
            }),
            ui: Mutex::new(UiRuntime {
                dictionary_count: 0,
                last_snapshot: None,
                live_in_game: false,
                in_champ_select: false,
                lcu_in_game: false,
                map_id: None,
                detected_champion: None,
                live_ally_champions: Vec::new(),
                live_enemy_champions: Vec::new(),
                manual_champion: None,
                selected_build_key: None,
                guide_collapsed: false,
                guide_manual_open: false,
                guide_opacity: prefs.guide_opacity,
                guide_collapsed_pos: None,
                api_incompatible: false,
                last_error: None,
                click_through: prefs.click_through,
                exclude_from_capture: prefs.exclude_from_capture,
                show_guide_in_champ_select: prefs.show_guide_in_champ_select,
                auto_item_sets: prefs.auto_item_sets,
            }),
            guide_last_expanded_pos: Arc::new(std::sync::Mutex::new(None)),
            item_sets_busy: AtomicBool::new(false),
            item_sets_failed: AtomicBool::new(false),
        })
    }

    async fn persist_preferences(&self) {
        let prefs = {
            let ui = self.ui.lock().await;
            AugmentPreferences {
                enabled: self.enabled.load(Ordering::SeqCst),
                click_through: ui.click_through,
                exclude_from_capture: ui.exclude_from_capture,
                show_guide_in_champ_select: ui.show_guide_in_champ_select,
                auto_item_sets: ui.auto_item_sets,
                guide_opacity: ui.guide_opacity,
            }
        };
        write_preferences(&self.prefs_path, &prefs);
    }

    /// Resolves ONNX model + YAML dictionary paths from `%APPDATA%/.../models/augment-ocr/`,
    /// falling back to local `testdata/augment-ocr/models/` during development.
    pub fn resolve_model_files(&self) -> Option<(PathBuf, PathBuf)> {
        let mut candidates = vec![self.models_dir.clone()];
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join("models/augment-ocr"));
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("testdata/augment-ocr/models"));
            candidates.push(cwd.join("../testdata/augment-ocr/models"));
        }
        let manifest_models =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/augment-ocr/models");
        candidates.push(manifest_models);

        for dir in candidates {
            let onnx = dir.join(MODEL_ONNX_FILE);
            let yml = dir.join(MODEL_YML_FILE);
            if onnx.is_file() && yml.is_file() {
                return Some((onnx, yml));
            }
        }
        None
    }

    pub async fn ensure_model_downloaded(&self, app: &AppHandle) -> AppResult<(PathBuf, PathBuf)> {
        if let Some(found) = self.resolve_model_files() {
            return Ok(found);
        }
        fs::create_dir_all(&self.models_dir)
            .map_err(|_| AppError::new("Io", "Cannot create OCR model directory"))?;

        let onnx_dst = self.models_dir.join(MODEL_ONNX_FILE);
        let yml_dst = self.models_dir.join(MODEL_YML_FILE);

        download_file_with_progress(
            &self.download_client,
            MODEL_YML_URL,
            &yml_dst,
            MODEL_YML_FILE,
            app,
        )
        .await?;
        download_file_with_progress(
            &self.download_client,
            MODEL_ONNX_URL,
            &onnx_dst,
            MODEL_ONNX_FILE,
            app,
        )
        .await?;

        Ok((onnx_dst, yml_dst))
    }

    pub async fn status(&self, app: &AppHandle) -> AugmentServiceStatus {
        let ui = self.ui.lock().await;
        let resolved = self.resolve_model_files();
        let overlay_visible = app
            .get_webview_window(OVERLAY_WINDOW_LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        let guide_visible = app
            .get_webview_window(GUIDE_WINDOW_LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        let (is_dark_mode, design_theme, appearance_mode) = app.state::<AppState>().theme_config();
        AugmentServiceStatus {
            enabled: self.enabled.load(Ordering::SeqCst),
            model_ready: resolved.is_some(),
            model_path: resolved
                .map(|(p, _)| p.to_string_lossy().to_string())
                .unwrap_or_else(|| self.models_dir.to_string_lossy().to_string()),
            dictionary_count: ui.dictionary_count,
            live_in_game: ui.live_in_game,
            in_champ_select: ui.in_champ_select,
            detected_champion: ui.detected_champion.clone(),
            live_ally_champions: ui.live_ally_champions.clone(),
            live_enemy_champions: ui.live_enemy_champions.clone(),
            manual_champion: ui.manual_champion.clone(),
            selected_build_key: ui.selected_build_key.clone(),
            overlay_visible,
            guide_visible,
            guide_manual_open: ui.guide_manual_open,
            guide_collapsed: ui.guide_collapsed,
            guide_opacity: ui.guide_opacity,
            click_through: ui.click_through,
            exclude_from_capture: ui.exclude_from_capture,
            show_guide_in_champ_select: ui.show_guide_in_champ_select,
            auto_item_sets: ui.auto_item_sets,
            overlay_available_panels: overlay::available_panels(&overlay_context(
                &ui,
                self.enabled.load(Ordering::SeqCst),
            )),
            is_dark_mode,
            design_theme,
            appearance_mode,
            api_incompatible: ui.api_incompatible,
            last_error: ui.last_error.clone(),
        }
    }

    async fn handle_upstream_error(&self, app: &AppHandle, err: &AppError) {
        if err.code != UPSTREAM_INCOMPATIBLE_CODE {
            return;
        }
        self.enabled.store(false, Ordering::SeqCst);
        hide_overlay(app);
        {
            let mut ui = self.ui.lock().await;
            ui.api_incompatible = true;
            ui.last_error = Some(err.message.clone());
        }
        // The floating window may still show other panels; the monitor hides it when none has
        // content any more.
        let st = self.status(app).await;
        let _ = app.emit("augment-status-changed", &st);
    }

    pub async fn get_hero_guide(
        &self,
        app: &AppHandle,
        champion: Option<&str>,
    ) -> AppResult<HeroGuidePayload> {
        let (query, selected_build) = {
            let ui = self.ui.lock().await;
            let q = champion
                .filter(|s| !s.trim().is_empty())
                .map(String::from)
                .or_else(|| ui.manual_champion.clone())
                .or_else(|| ui.detected_champion.clone())
                .unwrap_or_else(|| "caitlyn".into());
            (q, ui.selected_build_key.clone())
        };
        let result = {
            let mut data = self.data.lock().await;
            if let Err(err) = self.ensure_dictionary_locked(&mut data).await {
                Err(err)
            } else if let Err(err) = data.store.ensure_global_data().await {
                Err(err)
            } else if let Some(dict) = data.dict.clone() {
                data.store
                    .build_hero_guide(&query, selected_build.as_deref(), &dict)
                    .await
            } else {
                Err(AppError::new("Unavailable", "Dictionary unavailable"))
            }
        };
        if let Err(ref err) = result {
            self.handle_upstream_error(app, err).await;
        }
        result
    }

    pub async fn set_selected_build(
        &self,
        app: &AppHandle,
        build_key: Option<String>,
    ) -> AppResult<AugmentServiceStatus> {
        {
            let mut ui = self.ui.lock().await;
            ui.selected_build_key = build_key.filter(|s| !s.trim().is_empty());
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_guide_window(
        &self,
        app: &AppHandle,
        visible: bool,
        collapsed: bool,
        is_manual_toggle: bool,
    ) -> AppResult<AugmentServiceStatus> {
        let current_pos = app
            .get_webview_window(GUIDE_WINDOW_LABEL)
            .filter(|w| w.is_visible().unwrap_or(false))
            .and_then(|w| w.outer_position().ok())
            .map(|p| (p.x, p.y));
        let last_expanded_pos = self
            .guide_last_expanded_pos
            .lock()
            .ok()
            .and_then(|guard| *guard);
        let (saved_pos, exclude) = {
            let mut ui = self.ui.lock().await;
            if let Some(pos) = current_pos {
                if ui.guide_collapsed {
                    // Window was collapsed icon -> always remember where user dragged it.
                    ui.guide_collapsed_pos = Some(pos);
                } else {
                    // Window was expanded drawer -> only overwrite collapsed position if user
                    // actually dragged the expanded drawer away from its auto-clamped placement.
                    let user_moved = last_expanded_pos
                        .is_none_or(|(lx, ly)| (pos.0 - lx).abs() > 8 || (pos.1 - ly).abs() > 8);
                    if user_moved {
                        ui.guide_collapsed_pos = Some(pos);
                    }
                }
            }
            ui.guide_collapsed = collapsed;
            if is_manual_toggle {
                ui.guide_manual_open = visible;
            }
            (ui.guide_collapsed_pos, ui.exclude_from_capture)
        };
        if visible {
            let game_rect = find_game_window();
            show_guide_window(
                app,
                game_rect,
                collapsed,
                saved_pos,
                exclude,
                self.guide_last_expanded_pos.clone(),
                // User-initiated: activate so the hero search box receives keyboard input.
                true,
            )?;
        } else {
            hide_guide_window(app);
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_guide_opacity(
        &self,
        app: &AppHandle,
        opacity: f32,
    ) -> AppResult<AugmentServiceStatus> {
        {
            let mut ui = self.ui.lock().await;
            ui.guide_opacity = opacity.clamp(0.25, 1.0);
        }
        self.persist_preferences().await;
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_exclude_from_capture(
        &self,
        app: &AppHandle,
        exclude: bool,
    ) -> AppResult<AugmentServiceStatus> {
        let click_through = {
            let mut ui = self.ui.lock().await;
            ui.exclude_from_capture = exclude;
            ui.click_through
        };
        self.persist_preferences().await;
        if let Some(window) = app.get_webview_window(OVERLAY_WINDOW_LABEL) {
            apply_overlay_native_flags(&window, click_through, exclude, true);
        }
        if let Some(window) = app.get_webview_window(GUIDE_WINDOW_LABEL) {
            apply_overlay_native_flags(&window, false, exclude, true);
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_show_guide_in_champ_select(
        &self,
        app: &AppHandle,
        show: bool,
    ) -> AppResult<AugmentServiceStatus> {
        let should_hide = {
            let mut ui = self.ui.lock().await;
            ui.show_guide_in_champ_select = show;
            !show && ui.in_champ_select && !ui.live_in_game && !ui.guide_manual_open
        };
        self.persist_preferences().await;
        if should_hide {
            hide_guide_window(app);
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_auto_item_sets(
        &self,
        app: &AppHandle,
        on: bool,
    ) -> AppResult<AugmentServiceStatus> {
        {
            let mut ui = self.ui.lock().await;
            ui.auto_item_sets = on;
        }
        self.persist_preferences().await;
        if !on {
            // Turning the feature off removes our files so the shop stops showing them.
            if let Err(err) = self.apply_item_sets(app, None).await {
                let mut ui = self.ui.lock().await;
                ui.last_error = Some(err.message);
            }
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    /// Writes the champion's builds as shop item sets, or removes ours when `champion` is None.
    /// Returns how many sets were written.
    async fn apply_item_sets(&self, app: &AppHandle, champion: Option<&str>) -> AppResult<usize> {
        let install_dir = tauri::async_runtime::spawn_blocking(crate::lcu::client_install_dir)
            .await
            .ok()
            .flatten()
            .ok_or_else(|| AppError::new("Unavailable", "League install folder not found"))?;
        let dir = item_sets::recommended_dir(&install_dir);
        let sets = match champion {
            Some(champion) => match self.get_hero_guide(app, Some(champion)).await {
                Ok(guide) => item_sets::build_item_sets(&guide),
                // No haidou data for this champion: drop the previous champion's sets.
                Err(err) if err.code == "InvalidInput" => Vec::new(),
                Err(err) => return Err(err),
            },
            None => Vec::new(),
        };
        let count = sets.len();
        tauri::async_runtime::spawn_blocking(move || item_sets::write_item_sets(&dir, &sets))
            .await
            .map_err(|_| AppError::new("Internal", "Item set writer stopped"))?
            .map_err(|err| AppError::new("Io", &format!("Cannot write item sets: {err}")))?;
        Ok(count)
    }

    /// Called from the monitor's LCU poll: writes item sets once per champion in champ select
    /// (again after an ARAM bench swap). Leaving champ select does not touch the files.
    async fn sync_item_sets(
        self: &Arc<Self>,
        app: &AppHandle,
        snapshot: &crate::lcu::LcuSnapshot,
        in_champ_select: bool,
        applied: &mut Option<ItemSetTarget>,
        retry_at: &mut Instant,
    ) {
        if self.item_sets_failed.swap(false, Ordering::SeqCst) {
            *applied = None;
            *retry_at = Instant::now() + Duration::from_secs(5);
        }
        let auto_item_sets = self.ui.lock().await.auto_item_sets;
        let Some(target) = item_set_target(snapshot, in_champ_select, auto_item_sets) else {
            *applied = None;
            return;
        };
        if applied.as_ref() == Some(&target)
            || Instant::now() < *retry_at
            || self.item_sets_busy.swap(true, Ordering::SeqCst)
        {
            return;
        }
        *applied = Some(target.clone());
        let svc = Arc::clone(self);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let champion = match &target {
                ItemSetTarget::Champion(id) => Some(id.as_str()),
                ItemSetTarget::Clear => None,
            };
            if let Err(err) = svc.apply_item_sets(&app, champion).await {
                svc.item_sets_failed.store(true, Ordering::SeqCst);
                svc.ui.lock().await.last_error = Some(err.message);
            }
            svc.item_sets_busy.store(false, Ordering::SeqCst);
        });
    }

    pub async fn list_heroes(&self, app: &AppHandle) -> AppResult<Vec<HeroIndexSummary>> {
        let result = {
            let mut data = self.data.lock().await;
            if let Err(err) = self.ensure_dictionary_locked(&mut data).await {
                Err(err)
            } else if let Err(err) = data.store.ensure_global_data().await {
                Err(err)
            } else if let Some(dict) = data.dict.as_ref() {
                Ok(data.store.list_heroes(dict))
            } else {
                Err(AppError::new("Unavailable", "Dictionary unavailable"))
            }
        };
        if let Err(ref err) = result {
            self.handle_upstream_error(app, err).await;
        }
        result
    }

    pub async fn set_enabled(
        &self,
        app: &AppHandle,
        enabled: bool,
    ) -> AppResult<AugmentServiceStatus> {
        if enabled {
            let (onnx, yml) = self.ensure_model_downloaded(app).await?;
            let init_res: AppResult<()> = {
                let mut data = self.data.lock().await;
                if data.ocr.is_none() {
                    data.ocr = Some(OnnxRecEngine::load(&onnx, &yml)?);
                }
                if let Err(err) = self.ensure_dictionary_locked(&mut data).await {
                    Err(err)
                } else {
                    data.store.ensure_global_data().await
                }
            };
            if let Err(err) = init_res {
                self.handle_upstream_error(app, &err).await;
                return Err(err);
            }
            {
                let mut ui = self.ui.lock().await;
                ui.api_incompatible = false;
                ui.last_error = None;
            }
            // Do NOT force-pop the floating guide window immediately on desktop;
            // `run_monitor` automatically shows it only when League of Legends is foreground.
            self.enabled.store(true, Ordering::SeqCst);
        } else {
            self.enabled.store(false, Ordering::SeqCst);
            hide_overlay(app);
            // The floating window is left to the monitor: other panels may still have content.
        }
        self.persist_preferences().await;
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_manual_champion(
        &self,
        app: &AppHandle,
        champion: Option<String>,
    ) -> AppResult<AugmentServiceStatus> {
        {
            let mut ui = self.ui.lock().await;
            ui.manual_champion = champion.filter(|s| !s.trim().is_empty());
            ui.selected_build_key = None;
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn set_click_through(
        &self,
        app: &AppHandle,
        click_through: bool,
    ) -> AppResult<AugmentServiceStatus> {
        let exclude = {
            let mut ui = self.ui.lock().await;
            ui.click_through = click_through;
            ui.exclude_from_capture
        };
        self.persist_preferences().await;
        if let Some(window) = app.get_webview_window(OVERLAY_WINDOW_LABEL) {
            apply_overlay_native_flags(&window, click_through, exclude, true);
        }
        let status = self.status(app).await;
        let _ = app.emit("augment-status-changed", &status);
        Ok(status)
    }

    pub async fn last_snapshot(&self) -> Option<AugmentRecommendationSnapshot> {
        self.ui.lock().await.last_snapshot.clone()
    }

    /// Runs the full Scheme B ONNX pipeline on a local image file (for instant offline testing
    /// and calibration without launching a League match).
    pub async fn recognize_image_file(
        &self,
        app: &AppHandle,
        image_path: &Path,
        champion_override: Option<&str>,
        show_overlay_preview: bool,
    ) -> AppResult<AugmentRecommendationSnapshot> {
        let total_started = Instant::now();
        let img = image::open(image_path)
            .map_err(|e| AppError::new("Io", &format!("Cannot open image: {e}")))?
            .to_rgb8();
        let capture_ms = total_started.elapsed().as_secs_f64() * 1000.0;

        let layout = detect_card_layout_gate(&img, img.width(), img.height(), 0)
            .unwrap_or(CardLayout::Three);
        let mut snap = self
            .recognize_rgb_frame(
                app,
                &img,
                img.width(),
                img.height(),
                0,
                layout,
                champion_override,
                capture_ms,
                total_started,
            )
            .await?;

        if show_overlay_preview {
            snap.preview_image_url = encode_image_data_url(image_path);
            snap.preview_width = Some(img.width());
            snap.preview_height = Some(img.height());
            let exclude = {
                let mut ui = self.ui.lock().await;
                ui.last_snapshot = Some(snap.clone());
                ui.exclude_from_capture
            };
            show_overlay_for_preview(app, exclude, &snap)?;
        }
        Ok(snap)
    }

    #[allow(clippy::too_many_arguments)]
    async fn recognize_rgb_frame(
        &self,
        app: &AppHandle,
        image: &RgbImage,
        client_w: u32,
        client_h: u32,
        band_top_px: u32,
        layout: CardLayout,
        champion_override: Option<&str>,
        capture_ms: f64,
        total_started: Instant,
    ) -> AppResult<AugmentRecommendationSnapshot> {
        let (onnx, yml) = self.ensure_model_downloaded(app).await?;
        let (hero_query, selected_build) = {
            let ui = self.ui.lock().await;
            ocr_hero_query(
                champion_override,
                ui.detected_champion.as_deref(),
                ui.manual_champion.as_deref(),
                ui.selected_build_key.as_deref(),
            )
        };

        let mut data = self.data.lock().await;
        if data.ocr.is_none() {
            data.ocr = Some(OnnxRecEngine::load(&onnx, &yml)?);
        }
        self.ensure_dictionary_locked(&mut data).await?;

        let rects = title_rects(client_w, client_h, layout, band_top_px);
        let crops: Vec<RgbImage> = rects.iter().map(|&r| crop_rgb(image, r)).collect();

        let (batch, model_name) = {
            let ocr = data
                .ocr
                .as_mut()
                .ok_or_else(|| AppError::new("Internal", "OCR engine unavailable"))?;
            let batch = ocr.recognize_batch(&crops)?;
            (batch, ocr.model_name().to_string())
        };

        let match_started = Instant::now();
        let ocr_pairs: Vec<(String, f32)> = batch
            .predictions
            .iter()
            .map(|p| (p.text.clone(), p.confidence))
            .collect();
        let boxes = card_boxes(client_w, client_h, layout);
        let dict = data
            .dict
            .clone()
            .ok_or_else(|| AppError::new("Unavailable", "Dictionary unavailable"))?;
        let timing = TimingInfo {
            capture_ms,
            ocr_ms: batch.elapsed_ms,
            match_ms: 0.0,
            total_ms: 0.0,
            model_name,
        };
        let mut snap = data
            .store
            .build_recommendations(
                hero_query.as_deref(),
                selected_build.as_deref(),
                &ocr_pairs,
                &boxes,
                &dict,
                timing,
            )
            .await?;
        drop(data);

        snap.timing.match_ms = match_started.elapsed().as_secs_f64() * 1000.0;
        snap.timing.total_ms = total_started.elapsed().as_secs_f64() * 1000.0;
        {
            let mut ui = self.ui.lock().await;
            ui.last_snapshot = Some(snap.clone());
        }

        let _ = app.emit("augment-state-changed", &snap);
        Ok(snap)
    }

    async fn ensure_dictionary_locked(&self, data: &mut DataRuntime) -> AppResult<()> {
        if data.dict.is_none() {
            let dict = AugmentDictionary::load_or_fetch(&self.cache_dir, &self.client).await?;
            let count = dict.augments_by_id.len();
            data.dict = Some(dict);
            self.ui.lock().await.dictionary_count = count;
        }
        Ok(())
    }

    /// Background high-frequency monitor:
    /// - Polls LCU Champ Select every ~400ms (in-memory) so the guide updates during Champ Select & bench swaps.
    /// - Polls Live Client Data every ~1.5s for in-game status + full ally/enemy roster.
    /// - When in-game & enabled, runs fast Win32 band BitBlt + pixel gate every 120ms (<2ms CPU).
    /// - Only triggers ONNX batch inference (~16ms) when card borders appear and title pixels change.
    pub async fn run_monitor(self: Arc<Self>, app: AppHandle, shutdown: CancellationToken) {
        if self.initial_auto_enable {
            let svc = Arc::clone(&self);
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = svc.set_enabled(&app_clone, true).await {
                    {
                        let mut ui = svc.ui.lock().await;
                        ui.last_error = Some(err.message);
                    }
                    let st = svc.status(&app_clone).await;
                    let _ = app_clone.emit("augment-status-changed", &st);
                }
            });
        }
        let mut last_lcu_poll = Instant::now() - Duration::from_secs(10);
        let mut last_live_poll = Instant::now() - Duration::from_secs(10);
        let mut last_signature: Vec<u8> = Vec::new();
        let mut miss_streak = 0_u32;
        let mut overlay_active = false;
        let mut auto_guide_shown = false;
        let mut guide_fg_lost_since: Option<Instant> = None;
        let mut ocr_fg_lost_since: Option<Instant> = None;
        let mut live_miss_streak = 0_u32;
        let mut item_set_applied: Option<ItemSetTarget> = None;
        let mut item_set_retry_at = Instant::now();

        loop {
            let ocr_enabled = self.enabled.load(Ordering::SeqCst);
            let game_rect = find_game_window();
            let sleep_ms = if ocr_enabled && game_rect.is_some() {
                120
            } else {
                400
            };
            tokio::select! {
                _ = shutdown.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_millis(sleep_ms)) => {}
            }

            let guide_window = app.get_webview_window(GUIDE_WINDOW_LABEL);
            let guide_visible = guide_window
                .as_ref()
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            // The guide and the auto-shown OCR overlay count as "League still in front"; otherwise
            // the overlay gaining focus would hide itself and the guide, then reappear on the next
            // tick. The overlay only counts while auto-shown, so a focused preview does not start OCR.
            #[cfg(windows)]
            let own_hwnds: Vec<isize> = [
                guide_window.as_ref(),
                app.get_webview_window(OVERLAY_WINDOW_LABEL)
                    .filter(|_| overlay_active)
                    .as_ref(),
            ]
            .into_iter()
            .flatten()
            .filter_map(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .collect();
            #[cfg(not(windows))]
            let own_hwnds: Vec<isize> = Vec::new();

            let ocr_enabled = self.enabled.load(Ordering::SeqCst);
            let game_rect = find_game_window();
            let fg = foreground_window_kind(&own_hwnds);

            // Poll LCU Champ Select (pure in-memory read) every 400ms so the user's champion
            // guide updates immediately during Champ Select & ARAM bench swaps.
            if last_lcu_poll.elapsed() >= Duration::from_millis(400) {
                last_lcu_poll = Instant::now();
                let lcu_snap = app.state::<AppState>().lcu_snapshot().await;
                let lcu_in_champ_select = lcu_snap.phase.eq_ignore_ascii_case("ChampSelect");
                let lcu_in_game = ["GameStart", "InProgress"]
                    .iter()
                    .any(|phase| lcu_snap.phase.eq_ignore_ascii_case(phase));
                let map_id = gameflow_map_id(&lcu_snap);
                let context_changed = {
                    let mut ui = self.ui.lock().await;
                    let changed = ui.lcu_in_game != lcu_in_game || ui.map_id != map_id;
                    ui.lcu_in_game = lcu_in_game;
                    ui.map_id = map_id;
                    changed
                };
                if context_changed {
                    let st = self.status(&app).await;
                    let _ = app.emit("augment-status-changed", &st);
                }
                self.sync_item_sets(
                    &app,
                    &lcu_snap,
                    lcu_in_champ_select,
                    &mut item_set_applied,
                    &mut item_set_retry_at,
                )
                .await;
                if lcu_in_champ_select {
                    let cs_roster = extract_champ_select_roster(&lcu_snap.champ_select);
                    let next_me = cs_roster.as_ref().and_then(|r| r.me.clone());
                    let next_allies = cs_roster
                        .as_ref()
                        .map(|r| r.allies.clone())
                        .unwrap_or_default();
                    let next_enemies = cs_roster
                        .as_ref()
                        .map(|r| r.enemies.clone())
                        .unwrap_or_default();
                    let changed = {
                        let mut ui = self.ui.lock().await;
                        let c = !ui.in_champ_select
                            || ui.live_in_game
                            || (next_me.is_some() && ui.detected_champion != next_me)
                            || ui.live_ally_champions != next_allies
                            || ui.live_enemy_champions != next_enemies;
                        ui.in_champ_select = true;
                        ui.live_in_game = false;
                        if next_me.is_some() {
                            ui.detected_champion = next_me;
                        }
                        ui.live_ally_champions = next_allies;
                        ui.live_enemy_champions = next_enemies;
                        c
                    };
                    if changed {
                        let st = self.status(&app).await;
                        let _ = app.emit("augment-status-changed", &st);
                    }
                } else {
                    let changed = {
                        let mut ui = self.ui.lock().await;
                        if ui.in_champ_select {
                            ui.in_champ_select = false;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        let st = self.status(&app).await;
                        let _ = app.emit("augment-status-changed", &st);
                    }
                }
            }

            // Refresh live in-game roster ONLY when the LoL game window actually exists
            // (zero localhost socket polls when no match is running).
            if game_rect.is_some() && last_live_poll.elapsed() >= Duration::from_millis(1500) {
                last_live_poll = Instant::now();
                let roster = poll_live_roster(&self.live_client).await;
                if roster.is_some() {
                    live_miss_streak = 0;
                } else {
                    live_miss_streak = live_miss_streak.saturating_add(1);
                }
                // A single slow/failed poll (common while the match is still starting) must not
                // flip `live_in_game` off, which would immediately hide the OCR overlay.
                let tolerate_miss = roster.is_none() && live_miss_streak < LIVE_POLL_MISS_TOLERANCE;
                let changed = !tolerate_miss && {
                    let mut ui = self.ui.lock().await;
                    let in_game = roster.is_some();
                    let next_me = roster.as_ref().and_then(|r| r.me.clone());
                    let next_allies = roster
                        .as_ref()
                        .map(|r| r.allies.clone())
                        .unwrap_or_default();
                    let next_enemies = roster
                        .as_ref()
                        .map(|r| r.enemies.clone())
                        .unwrap_or_default();
                    let c = ui.live_in_game != in_game
                        || (next_me.is_some() && ui.detected_champion != next_me)
                        || (in_game
                            && (ui.live_ally_champions != next_allies
                                || ui.live_enemy_champions != next_enemies));
                    ui.live_in_game = in_game;
                    if next_me.is_some() {
                        ui.detected_champion = next_me;
                    }
                    if in_game {
                        ui.live_ally_champions = next_allies;
                        ui.live_enemy_champions = next_enemies;
                    }
                    c
                };
                if changed {
                    let st = self.status(&app).await;
                    let _ = app.emit("augment-status-changed", &st);
                }
            } else if game_rect.is_none() {
                live_miss_streak = 0;
                let changed = {
                    let mut ui = self.ui.lock().await;
                    let should_clear = !ui.in_champ_select
                        && (ui.live_in_game
                            || !ui.live_ally_champions.is_empty()
                            || !ui.live_enemy_champions.is_empty());
                    if should_clear {
                        ui.live_in_game = false;
                        ui.live_ally_champions.clear();
                        ui.live_enemy_champions.clear();
                        true
                    } else if ui.live_in_game {
                        ui.live_in_game = false;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    let st = self.status(&app).await;
                    let _ = app.emit("augment-status-changed", &st);
                }
            }

            // Auto-manage the floating window (OP.GG style) unless the user opened it from the
            // main app: show it while one of the panels the user enabled has content, and only
            // when the League game is in front, or the League client during Champ Select.
            let (
                in_champ_select,
                live_in_game,
                guide_manual_open,
                collapsed,
                saved_pos,
                exclude,
                show_in_champ_select,
                context,
            ) = {
                let ui = self.ui.lock().await;
                (
                    ui.in_champ_select,
                    ui.live_in_game,
                    ui.guide_manual_open,
                    ui.guide_collapsed,
                    ui.guide_collapsed_pos,
                    ui.exclude_from_capture,
                    ui.show_guide_in_champ_select,
                    overlay_context(&ui, ocr_enabled),
                )
            };
            let has_content = app
                .state::<AppState>()
                .overlay_config()
                .has_content(&context);

            if !guide_manual_open {
                let desired_visible = has_content
                    && match fg {
                        ForegroundWindowKind::LeagueGame => true,
                        ForegroundWindowKind::LeagueClient => {
                            in_champ_select && show_in_champ_select
                        }
                        ForegroundWindowKind::OwnWindow => auto_guide_shown || guide_visible,
                        ForegroundWindowKind::Other => false,
                    };
                // Hide only after League has stayed out of the foreground for the grace period.
                let hide_now = if desired_visible || !guide_visible {
                    guide_fg_lost_since = None;
                    false
                } else {
                    guide_fg_lost_since
                        .get_or_insert_with(Instant::now)
                        .elapsed()
                        >= FOREGROUND_LOSS_GRACE
                };
                if desired_visible && !guide_visible {
                    if show_guide_window(
                        &app,
                        game_rect,
                        collapsed,
                        saved_pos,
                        exclude,
                        self.guide_last_expanded_pos.clone(),
                        // Auto-shown over the game: never take the foreground from League.
                        false,
                    )
                    .is_ok()
                    {
                        auto_guide_shown = true;
                        let st = self.status(&app).await;
                        let _ = app.emit("augment-status-changed", &st);
                    }
                } else if hide_now {
                    hide_guide_window(&app);
                    auto_guide_shown = false;
                    guide_fg_lost_since = None;
                    let st = self.status(&app).await;
                    let _ = app.emit("augment-status-changed", &st);
                }
            } else {
                guide_fg_lost_since = None;
                auto_guide_shown = false;
            }

            // Strictly run screen capture + ONNX OCR ONLY when:
            // 1. OCR is enabled
            // 2. Confirmed in an active League match (`live_in_game`)
            // 3. League game window exists AND is in the foreground (or one of our own windows is)
            let game_is_foreground = matches!(
                fg,
                ForegroundWindowKind::LeagueGame | ForegroundWindowKind::OwnWindow
            );
            if game_is_foreground {
                ocr_fg_lost_since = None;
            } else if overlay_active && ocr_enabled && live_in_game && game_rect.is_some() {
                // Keep the current overlay (without capturing) during a brief foreground loss.
                let since = *ocr_fg_lost_since.get_or_insert_with(Instant::now);
                if since.elapsed() < FOREGROUND_LOSS_GRACE {
                    continue;
                }
            }
            let Some(game_rect) =
                game_rect.filter(|_| ocr_enabled && live_in_game && game_is_foreground)
            else {
                if overlay_active {
                    hide_overlay(&app);
                    overlay_active = false;
                }
                ocr_fg_lost_since = None;
                last_signature.clear();
                miss_streak = 0;
                continue;
            };

            let total_started = Instant::now();
            let Some(band) = capture_game_card_band(game_rect) else {
                continue;
            };
            let capture_ms = total_started.elapsed().as_secs_f64() * 1000.0;

            let Some(layout) = detect_card_layout_gate(
                &band.image,
                game_rect.width,
                game_rect.height,
                band.band_top_px,
            ) else {
                miss_streak += 1;
                if overlay_active && miss_streak >= 3 {
                    hide_overlay(&app);
                    overlay_active = false;
                    last_signature.clear();
                }
                continue;
            };
            miss_streak = 0;

            let rects = title_rects(game_rect.width, game_rect.height, layout, band.band_top_px);
            let crops: Vec<RgbImage> = rects.iter().map(|&r| crop_rgb(&band.image, r)).collect();
            let sig = title_strip_signature(&crops);
            if overlay_active && signature_mean_diff(&sig, &last_signature) < 2.5 {
                // Screen hasn't changed (no reroll / no new round); keep overlay pinned to game rect.
                continue;
            }

            match self
                .recognize_rgb_frame(
                    &app,
                    &band.image,
                    game_rect.width,
                    game_rect.height,
                    band.band_top_px,
                    layout,
                    None,
                    capture_ms,
                    total_started,
                )
                .await
            {
                Ok(snap) if snap.active => {
                    last_signature = sig;
                    let (click_through, exclude) = {
                        let ui = self.ui.lock().await;
                        (ui.click_through, ui.exclude_from_capture)
                    };
                    if show_overlay_over_game(&app, game_rect, click_through, exclude, &snap)
                        .is_ok()
                    {
                        overlay_active = true;
                    }
                }
                Ok(_) => {
                    if overlay_active {
                        miss_streak += 1;
                        if miss_streak >= 3 {
                            hide_overlay(&app);
                            overlay_active = false;
                            last_signature.clear();
                        }
                    }
                }
                Err(err) => {
                    if err.code == UPSTREAM_INCOMPATIBLE_CODE {
                        self.handle_upstream_error(&app, &err).await;
                        overlay_active = false;
                        auto_guide_shown = false;
                        last_signature.clear();
                    } else {
                        let mut ui = self.ui.lock().await;
                        ui.last_error = Some(err.message);
                    }
                }
            }
        }
    }
}

/// Champion and build used for card recommendations. The guide's hero picker only browses other
/// champions: in a match the cards always follow the player's own champion, and a build tab
/// picked while browsing another champion is ignored. The manual pick is used only when no
/// champion has been detected (e.g. testing outside a match).
fn ocr_hero_query(
    champion_override: Option<&str>,
    detected: Option<&str>,
    manual: Option<&str>,
    selected_build: Option<&str>,
) -> (Option<String>, Option<String>) {
    if let Some(champion) = champion_override {
        return (Some(champion.to_string()), selected_build.map(String::from));
    }
    match (detected, manual) {
        (Some(own), Some(_)) => (Some(own.to_string()), None),
        (Some(own), None) => (Some(own.to_string()), selected_build.map(String::from)),
        (None, manual) => (manual.map(String::from), selected_build.map(String::from)),
    }
}

/// What the shop item set files should hold for the current champ select.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ItemSetTarget {
    Champion(String),
    Clear,
}

fn gameflow_map_id(snapshot: &crate::lcu::LcuSnapshot) -> Option<u64> {
    snapshot
        .gameflow
        .pointer("/map/id")
        .or_else(|| snapshot.gameflow.pointer("/gameData/queue/mapId"))
        .and_then(Value::as_u64)
}

fn overlay_context(ui: &UiRuntime, augment_enabled: bool) -> OverlayContext {
    OverlayContext {
        augment_enabled,
        in_champ_select: ui.in_champ_select,
        in_game: ui.live_in_game || ui.lcu_in_game,
        map_id: ui.map_id,
    }
}

fn item_set_target(
    snapshot: &crate::lcu::LcuSnapshot,
    in_champ_select: bool,
    auto_item_sets: bool,
) -> Option<ItemSetTarget> {
    if !in_champ_select || !auto_item_sets {
        return None;
    }
    let map_id = gameflow_map_id(snapshot)?;
    if map_id != item_sets::ITEM_SET_MAP_ID {
        // Another map: remove our Howling Abyss sets so they do not show up there.
        return Some(ItemSetTarget::Clear);
    }
    extract_champ_select_roster(&snapshot.champ_select)
        .and_then(|roster| roster.me)
        .map(ItemSetTarget::Champion)
}

struct LiveRoster {
    me: Option<String>,
    allies: Vec<String>,
    enemies: Vec<String>,
}

fn extract_champ_select_roster(session: &Value) -> Option<LiveRoster> {
    if session.is_null() {
        return None;
    }
    let local_cell = session.get("localPlayerCellId").and_then(Value::as_i64);
    let my_team = session.get("myTeam").and_then(Value::as_array);
    let their_team = session.get("theirTeam").and_then(Value::as_array);

    let mut me_id: Option<u64> = None;
    let mut allies: Vec<String> = Vec::new();
    let mut enemies: Vec<String> = Vec::new();

    if let Some(team) = my_team {
        if let Some(cell) = local_cell
            && let Some(local_member) = team
                .iter()
                .find(|m| m.get("cellId").and_then(Value::as_i64) == Some(cell))
        {
            let picked = local_member
                .get("championId")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0);
            let intent = local_member
                .get("championPickIntent")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0);
            me_id = picked.or(intent);
        }
        if me_id.is_none()
            && let Some(cell) = local_cell
            && let Some(groups) = session.get("actions").and_then(Value::as_array)
        {
            for group in groups {
                if let Some(actions) = group.as_array() {
                    for action in actions {
                        let is_pick = action
                            .get("type")
                            .and_then(Value::as_str)
                            .is_some_and(|t| t.eq_ignore_ascii_case("pick"));
                        if is_pick
                            && action.get("actorCellId").and_then(Value::as_i64) == Some(cell)
                            && let Some(cid) = action
                                .get("championId")
                                .and_then(Value::as_u64)
                                .filter(|&id| id > 0)
                        {
                            me_id = Some(cid);
                        }
                    }
                }
            }
        }

        if let Some(cid) = me_id {
            allies.push(cid.to_string());
        }
        for member in team {
            let cid = member
                .get("championId")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0)
                .or_else(|| {
                    member
                        .get("championPickIntent")
                        .and_then(Value::as_u64)
                        .filter(|&id| id > 0)
                });
            if let Some(cid) = cid {
                let key = cid.to_string();
                if !allies.contains(&key) {
                    allies.push(key);
                }
            }
        }
    }

    if let Some(team) = their_team {
        for member in team {
            if let Some(cid) = member
                .get("championId")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0)
            {
                let key = cid.to_string();
                if !enemies.contains(&key) {
                    enemies.push(key);
                }
            }
        }
    }

    if me_id.is_none() && allies.is_empty() && enemies.is_empty() {
        return None;
    }

    Some(LiveRoster {
        me: me_id.map(|id| id.to_string()),
        allies,
        enemies,
    })
}

fn extract_champion_key(player: &Value) -> Option<String> {
    player
        .get("rawChampionName")
        .and_then(Value::as_str)
        .and_then(|raw| raw.strip_prefix("game_character_displayname_"))
        .map(String::from)
        .or_else(|| {
            player
                .get("championName")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .filter(|s| !s.trim().is_empty())
}

async fn poll_live_roster(client: &reqwest::Client) -> Option<LiveRoster> {
    let resp = client
        .get("https://127.0.0.1:2999/liveclientdata/allgamedata")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data: Value = resp.json().await.ok()?;
    let active_riot_id = data
        .pointer("/activePlayer/riotId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let active_summoner = data
        .pointer("/activePlayer/summonerName")
        .and_then(Value::as_str)
        .unwrap_or("");

    let players = data.get("allPlayers")?.as_array()?;
    let me_player = players.iter().find(|p| {
        (!active_riot_id.is_empty()
            && p.get("riotId").and_then(Value::as_str) == Some(active_riot_id))
            || (!active_summoner.is_empty()
                && p.get("summonerName").and_then(Value::as_str) == Some(active_summoner))
    });
    let my_team = me_player
        .and_then(|p| p.get("team").and_then(Value::as_str))
        .unwrap_or("ORDER");
    let me = me_player.and_then(extract_champion_key);

    let mut allies: Vec<String> = Vec::new();
    let mut enemies: Vec<String> = Vec::new();
    if let Some(m) = &me {
        allies.push(m.clone());
    }
    for p in players {
        let Some(champ) = extract_champion_key(p) else {
            continue;
        };
        let team = p.get("team").and_then(Value::as_str).unwrap_or("");
        if team == my_team {
            if !allies.iter().any(|c| c.eq_ignore_ascii_case(&champ)) {
                allies.push(champ);
            }
        } else if !enemies.iter().any(|c| c.eq_ignore_ascii_case(&champ)) {
            enemies.push(champ);
        }
    }

    Some(LiveRoster {
        me,
        allies,
        enemies,
    })
}

async fn download_file_with_progress(
    client: &reqwest::Client,
    url: &str,
    dst: &Path,
    label: &str,
    app: &AppHandle,
) -> AppResult<()> {
    use std::io::Write;

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::new("Network", &format!("Cannot download {label}: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::new(
            "Network",
            &format!("HTTP {} downloading {label}", resp.status()),
        ));
    }
    let total = resp.content_length().unwrap_or(0);
    let tmp = dst.with_extension("part");
    let mut file = fs::File::create(&tmp)
        .map_err(|e| AppError::new("Io", &format!("Cannot create {label}: {e}")))?;
    let mut downloaded = 0_u64;
    let mut last_emit = Instant::now();

    let write_res: AppResult<()> = async {
        while let Some(bytes) = resp
            .chunk()
            .await
            .map_err(|e| AppError::new("Network", &format!("Download interrupted: {e}")))?
        {
            file.write_all(&bytes)
                .map_err(|e| AppError::new("Io", &format!("Write failed: {e}")))?;
            downloaded += bytes.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(120) || downloaded == total {
                last_emit = Instant::now();
                let _ = app.emit(
                    "augment-model-progress",
                    ModelDownloadProgress {
                        file: label.into(),
                        downloaded,
                        total,
                    },
                );
            }
        }
        if total > 0 && downloaded != total {
            return Err(AppError::new(
                "Network",
                &format!("Incomplete download for {label}: {downloaded}/{total} bytes"),
            ));
        }
        file.flush()
            .map_err(|e| AppError::new("Io", &format!("Flush failed: {e}")))?;
        Ok(())
    }
    .await;
    drop(file);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(AppError::new(
            "Io",
            &format!("Finalize {label} failed: {e}"),
        ));
    }
    Ok(())
}

fn encode_image_data_url(path: &Path) -> Option<String> {
    use base64::Engine;
    const MAX_PREVIEW_BYTES: u64 = 25 * 1024 * 1024;
    let meta = fs::metadata(path).ok()?;
    if meta.len() > MAX_PREVIEW_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn theme_init_script(app: &AppHandle) -> String {
    let (is_dark_mode, design_theme, appearance_mode) = app.state::<AppState>().theme_config();
    let theme_json = serde_json::to_string(&design_theme).unwrap_or_else(|_| "\"default\"".into());
    let mode_json = serde_json::to_string(&appearance_mode).unwrap_or_else(|_| "null".into());
    format!(
        "window.__LOL_INITIAL_DARK_MODE__ = {is_dark_mode}; window.__LOL_INITIAL_DESIGN_THEME__ = {theme_json}; window.__LOL_INITIAL_APPEARANCE_MODE__ = {mode_json}; window.addEventListener('contextmenu', function(e) {{ e.preventDefault(); }}, true);"
    )
}

fn ensure_overlay_window(app: &AppHandle) -> AppResult<tauri::WebviewWindow> {
    if let Some(existing) = app.get_webview_window(OVERLAY_WINDOW_LABEL) {
        return Ok(existing);
    }
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        OVERLAY_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/augment-overlay".into()),
    )
    .title("Augment Overlay")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .resizable(false)
    .visible(false)
    .inner_size(1280.0, 720.0)
    .initialization_script(theme_init_script(app));

    builder
        .build()
        .map_err(|e| AppError::new("Io", &format!("Cannot create overlay window: {e}")))
}

fn apply_overlay_native_flags(
    window: &tauri::WebviewWindow,
    click_through: bool,
    exclude_from_capture: bool,
    no_activate: bool,
) {
    let _ = window.set_ignore_cursor_events(click_through);
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        configure_overlay_hwnd(
            hwnd.0 as isize,
            click_through,
            exclude_from_capture,
            no_activate,
        );
    }
}

/// Shows an augment window without activating it, so the game keeps the foreground.
/// Must run on the main thread.
fn show_window_without_activation(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        show_window_no_activate(hwnd.0 as isize);
        return;
    }
    let _ = window.show();
}

/// Hides a window shown by either `show_window_without_activation` (native, which Tauri's
/// visibility state does not track) or Tauri's own `show()`. Must run on the main thread.
fn hide_window_fully(window: &tauri::WebviewWindow) {
    let _ = window.hide();
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        hide_window_native(hwnd.0 as isize);
    }
}

fn show_overlay_over_game(
    app: &AppHandle,
    rect: GameWindowRect,
    click_through: bool,
    exclude_from_capture: bool,
    snap: &AugmentRecommendationSnapshot,
) -> AppResult<()> {
    let handle = app.clone();
    let payload = snap.clone();
    app.run_on_main_thread(move || {
        if let Ok(window) = ensure_overlay_window(&handle) {
            let _ = window.set_position(PhysicalPosition::new(rect.left, rect.top));
            let _ = window.set_size(PhysicalSize::new(rect.width, rect.height));
            apply_overlay_native_flags(&window, click_through, exclude_from_capture, true);
            show_window_without_activation(&window);
            let _ = window.emit("augment-state-changed", &payload);
        }
    })
    .map_err(|_| AppError::new("Io", "Cannot display augment overlay"))
}

fn show_overlay_for_preview(
    app: &AppHandle,
    exclude_from_capture: bool,
    snap: &AugmentRecommendationSnapshot,
) -> AppResult<()> {
    let handle = app.clone();
    let payload = snap.clone();
    app.run_on_main_thread(move || {
        if let Ok(window) = ensure_overlay_window(&handle) {
            let monitor = handle
                .get_webview_window("main")
                .and_then(|w| w.current_monitor().ok().flatten())
                .or_else(|| window.current_monitor().ok().flatten())
                .or_else(|| window.primary_monitor().ok().flatten());
            if let Some(m) = monitor {
                let pos = m.position();
                let size = m.size();
                let _ = window.set_position(PhysicalPosition::new(pos.x, pos.y));
                let _ = window.set_size(PhysicalSize::new(size.width, size.height));
            } else {
                let _ = window.set_position(PhysicalPosition::new(0, 0));
                let _ = window.set_size(PhysicalSize::new(1920, 1080));
            }
            // Preview mode is interactive & focusable so Escape or the close button exits immediately.
            apply_overlay_native_flags(&window, false, exclude_from_capture, false);
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit("augment-state-changed", &payload);
        }
    })
    .map_err(|_| AppError::new("Io", "Cannot preview augment overlay"))
}

pub fn hide_overlay(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(OVERLAY_WINDOW_LABEL) {
            hide_window_fully(&window);
        }
    });
}

fn ensure_guide_window(app: &AppHandle) -> AppResult<tauri::WebviewWindow> {
    if let Some(existing) = app.get_webview_window(GUIDE_WINDOW_LABEL) {
        return Ok(existing);
    }
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        GUIDE_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/augment-guide".into()),
    )
    .title("Augment Guide")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .resizable(false)
    .visible(false)
    .inner_size(372.0, 760.0)
    .initialization_script(theme_init_script(app));

    builder
        .build()
        .map_err(|e| AppError::new("Io", &format!("Cannot create guide window: {e}")))
}

fn show_guide_window(
    app: &AppHandle,
    game_rect: Option<GameWindowRect>,
    collapsed: bool,
    saved_pos: Option<(i32, i32)>,
    exclude_from_capture: bool,
    last_expanded_pos: Arc<std::sync::Mutex<Option<(i32, i32)>>>,
    activate: bool,
) -> AppResult<()> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Ok(window) = ensure_guide_window(&handle) {
            let scale = window.scale_factor().unwrap_or(1.0);
            let monitor_area = window
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| window.primary_monitor().ok().flatten())
                .map(|m| {
                    let a = m.work_area();
                    (
                        a.position.x,
                        a.position.y,
                        a.size.width as i32,
                        a.size.height as i32,
                    )
                })
                .unwrap_or((0, 0, 1920, 1040));

            let (default_left, default_top, target_h) = if let Some(r) = game_rect {
                let avail_h = ((r.height as f64) * 0.86).clamp(520.0, 860.0 * scale);
                let top_offset = ((r.height as f64 - avail_h) * 0.45).max(16.0) as i32;
                (
                    r.left + (10.0 * scale) as i32,
                    r.top + top_offset,
                    avail_h as u32,
                )
            } else {
                let avail_h = ((monitor_area.3 as f64) * 0.84).clamp(520.0, 860.0 * scale);
                let top_offset = ((monitor_area.3 as f64 - avail_h) * 0.45).max(20.0) as i32;
                (
                    monitor_area.0 + (10.0 * scale) as i32,
                    monitor_area.1 + top_offset,
                    avail_h as u32,
                )
            };

            if collapsed {
                let icon_px = (48.0 * scale).round() as u32;
                let (x, y) = saved_pos.unwrap_or_else(|| {
                    let y0 = if let Some(r) = game_rect {
                        r.top + ((r.height as f64) * 0.24) as i32
                    } else {
                        default_top + (80.0 * scale) as i32
                    };
                    (default_left, y0)
                });
                let max_x = (monitor_area.0 + monitor_area.2 - icon_px as i32).max(monitor_area.0);
                let max_y = (monitor_area.1 + monitor_area.3 - icon_px as i32).max(monitor_area.1);
                let cx = x.clamp(monitor_area.0, max_x);
                let cy = y.clamp(monitor_area.1, max_y);
                let _ = window.set_size(PhysicalSize::new(icon_px, icon_px));
                let _ = window.set_position(PhysicalPosition::new(cx, cy));
            } else {
                let drawer_w = (392.0 * scale).round() as u32;
                let (base_x, base_y) = saved_pos.unwrap_or((default_left, default_top));
                let max_x = (monitor_area.0 + monitor_area.2 - drawer_w as i32).max(monitor_area.0);
                let max_y = (monitor_area.1 + monitor_area.3 - target_h as i32).max(monitor_area.1);
                let ex = base_x.clamp(monitor_area.0, max_x);
                let ey = base_y.clamp(monitor_area.1, max_y);
                let _ = window.set_size(PhysicalSize::new(drawer_w, target_h));
                let _ = window.set_position(PhysicalPosition::new(ex, ey));
                let actual = window
                    .outer_position()
                    .map(|p| (p.x, p.y))
                    .unwrap_or((ex, ey));
                if let Ok(mut guard) = last_expanded_pos.lock() {
                    *guard = Some(actual);
                }
            }
            apply_overlay_native_flags(&window, false, exclude_from_capture, true);
            if activate {
                let _ = window.show();
                let _ = window.set_focus();
            } else {
                show_window_without_activation(&window);
            }
        }
    })
    .map_err(|_| AppError::new("Io", "Cannot display hero guide window"))
}

pub fn hide_guide_window(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(GUIDE_WINDOW_LABEL) {
            hide_window_fully(&window);
        }
    });
}

fn guard_augment_window(window: &tauri::WebviewWindow) -> AppResult<()> {
    if matches!(
        window.label(),
        "main" | OVERLAY_WINDOW_LABEL | GUIDE_WINDOW_LABEL
    ) {
        Ok(())
    } else {
        Err(AppError::new("Unauthorized", "Unknown window"))
    }
}

fn guard_guide_or_main(window: &tauri::WebviewWindow) -> AppResult<()> {
    if matches!(window.label(), "main" | GUIDE_WINDOW_LABEL) {
        Ok(())
    } else {
        Err(AppError::new("Unauthorized", "Main or guide window only"))
    }
}

fn guard_main_window(window: &tauri::WebviewWindow) -> AppResult<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err(AppError::new("Unauthorized", "Main window only"))
    }
}

#[tauri::command]
pub async fn get_augment_status(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<AugmentServiceStatus> {
    guard_augment_window(&window)?;
    Ok(state.augment.status(window.app_handle()).await)
}

#[tauri::command]
pub async fn get_augment_snapshot(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Option<AugmentRecommendationSnapshot>> {
    guard_augment_window(&window)?;
    Ok(state.augment.last_snapshot().await)
}

#[tauri::command]
pub async fn set_augment_enabled(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_main_window(&window)?;
    state
        .augment
        .set_enabled(window.app_handle(), enabled)
        .await
}

#[tauri::command]
pub async fn set_augment_champion(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    champion: Option<String>,
) -> AppResult<AugmentServiceStatus> {
    guard_guide_or_main(&window)?;
    state
        .augment
        .set_manual_champion(window.app_handle(), champion)
        .await
}

#[tauri::command]
pub async fn get_augment_hero_guide(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    champion: Option<String>,
) -> AppResult<HeroGuidePayload> {
    guard_guide_or_main(&window)?;
    state
        .augment
        .get_hero_guide(window.app_handle(), champion.as_deref())
        .await
}

#[tauri::command]
pub async fn set_augment_selected_build(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    build_key: Option<String>,
) -> AppResult<AugmentServiceStatus> {
    guard_guide_or_main(&window)?;
    state
        .augment
        .set_selected_build(window.app_handle(), build_key)
        .await
}

#[tauri::command]
pub async fn set_augment_guide_window(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    visible: bool,
    collapsed: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_guide_or_main(&window)?;
    let is_manual_toggle = window.label() == "main";
    let effective_visible = if is_manual_toggle { visible } else { true };
    state
        .augment
        .set_guide_window(
            window.app_handle(),
            effective_visible,
            collapsed,
            is_manual_toggle,
        )
        .await
}

#[tauri::command]
pub async fn set_augment_guide_opacity(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    opacity: f32,
) -> AppResult<AugmentServiceStatus> {
    guard_guide_or_main(&window)?;
    state
        .augment
        .set_guide_opacity(window.app_handle(), opacity)
        .await
}

#[tauri::command]
pub async fn set_augment_exclude_capture(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    exclude: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_main_window(&window)?;
    state
        .augment
        .set_exclude_from_capture(window.app_handle(), exclude)
        .await
}

#[tauri::command]
pub async fn set_augment_show_guide_in_champ_select(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    show: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_main_window(&window)?;
    state
        .augment
        .set_show_guide_in_champ_select(window.app_handle(), show)
        .await
}

#[tauri::command]
pub async fn set_augment_auto_item_sets(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    on: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_main_window(&window)?;
    state
        .augment
        .set_auto_item_sets(window.app_handle(), on)
        .await
}

#[tauri::command]
pub async fn set_augment_click_through(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    click_through: bool,
) -> AppResult<AugmentServiceStatus> {
    guard_augment_window(&window)?;
    state
        .augment
        .set_click_through(window.app_handle(), click_through)
        .await
}

#[tauri::command]
pub async fn hide_augment_overlay(window: tauri::WebviewWindow) -> AppResult<()> {
    guard_augment_window(&window)?;
    hide_overlay(window.app_handle());
    Ok(())
}

#[tauri::command]
pub async fn download_augment_model(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<AugmentServiceStatus> {
    guard_main_window(&window)?;
    let _ = state
        .augment
        .ensure_model_downloaded(window.app_handle())
        .await?;
    Ok(state.augment.status(window.app_handle()).await)
}

#[tauri::command]
pub async fn list_augment_heroes(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<HeroIndexSummary>> {
    guard_guide_or_main(&window)?;
    state.augment.list_heroes(window.app_handle()).await
}

#[tauri::command]
pub async fn pick_augment_image_file(window: tauri::WebviewWindow) -> AppResult<Option<String>> {
    guard_main_window(&window)?;
    #[cfg(windows)]
    let owner = window.hwnd().ok().map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(windows))]
    let owner = 0_isize;
    tokio::task::spawn_blocking(move || pick_image_file_dialog(owner))
        .await
        .map_err(|_| AppError::new("Internal", "File dialog task interrupted"))
}

#[tauri::command]
pub async fn recognize_augment_image(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    image_path: String,
    champion: Option<String>,
    show_overlay: Option<bool>,
) -> AppResult<AugmentRecommendationSnapshot> {
    guard_main_window(&window)?;
    let path = PathBuf::from(image_path.trim());
    if !path.is_file() {
        return Err(AppError::new("InvalidInput", "Image file does not exist"));
    }
    state
        .augment
        .recognize_image_file(
            window.app_handle(),
            &path,
            champion.as_deref(),
            show_overlay.unwrap_or(false),
        )
        .await
}

#[tauri::command]
pub async fn preview_sample_augment_image(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    champion: Option<String>,
    show_overlay: Option<bool>,
) -> AppResult<AugmentRecommendationSnapshot> {
    guard_main_window(&window)?;
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../testdata/augment-ocr/zh-tw-prismatic-3cards.jpg");
    if !sample.is_file() {
        return Err(AppError::new(
            "Unavailable",
            "Sample screenshot is not present",
        ));
    }
    state
        .augment
        .recognize_image_file(
            window.app_handle(),
            &sample,
            champion.as_deref().or(Some("akali")),
            show_overlay.unwrap_or(true),
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_follows_own_champion_while_guide_browses_another() {
        let q = |o, d, m, b| ocr_hero_query(o, d, m, b);
        let own = |c: &str, b: Option<&str>| (Some(c.to_string()), b.map(String::from));
        // Browsing a teammate in the guide: cards stay on our champion, teammate's tab ignored.
        assert_eq!(
            q(None, Some("96"), Some("jinx"), Some("crit")),
            own("96", None)
        );
        // Following our own champion: the picked build tab applies.
        assert_eq!(q(None, Some("96"), None, Some("ap")), own("96", Some("ap")));
        // Nothing detected (testing outside a match): the manual pick is used.
        assert_eq!(
            q(None, None, Some("jinx"), Some("crit")),
            own("jinx", Some("crit"))
        );
        assert_eq!(q(None, None, None, None), (None, None));
        // An explicit test-image champion always wins.
        assert_eq!(
            q(Some("ahri"), Some("96"), Some("jinx"), None),
            own("ahri", None)
        );
    }

    #[test]
    fn preferences_round_trip_and_clamp_opacity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("augment/preferences.json");
        let defaults = load_preferences(&path);
        assert!(!defaults.enabled);
        assert!(defaults.click_through);
        assert!(!defaults.exclude_from_capture);
        assert!(defaults.show_guide_in_champ_select);
        assert!(defaults.auto_item_sets);
        assert!((defaults.guide_opacity - 0.85).abs() < 1e-6);

        let custom = AugmentPreferences {
            enabled: true,
            click_through: false,
            exclude_from_capture: true,
            show_guide_in_champ_select: false,
            auto_item_sets: false,
            guide_opacity: 2.5,
        };
        write_preferences(&path, &custom);
        let loaded = load_preferences(&path);
        assert!(loaded.enabled);
        assert!(!loaded.click_through);
        assert!(loaded.exclude_from_capture);
        assert!(!loaded.show_guide_in_champ_select);
        assert!(!loaded.auto_item_sets);
        assert!((loaded.guide_opacity - 1.0).abs() < 1e-6);
    }

    #[tokio::test]
    async fn end_to_end_real_screenshot_ocr_and_zh_tw_to_haidou_translation() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/augment-ocr");
        let img_path = root.join("zh-tw-prismatic-3cards.jpg");
        let model_path = root.join("models/ppocrv5_mobile_rec.onnx");
        let yml_path = root.join("models/ppocrv5_mobile_rec.yml");
        if !img_path.is_file() || !model_path.is_file() || !yml_path.is_file() {
            return;
        }

        let img = image::open(&img_path).unwrap().to_rgb8();
        let layout = detect_card_layout_gate(&img, img.width(), img.height(), 0).unwrap();
        assert_eq!(layout, CardLayout::Three);

        let rects = title_rects(img.width(), img.height(), layout, 0);
        let crops: Vec<RgbImage> = rects.iter().map(|&r| crop_rgb(&img, r)).collect();

        let mut ocr = OnnxRecEngine::load(&model_path, &yml_path).unwrap();
        let batch = ocr.recognize_batch(&crops).unwrap();
        assert_eq!(batch.predictions.len(), 3);

        // Fetch live CommunityDragon zh_TW + Haidou data into a temp cache to verify full end-to-end mapping!
        let tmp = tempfile::tempdir().unwrap();
        let client = reqwest::Client::builder()
            .user_agent("lol-auto-accept-test/1.0")
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap();
        let dict = match AugmentDictionary::load_or_fetch(tmp.path(), &client).await {
            Ok(d) => d,
            Err(_) => return, // Skip network assertions if offline
        };
        let mut store = HaidouDataStore::new(tmp.path().join("haidou"), client);
        let pairs: Vec<(String, f32)> = batch
            .predictions
            .iter()
            .map(|p| (p.text.clone(), p.confidence))
            .collect();
        let boxes = card_boxes(img.width(), img.height(), layout);
        let timing = TimingInfo {
            capture_ms: 0.0,
            ocr_ms: batch.elapsed_ms,
            match_ms: 0.0,
            total_ms: batch.elapsed_ms,
            model_name: ocr.model_name().into(),
        };
        let snap = store
            .build_recommendations(Some("akali"), None, &pairs, &boxes, &dict, timing)
            .await
            .unwrap();

        assert!(snap.active);
        let hero = snap.hero.as_ref().unwrap();
        assert_eq!(hero.slug, "akali");
        assert_eq!(hero.zh_tw_name, "阿卡莉");

        // Card 0: 觸發地獄火狂襲 -> ID 2005 (CN: 扳机炼狱)
        let c0 = snap.cards[0].matched.as_ref().unwrap();
        assert_eq!(c0.id, 2005);
        assert_eq!(c0.zh_tw_name, "觸發地獄火狂襲");
        assert_eq!(c0.cn_name.as_deref(), Some("扳机炼狱"));
        assert!(snap.cards[0].win_rate.is_some());

        // Card 1: 巨人 -> ID 1041 (CN: 歌利亚巨人), best pick for Akali among these 3!
        let c1 = snap.cards[1].matched.as_ref().unwrap();
        assert_eq!(c1.id, 1041);
        assert_eq!(c1.zh_tw_name, "巨人");
        assert_eq!(c1.cn_name.as_deref(), Some("歌利亚巨人"));
        assert!(snap.cards[1].is_best_pick);

        // Card 2: 終極革新 (OCR '终極革新') -> ID 1088 (CN: 终极刷新)
        let c2 = snap.cards[2].matched.as_ref().unwrap();
        assert_eq!(c2.id, 1088);
        assert_eq!(c2.zh_tw_name, "終極革新");
        assert_eq!(c2.cn_name.as_deref(), Some("终极刷新"));

        eprintln!(
            "E2E OK ({:.1}ms OCR): [{}] {} ({:.1}% WR, Tier {}) | [{}] {} ({:.1}% WR, Tier {}) | [{}] {} ({:.1}% WR, Tier {})",
            snap.timing.ocr_ms,
            c0.id,
            c0.zh_tw_name,
            snap.cards[0].win_rate.unwrap_or(0.0) * 100.0,
            snap.cards[0].tier,
            c1.id,
            c1.zh_tw_name,
            snap.cards[1].win_rate.unwrap_or(0.0) * 100.0,
            snap.cards[1].tier,
            c2.id,
            c2.zh_tw_name,
            snap.cards[2].win_rate.unwrap_or(0.0) * 100.0,
            snap.cards[2].tier,
        );
    }

    #[tokio::test]
    async fn end_to_end_real_4card_screenshot_ocr_and_caitlyn_guide() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/augment-ocr");
        let img_path = root.join("zh-tw-prismatic-4cards.jpg");
        let model_path = root.join("models/ppocrv5_mobile_rec.onnx");
        let yml_path = root.join("models/ppocrv5_mobile_rec.yml");
        if !img_path.is_file() || !model_path.is_file() || !yml_path.is_file() {
            return;
        }

        let img = image::open(&img_path).unwrap().to_rgb8();
        let layout = detect_card_layout_gate(&img, img.width(), img.height(), 0).unwrap();
        assert_eq!(layout, CardLayout::Four);

        let rects = title_rects(img.width(), img.height(), layout, 0);
        let crops: Vec<RgbImage> = rects.iter().map(|&r| crop_rgb(&img, r)).collect();

        let mut ocr = OnnxRecEngine::load(&model_path, &yml_path).unwrap();
        let batch = ocr.recognize_batch(&crops).unwrap();
        assert_eq!(batch.predictions.len(), 4);

        let tmp = tempfile::tempdir().unwrap();
        let client = reqwest::Client::builder()
            .user_agent("lol-auto-accept-test/1.0")
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap();
        let dict = match AugmentDictionary::load_or_fetch(tmp.path(), &client).await {
            Ok(d) => d,
            Err(_) => return,
        };
        let mut store = HaidouDataStore::new(tmp.path().join("haidou"), client);
        let pairs: Vec<(String, f32)> = batch
            .predictions
            .iter()
            .map(|p| (p.text.clone(), p.confidence))
            .collect();
        let boxes = card_boxes(img.width(), img.height(), layout);
        let timing = TimingInfo {
            capture_ms: 0.0,
            ocr_ms: batch.elapsed_ms,
            match_ms: 0.0,
            total_ms: batch.elapsed_ms,
            model_name: ocr.model_name().into(),
        };
        let snap = store
            .build_recommendations(Some("jinx"), None, &pairs, &boxes, &dict, timing)
            .await
            .unwrap();
        assert!(snap.active);
        let expected_names = ["黃金撕裂", "戰爭交響曲", "三度傷害", "玻璃大砲"];
        for (i, exp) in expected_names.iter().enumerate() {
            let m = snap.cards[i].matched.as_ref().unwrap_or_else(|| {
                panic!("Card {i} unmatched (raw='{}')", snap.cards[i].raw_ocr_text)
            });
            assert_eq!(
                m.zh_tw_name, *exp,
                "Card {i} raw='{}' matched '{}'",
                snap.cards[i].raw_ocr_text, m.zh_tw_name
            );
        }

        // Also verify full Caitlyn hero guide payload (builds, localized zh_TW items, special plays, combinations).
        let guide = store
            .build_hero_guide("caitlyn", None, &dict)
            .await
            .unwrap();
        assert_eq!(guide.hero.zh_tw_name, "凱特琳");
        assert!(!guide.summoner_spells.is_empty());
        assert!(guide.builds.len() >= 2);
        assert!(!guide.builds[0].starter_items.is_empty());
        assert!(!guide.builds[0].recommended_items.is_empty());
        assert!(!guide.builds[0].augments.is_empty());
        assert!(!guide.special_plays.is_empty());
        assert!(!guide.combinations.is_empty());
        eprintln!(
            "4-CARD E2E OK ({:.1}ms OCR): {:?} | Caitlyn builds={}, specialPlays={}, combos={}",
            snap.timing.ocr_ms,
            snap.cards
                .iter()
                .map(|c| c
                    .matched
                    .as_ref()
                    .map(|m| m.zh_tw_name.as_str())
                    .unwrap_or("?"))
                .collect::<Vec<_>>(),
            guide.builds.len(),
            guide.special_plays.len(),
            guide.combinations.len()
        );
    }
}
