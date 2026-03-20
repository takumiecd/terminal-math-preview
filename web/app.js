const rendered = document.getElementById('rendered');
const mathList = document.getElementById('math-list');
const statusLine = document.getElementById('status');
const commandLine = document.getElementById('command');
const appTitle = document.getElementById('app-title');
const orderToggle = document.getElementById('order-toggle');
const pinToggle = document.getElementById('pin-toggle');
const themeToggle = document.getElementById('theme-toggle');
const sidecarHistory = document.getElementById('sidecar-history');

let lastMarkdown = '';
let lastMathSignature = '';
let mathJaxReady = false;
const params = new URLSearchParams(window.location.search);
const mode = params.get('mode') === 'sidecar' ? 'sidecar' : 'full';
const THEME_STORAGE_KEY = 'terminal-math-preview.theme';
const THEME_ORDER = ['system', 'dark', 'light'];
const FORMULA_ORDER_STORAGE_KEY = 'terminal-math-preview.formula-order';
const FORMULA_ORDER_OPTIONS = ['newest', 'oldest'];
const PIN_STORAGE_KEY = 'terminal-math-preview.sidecar-pinned';
const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
const nativeSidecarBridge = window.webkit?.messageHandlers?.sidecar ?? null;
let themePreference = loadThemePreference();
let formulaOrder = loadFormulaOrder();
let pinnedPreference = loadPinnedPreference();

if (mode === 'sidecar') {
  document.body.classList.add('sidecar-mode');
  appTitle.textContent = 'AI Math Sidecar';
}

applyTheme(themePreference);
applyPinnedState(pinnedPreference, { syncNative: false });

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
    lastMathSignature = '';
    refresh();
  });
}

if (pinToggle) {
  pinToggle.addEventListener('click', () => {
    applyPinnedState(!pinnedPreference, { syncNative: true });
  });
}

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

  if (syncNative && nativeSidecarBridge) {
    nativeSidecarBridge.postMessage({
      type: 'setPinned',
      pinned: pinnedPreference
    });
  }
}

function orderedItems(items) {
  const normalized = Array.isArray(items) ? items.slice() : [];
  return formulaOrder === 'oldest' ? normalized : normalized.reverse();
}

function renderMathList(items) {
  if (!items.length) {
    mathList.className = 'math-list empty';
    mathList.textContent = 'No math detected yet.';
    return;
  }

  mathList.className = 'math-list';
  mathList.innerHTML = orderedItems(items)
    .map(
      (item) => `<div class="math-card">
        <div class="math-source">${escapeHtml(item.source)}</div>
        <div class="math-render">${item.source}</div>
      </div>`
    )
    .join('');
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

function renderSidecar(mathPayload) {
  const items = Array.isArray(mathPayload.items) ? mathPayload.items : [];

  if (!items.length) {
    sidecarHistory.className = 'sidecar-history empty';
    sidecarHistory.textContent = 'No history yet.';
    return;
  }

  sidecarHistory.className = 'sidecar-history';
  sidecarHistory.innerHTML = orderedItems(items)
    .map(
      (item) => `<div class="history-card">
        <div class="history-context">${escapeHtml(item.context || 'Formula')}</div>
        <div class="history-render">${item.source}</div>
        <div class="history-source">${escapeHtml(item.source)}</div>
      </div>`
    )
    .join('');
}

async function refresh() {
  try {
    const [statusPayload, mathPayload, markdown] = await Promise.all([
      fetchJson('/session/status.json'),
      fetchJson('/session/math.json'),
      mode === 'full' ? fetchText('/session/preview.md') : Promise.resolve('')
    ]);

    const parsedStatus = statusPayload;
    const command = Array.isArray(parsedStatus.command) ? parsedStatus.command.join(' ') : 'unknown';
    commandLine.textContent = command;
    statusLine.textContent = `Updated ${new Date(parsedStatus.updated_at * 1000).toLocaleTimeString()}`;

    if (mode === 'full' && markdown !== lastMarkdown) {
      lastMarkdown = markdown;
      rendered.className = 'content';
      rendered.innerHTML = marked.parse(markdown, { breaks: true, gfm: true });
    }

    const mathSignature = JSON.stringify(mathPayload.items || []);
    if (mathSignature !== lastMathSignature) {
      lastMathSignature = mathSignature;
      renderMathList(mathPayload.items || []);
      renderSidecar(mathPayload);

      if (mathJaxReady) {
        const targets = [mathList, sidecarHistory];
        if (mode === 'full') {
          targets.unshift(rendered);
        }
        await window.MathJax.typesetPromise(targets.filter(Boolean));
      }
    }
  } catch (_error) {
    statusLine.textContent = 'Waiting for preview server or active session...';
  }
}

applyFormulaOrder(formulaOrder);
refresh();
window.setInterval(refresh, 800);
