const rendered = document.getElementById('rendered');
const mathList = document.getElementById('math-list');
const statusLine = document.getElementById('status');
const commandLine = document.getElementById('command');

let lastMarkdown = '';
let mathJaxReady = false;

window.addEventListener('load', () => {
  const pollMathJax = window.setInterval(() => {
    if (window.MathJax?.typesetPromise) {
      mathJaxReady = true;
      window.clearInterval(pollMathJax);
    }
  }, 250);
});

function extractMath(text) {
  const patterns = [
    /\$\$[\s\S]+?\$\$/g,
    /\\\[[\s\S]+?\\\]/g,
    /\\\([\s\S]+?\\\)/g,
    /(?<!\\)\$(?!\$)(?:\\\$|[^$\n])+(?<!\\)\$/g
  ];
  const seen = new Set();
  const found = [];

  for (const pattern of patterns) {
    const matches = text.match(pattern) || [];
    for (const match of matches) {
      const normalized = match.trim();
      if (!normalized || seen.has(normalized)) {
        continue;
      }
      seen.add(normalized);
      found.push(normalized);
    }
  }

  return found.slice(-20);
}

function renderMathList(items) {
  if (!items.length) {
    mathList.className = 'math-list empty';
    mathList.textContent = 'No math detected yet.';
    return;
  }

  mathList.className = 'math-list';
  mathList.innerHTML = items
    .map((item) => `<div class="math-card"><div class="math-source">${escapeHtml(item)}</div><div class="math-render">${item}</div></div>`)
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

async function refresh() {
  try {
    const [markdown, status] = await Promise.all([
      fetchText('/session/preview.md'),
      fetchText('/session/status.json')
    ]);

    const parsedStatus = JSON.parse(status);
    const command = Array.isArray(parsedStatus.command) ? parsedStatus.command.join(' ') : 'unknown';
    commandLine.textContent = command;
    statusLine.textContent = `Updated ${new Date(parsedStatus.updated_at * 1000).toLocaleTimeString()}`;

    if (markdown !== lastMarkdown) {
      lastMarkdown = markdown;
      rendered.className = 'content';
      rendered.innerHTML = marked.parse(markdown, { breaks: true, gfm: true });
      renderMathList(extractMath(markdown));

      if (mathJaxReady) {
        await window.MathJax.typesetPromise([rendered, mathList]);
      }
    }
  } catch (_error) {
    statusLine.textContent = 'Waiting for preview server or active session...';
  }
}

refresh();
window.setInterval(refresh, 800);
