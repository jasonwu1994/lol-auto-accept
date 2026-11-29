const STORAGE_KEY = 'lol-auto-accept-dev-mode';
const EVENT_NAME = 'lol-dev-mode-changed';

export function isDevModeEnabled() {
  if (typeof window === 'undefined') return false;
  try {
    return window.localStorage?.getItem(STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

export function setDevModeEnabled(enabled) {
  const next = Boolean(enabled);
  if (typeof window === 'undefined') return next;
  try {
    if (next) {
      window.localStorage?.setItem(STORAGE_KEY, '1');
    } else {
      window.localStorage?.removeItem(STORAGE_KEY);
    }
  } catch {
    // Ignore storage quota or sandbox restrictions.
  }
  window.dispatchEvent(new CustomEvent(EVENT_NAME, {detail: next}));
  return next;
}

export function subscribeDevMode(callback) {
  if (typeof window === 'undefined') return () => {};
  const onEvent = event => callback(Boolean(event.detail));
  const onStorage = event => {
    if (event.key === STORAGE_KEY) callback(event.newValue === '1');
  };
  window.addEventListener(EVENT_NAME, onEvent);
  window.addEventListener('storage', onStorage);
  return () => {
    window.removeEventListener(EVENT_NAME, onEvent);
    window.removeEventListener('storage', onStorage);
  };
}
