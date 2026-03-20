const rendered = document.getElementById('rendered');
const mathList = document.getElementById('math-list');
const statusLine = document.getElementById('status');
const commandLine = document.getElementById('command');
const appTitle = document.getElementById('app-title');
const latestRender = document.getElementById('latest-render');
const latestSource = document.getElementById('latest-source');
const latestContext = document.getElementById('latest-context');
const sidecarHistory = document.getElementById('sidecar-history');

let lastMarkdown = '';
let lastMathSignature = '';
let mathJaxReady = false;
const mode = new URLSearchParams(window.location.search).get('mode') === 'sidecar' ? 'sidecar' : 'full';

if (mode === 'sidecar') {
  document.body.classList.add('sidecar-mode');
  appTitle.textContent = 'AI Math Sidecar';
}

window.addEventListener('load', () => {
  const pollMathJax = window.setInterval(() => {
    if (window.MathJax?.typesetPromise) {
      mathJaxReady = true;
      window.clearInterval(pollMathJax);
    }
  }, 250);
});

function renderMathList(items) {
  if (!items.length) {
    mathList.className = 'math-list empty';
    mathList.textContent = 'No math detected yet.';
    return;
  }

  mathList.className = 'math-list';
  mathList.innerHTML = items
    .slice()
    .reverse()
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
  const latest = mathPayload.latest;
  const items = Array.isArray(mathPayload.items) ? mathPayload.items : [];

  if (!latest) {
    latestContext.className = 'latest-context empty';
    latestContext.textContent = 'No formula detected yet.';
    latestRender.className = 'latest-render empty';
    latestRender.textContent = 'Waiting for math...';
    latestSource.textContent = '';
    sidecarHistory.className = 'sidecar-history empty';
    sidecarHistory.textContent = 'No history yet.';
    return;
  }

  latestContext.className = 'latest-context';
  latestContext.textContent = latest.context || 'Latest formula';
  latestRender.className = 'latest-render';
  latestRender.innerHTML = latest.source;
  latestSource.textContent = latest.source;

  const historyItems = items.slice(0, -1).slice(-8).reverse();
  if (!historyItems.length) {
    sidecarHistory.className = 'sidecar-history empty';
    sidecarHistory.textContent = 'No history yet.';
    return;
  }

  sidecarHistory.className = 'sidecar-history';
  sidecarHistory.innerHTML = historyItems
    .map(
      (item) => `<div class="history-card">
        <div class="history-context">${escapeHtml(item.context || 'Formula')}</div>
        <div class="history-render">${item.source}</div>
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
        const targets = [mathList, latestRender, sidecarHistory];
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

refresh();
window.setInterval(refresh, 800);
