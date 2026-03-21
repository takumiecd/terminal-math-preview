import { fixedSessionId, mode } from './config.js';

export async function fetchText(path) {
  const response = await fetch(`${path}?t=${Date.now()}`, { cache: 'no-store' });
  if (!response.ok) {
    throw new Error(`failed to fetch ${path}`);
  }
  return response.text();
}

export async function fetchJson(path) {
  return JSON.parse(await fetchText(path));
}

export function sessionBasePath(sessionId) {
  if (!sessionId) {
    return '/session';
  }

  return `/session/sessions/${encodeURIComponent(sessionId)}`;
}

export async function resolveSessionId() {
  if (fixedSessionId) {
    return fixedSessionId;
  }

  const index = await fetchJson('/session/index.json');
  return index.active_session || index.latest_session || null;
}

export async function fetchSessionSnapshot(sessionId) {
  const basePath = sessionBasePath(sessionId);
  const [statusPayload, mathPayload, markdown] = await Promise.all([
    fetchJson(`${basePath}/status.json`),
    fetchJson(`${basePath}/math.json`),
    mode === 'full' ? fetchText(`${basePath}/preview.md`) : Promise.resolve('')
  ]);

  return {
    statusPayload,
    mathPayload,
    markdown
  };
}
