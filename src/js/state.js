import { formatSpawnerLabel, getActiveLang, t } from "./i18n.js";

export const SVG = {
  external: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>`,
  terminal: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`,
  code: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>`,
  bookmark: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"/></svg>`,
  folder: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>`,
  stop: `<svg class="stop-glyph" viewBox="0 0 24 24" width="14" height="14" fill="currentColor" stroke="none"><rect x="5" y="5" width="14" height="14" rx="2.5"/></svg>`,
  play: `<svg class="play-glyph" viewBox="0 0 24 24" width="14" height="14" fill="currentColor" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><polygon points="7 5.5 18.5 12 7 18.5 7 5.5"/></svg>`,
  restart: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><polyline points="21 3 21 9 15 9"/></svg>`,
  edit: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>`,
  trash: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>`,
  moreHorizontal: `<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" stroke="none"><circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/></svg>`,
  copy: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>`,
  chevronRight: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>`,
  chevronDown: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>`,
  note: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V8Z"/><path d="M15 3v4a2 2 0 0 0 2 2h4"/></svg>`,
  pin: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></svg>`,
  lan: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h.01"/><path d="M2 8.82a15 15 0 0 1 20 0"/><path d="M5 12.859a10 10 0 0 1 14 0"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/></svg>`,
  maximize: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>`,
  minimize: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>`,
  check: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>`,
  close: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>`,
  info: `<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>`,
};

export const ANSI_FG_CLASSES = {
  30: "ansi-black",
  31: "ansi-red",
  32: "ansi-green",
  33: "ansi-yellow",
  34: "ansi-blue",
  35: "ansi-magenta",
  36: "ansi-cyan",
  37: "ansi-white",
  90: "ansi-bright-black",
  91: "ansi-bright-red",
  92: "ansi-bright-green",
  93: "ansi-bright-yellow",
  94: "ansi-bright-blue",
  95: "ansi-bright-magenta",
  96: "ansi-bright-cyan",
  97: "ansi-bright-white",
};

export const state = {
  tab: "radar",
  showAllPorts: false,
  radarSort: "default",
  radarSearch: "",
  projectsSearch: "",
  projectsFilter: "all",
  projectsSort: "running-first",
  ports: [],
  managedRunning: {},
  totalPorts: 0,
  devPorts: 0,
  appInfo: {
    version: "0.2.2",
    config_path: "",
    accent_color: null,
    config_recovered: false,
    config_backup_path: null,
    started_hidden: false,
  },
  config: {
    projects: [],
    settings: {
      language: "vi",
      theme: "system",
      always_on_top: false,
      scan_interval_ms: 1500,
      confirm_external_kill: true,
      auto_open_browser: false,
      close_action: "tray",
      launch_at_login: false,
      preferred_editor: "auto",
      radar_sort: "default",
      projects_sort: "running-first",
    },
  },
  expandedRadarKey: null,
  expandedProjectId: null,
  pendingKeys: new Set(),
  crashedProjects: {},
  copiedSocketKey: null,
  copiedSocketTimer: null,
  activeLogProjectId: null,
  lastLogProjectId: null,
  logs: [],
  logSearch: "",
  logErrorsOnly: false,
  logTailLocked: true,
  logMaximized: false,
  logHeight: 240,
  scannedProjects: [],
  hideSavedScanItems: false,
  pendingConflictStart: null,
  isWindowHidden: false,
  isScanning: false,
  pendingScan: false,
  scanTimerId: null,
  confirmCallback: null,
  selectControls: {},
  activeMenuCleanup: null,
  isStoppingAll: false,
  hasCompletedInitialScan: false,
  scanConsecutiveErrors: 0,
  logStderrCount: 0,
  isLoadingLogs: false,
  inFlightLogQueue: [],
  pendingLogRenderQueue: [],
  logRenderRafId: null,
  hiddenOnceHintPending: false,
};

export const $ = (id) => (typeof document !== "undefined" ? document.getElementById(id) : null);

export function invoke(cmd, args) {
  return window.__TAURI__.core.invoke(cmd, args);
}

export function listen(event, handler) {
  return window.__TAURI__.event.listen(event, handler);
}

export function escapeHtml(value) {
  if (value === null || value === undefined) return "";
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function normalizePath(p) {
  if (!p) return "";
  let s = String(p).trim().replace(/\//g, "\\").toLowerCase();
  while (s.length > 3 && s.endsWith("\\")) {
    s = s.slice(0, -1);
  }
  return s;
}

export function formatUptime(startedAtMs, nowMs = Date.now()) {
  if (!startedAtMs || startedAtMs <= 0) return "";
  const sec = Math.max(0, Math.floor((nowMs - startedAtMs) / 1000));
  if (sec < 60) return "<1m";
  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}m`;
  const hr = Math.floor(min / 60);
  return `${hr}h ${min % 60}m`;
}

export function stripAnsi(text) {
  return String(text || "").replace(/\x1b\[[0-9;]*[A-Za-z]/g, "");
}

/** Linkify local dev URLs inside pre-escaped chunk text without regex backtracking. */
export function linkifyLocalUrls(plainChunk) {
  const urlPattern = /(https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]|\[::\]|\d{1,3}(?:\.\d{1,3}){3}):\d{2,5}(?:\/[^\s"'`<>)\]]*)?)/gi;
  let result = "";
  let lastIdx = 0;
  let match;
  while ((match = urlPattern.exec(plainChunk)) !== null) {
    const idx = match.index;
    if (idx > lastIdx) {
      result += escapeHtml(plainChunk.slice(lastIdx, idx));
    }
    const rawMatch = match[1];
    const trimmedUrl = rawMatch.replace(/[.,;:!?]+$/, "");
    const trailingPunct = rawMatch.slice(trimmedUrl.length);
    const href = trimmedUrl.replace(/^(https?:\/\/)(?:0\.0\.0\.0|\[::\])(?=:)/i, "$1localhost");
    result += `<button type="button" class="log-url-link" data-action="open-url" data-url="${escapeHtml(href)}">${escapeHtml(trimmedUrl)}</button>${escapeHtml(trailingPunct)}`;
    lastIdx = idx + rawMatch.length;
  }
  if (lastIdx < plainChunk.length) {
    result += escapeHtml(plainChunk.slice(lastIdx));
  }
  return result;
}

/** Render ANSI SGR color sequences + clickable localhost URLs safely with escaped HTML. */
export function formatLogTextHtml(rawText) {
  const text = String(rawText || "");
  const ansiRegex = /\x1b\[([0-9;]*)m/g;
  let out = "";
  let lastIdx = 0;
  let bold = false;
  let dim = false;
  let italic = false;
  let underline = false;
  let fgClass = "";

  const emitChunk = (chunk) => {
    if (!chunk) return;
    const body = linkifyLocalUrls(chunk);
    const classes = [];
    if (bold) classes.push("ansi-bold");
    if (dim) classes.push("ansi-dim");
    if (italic) classes.push("ansi-italic");
    if (underline) classes.push("ansi-underline");
    if (fgClass) classes.push(fgClass);
    if (classes.length === 0) {
      out += body;
    } else {
      out += `<span class="${classes.join(" ")}">${body}</span>`;
    }
  };

  let match;
  while ((match = ansiRegex.exec(text)) !== null) {
    if (match.index > lastIdx) {
      emitChunk(text.slice(lastIdx, match.index));
    }
    const rawCodes = match[1] ? match[1].split(";") : ["0"];
    for (let i = 0; i < rawCodes.length; i += 1) {
      const code = Number(rawCodes[i] || 0);
      if (code === 0) {
        bold = dim = italic = underline = false;
        fgClass = "";
      } else if (code === 1) {
        bold = true;
      } else if (code === 2) {
        dim = true;
      } else if (code === 3) {
        italic = true;
      } else if (code === 4) {
        underline = true;
      } else if (code === 22) {
        bold = false;
        dim = false;
      } else if (code === 23) {
        italic = false;
      } else if (code === 24) {
        underline = false;
      } else if (code === 38 || code === 48) {
        const mode = Number(rawCodes[i + 1]);
        if (mode === 5) {
          i += 2;
        } else if (mode === 2) {
          i += 4;
        }
      } else if (code === 39) {
        fgClass = "";
      } else if (ANSI_FG_CLASSES[code]) {
        fgClass = ANSI_FG_CLASSES[code];
      }
    }
    lastIdx = match.index + match[0].length;
  }

  if (lastIdx < text.length) {
    emitChunk(text.slice(lastIdx));
  }
  return out;
}

export function resolveLiveUrl(managedInfo, livePort, fallbackPort = null) {
  if (
    managedInfo?.detected_url &&
    /^https:\/\//i.test(managedInfo.detected_url) &&
    (!livePort || managedInfo.detected_port === livePort.port)
  ) {
    return managedInfo.detected_url;
  }
  return (
    livePort?.url ||
    managedInfo?.detected_url ||
    (fallbackPort ? `http://localhost:${fallbackPort}` : null)
  );
}

export function findLiveMatchForProject(proj, currentState = state) {
  const managedInfo = currentState.managedRunning[proj.id] || null;
  const projPathKey = normalizePath(proj.path);

  const livePort =
    currentState.ports.find((p) => p.managed_project_id === proj.id) ||
    currentState.ports.find((p) => !p.managed_project_id && p.saved_project_id === proj.id) ||
    currentState.ports.find(
      (p) =>
        !p.managed_project_id &&
        !p.saved_project_id &&
        projPathKey &&
        p.cwd &&
        normalizePath(p.cwd) === projPathKey &&
        (!proj.port || p.port === proj.port)
    ) ||
    undefined;

  return { managedInfo, livePort };
}

export function isSystemProtectedPort(item) {
  const proc = (item?.process_name || "").toLowerCase();
  return item?.pid === 0 || item?.pid === 4 || proc === "portdock.exe";
}

/**
 * Reconcile `.ledger-entry` nodes by stable `rowKey` and `sig` so unchanged rows keep hover,
 * selection, and focus across 1.5s polling ticks. Dynamic telemetry uses `entry.patch(el)`.
 */
export function syncKeyedList(containerEl, entries) {
  const existing = new Map();
  Array.from(containerEl.children).forEach((el) => {
    if (el.dataset.rowKey) {
      existing.set(el.dataset.rowKey, el);
    }
  });

  const wantedKeys = new Set();
  entries.forEach((entry, idx) => {
    wantedKeys.add(entry.key);
    let el = existing.get(entry.key);
    if (!el) {
      el = document.createElement("div");
      el.dataset.rowKey = entry.key;
    }
    const nextClass = entry.expanded ? "ledger-entry is-expanded" : "ledger-entry";
    if (el.className !== nextClass) {
      el.className = nextClass;
    }
    if (el.dataset.sig !== entry.sig) {
      el.innerHTML = entry.html;
      el.dataset.sig = entry.sig;
      if (entry.metaSub !== undefined) {
        el.dataset.metaSub = entry.metaSub;
      }
    } else if (typeof entry.patch === "function") {
      entry.patch(el);
    }
    const currentAtIdx = containerEl.children[idx];
    if (currentAtIdx !== el) {
      containerEl.insertBefore(el, currentAtIdx || null);
    }
  });

  Array.from(containerEl.children).forEach((el) => {
    if (!wantedKeys.has(el.dataset.rowKey)) {
      el.remove();
    }
  });
}

export function syncSearchControls(inputEl, clearEl, kbdEl) {
  const hasText = Boolean(inputEl.value);
  clearEl.classList.toggle("hidden", !hasText);
  if (kbdEl) {
    kbdEl.classList.toggle("hidden", hasText);
  }
}

export function getRadarSourceMeta(item, lang = getActiveLang()) {
  if (item?.source === "managed") {
    return { label: "PortDock", statusClass: "is-managed", socketClass: "is-managed" };
  }
  if (item?.category === "system") {
    return {
      label: t("radar.sourceSystem", {}, lang),
      statusClass: "is-system",
      socketClass: "is-system",
    };
  }
  if (item?.spawner === "Mồ côi") {
    return {
      label: t("radar.sourceOrphan", {}, lang),
      statusClass: "is-warning",
      socketClass: "is-warning",
    };
  }
  return {
    label: formatSpawnerLabel(item?.spawner, lang),
    statusClass: "is-external",
    socketClass: "is-external",
  };
}

export function sortProjectRows(rows, sortMode = "running-first") {
  const copy = [...rows];
  const pinRank = (row) => (row.proj?.pinned ? 0 : 1);
  const locale = getActiveLang();
  if (sortMode === "saved-order") {
    copy.sort((a, b) => pinRank(a) - pinRank(b) || a.index - b.index);
    return copy;
  }
  if (sortMode === "name-asc") {
    copy.sort((a, b) => {
      const p = pinRank(a) - pinRank(b);
      if (p !== 0) return p;
      const cmp = String(a.proj?.name || "").localeCompare(String(b.proj?.name || ""), locale, {
        sensitivity: "base",
      });
      return cmp !== 0 ? cmp : a.index - b.index;
    });
    return copy;
  }
  const statusRank = (row) => (row.isRunning ? 0 : row.isCrashed ? 1 : 2);
  copy.sort((a, b) => {
    const r = statusRank(a) - statusRank(b);
    if (r !== 0) return r;
    const p = pinRank(a) - pinRank(b);
    return p !== 0 ? p : a.index - b.index;
  });
  return copy;
}

export function countStderrLogs(logs) {
  if (!Array.isArray(logs)) return 0;
  let count = 0;
  for (const entry of logs) {
    if (entry?.stream === "stderr") count += 1;
  }
  return count;
}

export function resolveConsoleToggleTarget(currentState = state) {
  const projects = currentState?.config?.projects || [];
  const managedRunning = currentState?.managedRunning || {};
  const crashedProjects = currentState?.crashedProjects || {};
  const hasProject = (id) =>
    Boolean(id && (managedRunning[id] || projects.some((p) => p.id === id)));

  if (hasProject(currentState?.lastLogProjectId)) {
    return currentState.lastLogProjectId;
  }
  for (const id of Object.keys(crashedProjects)) {
    if (hasProject(id)) return id;
  }
  for (const id of Object.keys(managedRunning)) {
    if (hasProject(id)) return id;
  }
  return null;
}

// ===== WCAG 2.1 Accessible Accent Color Derivation =====
export function hexToHsl(hex) {
  const clean = String(hex || "").replace("#", "");
  if (clean.length !== 6) return null;
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  let h = 0;
  let s = 0;
  const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case r:
        h = (g - b) / d + (g < b ? 6 : 0);
        break;
      case g:
        h = (b - r) / d + 2;
        break;
      default:
        h = (r - g) / d + 4;
    }
    h /= 6;
  }
  return { h: h * 360, s: s * 100, l: l * 100 };
}

export function hslToHex(h, s, l) {
  const hn = ((h % 360) + 360) % 360;
  const sn = Math.max(0, Math.min(100, s)) / 100;
  const ln = Math.max(0, Math.min(100, l)) / 100;
  const c = (1 - Math.abs(2 * ln - 1)) * sn;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const m = ln - c / 2;
  let r = 0, g = 0, b = 0;
  if (hn < 60) { r = c; g = x; }
  else if (hn < 120) { r = x; g = c; }
  else if (hn < 180) { g = c; b = x; }
  else if (hn < 240) { g = x; b = c; }
  else if (hn < 300) { r = x; b = c; }
  else { r = c; b = x; }
  const toHex = (v) => Math.round((v + m) * 255).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function relativeLuminance(hex) {
  const clean = String(hex || "").replace("#", "");
  if (clean.length !== 6) return 0;
  const toLinear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const r = toLinear(parseInt(clean.slice(0, 2), 16) / 255);
  const g = toLinear(parseInt(clean.slice(2, 4), 16) / 255);
  const b = toLinear(parseInt(clean.slice(4, 6), 16) / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrastRatio(hexA, hexB) {
  const l1 = relativeLuminance(hexA);
  const l2 = relativeLuminance(hexB);
  const bright = Math.max(l1, l2);
  const dark = Math.min(l1, l2);
  return (bright + 0.05) / (dark + 0.05);
}

export function computeAccessibleAccentTokens(baseHex, isDark) {
  const hsl = hexToHsl(baseHex);
  if (!hsl || hsl.s < 8) return null;
  const sat = Math.max(48, Math.min(92, hsl.s));

  let termL = Math.max(66, Math.min(78, hsl.l + 24));
  while (termL < 90 && contrastRatio(hslToHex(hsl.h, sat, termL), "#131417") < 4.55) {
    termL += 1;
  }
  const termAccent = hslToHex(hsl.h, sat, termL);

  if (isDark) {
    let minDarkL = 50;
    while (minDarkL < 88 && contrastRatio(hslToHex(hsl.h, sat, minDarkL), "#000000") < 4.55) {
      minDarkL += 1;
    }
    const mainL = Math.max(minDarkL + 8, Math.min(84, hsl.l + 24));
    const hoverL = Math.max(minDarkL, mainL - 4);
    const pressedL = Math.max(minDarkL, mainL - 8);
    let textL = Math.max(minDarkL, Math.min(90, mainL + 8));
    while (textL < 92 && contrastRatio(hslToHex(hsl.h, sat, textL), "#181a1f") < 4.55) {
      textL += 1;
    }
    return {
      accent: hslToHex(hsl.h, sat, mainL),
      accentHover: hslToHex(hsl.h, sat, hoverL),
      accentPressed: hslToHex(hsl.h, sat, pressedL),
      accentText: hslToHex(hsl.h, sat, textL),
      accentContrast: "#000000",
      termAccent,
    };
  }

  let maxLightL = 60;
  while (maxLightL > 12 && contrastRatio(hslToHex(hsl.h, sat, maxLightL), "#ffffff") < 4.55) {
    maxLightL -= 1;
  }
  const mainL = Math.max(12, Math.min(maxLightL, hsl.l - 2));
  const hoverL = Math.max(10, mainL - 4);
  const pressedL = Math.max(8, mainL - 8);
  let maxTextL = maxLightL;
  while (maxTextL > 10 && contrastRatio(hslToHex(hsl.h, sat, maxTextL), "#f8f9fb") < 4.55) {
    maxTextL -= 1;
  }
  const textL = Math.max(10, Math.min(maxTextL, mainL - 4));
  return {
    accent: hslToHex(hsl.h, sat, mainL),
    accentHover: hslToHex(hsl.h, sat, hoverL),
    accentPressed: hslToHex(hsl.h, sat, pressedL),
    accentText: hslToHex(hsl.h, sat, textL),
    accentContrast: "#ffffff",
    termAccent,
  };
}

function scanEnvLines(raw, { strict = false, lang = getActiveLang() } = {}) {
  const keys = [];
  const lines = String(raw || "").split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const lineNo = i + 1;
    const trimmed = lines[i].trim().replace(/^\uFEFF/, "").trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const exportMatch = trimmed.match(/^export\s+([\s\S]*)$/);
    const cleaned = exportMatch ? exportMatch[1].trimStart() : trimmed;
    const eqIdx = cleaned.indexOf("=");
    if (eqIdx === -1) {
      if (strict) return { ok: false, error: t("env.missingEquals", { line: lineNo }, lang) };
      continue;
    }
    const key = cleaned.slice(0, eqIdx).trim();
    const valRaw = cleaned.slice(eqIdx + 1).trim();
    if (!key) {
      if (strict) {
        return { ok: false, error: t("env.missingKey", { line: lineNo }, lang) };
      }
      continue;
    }
    if (/[\s\x00-\x1f\x7f=]/.test(key)) {
      if (strict) return { ok: false, error: t("env.invalidKey", { line: lineNo, key }, lang) };
      continue;
    }
    if (valRaw.includes("\0")) {
      if (strict) return { ok: false, error: t("env.invalidValue", { line: lineNo, key }, lang) };
      continue;
    }
    const lowerKey = key.toLowerCase();
    const existingIdx = keys.findIndex((k) => k.toLowerCase() === lowerKey);
    if (existingIdx !== -1) keys.splice(existingIdx, 1);
    keys.push(key);
  }
  return { ok: true, keys };
}

export function parseEnvVarKeys(raw) {
  return scanEnvLines(raw, { strict: false }).keys;
}

export function validateEnvInput(raw, lang = getActiveLang()) {
  return scanEnvLines(raw, { strict: true, lang });
}
