import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import type {
  AugmentRecommendationSnapshot,
  AugmentServiceStatus,
  HeroGuidePayload,
  HeroIndexSummary,
  ModelDownloadProgress,
} from './types';

export const augmentApi = {
  getStatus: () => invoke<AugmentServiceStatus>('get_augment_status'),
  getSnapshot: () => invoke<AugmentRecommendationSnapshot | null>('get_augment_snapshot'),
  getHeroGuide: (champion?: string | null) =>
    invoke<HeroGuidePayload>('get_augment_hero_guide', {champion: champion || null}),
  setEnabled: (enabled: boolean) => invoke<AugmentServiceStatus>('set_augment_enabled', {enabled}),
  setChampion: (champion: string | null) =>
    invoke<AugmentServiceStatus>('set_augment_champion', {champion}),
  setSelectedBuild: (buildKey: string | null) =>
    invoke<AugmentServiceStatus>('set_augment_selected_build', {buildKey}),
  setGuideWindow: (visible: boolean, collapsed: boolean) =>
    invoke<AugmentServiceStatus>('set_augment_guide_window', {visible, collapsed}),
  setGuideOpacity: (opacity: number) =>
    invoke<AugmentServiceStatus>('set_augment_guide_opacity', {opacity}),
  setClickThrough: (clickThrough: boolean) =>
    invoke<AugmentServiceStatus>('set_augment_click_through', {clickThrough}),
  setExcludeFromCapture: (exclude: boolean) =>
    invoke<AugmentServiceStatus>('set_augment_exclude_capture', {exclude}),
  setShowGuideInChampSelect: (show: boolean) =>
    invoke<AugmentServiceStatus>('set_augment_show_guide_in_champ_select', {show}),
  setAutoItemSets: (on: boolean) =>
    invoke<AugmentServiceStatus>('set_augment_auto_item_sets', {on}),
  hideOverlay: () => invoke<void>('hide_augment_overlay'),
  downloadModel: () => invoke<AugmentServiceStatus>('download_augment_model'),
  listHeroes: () => invoke<HeroIndexSummary[]>('list_augment_heroes'),
  pickImageFile: () => invoke<string | null>('pick_augment_image_file'),
  recognizeImage: (imagePath: string, champion?: string | null, showOverlay = false) =>
    invoke<AugmentRecommendationSnapshot>('recognize_augment_image', {
      imagePath,
      champion: champion || null,
      showOverlay,
    }),
  previewSample: (champion?: string | null, showOverlay = true) =>
    invoke<AugmentRecommendationSnapshot>('preview_sample_augment_image', {
      champion: champion || null,
      showOverlay,
    }),
  listenSnapshot: (handler: (snap: AugmentRecommendationSnapshot) => void) =>
    listen<AugmentRecommendationSnapshot>('augment-state-changed', event => handler(event.payload)),
  listenStatus: (handler: (status: AugmentServiceStatus) => void) =>
    listen<AugmentServiceStatus>('augment-status-changed', event => handler(event.payload)),
  listenModelProgress: (handler: (progress: ModelDownloadProgress) => void) =>
    listen<ModelDownloadProgress>('augment-model-progress', event => handler(event.payload)),
};
