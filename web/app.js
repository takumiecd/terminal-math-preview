const rendered = document.getElementById('rendered');
const mathList = document.getElementById('math-list');
const mathFrozen = document.getElementById('math-frozen');
const sidecarFrozen = document.getElementById('sidecar-frozen');
const sidecarHistory = document.getElementById('sidecar-history');
const statusLine = document.getElementById('status');
const commandLine = document.getElementById('command');
const appTitle = document.getElementById('app-title');
const orderToggle = document.getElementById('order-toggle');
const pinToggle = document.getElementById('pin-toggle');
const themeToggle = document.getElementById('theme-toggle');

let lastMarkdown = '';
let lastMathSignature = '';
let mathJaxReady = false;
let currentFormulaItems = [];
let selectedFormulaId = null;
let frozenFormulaId = null;
let statusOverride = null;
let statusOverrideUntil = 0;
let resolvedSessionId = null;

const params = new URLSearchParams(window.location.search);
const mode = params.get('mode') === 'sidecar' ? 'sidecar' : 'full';
const fixedSessionId = params.get('session');
const THEME_STORAGE_KEY = 'terminal-math-preview.theme';
const THEME_ORDER = ['system', 'dark', 'light'];
const FORMULA_ORDER_STORAGE_KEY = 'terminal-math-preview.formula-order';
const FORMULA_ORDER_OPTIONS = ['newest', 'oldest'];
const PIN_STORAGE_KEY = 'terminal-math-preview.sidecar-pinned';
const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
const nativeWindowBridge = window.webkit?.messageHandlers?.termathWindow ?? null;

let themePreference = loadThemePreference();
let formulaOrder = loadFormulaOrder();
let pinnedPreference = loadPinnedPreference();

if (mode === 'sidecar') {
  document.body.classList.add('sidecar-mode');
  appTitle.textContent = 'termath Sidecar';
} else {
  document.body.classList.add('preview-mode');
}

applyTheme(themePreference);
applyFormulaOrder(formulaOrder);
applyPinnedState(pinnedPreference, { syncNative: Boolean(nativeWindowBridge) });

window.addEventListener('load', () => {
  const pollMathJax = window.setInterval(() => {
    if (window.MathJax?.typesetPromise) {
      mathJaxReady = true;
      window.clearInterval(pollMathJax);
    }
  }, 250);
});

if (themeToggle) {
  themeToggle.addEventListener('click', () => {
    const currentIndex = THEME_ORDER.indexOf(themePreference);
    const nextPreference = THEME_ORDER[(currentIndex + 1) % THEME_ORDER.length];
    applyTheme(nextPreference);
  });
}

if (orderToggle) {
  orderToggle.addEventListener('click', () => {
    const currentIndex = FORMULA_ORDER_OPTIONS.indexOf(formulaOrder);
    const nextOrder = FORMULA_ORDER_OPTIONS[(currentIndex + 1) % FORMULA_ORDER_OPTIONS.length];
    applyFormulaOrder(nextOrder);
    rerenderFormulaPanels();
    void typesetFormulaPanels();
  });
}

if (pinToggle) {
  pinToggle.addEventListener('click', () => {
    applyPinnedState(!pinnedPreference, { syncNative: true });
  });
}

setupFormulaInteraction(mathList);
setupFormulaInteraction(sidecarHistory);
setupFormulaInteraction(mathFrozen);
setupFormulaInteraction(sidecarFrozen);

document.addEventListener('keydown', (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) {
    return;
  }

  const tagName = document.activeElement?.tagName?.toLowerCase();
  if (tagName === 'input' || tagName === 'textarea' || document.activeElement?.isContentEditable) {
    return;
  }

  const ordered = orderedItems(currentFormulaItems);
  if (!ordered.length) {
    return;
  }

  const currentIndex = ordered.findIndex((item) => item.id === selectedFormulaId);
  const safeIndex = currentIndex === -1 ? 0 : currentIndex;

  if (event.key === 'ArrowDown') {
    const nextIndex = Math.min(safeIndex + 1, ordered.length - 1);
    selectFormula(ordered[nextIndex].id);
    event.preventDefault();
    return;
  }

  if (event.key === 'ArrowUp') {
    const prevIndex = Math.max(safeIndex - 1, 0);
    selectFormula(ordered[prevIndex].id);
    event.preventDefault();
    return;
  }

  if (!selectedFormulaId) {
    return;
  }

  if (event.key === 'f') {
    toggleFreeze(selectedFormulaId);
    event.preventDefault();
    return;
  }

  if (event.key === 'y') {
    void copyFormulaField(selectedFormulaId, 'latex');
    event.preventDefault();
    return;
  }

  if (event.key === 'c') {
    void copyFormulaField(selectedFormulaId, 'context');
    event.preventDefault();
  }
});

if (mediaQuery.addEventListener) {
  mediaQuery.addEventListener('change', () => {
    if (themePreference === 'system') {
      applyTheme('system');
    }
  });
} else if (mediaQuery.addListener) {
  mediaQuery.addListener(() => {
    if (themePreference === 'system') {
      applyTheme('system');
    }
  });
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

function effectiveThemeFor(preference) {
  if (preference === 'system') {
    return mediaQuery.matches ? 'dark' : 'light';
  }

  return preference;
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

function applyTheme(preference) {
  themePreference = THEME_ORDER.includes(preference) ? preference : 'system';
  const effectiveTheme = effectiveThemeFor(themePreference);
  document.documentElement.dataset.theme = effectiveTheme;
  document.documentElement.dataset.themePreference = themePreference;
  document.documentElement.style.colorScheme = effectiveTheme;
  window.localStorage.setItem(THEME_STORAGE_KEY, themePreference);

  if (themeToggle) {
    themeToggle.textContent = `Theme: ${themePreference[0].toUpperCase()}${themePreference.slice(1)}`;
    themeToggle.title = `Current theme preference: ${themePreference}`;
  }
}

function applyFormulaOrder(order) {
  formulaOrder = FORMULA_ORDER_OPTIONS.includes(order) ? order : 'newest';
  window.localStorage.setItem(FORMULA_ORDER_STORAGE_KEY, formulaOrder);

  if (orderToggle) {
    const label = formulaOrder === 'newest' ? 'Newest' : 'Oldest';
    orderToggle.textContent = `Order: ${label}`;
    orderToggle.title = `Current formula order: ${label.toLowerCase()} first`;
  }
}

function applyPinnedState(pinned, { syncNative }) {
  pinnedPreference = Boolean(pinned);
  window.localStorage.setItem(PIN_STORAGE_KEY, String(pinnedPreference));

  if (pinToggle) {
    pinToggle.textContent = `Pin: ${pinnedPreference ? 'On' : 'Off'}`;
    pinToggle.title = pinnedPreference ? 'Always on top is enabled' : 'Always on top is disabled';
    pinToggle.classList.toggle('is-active', pinnedPreference);
  }

  if (syncNative && nativeWindowBridge) {
    nativeWindowBridge.postMessage({
      type: 'setPinned',
      pinned: pinnedPreference
    });
  }
}

function showStatus(message, durationMs = 2000) {
  statusOverride = message;
  statusOverrideUntil = Date.now() + durationMs;
  statusLine.textContent = message;
}

function orderedItems(items) {
  const normalized = Array.isArray(items) ? items.slice() : [];
  return formulaOrder === 'oldest' ? normalized : normalized.reverse();
}

function formulaById(id) {
  return currentFormulaItems.find((item) => item.id === id) ?? null;
}

function selectFormula(id) {
  if (!formulaById(id)) {
    return;
  }

  selectedFormulaId = id;
  rerenderFormulaPanels();
  void typesetFormulaPanels();
}

function toggleFreeze(id) {
  const item = formulaById(id);
  if (!item) {
    return;
  }

  frozenFormulaId = frozenFormulaId === id ? null : id;
  rerenderFormulaPanels();
  void typesetFormulaPanels();
  showStatus(frozenFormulaId === null ? 'Unfroze formula' : 'Froze formula');
}

function formulaActionsMarkup(item) {
  const freezeLabel = item.id === frozenFormulaId ? 'Unfreeze' : 'Freeze';
  const freezeClass = item.id === frozenFormulaId ? ' is-active' : '';
  return `
    <div class="formula-actions">
      <button class="formula-action${freezeClass}" type="button" data-action="freeze" data-formula-id="${item.id}">${freezeLabel}</button>
      <button class="formula-action" type="button" data-action="copy-latex" data-formula-id="${item.id}">LaTeX</button>
      <button class="formula-action" type="button" data-action="copy-context" data-formula-id="${item.id}">Context</button>
    </div>
  `;
}

function formulaRowMarkup(item, { frozen = false } = {}) {
  const selectedClass = item.id === selectedFormulaId ? ' is-selected' : '';
  const frozenClass = frozen ? ' is-frozen' : '';
  const frozenBadge = frozen ? '<span class="formula-badge is-frozen">Frozen</span>' : '';

  return `
    <article class="formula-row${selectedClass}${frozenClass}" data-formula-id="${item.id}" tabindex="0">
      <div class="formula-body">
        <div class="formula-meta">${frozenBadge}</div>
        <div class="formula-context">${escapeHtml(item.context || 'Formula')}</div>
        <div class="formula-render">${item.source}</div>
        <div class="formula-source">${escapeHtml(item.source)}</div>
      </div>
      ${formulaActionsMarkup(item)}
    </article>
  `;
}

function renderFrozenFormula(target, item) {
  if (!item) {
    target.classList.add('hidden');
    target.innerHTML = '';
    return;
  }

  target.classList.remove('hidden');
  target.innerHTML = `
    <div class="frozen-slot-label">Frozen Formula</div>
    <div class="frozen-slot-note">Held above while new formulas continue below.</div>
    ${formulaRowMarkup(item, { frozen: true })}
  `;
}

function renderFormulaList(target, items, emptyText) {
  if (!items.length) {
    target.className = `${target.id === 'math-list' ? 'math-list' : 'sidecar-history'} empty`;
    target.textContent = emptyText;
    return;
  }

  target.className = target.id === 'math-list' ? 'math-list' : 'sidecar-history';
  target.innerHTML = items.map((item) => formulaRowMarkup(item)).join('');
}

async function copyTextToClipboard(text) {
  if (!text) {
    return false;
  }

  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (_error) {
    }
  }

  if (nativeWindowBridge) {
    nativeWindowBridge.postMessage({
      type: 'copyText',
      text
    });
    return true;
  }

  const textarea = document.createElement('textarea');
  textarea.value = text;
  textarea.setAttribute('readonly', '');
  textarea.style.position = 'absolute';
  textarea.style.left = '-9999px';
  document.body.appendChild(textarea);
  textarea.select();
  const copied = document.execCommand('copy');
  document.body.removeChild(textarea);
  return copied;
}

async function copyFormulaField(id, field) {
  const item = formulaById(id);
  if (!item) {
    return;
  }

  const text = field === 'context' ? item.context : item.source;
  if (!text) {
    showStatus('Nothing to copy');
    return;
  }

  const copied = await copyTextToClipboard(text);
  showStatus(copied ? `Copied ${field === 'context' ? 'context' : 'LaTeX'}` : 'Copy failed');
}

function setupFormulaInteraction(container) {
  if (!container) {
    return;
  }

  container.addEventListener('click', (event) => {
    const actionButton = event.target.closest('[data-action]');
    if (actionButton) {
      const id = Number(actionButton.dataset.formulaId);
      if (!Number.isFinite(id)) {
        return;
      }

      if (actionButton.dataset.action === 'freeze') {
        toggleFreeze(id);
      } else if (actionButton.dataset.action === 'copy-latex') {
        void copyFormulaField(id, 'latex');
      } else if (actionButton.dataset.action === 'copy-context') {
        void copyFormulaField(id, 'context');
      }
      event.preventDefault();
      return;
    }

    const row = event.target.closest('[data-formula-id]');
    if (!row) {
      return;
    }

    const id = Number(row.dataset.formulaId);
    if (!Number.isFinite(id)) {
      return;
    }

    selectFormula(id);
  });
}

function rerenderFormulaPanels() {
  const ordered = orderedItems(currentFormulaItems);
  const frozenItem = frozenFormulaId === null ? null : formulaById(frozenFormulaId);
  const listItems = frozenItem ? ordered.filter((item) => item.id !== frozenItem.id) : ordered;

  renderFrozenFormula(mathFrozen, frozenItem);
  renderFrozenFormula(sidecarFrozen, frozenItem);
  renderFormulaList(
    mathList,
    listItems,
    frozenItem ? 'No other formulas yet.' : 'No math detected yet.'
  );
  renderFormulaList(
    sidecarHistory,
    listItems,
    frozenItem ? 'No other formulas yet.' : 'No history yet.'
  );
}

async function typesetFormulaPanels(includeTranscript = false) {
  if (!mathJaxReady) {
    return;
  }

  const targets = [mathList, sidecarHistory, mathFrozen, sidecarFrozen];
  if (includeTranscript && mode === 'full') {
    targets.unshift(rendered);
  }
  await window.MathJax.typesetPromise(targets.filter(Boolean));
}

function escapeHtml(text) {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

async function fetchText(path) {
  const response = await fetch(`${path}?t=${Date.now()}`, { cache: 'no-store' });
  if (!response.ok) {
    throw new Error(`failed to fetch ${path}`);
  }
  return response.text();
}

async function fetchJson(path) {
  return JSON.parse(await fetchText(path));
}

function sessionBasePath(sessionId) {
  if (!sessionId) {
    return '/session';
  }

  return `/session/sessions/${encodeURIComponent(sessionId)}`;
}

async function resolveSessionId() {
  if (fixedSessionId) {
    return fixedSessionId;
  }

  const index = await fetchJson('/session/index.json');
  return index.active_session || index.latest_session || null;
}

async function refresh() {
  try {
    const sessionId = await resolveSessionId();
    if (!sessionId) {
      throw new Error('no-session');
    }

    if (sessionId !== resolvedSessionId) {
      resolvedSessionId = sessionId;
      lastMarkdown = '';
      lastMathSignature = '';
      currentFormulaItems = [];
      selectedFormulaId = null;
      frozenFormulaId = null;
    }

    const basePath = sessionBasePath(sessionId);
    const [statusPayload, mathPayload, markdown] = await Promise.all([
      fetchJson(`${basePath}/status.json`),
      fetchJson(`${basePath}/math.json`),
      mode === 'full' ? fetchText(`${basePath}/preview.md`) : Promise.resolve('')
    ]);

    const parsedStatus = statusPayload;
    const command = Array.isArray(parsedStatus.command) ? parsedStatus.command.join(' ') : 'unknown';
    commandLine.textContent = `Session ${sessionId}: ${command}`;
    statusLine.textContent = `Updated ${new Date(parsedStatus.updated_at * 1000).toLocaleTimeString()}`;

    if (mode === 'full' && markdown !== lastMarkdown) {
      lastMarkdown = markdown;
      rendered.className = 'content';
      rendered.innerHTML = marked.parse(markdown, { breaks: true, gfm: true });
    }

    const mathSignature = JSON.stringify(mathPayload.items || []);
    if (mathSignature !== lastMathSignature) {
      lastMathSignature = mathSignature;
      currentFormulaItems = Array.isArray(mathPayload.items) ? mathPayload.items : [];

      const itemIds = new Set(currentFormulaItems.map((item) => item.id));
      if (frozenFormulaId !== null && !itemIds.has(frozenFormulaId)) {
        frozenFormulaId = null;
      }

      const ordered = orderedItems(currentFormulaItems);
      if (!ordered.length) {
        selectedFormulaId = null;
      } else if (selectedFormulaId === null || !itemIds.has(selectedFormulaId)) {
        selectedFormulaId = ordered[0].id;
      }

      rerenderFormulaPanels();
      await typesetFormulaPanels(true);
    }

    if (statusOverride && Date.now() < statusOverrideUntil) {
      statusLine.textContent = statusOverride;
    } else {
      statusOverride = null;
    }
  } catch (_error) {
    if (!(statusOverride && Date.now() < statusOverrideUntil)) {
      statusLine.textContent = 'Waiting for preview server or active session...';
    }
  }
}

refresh();
window.setInterval(refresh, 800);
