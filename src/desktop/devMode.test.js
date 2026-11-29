import {describe, expect, it, vi} from 'vitest';
import {isDevModeEnabled, setDevModeEnabled, subscribeDevMode} from './devMode';

describe('devMode persistence and notifications', () => {
  it('defaults off, persists toggles, and notifies subscribers', () => {
    const store = new Map();
    const listeners = new Map();
    const prevWindow = globalThis.window;
    const prevCustomEvent = globalThis.CustomEvent;
    globalThis.CustomEvent = class CustomEvent {
      constructor(type, init = {}) {
        this.type = type;
        this.detail = init.detail;
      }
    };
    globalThis.window = {
      localStorage: {
        getItem: key => (store.has(key) ? store.get(key) : null),
        setItem: (key, val) => store.set(key, String(val)),
        removeItem: key => store.delete(key),
      },
      addEventListener: (name, fn) => {
        if (!listeners.has(name)) listeners.set(name, new Set());
        listeners.get(name).add(fn);
      },
      removeEventListener: (name, fn) => listeners.get(name)?.delete(fn),
      dispatchEvent: evt => {
        for (const fn of listeners.get(evt.type) ?? []) fn(evt);
      },
    };
    try {
      expect(isDevModeEnabled()).toBe(false);
      const seen = [];
      const stop = subscribeDevMode(val => seen.push(val));

      setDevModeEnabled(true);
      expect(isDevModeEnabled()).toBe(true);
      setDevModeEnabled(false);
      expect(isDevModeEnabled()).toBe(false);

      stop();
      setDevModeEnabled(true);
      expect(seen).toEqual([true, false]);
    } finally {
      globalThis.window = prevWindow;
      globalThis.CustomEvent = prevCustomEvent;
    }
  });
});
