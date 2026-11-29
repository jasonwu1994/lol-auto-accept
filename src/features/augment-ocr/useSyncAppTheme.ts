import {useEffect} from 'react';
import {listen} from '@tauri-apps/api/event';
import store from '../../redux/store';
import {normalizeDesignTheme} from '../../styles/designThemes';
import type {AugmentServiceStatus} from './types';

interface AppConfigThemePayload {
  config?: {
    isDarkMode?: boolean;
    designTheme?: string;
    appearanceMode?: string | null;
  };
}

let themeSyncRevision = 1;

function applyThemeToStore(patch: {
  designTheme?: string;
  appearanceMode?: string | null;
  isDarkMode?: boolean;
}) {
  const prev = store.getState().ConfigReducer;
  const next = {...prev};
  let changed = false;

  if (patch.designTheme) {
    const normalized = normalizeDesignTheme(patch.designTheme);
    if (next.designTheme !== normalized) {
      next.designTheme = normalized;
      changed = true;
    }
  }
  if (patch.appearanceMode && ['light', 'dark', 'system'].includes(patch.appearanceMode)) {
    if (next.appearanceMode !== patch.appearanceMode) {
      next.appearanceMode = patch.appearanceMode;
      changed = true;
    }
    if (patch.appearanceMode !== 'system') {
      const dark = patch.appearanceMode === 'dark';
      if (next.isDarkMode !== dark) {
        next.isDarkMode = dark;
        changed = true;
      }
    }
  } else if (typeof patch.isDarkMode === 'boolean') {
    const mode = patch.isDarkMode ? 'dark' : 'light';
    if (next.isDarkMode !== patch.isDarkMode || next.appearanceMode !== mode) {
      next.isDarkMode = patch.isDarkMode;
      next.appearanceMode = mode;
      changed = true;
    }
  }

  if (!changed) return;
  // Dispatch `change-config` so secondary floating windows update ThemeProvider
  // locally without triggering configPersistence's main-window-only `update_config` IPC.
  themeSyncRevision += 1;
  store.dispatch({
    type: 'change-config',
    data: next,
    configRevision: themeSyncRevision,
  });
}

/**
 * Keeps secondary floating windows (`augment-guide`, `augment-overlay`) synchronized
 * with the main application's selected HeroUI theme and light/dark appearance mode.
 */
export function useSyncAppTheme(status: AugmentServiceStatus | null) {
  useEffect(() => {
    if (!status) return;
    applyThemeToStore({
      designTheme: status.designTheme,
      appearanceMode: status.appearanceMode,
      isDarkMode: status.isDarkMode,
    });
  }, [status?.designTheme, status?.appearanceMode, status?.isDarkMode]);

  useEffect(() => {
    let disposed = false;
    let unlisten = () => {};
    listen<AppConfigThemePayload>('app-state-changed', event => {
      if (disposed) return;
      const cfg = event.payload?.config;
      if (!cfg) return;
      applyThemeToStore({
        designTheme: cfg.designTheme,
        appearanceMode: cfg.appearanceMode,
        isDarkMode: cfg.isDarkMode,
      });
    })
      .then(stop => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten();
    };
  }, []);
}
