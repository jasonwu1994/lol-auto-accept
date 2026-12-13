import React, {useCallback, useEffect, useRef, useState, useSyncExternalStore} from 'react';
import {flushSync} from 'react-dom';
import {useSelector} from 'react-redux';
import {useTranslation} from 'react-i18next';
import {getCurrentWindow} from '@tauri-apps/api/window';
import {AimOutlined, BulbOutlined, HistoryOutlined, TeamOutlined} from '@ant-design/icons';
import {augmentApi} from '../augment-ocr/api';
import type {AugmentServiceStatus} from '../augment-ocr/types';
import AugmentGuidePanel from '../augment-ocr/AugmentGuidePanel';
import {desktop, reportError} from '../../desktop/tauri';
import {applySnapshot} from '../../desktop/storeBridge';
import ApiUtils from '../../api/api-utils';
import {championIconStore} from '../../api/championIcons';
import {useRosterRecovery} from '../../hooks/useCurrentRoster';
import ErrorBoundary from '../../components/error/ErrorBoundary';
import DuoPanel from './panels/DuoPanel';
import AramPanel from './panels/AramPanel';
import RecentPanel from './panels/RecentPanel';
import RecentTabBadge from './panels/RecentTabBadge';
import {panelMeta, resolveActivePanel, visiblePanels, type OverlayConfig, type OverlayPanelId} from './panels';
import logo from '../../resources/logo.png';
import '../augment-ocr/augment-ocr.css';
import './overlay.css';

const OPACITY_STORAGE_KEY = 'lol-augment-guide-opacity';
const ACTIVE_PANEL_STORAGE_KEY = 'lol-overlay-active-panel';

interface PanelProps {
  status: AugmentServiceStatus | null;
}

const PANEL_VIEWS: Record<OverlayPanelId, React.ComponentType<PanelProps>> = {
  augment: AugmentGuidePanel,
  duo: DuoPanel,
  aram: AramPanel,
  recent: RecentPanel,
};

const PANEL_ICONS: Record<OverlayPanelId, React.ReactNode> = {
  augment: <BulbOutlined aria-hidden="true" />,
  duo: <TeamOutlined aria-hidden="true" />,
  aram: <AimOutlined aria-hidden="true" />,
  recent: <HistoryOutlined aria-hidden="true" />,
};

function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStored(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage is only a convenience here.
  }
}

function readSavedOpacity(): number {
  const parsed = Number.parseFloat(readStored(OPACITY_STORAGE_KEY) ?? '');
  return Number.isNaN(parsed) ? 0.85 : Math.min(1, Math.max(0.25, parsed));
}

function useChampionIcon(championId: number): string {
  const subscribe = useCallback(
    (listener: () => void) => championIconStore.subscribe(championId, listener),
    [championId],
  );
  return useSyncExternalStore(subscribe, () => championIconStore.read(championId), () => '');
}

/**
 * Root of the floating in-game window (`augment-guide`): the panels the user picked in the
 * main window, as tabs. It shares the game state with the main window through the same
 * snapshots, and owns the window chrome (collapse, opacity, dragging).
 */
export default function OverlayApp() {
  const {t} = useTranslation();
  const [status, setStatus] = useState<AugmentServiceStatus | null>(null);
  const [opacity, setOpacity] = useState<number>(readSavedOpacity);
  const [preferred, setPreferred] = useState<string | null>(() => readStored(ACTIVE_PANEL_STORAGE_KEY));
  const [visited, setVisited] = useState<ReadonlySet<string>>(() => new Set());
  // Set while a collapse/expand request is in flight, so the content switches before the
  // backend resizes the window instead of after the status round-trip.
  const [collapsedOverride, setCollapsedOverride] = useState<boolean | null>(null);
  const dragStateRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    dragged: boolean;
    timer: ReturnType<typeof setTimeout> | null;
  } | null>(null);

  const overlay = useSelector((state: {ConfigReducer: {overlay?: OverlayConfig}}) => state.ConfigReducer.overlay);
  const ownChampionId = useSelector(
    (state: {GameReducer: {myTeam?: Array<{isSelf?: boolean; championId?: number}>}}) =>
      state.GameReducer.myTeam?.find(player => player.isSelf)?.championId ?? 0,
  );
  const ownChampionIcon = useChampionIcon(ownChampionId);

  useRosterRecovery();

  useEffect(() => {
    document.documentElement.classList.add('augment-overlay-mode');
    const blockContextMenu = (e: MouseEvent) => e.preventDefault();
    window.addEventListener('contextmenu', blockContextMenu, true);
    let disposed = false;
    let stopStatus = () => {};
    let stopSnapshot = () => {};
    const acceptStatus = (st: AugmentServiceStatus) => {
      if (disposed) return;
      setStatus(st);
      if (typeof st.guideOpacity === 'number' && !Number.isNaN(st.guideOpacity)) setOpacity(st.guideOpacity);
    };

    // Status first, so collapse and opacity respond before any game data arrives.
    augmentApi.getStatus().then(acceptStatus).catch(() => {});
    augmentApi
      .listenStatus(acceptStatus)
      .then(stop => (disposed ? stop() : (stopStatus = stop)))
      .catch(() => {});
    desktop
      .subscribe(value => {
        if (!disposed) applySnapshot(value, {mainWindow: false});
      })
      .then(stop => {
        if (disposed) {
          stop();
          return;
        }
        stopSnapshot = stop;
        Promise.all([ApiUtils.getAllChampionsByCache('zh_TW'), ApiUtils.getAllChampionsByCache('en_US')]).catch(reportError);
      })
      .catch(() => {});

    return () => {
      disposed = true;
      stopStatus();
      stopSnapshot();
      window.removeEventListener('contextmenu', blockContextMenu, true);
      document.documentElement.classList.remove('augment-overlay-mode');
    };
  }, []);

  // A failed action (pre-pick, swap, pick) is reported like in the main window, instead of
  // the click silently doing nothing.
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onError = (event: Event) => {
      const detail = (event as CustomEvent<unknown>).detail;
      setNotice(typeof detail === 'string' && detail ? detail : 'Operation failed');
      clearTimeout(timer);
      timer = setTimeout(() => setNotice(null), 4000);
    };
    window.addEventListener('desktop-error', onError);
    return () => {
      window.removeEventListener('desktop-error', onError);
      clearTimeout(timer);
    };
  }, []);

  const visible = visiblePanels(overlay, status?.overlayAvailablePanels, Boolean(status?.guideManualOpen));
  const active = resolveActivePanel(visible, preferred);

  useEffect(() => {
    if (active && !visited.has(active)) setVisited(prev => new Set(prev).add(active));
  }, [active, visited]);

  const collapsed = collapsedOverride ?? status?.guideCollapsed ?? false;

  const selectPanel = (id: OverlayPanelId) => {
    setPreferred(id);
    writeStored(ACTIVE_PANEL_STORAGE_KEY, id);
  };

  const handleToggleCollapse = (nextCollapsed: boolean) => {
    // Commit the new layout first: otherwise the collapsed avatar (sized to the window) is
    // stretched across the expanded window until the new status arrives.
    flushSync(() => setCollapsedOverride(nextCollapsed));
    augmentApi
      .setGuideWindow(true, nextCollapsed)
      .then(setStatus)
      .catch(() => {})
      .finally(() => setCollapsedOverride(null));
  };

  const handleOpacityChange = (nextOpacity: number) => {
    const clamped = Math.min(1, Math.max(0.25, nextOpacity));
    setOpacity(clamped);
    writeStored(OPACITY_STORAGE_KEY, String(clamped));
    augmentApi.setGuideOpacity(clamped).catch(() => {});
  };

  const beginNativeDrag = () => {
    getCurrentWindow()
      .startDragging()
      .catch(() => {});
  };

  const handleCollapsedPointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    const timer = setTimeout(() => {
      if (dragStateRef.current) {
        dragStateRef.current.dragged = true;
        dragStateRef.current.timer = null;
        beginNativeDrag();
      }
    }, 220);
    dragStateRef.current = {pointerId: e.pointerId, startX: e.clientX, startY: e.clientY, dragged: false, timer};
  };

  const handleCollapsedPointerMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragStateRef.current;
    if (!state || state.dragged || state.pointerId !== e.pointerId) return;
    if (Math.hypot(e.clientX - state.startX, e.clientY - state.startY) > 5) {
      if (state.timer) clearTimeout(state.timer);
      state.timer = null;
      state.dragged = true;
      beginNativeDrag();
    }
  };

  const handleCollapsedPointerUp = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragStateRef.current;
    if (!state || state.pointerId !== e.pointerId) return;
    if (state.timer) clearTimeout(state.timer);
    dragStateRef.current = null;
    if (!state.dragged) handleToggleCollapse(false);
  };

  const handleCollapsedPointerCancel = () => {
    if (dragStateRef.current?.timer) clearTimeout(dragStateRef.current.timer);
    dragStateRef.current = null;
  };

  // One opacity for the whole floating element, collapsed or expanded.
  const rootOpacityStyle = {opacity};

  if (collapsed) {
    return (
      <button
        type="button"
        className="guide-collapsed-icon-btn"
        style={rootOpacityStyle}
        title={t('overlay.shell.expand')}
        onPointerDown={handleCollapsedPointerDown}
        onPointerMove={handleCollapsedPointerMove}
        onPointerUp={handleCollapsedPointerUp}
        onPointerCancel={handleCollapsedPointerCancel}
      >
        <img
          className="guide-collapsed-avatar"
          src={ownChampionIcon || logo}
          alt={t('overlay.shell.title')}
          draggable={false}
        />
      </button>
    );
  }

  return (
    <div className="guide-drawer overlay-drawer" style={rootOpacityStyle}>
      <header className="guide-topbar overlay-topbar">
        <nav className="overlay-tabs" role="tablist" aria-label={t('overlay.shell.tabs')}>
          {visible.map(id => {
            const meta = panelMeta(id);
            const label = meta ? t(meta.labelKey) : id;
            const selected = id === active;
            return (
              <button
                type="button"
                role="tab"
                key={id}
                aria-selected={selected}
                title={label}
                className={`overlay-tab${selected ? ' is-active' : ''}`}
                onClick={() => selectPanel(id)}
              >
                {PANEL_ICONS[id]}
                {/* Past two tabs only the active one is labelled, so the bar fits the drawer. */}
                {(selected || visible.length <= 2) && <span className="overlay-tab-label">{label}</span>}
                {/* Tells the user there are players met before without opening the tab. */}
                {id === 'recent' && <RecentTabBadge />}
              </button>
            );
          })}
        </nav>

        <div
          className="overlay-drag-handle"
          onPointerDown={e => {
            if (e.button === 0) beginNativeDrag();
          }}
          title={t('overlay.shell.drag')}
        />

        <div
          className="guide-opacity-control"
          onPointerDown={e => e.stopPropagation()}
          title={t('overlay.shell.opacity', {value: Math.round(opacity * 100)})}
        >
          <input
            type="range"
            className="guide-opacity-slider"
            min={0.25}
            max={1}
            step={0.05}
            value={opacity}
            aria-label={t('overlay.shell.opacityLabel')}
            onChange={e => handleOpacityChange(Number.parseFloat(e.target.value))}
          />
          <span className="guide-opacity-val">{Math.round(opacity * 100)}%</span>
        </div>

        <button
          type="button"
          className="guide-icon-btn"
          title={t('overlay.shell.collapse')}
          onClick={() => handleToggleCollapse(true)}
        >
          ✕
        </button>
      </header>

      <div className="guide-accent-line" />

      {visible.length === 0 ? (
        <div className="overlay-empty" role="status">
          <strong>{t('overlay.shell.emptyTitle')}</strong>
          <span>{t('overlay.shell.emptyHint')}</span>
        </div>
      ) : (
        visible
          .filter(id => id === active || visited.has(id))
          .map(id => {
            const View = PANEL_VIEWS[id];
            return (
              <section key={id} className="overlay-panel" role="tabpanel" hidden={id !== active}>
                <ErrorBoundary>
                  <View status={status} />
                </ErrorBoundary>
              </section>
            );
          })
      )}

      {notice && (
        <div className="overlay-toast" role="alert" onClick={() => setNotice(null)}>
          {notice}
        </div>
      )}
    </div>
  );
}
