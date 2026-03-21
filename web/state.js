import {
  FORMULA_ORDER_OPTIONS,
  FORMULA_ORDER_STORAGE_KEY,
  PIN_STORAGE_KEY,
  THEME_ORDER,
  THEME_STORAGE_KEY,
  mediaQuery,
  nativeWindowBridge,
  params
} from './config.js';

export function createAppState() {
  return {
    lastMarkdown: '',
    lastMathSignature: '',
    mathJaxReady: false,
    currentFormulaItems: [],
    selectedFormulaId: null,
    frozenFormulaId: null,
    statusOverride: null,
    statusOverrideUntil: 0,
    resolvedSessionId: null,
    themePreference: loadThemePreference(),
    formulaOrder: loadFormulaOrder(),
    pinnedPreference: loadPinnedPreference()
  };
}

function loadThemePreference() {
  const queryTheme = params.get('theme');
  if (THEME_ORDER.includes(queryTheme)) {
    return queryTheme;
  }

  const storedTheme = window.localStorage.getItem(THEME_STORAGE_KEY);
  if (THEME_ORDER.includes(storedTheme)) {
    return storedTheme;
  }

  return 'system';
}

function loadFormulaOrder() {
  const queryOrder = params.get('order');
  if (FORMULA_ORDER_OPTIONS.includes(queryOrder)) {
    return queryOrder;
  }

  const storedOrder = window.localStorage.getItem(FORMULA_ORDER_STORAGE_KEY);
  if (FORMULA_ORDER_OPTIONS.includes(storedOrder)) {
    return storedOrder;
  }

  return 'newest';
}

function loadPinnedPreference() {
  const queryPinned = params.get('pinned');
  if (queryPinned === 'true') {
    return true;
  }
  if (queryPinned === 'false') {
    return false;
  }

  const storedPinned = window.localStorage.getItem(PIN_STORAGE_KEY);
  if (storedPinned === 'true') {
    return true;
  }
  if (storedPinned === 'false') {
    return false;
  }

  return true;
}

export function effectiveThemeFor(preference) {
  if (preference === 'system') {
    return mediaQuery.matches ? 'dark' : 'light';
  }

  return preference;
}

export function applyTheme(state, themeToggle, preference) {
  state.themePreference = THEME_ORDER.includes(preference) ? preference : 'system';
  const effectiveTheme = effectiveThemeFor(state.themePreference);
  document.documentElement.dataset.theme = effectiveTheme;
  document.documentElement.dataset.themePreference = state.themePreference;
  document.documentElement.style.colorScheme = effectiveTheme;
  window.localStorage.setItem(THEME_STORAGE_KEY, state.themePreference);

  if (themeToggle) {
    themeToggle.textContent = `Theme: ${state.themePreference[0].toUpperCase()}${state.themePreference.slice(1)}`;
    themeToggle.title = `Current theme preference: ${state.themePreference}`;
  }
}

export function applyFormulaOrder(state, orderToggle, order) {
  state.formulaOrder = FORMULA_ORDER_OPTIONS.includes(order) ? order : 'newest';
  window.localStorage.setItem(FORMULA_ORDER_STORAGE_KEY, state.formulaOrder);

  if (orderToggle) {
    const label = state.formulaOrder === 'newest' ? 'Newest' : 'Oldest';
    orderToggle.textContent = `Order: ${label}`;
    orderToggle.title = `Current formula order: ${label.toLowerCase()} first`;
  }
}

export function applyPinnedState(state, pinToggle, pinned, { syncNative }) {
  state.pinnedPreference = Boolean(pinned);
  window.localStorage.setItem(PIN_STORAGE_KEY, String(state.pinnedPreference));

  if (pinToggle) {
    pinToggle.textContent = `Pin: ${state.pinnedPreference ? 'On' : 'Off'}`;
    pinToggle.title = state.pinnedPreference
      ? 'Always on top is enabled'
      : 'Always on top is disabled';
    pinToggle.classList.toggle('is-active', state.pinnedPreference);
  }

  if (syncNative && nativeWindowBridge) {
    nativeWindowBridge.postMessage({
      type: 'setPinned',
      pinned: state.pinnedPreference
    });
  }
}

export function showStatus(state, statusLine, message, durationMs = 2000) {
  state.statusOverride = message;
  state.statusOverrideUntil = Date.now() + durationMs;
  statusLine.textContent = message;
}

export function orderedItems(state, items) {
  const normalized = Array.isArray(items) ? items.slice() : [];
  return state.formulaOrder === 'oldest' ? normalized : normalized.reverse();
}

export function formulaById(state, id) {
  return state.currentFormulaItems.find((item) => item.id === id) ?? null;
}

export function resetSessionState(state, sessionId) {
  state.resolvedSessionId = sessionId;
  state.lastMarkdown = '';
  state.lastMathSignature = '';
  state.currentFormulaItems = [];
  state.selectedFormulaId = null;
  state.frozenFormulaId = null;
}
