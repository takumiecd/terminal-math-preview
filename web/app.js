import { FORMULA_ORDER_OPTIONS, THEME_ORDER, mediaQuery, mode, nativeWindowBridge } from './config.js';
import {
  applyFormulaOrder,
  applyPinnedState,
  applyTheme,
  createAppState,
  formulaById,
  orderedItems,
  resetSessionState,
  showStatus
} from './state.js';
import { createRenderer } from './render.js';
import { fetchSessionSnapshot, resolveSessionId } from './session-api.js';

const elements = {
  rendered: document.getElementById('rendered'),
  mathList: document.getElementById('math-list'),
  mathFrozen: document.getElementById('math-frozen'),
  sidecarFrozen: document.getElementById('sidecar-frozen'),
  sidecarHistory: document.getElementById('sidecar-history'),
  statusLine: document.getElementById('status'),
  commandLine: document.getElementById('command'),
  appTitle: document.getElementById('app-title'),
  orderToggle: document.getElementById('order-toggle'),
  pinToggle: document.getElementById('pin-toggle'),
  themeToggle: document.getElementById('theme-toggle')
};

const state = createAppState();
const renderer = createRenderer(elements, state);
let refreshInFlight = false;
let refreshQueued = false;

if (mode === 'sidecar') {
  document.body.classList.add('sidecar-mode');
  elements.appTitle.textContent = 'termath Sidecar';
} else {
  document.body.classList.add('preview-mode');
}

applyTheme(state, elements.themeToggle, state.themePreference);
applyFormulaOrder(state, elements.orderToggle, state.formulaOrder);
applyPinnedState(state, elements.pinToggle, state.pinnedPreference, {
  syncNative: Boolean(nativeWindowBridge)
});

window.addEventListener('load', () => {
  const pollMathJax = window.setInterval(() => {
    if (window.MathJax?.typesetPromise) {
      state.mathJaxReady = true;
      window.clearInterval(pollMathJax);
    }
  }, 250);
});

function selectFormula(id) {
  if (!formulaById(state, id)) {
    return;
  }

  state.selectedFormulaId = id;
  renderer.rerenderFormulaPanels();
  void renderer.typesetFormulaPanels();
}

function toggleFreeze(id) {
  const item = formulaById(state, id);
  if (!item) {
    return;
  }

  state.frozenFormulaId = state.frozenFormulaId === id ? null : id;
  renderer.rerenderFormulaPanels();
  void renderer.typesetFormulaPanels();
  showStatus(
    state,
    elements.statusLine,
    state.frozenFormulaId === null ? 'Unfroze formula' : 'Froze formula'
  );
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
  const item = formulaById(state, id);
  if (!item) {
    return;
  }

  const text = field === 'context' ? item.context : item.source;
  if (!text) {
    showStatus(state, elements.statusLine, 'Nothing to copy');
    return;
  }

  const copied = await copyTextToClipboard(text);
  showStatus(
    state,
    elements.statusLine,
    copied ? `Copied ${field === 'context' ? 'context' : 'LaTeX'}` : 'Copy failed'
  );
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

function bindControls() {
  if (elements.themeToggle) {
    elements.themeToggle.addEventListener('click', () => {
      const currentIndex = THEME_ORDER.indexOf(state.themePreference);
      const nextPreference = THEME_ORDER[(currentIndex + 1) % THEME_ORDER.length];
      applyTheme(state, elements.themeToggle, nextPreference);
    });
  }

  if (elements.orderToggle) {
    elements.orderToggle.addEventListener('click', () => {
      const currentIndex = FORMULA_ORDER_OPTIONS.indexOf(state.formulaOrder);
      const nextOrder = FORMULA_ORDER_OPTIONS[(currentIndex + 1) % FORMULA_ORDER_OPTIONS.length];
      applyFormulaOrder(state, elements.orderToggle, nextOrder);
      renderer.rerenderFormulaPanels();
      void renderer.typesetFormulaPanels();
    });
  }

  if (elements.pinToggle) {
    elements.pinToggle.addEventListener('click', () => {
      applyPinnedState(state, elements.pinToggle, !state.pinnedPreference, { syncNative: true });
    });
  }

  setupFormulaInteraction(elements.mathList);
  setupFormulaInteraction(elements.sidecarHistory);
  setupFormulaInteraction(elements.mathFrozen);
  setupFormulaInteraction(elements.sidecarFrozen);

  document.addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) {
      return;
    }

    const tagName = document.activeElement?.tagName?.toLowerCase();
    if (tagName === 'input' || tagName === 'textarea' || document.activeElement?.isContentEditable) {
      return;
    }

    const ordered = orderedItems(state, state.currentFormulaItems);
    if (!ordered.length) {
      return;
    }

    const currentIndex = ordered.findIndex((item) => item.id === state.selectedFormulaId);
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

    if (!state.selectedFormulaId) {
      return;
    }

    if (event.key === 'f') {
      toggleFreeze(state.selectedFormulaId);
      event.preventDefault();
      return;
    }

    if (event.key === 'y') {
      void copyFormulaField(state.selectedFormulaId, 'latex');
      event.preventDefault();
      return;
    }

    if (event.key === 'c') {
      void copyFormulaField(state.selectedFormulaId, 'context');
      event.preventDefault();
    }
  });

  if (mediaQuery.addEventListener) {
    mediaQuery.addEventListener('change', () => {
      if (state.themePreference === 'system') {
        applyTheme(state, elements.themeToggle, 'system');
      }
    });
  } else if (mediaQuery.addListener) {
    mediaQuery.addListener(() => {
      if (state.themePreference === 'system') {
        applyTheme(state, elements.themeToggle, 'system');
      }
    });
  }
}

async function refresh() {
  try {
    const sessionId = await resolveSessionId();
    if (!sessionId) {
      throw new Error('no-session');
    }

    if (sessionId !== state.resolvedSessionId) {
      resetSessionState(state, sessionId);
    }

    const { statusPayload, mathPayload, markdown } = await fetchSessionSnapshot(sessionId);
    const command = Array.isArray(statusPayload.command) ? statusPayload.command.join(' ') : 'unknown';
    elements.commandLine.textContent = `Session ${sessionId}: ${command}`;
    elements.statusLine.textContent = `Updated ${new Date(statusPayload.updated_at * 1000).toLocaleTimeString()}`;

    if (mode === 'full' && markdown !== state.lastMarkdown) {
      state.lastMarkdown = markdown;
      renderer.renderTranscript(markdown);
    }

    const mathSignature = JSON.stringify(mathPayload.items || []);
    if (mathSignature !== state.lastMathSignature) {
      state.lastMathSignature = mathSignature;
      state.currentFormulaItems = Array.isArray(mathPayload.items) ? mathPayload.items : [];

      const itemIds = new Set(state.currentFormulaItems.map((item) => item.id));
      if (state.frozenFormulaId !== null && !itemIds.has(state.frozenFormulaId)) {
        state.frozenFormulaId = null;
      }

      const ordered = orderedItems(state, state.currentFormulaItems);
      if (!ordered.length) {
        state.selectedFormulaId = null;
      } else if (state.selectedFormulaId === null || !itemIds.has(state.selectedFormulaId)) {
        state.selectedFormulaId = ordered[0].id;
      }

      renderer.rerenderFormulaPanels();
      await renderer.typesetFormulaPanels(true);
    }

    if (state.statusOverride && Date.now() < state.statusOverrideUntil) {
      elements.statusLine.textContent = state.statusOverride;
    } else {
      state.statusOverride = null;
    }
  } catch (_error) {
    if (!(state.statusOverride && Date.now() < state.statusOverrideUntil)) {
      elements.statusLine.textContent = 'Waiting for preview server or active session...';
    }
  }
}

async function runRefreshCycle() {
  if (refreshInFlight) {
    refreshQueued = true;
    return;
  }

  refreshInFlight = true;
  try {
    await refresh();
  } finally {
    refreshInFlight = false;
    if (refreshQueued) {
      refreshQueued = false;
      queueMicrotask(() => {
        void runRefreshCycle();
      });
    }
  }
}

bindControls();
void runRefreshCycle();
window.setInterval(() => {
  void runRefreshCycle();
}, 800);
