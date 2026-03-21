export const params = new URLSearchParams(window.location.search);
export const mode = params.get('mode') === 'sidecar' ? 'sidecar' : 'full';
export const fixedSessionId = params.get('session');

export const THEME_STORAGE_KEY = 'terminal-math-preview.theme';
export const THEME_ORDER = ['system', 'dark', 'light'];
export const FORMULA_ORDER_STORAGE_KEY = 'terminal-math-preview.formula-order';
export const FORMULA_ORDER_OPTIONS = ['newest', 'oldest'];
export const PIN_STORAGE_KEY = 'terminal-math-preview.sidecar-pinned';

export const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
export const nativeWindowBridge = window.webkit?.messageHandlers?.termathWindow ?? null;
