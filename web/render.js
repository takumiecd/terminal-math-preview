import { mode } from './config.js';
import { formulaById, orderedItems } from './state.js';

export function createRenderer(elements, state) {
  const { rendered, mathList, mathFrozen, sidecarFrozen, sidecarHistory } = elements;
  const allowedTags = new Set([
    'a',
    'blockquote',
    'br',
    'code',
    'del',
    'em',
    'h1',
    'h2',
    'h3',
    'h4',
    'h5',
    'h6',
    'hr',
    'li',
    'ol',
    'p',
    'pre',
    'strong',
    'table',
    'tbody',
    'td',
    'th',
    'thead',
    'tr',
    'ul'
  ]);
  const blockedTags = new Set(['embed', 'iframe', 'link', 'meta', 'object', 'script', 'style']);
  const allowedAttributes = new Map([
    ['a', new Set(['href', 'title'])],
    ['th', new Set(['align'])],
    ['td', new Set(['align'])]
  ]);
  const allowedHrefProtocols = new Set(['http:', 'https:', 'mailto:']);

  function createFormulaActionButton(item, action, label) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'formula-action';
    button.dataset.action = action;
    button.dataset.formulaId = String(item.id);
    button.textContent = label;
    return button;
  }

  function createFormulaRowElement(item, { frozen = false } = {}) {
    const article = document.createElement('article');
    article.className = 'formula-row';
    article.dataset.formulaId = String(item.id);
    article.tabIndex = 0;
    if (item.id === state.selectedFormulaId) {
      article.classList.add('is-selected');
    }
    if (frozen) {
      article.classList.add('is-frozen');
    }

    const body = document.createElement('div');
    body.className = 'formula-body';

    const meta = document.createElement('div');
    meta.className = 'formula-meta';
    if (frozen) {
      const badge = document.createElement('span');
      badge.className = 'formula-badge is-frozen';
      badge.textContent = 'Frozen';
      meta.appendChild(badge);
    }

    const context = document.createElement('div');
    context.className = 'formula-context';
    context.textContent = item.context || 'Formula';

    const render = document.createElement('div');
    render.className = 'formula-render';
    render.textContent = item.source;

    const source = document.createElement('div');
    source.className = 'formula-source';
    source.textContent = item.source;

    body.append(meta, context, render, source);

    const actions = document.createElement('div');
    actions.className = 'formula-actions';

    const freezeButton = createFormulaActionButton(
      item,
      'freeze',
      item.id === state.frozenFormulaId ? 'Unfreeze' : 'Freeze'
    );
    if (item.id === state.frozenFormulaId) {
      freezeButton.classList.add('is-active');
    }
    actions.append(
      freezeButton,
      createFormulaActionButton(item, 'copy-latex', 'LaTeX'),
      createFormulaActionButton(item, 'copy-context', 'Context')
    );

    article.append(body, actions);
    return article;
  }

  function renderFrozenFormula(target, item) {
    if (!item) {
      target.classList.add('hidden');
      target.replaceChildren();
      return;
    }

    target.classList.remove('hidden');
    const label = document.createElement('div');
    label.className = 'frozen-slot-label';
    label.textContent = 'Frozen Formula';

    const note = document.createElement('div');
    note.className = 'frozen-slot-note';
    note.textContent = 'Held above while new formulas continue below.';

    target.replaceChildren(label, note, createFormulaRowElement(item, { frozen: true }));
  }

  function renderFormulaList(target, items, emptyText) {
    if (!items.length) {
      target.className = `${target.id === 'math-list' ? 'math-list' : 'sidecar-history'} empty`;
      target.textContent = emptyText;
      return;
    }

    target.className = target.id === 'math-list' ? 'math-list' : 'sidecar-history';
    const fragment = document.createDocumentFragment();
    items.forEach((item) => {
      fragment.appendChild(createFormulaRowElement(item));
    });
    target.replaceChildren(fragment);
  }

  function sanitizeUrl(value) {
    try {
      const parsed = new URL(value, window.location.origin);
      if (!allowedHrefProtocols.has(parsed.protocol)) {
        return null;
      }
      return parsed.href;
    } catch (_error) {
      return null;
    }
  }

  function sanitizeElement(element) {
    const tagName = element.tagName.toLowerCase();
    if (blockedTags.has(tagName)) {
      element.remove();
      return;
    }

    [...element.childNodes].forEach((child) => {
      sanitizeNode(child);
    });

    if (!allowedTags.has(tagName)) {
      element.replaceWith(...element.childNodes);
      return;
    }

    const allowedForTag = allowedAttributes.get(tagName) || new Set();
    [...element.attributes].forEach((attribute) => {
      const name = attribute.name.toLowerCase();
      if (!allowedForTag.has(name)) {
        element.removeAttribute(attribute.name);
        return;
      }

      if (tagName === 'a' && name === 'href') {
        const sanitized = sanitizeUrl(attribute.value.trim());
        if (!sanitized) {
          element.removeAttribute('href');
          return;
        }
        element.setAttribute('href', sanitized);
        element.setAttribute('rel', 'noreferrer noopener');
      }
    });
  }

  function sanitizeNode(node) {
    if (node.nodeType === Node.TEXT_NODE) {
      return;
    }

    if (node.nodeType === Node.COMMENT_NODE) {
      node.remove();
      return;
    }

    if (node.nodeType === Node.ELEMENT_NODE) {
      sanitizeElement(node);
      return;
    }

    node.remove();
  }

  function sanitizeHtml(html) {
    const template = document.createElement('template');
    template.innerHTML = html;
    [...template.content.childNodes].forEach((node) => {
      sanitizeNode(node);
    });
    return template.innerHTML;
  }

  function renderTranscript(markdown) {
    rendered.className = 'content';
    rendered.innerHTML = sanitizeHtml(marked.parse(markdown, { breaks: true, gfm: true }));
  }

  function rerenderFormulaPanels() {
    const ordered = orderedItems(state, state.currentFormulaItems);
    const frozenItem = state.frozenFormulaId === null ? null : formulaById(state, state.frozenFormulaId);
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
    if (!state.mathJaxReady) {
      return;
    }

    const targets = [mathList, sidecarHistory, mathFrozen, sidecarFrozen];
    if (includeTranscript && mode === 'full') {
      targets.unshift(rendered);
    }
    await window.MathJax.typesetPromise(targets.filter(Boolean));
  }

  return {
    renderTranscript,
    rerenderFormulaPanels,
    typesetFormulaPanels
  };
}
