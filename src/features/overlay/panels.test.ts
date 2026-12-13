import {describe, expect, it} from 'vitest';
import {
  DEFAULT_OVERLAY_CONFIG,
  isPanelEnabled,
  movePanel,
  normalizeOverlayConfig,
  resolveActivePanel,
  setPanelEnabled,
  visiblePanels,
} from './panels';

describe('overlay panels', () => {
  it('keeps the saved order and appends new panels like the backend', () => {
    const config = normalizeOverlayConfig({
      enabled: false,
      panels: [
        {id: 'aram', enabled: false},
        {id: 'gone', enabled: true},
        {id: 'aram', enabled: true},
        {id: 'augment', enabled: true},
      ],
    });
    expect(config).toEqual({
      enabled: false,
      panels: [
        {id: 'aram', enabled: false},
        {id: 'augment', enabled: true},
        {id: 'duo', enabled: true},
        {id: 'recent', enabled: true},
      ],
    });
    expect(normalizeOverlayConfig(undefined)).toEqual(DEFAULT_OVERLAY_CONFIG);
  });

  it('shows enabled panels with content in the user order', () => {
    const config = movePanel(setPanelEnabled(DEFAULT_OVERLAY_CONFIG, 'augment', false), 'aram', 1);
    expect(config.panels.map(p => p.id)).toEqual(['augment', 'aram', 'duo', 'recent']);
    expect(visiblePanels(config, ['augment', 'duo', 'aram'], false)).toEqual(['aram', 'duo']);
    expect(visiblePanels(config, ['duo'], false)).toEqual(['duo']);
    expect(visiblePanels(config, [], false)).toEqual([]);
  });

  it('shows every enabled panel when opened from the main window', () => {
    const config = setPanelEnabled(DEFAULT_OVERLAY_CONFIG, 'duo', false);
    expect(visiblePanels(config, [], true)).toEqual(['augment', 'aram', 'recent']);
  });

  it('pins a panel only while the window is switched on', () => {
    expect(isPanelEnabled(DEFAULT_OVERLAY_CONFIG, 'duo')).toBe(true);
    expect(isPanelEnabled(setPanelEnabled(DEFAULT_OVERLAY_CONFIG, 'duo', false), 'duo')).toBe(false);
    expect(isPanelEnabled({...DEFAULT_OVERLAY_CONFIG, enabled: false}, 'duo')).toBe(false);
  });

  it('keeps the picked tab while it is shown', () => {
    expect(resolveActivePanel(['duo', 'aram'], 'aram')).toBe('aram');
    expect(resolveActivePanel(['duo'], 'aram')).toBe('duo');
    expect(resolveActivePanel([], 'aram')).toBeNull();
  });

  it('moves a panel to where it was dropped', () => {
    expect(movePanel(DEFAULT_OVERLAY_CONFIG, 'augment', 2).panels.map(p => p.id)).toEqual(['duo', 'aram', 'augment', 'recent']);
    expect(movePanel(DEFAULT_OVERLAY_CONFIG, 'aram', 0).panels.map(p => p.id)).toEqual(['aram', 'augment', 'duo', 'recent']);
  });

  it('does not move past either end', () => {
    expect(movePanel(DEFAULT_OVERLAY_CONFIG, 'augment', -1).panels.map(p => p.id)).toEqual(['augment', 'duo', 'aram', 'recent']);
    expect(movePanel(DEFAULT_OVERLAY_CONFIG, 'aram', 4).panels.map(p => p.id)).toEqual(['augment', 'duo', 'aram', 'recent']);
  });
});
