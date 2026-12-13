/**
 * Floating-window panels. Each one mirrors a main-window page and is switched on or off by
 * the user; the order is the tab order. The backend keeps the same list (src-tauri
 * src/overlay.rs) and says which panels have content right now.
 */
export type OverlayPanelId = 'augment' | 'duo' | 'aram' | 'recent';

export interface OverlayPanelSetting {
  id: string;
  enabled: boolean;
}

export interface OverlayConfig {
  enabled: boolean;
  panels: OverlayPanelSetting[];
}

export interface OverlayPanelMeta {
  id: OverlayPanelId;
  /** i18n key of the tab name. */
  labelKey: string;
  /** i18n key of when the panel has content. */
  whenKey: string;
  /** The main-window page it mirrors. */
  route: string;
}

export const OVERLAY_PANELS: readonly OverlayPanelMeta[] = Object.freeze([
  {id: 'augment', labelKey: 'overlay.panels.augment', whenKey: 'overlay.when.augment', route: '/main'},
  {id: 'duo', labelKey: 'overlay.panels.duo', whenKey: 'overlay.when.duo', route: '/duo'},
  {id: 'aram', labelKey: 'overlay.panels.aram', whenKey: 'overlay.when.aram', route: '/aram'},
  {id: 'recent', labelKey: 'overlay.panels.recent', whenKey: 'overlay.when.recent', route: '/recentPlayers'},
]);

const PANEL_IDS = OVERLAY_PANELS.map(panel => panel.id);

export const DEFAULT_OVERLAY_CONFIG: OverlayConfig = Object.freeze({
  enabled: true,
  panels: PANEL_IDS.map(id => ({id, enabled: true})),
}) as OverlayConfig;

export function panelMeta(id: string): OverlayPanelMeta | undefined {
  return OVERLAY_PANELS.find(panel => panel.id === id);
}

/** Mirrors the backend migration: keeps the saved order and choice of known panels, drops
 *  unknown or repeated ones and appends new panels, shown by default. */
export function normalizeOverlayConfig(saved: Partial<OverlayConfig> | null | undefined): OverlayConfig {
  const panels: OverlayPanelSetting[] = [];
  for (const panel of Array.isArray(saved?.panels) ? saved.panels : []) {
    if (PANEL_IDS.includes(panel?.id as OverlayPanelId) && !panels.some(p => p.id === panel.id)) {
      panels.push({id: panel.id, enabled: panel.enabled !== false});
    }
  }
  for (const id of PANEL_IDS) {
    if (!panels.some(p => p.id === id)) panels.push({id, enabled: true});
  }
  return {enabled: saved?.enabled !== false, panels};
}

export function setPanelEnabled(config: OverlayConfig, id: string, enabled: boolean): OverlayConfig {
  const current = normalizeOverlayConfig(config);
  return {...current, panels: current.panels.map(p => (p.id === id ? {...p, enabled} : p))};
}

export function isPanelEnabled(config: OverlayConfig | null | undefined, id: string): boolean {
  const current = normalizeOverlayConfig(config);
  return current.enabled && current.panels.some(p => p.id === id && p.enabled);
}

/** Moves a panel to a place in the tab order (where a drag dropped it). */
export function movePanel(config: OverlayConfig, id: string, to: number): OverlayConfig {
  const current = normalizeOverlayConfig(config);
  const from = current.panels.findIndex(p => p.id === id);
  if (from < 0 || from === to || to < 0 || to >= current.panels.length) return current;
  const panels = [...current.panels];
  const [moved] = panels.splice(from, 1);
  panels.splice(to, 0, moved);
  return {...current, panels};
}

/**
 * The tabs the window shows, in the user's order: enabled panels with content. A window the
 * user opened from the main app shows every enabled panel, so they can browse outside a game.
 */
export function visiblePanels(
  config: OverlayConfig | null | undefined,
  available: readonly string[] | null | undefined,
  manualOpen: boolean,
): OverlayPanelId[] {
  const current = normalizeOverlayConfig(config);
  const has = new Set(available ?? []);
  return current.panels
    .filter(p => p.enabled && (manualOpen || has.has(p.id)))
    .map(p => p.id as OverlayPanelId);
}

/** Keeps the tab the user picked while it is still shown, otherwise the first one. */
export function resolveActivePanel(
  visible: readonly OverlayPanelId[],
  preferred: string | null | undefined,
): OverlayPanelId | null {
  if (preferred && visible.includes(preferred as OverlayPanelId)) return preferred as OverlayPanelId;
  return visible[0] ?? null;
}
