'use strict';

/**
 * Antigravity App (Hub) battery CSS animation guard.
 *
 * Loaded into Electron's browser (main) process via NODE_OPTIONS=--require.
 * Immediately strips itself from process.env.NODE_OPTIONS so child processes
 * (language_server, MCP servers, agent terminals) never inherit it.
 *
 * Uses Electron's UPower-backed powerMonitor (event-driven, zero polling) to
 * clamp all CSS animations & transitions in local Hub UI views while on battery
 * (covering animations that lack @media (prefers-reduced-motion: reduce)) and
 * restores them live on AC without restarting.
 */

(function stripSelfFromNodeOptions() {
  const raw = process.env.NODE_OPTIONS;
  if (!raw) return;

  const selfPath = __filename;
  const escaped = selfPath.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const cleaned = raw
    .replace(new RegExp(`(?:^|\\s)(?:--require|-r)(?:=|\\s+)["']?${escaped}["']?(?=\\s|$)`, 'g'), ' ')
    .trim();

  if (cleaned) {
    process.env.NODE_OPTIONS = cleaned;
  } else {
    delete process.env.NODE_OPTIONS;
  }
})();

if (!process.versions || !process.versions.electron || process.type !== 'browser') {
  return;
}

const { app, powerMonitor, webContents } = require('electron');

// Clamp durations to 0.001ms + 1 iteration rather than `animation: none` so JS
// `animationend` / `transitionend` listeners still fire and never hang.
const KILL_ANIMATIONS_CSS = `
*, *::before, *::after {
  animation-duration: 0.001ms !important;
  animation-delay: 0ms !important;
  animation-iteration-count: 1 !important;
  transition-duration: 0.001ms !important;
  transition-delay: 0ms !important;
  scroll-behavior: auto !important;
}
`;

/** @type {WeakMap<Electron.WebContents, { key: string | null, seq: number }>} */
const stateByContents = new WeakMap();

let onBattery = false;

function isHubUiUrl(url) {
  if (!url) return false;
  return (
    url.startsWith('http://127.0.0.1') ||
    url.startsWith('http://localhost') ||
    url.startsWith('https://127.0.0.1') ||
    url.startsWith('https://localhost') ||
    url.startsWith('file://') ||
    url.startsWith('data:')
  );
}

function getState(wc) {
  let st = stateByContents.get(wc);
  if (!st) {
    st = { key: null, seq: 0 };
    stateByContents.set(wc, st);
  }
  return st;
}

async function syncContents(wc) {
  if (!wc || wc.isDestroyed()) return;

  const st = getState(wc);
  const seq = ++st.seq;
  const shouldClamp = onBattery && isHubUiUrl(wc.getURL());

  if (shouldClamp) {
    if (st.key) return;
    try {
      const key = await wc.insertCSS(KILL_ANIMATIONS_CSS, { cssOrigin: 'user' });
      if (wc.isDestroyed()) return;
      if (st.seq !== seq || !onBattery || !isHubUiUrl(wc.getURL())) {
        await wc.removeInsertedCSS(key).catch(() => {});
        return;
      }
      st.key = key;
    } catch {
      // Renderer may be navigating or closing; next load event will reconcile.
    }
  } else if (st.key) {
    const prevKey = st.key;
    st.key = null;
    try {
      await wc.removeInsertedCSS(prevKey);
    } catch {
      // Ignore already-destroyed or navigated frames.
    }
  }
}

function syncAllContents() {
  for (const wc of webContents.getAllWebContents()) {
    void syncContents(wc);
  }
}

function attachContents(wc) {
  if (!wc || wc.isDestroyed()) return;
  const resetAndSync = () => {
    const st = getState(wc);
    // Full document navigation drops previously inserted CSS in Chromium.
    st.key = null;
    void syncContents(wc);
  };
  wc.on('did-finish-load', resetAndSync);
  wc.on('did-navigate', resetAndSync);
  wc.on('did-navigate-in-page', () => void syncContents(wc));
  void syncContents(wc);
}

app.on('web-contents-created', (_event, wc) => {
  attachContents(wc);
});

app.whenReady().then(() => {
  try {
    onBattery = powerMonitor.isOnBatteryPower();
  } catch {
    onBattery = false;
  }

  for (const wc of webContents.getAllWebContents()) {
    attachContents(wc);
  }

  powerMonitor.on('on-battery', () => {
    onBattery = true;
    syncAllContents();
  });

  powerMonitor.on('on-ac', () => {
    onBattery = false;
    syncAllContents();
  });
});
