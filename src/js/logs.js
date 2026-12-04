import {
  $,
  SVG,
  countStderrLogs,
  escapeHtml,
  findLiveMatchForProject,
  formatLogTextHtml,
  invoke,
  resolveLiveUrl,
  state,
  stripAnsi,
} from "./state.js";
import { copyToClipboard, showToast } from "./ui.js";
import { t } from "./i18n.js";

let statusChangeHook = null;

export function doesLogMatchFilter(entry) {
  if (state.logErrorsOnly && entry.stream !== "stderr") {
    return false;
  }
  const q = state.logSearch.trim().toLowerCase();
  if (!q) return true;
  return stripAnsi(entry.text).toLowerCase().includes(q);
}

function createLogLineEl(entry) {
  const line = document.createElement("div");
  line.className = `log-line ${entry.stream || "stdout"}`;

  const tsSpan = document.createElement("span");
  tsSpan.className = "log-ts";
  tsSpan.textContent = entry.ts || "";

  const textSpan = document.createElement("span");
  textSpan.className = "log-text";
  textSpan.innerHTML = formatLogTextHtml(entry.text);

  line.append(tsSpan, textSpan);
  return line;
}

function syncActualDrawerHeight() {
  const drawer = $("log-drawer");
  if (!drawer || drawer.classList.contains("hidden")) {
    document.documentElement.style.removeProperty("--log-drawer-actual-h");
    return;
  }
  const actualH = Math.round(drawer.getBoundingClientRect().height);
  if (actualH > 0) {
    document.documentElement.style.setProperty("--log-drawer-actual-h", `${actualH}px`);
  }
}

function syncLogDrawerBodyClasses(isOpen) {
  document.body.classList.toggle("has-log-drawer", isOpen);
  document.body.classList.toggle("has-log-maximized", isOpen && state.logMaximized);
  const clampedHeight =
    window.innerHeight <= 560
      ? Math.min(state.logHeight, Math.max(128, Math.round(window.innerHeight * 0.48)))
      : state.logHeight;
  document.documentElement.style.setProperty("--log-drawer-h", `${clampedHeight}px`);
  if (isOpen) {
    requestAnimationFrame(syncActualDrawerHeight);
  } else {
    document.documentElement.style.removeProperty("--log-drawer-actual-h");
  }
}

export function syncLogErrorCount() {
  const badge = $("log-error-count");
  if (!badge) return;
  const errCount = state.logStderrCount;
  badge.textContent = String(errCount);
  badge.classList.toggle("hidden", errCount === 0);
}

function syncLogSearchClear() {
  const clearBtn = $("log-search-clear");
  if (!clearBtn) return;
  clearBtn.classList.toggle("hidden", !state.logSearch);
}

export function renderLogTabs() {
  const tabsEl = $("log-tabs");
  const titleWrap = $("log-title-wrap");
  const tabsMeta = $("log-tabs-meta");
  if (!tabsEl || !state.activeLogProjectId) return;

  const ids = new Set(Object.keys(state.managedRunning));
  Object.keys(state.crashedProjects).forEach((id) => ids.add(id));
  if (state.activeLogProjectId) ids.add(state.activeLogProjectId);

  const showTabs = ids.size > 1;
  tabsEl.classList.toggle("hidden", !showTabs);
  titleWrap?.classList.toggle("hidden", showTabs);
  tabsMeta?.classList.toggle("hidden", !showTabs);

  if (!showTabs) {
    if (tabsEl.dataset.sig !== "") {
      tabsEl.innerHTML = "";
      tabsEl.dataset.sig = "";
    }
    return;
  }

  const rows = Array.from(ids).map((id) => {
    const proj = state.config.projects.find((p) => p.id === id);
    const name = proj ? proj.name : id;
    const active = id === state.activeLogProjectId;
    const running = Boolean(state.managedRunning[id]);
    const crashed = !running && Boolean(state.crashedProjects[id]);
    return { id, name, active, running, crashed };
  });

  const nextSig = rows
    .map((r) => `${r.id}:${r.name}:${r.active ? 1 : 0}:${r.running ? 1 : 0}:${r.crashed ? 1 : 0}`)
    .join("|");
  if (tabsEl.dataset.sig === nextSig) return;
  tabsEl.dataset.sig = nextSig;

  tabsEl.innerHTML = rows
    .map(
      (r) => `
        <button class="log-tab ${r.active ? "active" : ""} ${r.crashed ? "is-crashed" : ""}" type="button" role="tab" aria-selected="${r.active ? "true" : "false"}" data-action="open-log" data-project-id="${escapeHtml(r.id)}" title="${escapeHtml(r.name)}">
          <span class="status-dot ${r.running ? "active" : ""}"></span>
          <span>${escapeHtml(r.name)}</span>
        </button>
      `
    )
    .join("");
}

export function updateLogDrawerStatus() {
  if (!state.activeLogProjectId) return;
  const id = state.activeLogProjectId;
  const proj = state.config.projects.find((p) => p.id === id);
  const managed = state.managedRunning[id];
  const crashed = !managed ? state.crashedProjects[id] : null;
  const { livePort } = proj ? findLiveMatchForProject(proj) : { livePort: null };
  const activeUrl = resolveLiveUrl(managed, livePort);
  const isRestartPending =
    state.pendingKeys.has(`start:${id}`) || state.pendingKeys.has(`restart:${id}`);
  const isStopPending = state.pendingKeys.has(`stop:${id}`);

  $("log-title").textContent = proj ? proj.name : t("logs.titleDefault");
  $("log-status-bar").classList.toggle("active", Boolean(managed));

  const statusText = managed
    ? t("logs.statusRunning", { pid: managed.pid || "..." })
    : crashed
    ? t("logs.statusCrashed", { code: crashed.exitCode })
    : livePort
    ? t("logs.statusExternal", { port: livePort.port })
    : t("logs.statusStopped");

  $("log-subtitle").textContent = statusText;
  const tabsMeta = $("log-tabs-meta");
  if (tabsMeta) {
    tabsMeta.textContent = statusText;
  }

  const openUrlBtn = $("btn-log-open-url");
  openUrlBtn.classList.toggle("hidden", !activeUrl);
  if (activeUrl) openUrlBtn.dataset.url = activeUrl;

  const restartBtn = $("btn-log-restart");
  restartBtn.classList.toggle("hidden", !proj);
  restartBtn.disabled = isRestartPending || isStopPending;
  restartBtn.innerHTML = managed ? SVG.restart : SVG.play;
  const restartLabel = managed ? t("common.restart") : t("common.restartProject");
  restartBtn.title = restartLabel;
  restartBtn.setAttribute("aria-label", restartLabel);

  const stopBtn = $("btn-log-stop");
  stopBtn.classList.toggle("hidden", !managed);
  stopBtn.disabled = isStopPending;

  const maxBtn = $("btn-log-maximize");
  if (maxBtn) {
    maxBtn.innerHTML = state.logMaximized ? SVG.minimize : SVG.maximize;
    const maxLabel = state.logMaximized ? t("logs.collapseLabel") : t("logs.expandLabel");
    maxBtn.title = maxLabel;
    maxBtn.setAttribute("aria-label", maxLabel);
  }
}

function renderLogEmptyState(out) {
  const empty = document.createElement("div");
  empty.className = "log-empty-state";
  const hasFilter = Boolean(state.logSearch.trim() || state.logErrorsOnly);
  if (state.logs.length === 0) {
    empty.innerHTML = `<span>${escapeHtml(t("logs.emptyNoLogs"))}</span>`;
  } else if (hasFilter) {
    empty.innerHTML = `
      <span>${escapeHtml(t("logs.emptyNoMatch"))}</span>
      <button class="log-action-btn" type="button" data-action="clear-log-filter">${escapeHtml(t("logs.clearFilterBtn"))}</button>
    `;
  }
  out.appendChild(empty);
}

export function renderLogs(scrollToBottom = false) {
  const out = $("log-output");
  out.innerHTML = "";
  state.logStderrCount = countStderrLogs(state.logs);
  syncLogErrorCount();
  syncLogSearchClear();

  const frag = document.createDocumentFragment();
  let renderedCount = 0;
  state.logs.forEach((entry) => {
    if (doesLogMatchFilter(entry)) {
      frag.appendChild(createLogLineEl(entry));
      renderedCount += 1;
    }
  });

  if (renderedCount === 0) {
    renderLogEmptyState(out);
    $("btn-log-tail").classList.add("hidden");
    return;
  }

  out.appendChild(frag);

  if (scrollToBottom || state.logTailLocked) {
    out.scrollTop = out.scrollHeight;
    $("btn-log-tail").classList.add("hidden");
  }
}

function flushPendingLogs() {
  state.logRenderRafId = null;
  const batch = state.pendingLogRenderQueue;
  state.pendingLogRenderQueue = [];
  if (!state.activeLogProjectId || batch.length === 0) return;

  syncLogErrorCount();

  const hasFilter = Boolean(state.logSearch.trim() || state.logErrorsOnly);
  if (hasFilter && state.logs.length >= 500) {
    const out = $("log-output");
    const prevScrollTop = out.scrollTop;
    renderLogs(state.logTailLocked);
    if (!state.logTailLocked) {
      out.scrollTop = prevScrollTop;
      $("btn-log-tail").classList.remove("hidden");
    }
    return;
  }

  const matching = batch.filter(doesLogMatchFilter);
  if (matching.length === 0) return;

  const out = $("log-output");
  const emptyEl = out.querySelector(".log-empty-state");
  if (emptyEl) {
    emptyEl.remove();
  }

  const frag = document.createDocumentFragment();
  for (const entry of matching) {
    frag.appendChild(createLogLineEl(entry));
  }
  out.appendChild(frag);

  let removedHeight = 0;
  while (out.children.length > 500) {
    const first = out.firstElementChild;
    if (!first) break;
    if (!state.logTailLocked) {
      removedHeight += first.offsetHeight || 0;
    }
    first.remove();
  }

  if (state.logTailLocked) {
    out.scrollTop = out.scrollHeight;
    $("btn-log-tail").classList.add("hidden");
  } else {
    if (removedHeight > 0) {
      out.scrollTop = Math.max(0, out.scrollTop - removedHeight);
    }
    $("btn-log-tail").classList.remove("hidden");
  }
}

export function enqueueLiveLogEntry(payload) {
  if (!payload || payload.project_id !== state.activeLogProjectId) return;
  const entry = payload.entry;
  if (!entry) return;

  if (state.isLoadingLogs) {
    state.inFlightLogQueue.push(entry);
    return;
  }

  state.logs.push(entry);
  if (entry.stream === "stderr") {
    state.logStderrCount += 1;
  }
  while (state.logs.length > 500) {
    const shifted = state.logs.shift();
    if (shifted?.stream === "stderr") {
      state.logStderrCount = Math.max(0, state.logStderrCount - 1);
    }
  }

  state.pendingLogRenderQueue.push(entry);
  if (state.logRenderRafId === null) {
    state.logRenderRafId = requestAnimationFrame(flushPendingLogs);
  }
}

export async function openLogDrawer(projectId) {
  const isSwitchingProject = state.activeLogProjectId !== projectId;
  state.activeLogProjectId = projectId;
  state.lastLogProjectId = projectId;
  state.logTailLocked = true;
  if (state.logRenderRafId !== null) {
    cancelAnimationFrame(state.logRenderRafId);
    state.logRenderRafId = null;
  }
  state.pendingLogRenderQueue = [];
  state.inFlightLogQueue = [];
  state.isLoadingLogs = true;

  if (isSwitchingProject) {
    state.logSearch = "";
    state.logErrorsOnly = false;
    $("log-search").value = "";
    $("btn-log-errors").classList.remove("active");
    $("btn-log-errors").setAttribute("aria-pressed", "false");
  }
  state.logs = [];
  state.logStderrCount = 0;
  $("log-output").innerHTML = "";
  $("log-drawer").classList.remove("hidden");
  $("log-drawer").classList.toggle("is-maximized", state.logMaximized);
  syncLogDrawerBodyClasses(true);
  syncLogErrorCount();
  syncLogSearchClear();
  renderLogTabs();
  updateLogDrawerStatus();
  statusChangeHook?.();
  try {
    const fetched = await invoke("get_project_logs", { id: projectId, subscribe: true });
    if (state.activeLogProjectId !== projectId) return;
    const baseLogs = Array.isArray(fetched) ? fetched : [];
    const lastSeq = baseLogs.length > 0 ? Number(baseLogs[baseLogs.length - 1].seq || 0) : 0;
    const queued = state.inFlightLogQueue.filter((e) => Number(e?.seq || 0) > lastSeq);
    state.logs = [...baseLogs, ...queued].slice(-500);
    state.isLoadingLogs = false;
    state.inFlightLogQueue = [];
    renderLogs(true);
  } catch (err) {
    if (state.activeLogProjectId === projectId) {
      state.isLoadingLogs = false;
      state.inFlightLogQueue = [];
    }
    showToast(t("logs.errLoad", { err }), "error");
  }
}

export function closeLogDrawer() {
  if (state.logRenderRafId !== null) {
    cancelAnimationFrame(state.logRenderRafId);
    state.logRenderRafId = null;
  }
  state.pendingLogRenderQueue = [];
  state.inFlightLogQueue = [];
  state.isLoadingLogs = false;
  state.activeLogProjectId = null;
  state.logs = [];
  state.logStderrCount = 0;
  state.logMaximized = false;
  $("log-drawer").classList.add("hidden");
  $("log-drawer").classList.remove("is-maximized");
  syncLogDrawerBodyClasses(false);
  statusChangeHook?.();
  invoke("set_active_log_project", { id: null }).catch(() => {});
}

export function bindLogDrawerEvents(handlers) {
  statusChangeHook = handlers.onDrawerStateChange || null;

  $("btn-close-logs").addEventListener("click", closeLogDrawer);
  $("btn-log-open-url").addEventListener("click", async () => {
    const url = $("btn-log-open-url").dataset.url;
    if (!url) return;
    try {
      await invoke("open_url", { url });
    } catch (err) {
      showToast(t("common.errOpenBrowser", { err }), "error");
    }
  });
  $("btn-log-restart").addEventListener("click", async () => {
    if (!state.activeLogProjectId) return;
    if (state.managedRunning[state.activeLogProjectId]) {
      await handlers.restartProject(state.activeLogProjectId);
    } else {
      await handlers.startProject(state.activeLogProjectId);
    }
  });
  $("btn-log-stop").addEventListener("click", async () => {
    if (!state.activeLogProjectId) return;
    await handlers.stopProject(state.activeLogProjectId);
  });
  $("log-search").addEventListener("input", (e) => {
    state.logSearch = e.target.value;
    renderLogs(false);
  });
  $("log-search-clear").addEventListener("click", () => {
    state.logSearch = "";
    $("log-search").value = "";
    $("log-search").focus();
    renderLogs(false);
  });
  $("btn-log-errors").addEventListener("click", () => {
    state.logErrorsOnly = !state.logErrorsOnly;
    $("btn-log-errors").classList.toggle("active", state.logErrorsOnly);
    $("btn-log-errors").setAttribute("aria-pressed", String(state.logErrorsOnly));
    renderLogs(false);
  });
  $("log-output").addEventListener("click", (e) => {
    const clearBtn = e.target.closest('[data-action="clear-log-filter"]');
    if (!clearBtn) return;
    state.logSearch = "";
    state.logErrorsOnly = false;
    $("log-search").value = "";
    $("btn-log-errors").classList.remove("active");
    $("btn-log-errors").setAttribute("aria-pressed", "false");
    renderLogs(false);
  });
  $("btn-clear-logs").addEventListener("click", async () => {
    const targetId = state.activeLogProjectId;
    if (!targetId) return;
    try {
      await invoke("clear_project_logs", { id: targetId });
      if (state.activeLogProjectId !== targetId) return;
      state.pendingLogRenderQueue = [];
      state.logs = [];
      state.logStderrCount = 0;
      renderLogs(false);
    } catch (err) {
      showToast(t("logs.errClear", { err }), "error");
    }
  });
  $("btn-copy-logs").addEventListener("click", async () => {
    const filtered = state.logs.filter(doesLogMatchFilter);
    if (filtered.length === 0) {
      showToast(t("logs.emptyCopy"), "info");
      return;
    }
    const text = filtered.map((l) => `[${l.ts}] ${stripAnsi(l.text)}`).join("\n");
    await copyToClipboard(
      text,
      state.logSearch.trim() || state.logErrorsOnly
        ? t("logs.copiedFiltered", { count: filtered.length })
        : t("logs.copiedAll")
    );
  });
  $("btn-log-maximize").addEventListener("click", () => {
    state.logMaximized = !state.logMaximized;
    $("log-drawer").classList.toggle("is-maximized", state.logMaximized);
    syncLogDrawerBodyClasses(true);
    updateLogDrawerStatus();
    if (state.logTailLocked) {
      const out = $("log-output");
      out.scrollTop = out.scrollHeight;
    }
  });
  $("btn-log-tail").addEventListener("click", () => {
    state.logTailLocked = true;
    const out = $("log-output");
    out.scrollTop = out.scrollHeight;
    $("btn-log-tail").classList.add("hidden");
  });
  $("log-output").addEventListener("scroll", () => {
    const out = $("log-output");
    state.logTailLocked = out.scrollHeight - out.scrollTop - out.clientHeight < 36;
    $("btn-log-tail").classList.toggle("hidden", state.logTailLocked);
  });

  const resizeHandle = $("log-resize-handle");
  resizeHandle.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    state.logMaximized = false;
    $("log-drawer").classList.remove("is-maximized");
    updateLogDrawerStatus();
    const startY = e.clientY;
    const startH = $("log-drawer").getBoundingClientRect().height;
    resizeHandle.classList.add("is-dragging");
    resizeHandle.setPointerCapture(e.pointerId);

    const onMove = (ev) => {
      const maxH = Math.round(window.innerHeight * 0.72);
      const nextH = Math.max(168, Math.min(maxH, Math.round(startH + (startY - ev.clientY))));
      state.logHeight = nextH;
      syncLogDrawerBodyClasses(true);
    };
    const onUp = () => {
      resizeHandle.classList.remove("is-dragging");
      resizeHandle.removeEventListener("pointermove", onMove);
      resizeHandle.removeEventListener("pointerup", onUp);
      resizeHandle.removeEventListener("pointercancel", onUp);
    };
    resizeHandle.addEventListener("pointermove", onMove);
    resizeHandle.addEventListener("pointerup", onUp);
    resizeHandle.addEventListener("pointercancel", onUp);
  });

  const drawer = $("log-drawer");
  if (drawer && typeof ResizeObserver !== "undefined") {
    const observer = new ResizeObserver(syncActualDrawerHeight);
    observer.observe(drawer);
  }
  window.addEventListener("resize", () => {
    if (state.activeLogProjectId) {
      syncLogDrawerBodyClasses(true);
    }
  });
}
