import {
  $,
  findLiveMatchForProject,
  invoke,
  listen,
  resolveConsoleToggleTarget,
  state,
  syncSearchControls,
} from "./state.js";
import {
  applySettingsToDom,
  copyToClipboard,
  mountFluentSelect,
  persistSettings,
  setLanguageChangeHook,
  showToast,
  switchTab,
  systemDarkMedia,
} from "./ui.js";
import { openRadarRowMenu, renderRadar } from "./radar.js";
import {
  openProjectModal,
  openProjectRowMenu,
  openWorkspaceScanFlow,
  renderProjects,
  savePortAsProject,
  syncAdvancedSummaryPreview,
} from "./projects.js";
import {
  bindLogDrawerEvents,
  enqueueLiveLogEntry,
  openLogDrawer,
  renderLogTabs,
  renderLogs,
  updateLogDrawerStatus,
} from "./logs.js";
import { createActionHandlers } from "./actions.js";
import { bindModalEvents } from "./modals.js";
import { bindGlobalHotkeys } from "./hotkeys.js";
import { t } from "./i18n.js";

// ===== Scanning & Polling =====
function clearScanTimer() {
  if (state.scanTimerId !== null) {
    clearTimeout(state.scanTimerId);
    state.scanTimerId = null;
  }
}

function scheduleNextScan() {
  clearScanTimer();
  if (state.isWindowHidden || document.hidden) return;
  const delay = Math.max(500, Number(state.config.settings.scan_interval_ms) || 1500);
  state.scanTimerId = setTimeout(() => {
    runScan();
  }, delay);
}

async function runScan() {
  if (state.isWindowHidden || document.hidden) return;
  if (state.isScanning) {
    state.pendingScan = true;
    return;
  }
  state.isScanning = true;
  try {
    const res = await invoke("scan_ports", { showAll: state.showAllPorts });
    state.ports = res.ports || [];
    state.managedRunning = res.managed_running || {};
    state.totalPorts = res.total_ports || 0;
    state.devPorts = res.dev_ports || 0;
    state.hasCompletedInitialScan = true;
    state.scanConsecutiveErrors = 0;

    updateShellStatusAndCounts();
    renderRadar();
    renderProjects();
    renderLogTabs();
    updateLogDrawerStatus();
  } catch (err) {
    console.error("scan_ports failed:", err);
    state.hasCompletedInitialScan = true;
    state.scanConsecutiveErrors += 1;
    if (state.scanConsecutiveErrors === 3) {
      showToast(t("radar.scanFailedRepeated"), "error");
    }
    renderRadar();
  } finally {
    state.isScanning = false;
    if (state.pendingScan) {
      state.pendingScan = false;
      runScan();
    } else {
      scheduleNextScan();
    }
  }
}

function updateTopConsoleButton() {
  const btn = $("btn-top-console");
  const countEl = $("top-console-count");
  if (!btn || !countEl) return;

  const managedCount = Object.keys(state.managedRunning).length;
  const crashedCount = Object.keys(state.crashedProjects).length;
  const isOpen = Boolean(state.activeLogProjectId);
  const toggleTarget = resolveConsoleToggleTarget(state);
  const shouldShow = isOpen || managedCount > 0 || crashedCount > 0 || Boolean(toggleTarget);

  btn.classList.toggle("hidden", !shouldShow);
  btn.classList.toggle("is-open", isOpen);
  btn.classList.toggle("is-running", managedCount > 0);
  btn.classList.toggle("has-crash", !isOpen && crashedCount > 0);
  btn.setAttribute("aria-pressed", String(isOpen));

  if (crashedCount > 0 && !isOpen) {
    countEl.textContent = `!`;
    countEl.classList.remove("hidden");
  } else if (managedCount > 0) {
    countEl.textContent = String(managedCount);
    countEl.classList.remove("hidden");
  } else {
    countEl.classList.add("hidden");
  }

  const tipParts = [];
  if (managedCount > 0) tipParts.push(t("nav.consoleManagedPart", { n: managedCount }));
  if (crashedCount > 0) tipParts.push(t("nav.consoleCrashPart", { n: crashedCount }));
  const titleText =
    tipParts.length > 0
      ? t("nav.consoleTitleDetail", { detail: tipParts.join(", ") })
      : t("nav.consoleTitle");
  btn.setAttribute("title", titleText);
}

function updateShellStatusAndCounts() {
  const managedCount = Object.keys(state.managedRunning).length;

  $("btn-stop-all").classList.toggle("hidden", managedCount === 0);
  $("btn-stop-all-projects").classList.toggle("hidden", managedCount === 0);

  $("radar-summary-text").textContent = (() => {
    const lanCount = state.ports.filter((p) => p.is_lan_exposed).length;
    const parts = [];
    if (managedCount > 0) parts.push(t("radar.managedPart", { n: managedCount }));
    if (lanCount > 0) parts.push(t("radar.lanPart", { n: lanCount }));
    return parts.length > 0 ? parts.join(" / ") : t("radar.subtitleDefault");
  })();

  const totalProjects = state.config.projects.length;
  const liveProjectsCount = state.config.projects.filter((proj) => {
    const { managedInfo, livePort } = findLiveMatchForProject(proj);
    return Boolean(managedInfo || livePort);
  }).length;
  const stoppedProjectsCount = Math.max(0, totalProjects - liveProjectsCount);
  const crashedCount = Object.keys(state.crashedProjects).length;
  const pinnedCount = state.config.projects.filter((p) => p.pinned).length;

  $("proj-summary-text").textContent = (() => {
    if (crashedCount > 0) return t("projects.subtitleCrashed", { count: crashedCount });
    if (managedCount > 0) return t("projects.subtitleManaged", { count: managedCount });
    if (pinnedCount > 0) return t("projects.subtitlePinned", { count: pinnedCount });
    return t("projects.subtitleDefault");
  })();

  $("count-proj-all").textContent = String(totalProjects);
  $("count-proj-running").textContent = String(liveProjectsCount);
  $("count-proj-stopped").textContent = String(stoppedProjectsCount);

  const radarNavCount = $("nav-radar-count");
  radarNavCount.textContent = String(state.devPorts);
  radarNavCount.classList.toggle("hidden", state.devPorts === 0);

  const projNavCount = $("nav-projects-count");
  projNavCount.textContent = String(liveProjectsCount);
  projNavCount.classList.toggle("hidden", liveProjectsCount === 0);

  $("count-dev").textContent = String(state.devPorts);
  $("count-all").textContent = String(state.totalPorts);

  updateTopConsoleButton();
}

function triggerScanWithFeedback() {
  const icon = $("btn-scan-now").querySelector(".spin-target");
  if (icon) {
    icon.classList.remove("spinning");
    void icon.offsetWidth;
    icon.classList.add("spinning");
  }
  runScan();
}

const actions = createActionHandlers({ runScan, updateShellStatusAndCounts });

function getSelectConfigs() {
  return {
    radarSort: {
      ariaLabel: t("radar.sortAria"),
      options: [
        { value: "default", label: t("radar.sortDefault") },
        { value: "port-asc", label: t("radar.sortPortAsc") },
        { value: "ram-desc", label: t("radar.sortRamDesc") },
      ],
    },
    projectsSort: {
      ariaLabel: t("projects.sortAria"),
      options: [
        { value: "running-first", label: t("projects.sortRunningFirst") },
        { value: "name-asc", label: t("projects.sortNameAsc") },
        { value: "saved-order", label: t("projects.sortSavedOrder") },
      ],
    },
    theme: {
      ariaLabel: t("settings.themeAria"),
      options: [
        { value: "system", label: t("settings.themeSystem") },
        { value: "light", label: t("settings.themeLight") },
        { value: "dark", label: t("settings.themeDark") },
      ],
    },
    language: {
      ariaLabel: t("settings.languageAria"),
      options: [
        { value: "vi", label: "Tiếng Việt" },
        { value: "en", label: "English" },
      ],
    },
    closeAction: {
      ariaLabel: t("settings.closeActionAria"),
      options: [
        { value: "tray", label: t("settings.closeTray") },
        { value: "quit", label: t("settings.closeQuit") },
      ],
    },
    preferredEditor: {
      ariaLabel: t("settings.editorAria"),
      options: [
        { value: "auto", label: t("settings.editorAuto") },
        { value: "vscode", label: "VS Code" },
        { value: "cursor", label: "Cursor" },
        { value: "windsurf", label: "Windsurf" },
        { value: "antigravity", label: "Antigravity" },
      ],
    },
    scanInterval: {
      ariaLabel: t("settings.scanIntervalAria"),
      options: [
        { value: "1000", label: t("settings.scanInterval1000") },
        { value: "1500", label: t("settings.scanInterval1500") },
        { value: "3000", label: t("settings.scanInterval3000") },
        { value: "5000", label: t("settings.scanInterval5000") },
      ],
    },
  };
}

function refreshSelectTranslations() {
  const cfgs = getSelectConfigs();
  Object.entries(cfgs).forEach(([key, cfg]) => {
    state.selectControls[key]?.setOptions(cfg.options, cfg.ariaLabel);
  });
}

// ===== Event Wiring =====
function bindEvents() {
  const selectCfgs = getSelectConfigs();

  state.selectControls.radarSort = mountFluentSelect($("select-radar-sort"), {
    options: selectCfgs.radarSort.options,
    value: state.radarSort,
    minWidth: 156,
    onChange: (val) => {
      state.radarSort = val;
      renderRadar();
      persistSettings({ radar_sort: val });
    },
  });

  state.selectControls.projectsSort = mountFluentSelect($("select-projects-sort"), {
    options: selectCfgs.projectsSort.options,
    value: state.projectsSort,
    minWidth: 162,
    onChange: (val) => {
      state.projectsSort = val;
      renderProjects();
      persistSettings({ projects_sort: val });
    },
  });

  state.selectControls.theme = mountFluentSelect($("select-theme"), {
    options: selectCfgs.theme.options,
    value: state.config.settings.theme,
    onChange: (theme) => persistSettings({ theme }),
  });

  state.selectControls.language = mountFluentSelect($("select-language"), {
    options: selectCfgs.language.options,
    value: state.config.settings.language || "vi",
    onChange: (language) => persistSettings({ language }),
  });

  state.selectControls.closeAction = mountFluentSelect($("select-close-action"), {
    options: selectCfgs.closeAction.options,
    value: state.config.settings.close_action || "tray",
    onChange: (close_action) => persistSettings({ close_action }),
  });

  state.selectControls.preferredEditor = mountFluentSelect($("select-editor"), {
    options: selectCfgs.preferredEditor.options,
    value: state.config.settings.preferred_editor || "auto",
    onChange: (preferred_editor) => persistSettings({ preferred_editor }),
  });

  state.selectControls.scanInterval = mountFluentSelect($("select-scan-interval"), {
    options: selectCfgs.scanInterval.options,
    value: String(state.config.settings.scan_interval_ms),
    onChange: (val) => persistSettings({ scan_interval_ms: Number(val) }, scheduleNextScan),
  });

  setLanguageChangeHook((_, changed) => {
    refreshSelectTranslations();
    updateShellStatusAndCounts();
    syncAdvancedSummaryPreview();
    if (changed) {
      renderRadar();
      renderProjects();
      renderLogTabs();
      updateLogDrawerStatus();
      if (state.activeLogProjectId) renderLogs(false);
    }
  });

  // Top Nav tabs & Console Toggle
  document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });
  $("btn-top-console").addEventListener("click", actions.toggleConsoleDrawer);

  $("btn-stop-all").addEventListener("click", actions.handleStopAllProjects);
  $("btn-stop-all-projects").addEventListener("click", actions.handleStopAllProjects);
  $("btn-quit-all-settings").addEventListener("click", actions.handleQuitAll);

  // Smart contextual empty state CTAs
  $("btn-empty-radar-action").addEventListener("click", (e) => {
    const action = e.currentTarget.dataset.emptyAction;
    if (action === "clear-search") {
      state.radarSearch = "";
      $("radar-search").value = "";
      syncSearchControls($("radar-search"), $("radar-search-clear"), $("radar-search-kbd"));
      $("radar-search").focus();
      renderRadar();
    } else {
      switchTab("projects");
    }
  });

  $("btn-empty-radar-secondary").addEventListener("click", () => {
    state.showAllPorts = true;
    $("filter-all").classList.add("active");
    $("filter-all").setAttribute("aria-selected", "true");
    $("filter-dev").classList.remove("active");
    $("filter-dev").setAttribute("aria-selected", "false");
    runScan();
  });

  $("btn-empty-proj-action").addEventListener("click", (e) => {
    const action = e.currentTarget.dataset.emptyAction;
    if (action === "reset-filter") {
      state.projectsSearch = "";
      $("projects-search").value = "";
      syncSearchControls($("projects-search"), $("projects-search-clear"), $("projects-search-kbd"));
      state.projectsFilter = "all";
      document.querySelectorAll("[data-proj-filter]").forEach((b) => {
        const active = b.dataset.projFilter === "all";
        b.classList.toggle("active", active);
        b.setAttribute("aria-selected", String(active));
      });
      renderProjects();
    } else {
      openProjectModal(null);
    }
  });

  $("btn-scan-now").addEventListener("click", triggerScanWithFeedback);
  $("btn-scan-workspace").addEventListener("click", openWorkspaceScanFlow);

  // SearchBoxes
  $("radar-search").addEventListener("input", (e) => {
    state.radarSearch = e.target.value;
    syncSearchControls($("radar-search"), $("radar-search-clear"), $("radar-search-kbd"));
    renderRadar();
  });
  $("radar-search-clear").addEventListener("click", () => {
    state.radarSearch = "";
    $("radar-search").value = "";
    syncSearchControls($("radar-search"), $("radar-search-clear"), $("radar-search-kbd"));
    $("radar-search").focus();
    renderRadar();
  });

  $("filter-dev").addEventListener("click", () => {
    state.showAllPorts = false;
    $("filter-dev").classList.add("active");
    $("filter-dev").setAttribute("aria-selected", "true");
    $("filter-all").classList.remove("active");
    $("filter-all").setAttribute("aria-selected", "false");
    runScan();
  });
  $("filter-all").addEventListener("click", () => {
    state.showAllPorts = true;
    $("filter-all").classList.add("active");
    $("filter-all").setAttribute("aria-selected", "true");
    $("filter-dev").classList.remove("active");
    $("filter-dev").setAttribute("aria-selected", "false");
    runScan();
  });

  $("btn-add-project").addEventListener("click", () => openProjectModal(null));
  $("projects-search").addEventListener("input", (e) => {
    state.projectsSearch = e.target.value;
    syncSearchControls($("projects-search"), $("projects-search-clear"), $("projects-search-kbd"));
    renderProjects();
  });
  $("projects-search-clear").addEventListener("click", () => {
    state.projectsSearch = "";
    $("projects-search").value = "";
    syncSearchControls($("projects-search"), $("projects-search-clear"), $("projects-search-kbd"));
    $("projects-search").focus();
    renderProjects();
  });

  document.querySelectorAll("[data-proj-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.projectsFilter = btn.dataset.projFilter;
      document.querySelectorAll("[data-proj-filter]").forEach((b) => {
        const active = b === btn;
        b.classList.toggle("active", active);
        b.setAttribute("aria-selected", String(active));
      });
      renderProjects();
    });
  });

  const menuCallbacks = {
    openLog: openLogDrawer,
    restartProject: actions.handleRestartProject,
    openTool: actions.invokePathTool,
    openUrl: actions.openExternalUrl,
    saveFromPort: savePortAsProject,
    deleteProject: actions.handleDeleteProject,
    gotoProject: actions.gotoSavedProject,
    togglePin: actions.handleTogglePin,
  };

  // Delegated actions & row inspector toggling
  document.addEventListener("click", async (e) => {
    const btn = e.target.closest("[data-action]");
    if (btn) {
      const action = btn.dataset.action;
      switch (action) {
        case "toggle-row":
          actions.toggleRowExpansion(btn);
          return;
        case "copy-socket":
          await actions.handleCopySocket(btn.dataset.socketKey, btn.dataset.url);
          return;
        case "copy-text":
          await copyToClipboard(btn.dataset.copyValue, btn.dataset.copyLabel);
          return;
        case "open-url":
          await actions.openExternalUrl(btn.dataset.url);
          return;
        case "open-terminal":
          await actions.invokePathTool("open_terminal", btn.dataset.path, t("common.errOpenTerminal"));
          return;
        case "open-editor":
          await actions.invokePathTool("open_in_editor", btn.dataset.path, t("common.errOpenEditor"));
          return;
        case "open-log":
          await openLogDrawer(btn.dataset.projectId);
          return;
        case "goto-project":
          actions.gotoSavedProject(btn.dataset.id);
          return;
        case "save-from-port":
          await savePortAsProject(Number(btn.dataset.port), Number(btn.dataset.pid));
          return;
        case "kill-port":
          await actions.handleKillPort(Number(btn.dataset.port), Number(btn.dataset.pid));
          return;
        case "start-project":
          await actions.handleStartProject(btn.dataset.id);
          return;
        case "stop-project":
          await actions.handleStopProject(btn.dataset.id);
          return;
        case "restart-project":
          await actions.handleRestartProject(btn.dataset.id);
          return;
        case "edit-project": {
          const proj = state.config.projects.find((p) => p.id === btn.dataset.id);
          if (proj) openProjectModal(proj);
          return;
        }
        case "toggle-pin":
          e.stopPropagation();
          await actions.handleTogglePin(btn.dataset.id);
          return;
        case "radar-menu": {
          e.stopPropagation();
          const port = Number(btn.dataset.port);
          const pid = Number(btn.dataset.pid);
          const item = state.ports.find((p) => p.port === port && p.pid === pid);
          if (item) openRadarRowMenu(btn, item, menuCallbacks);
          return;
        }
        case "proj-menu": {
          e.stopPropagation();
          const proj = state.config.projects.find((p) => p.id === btn.dataset.id);
          if (proj) openProjectRowMenu(btn, proj, menuCallbacks);
          return;
        }
      }
    }

    if (e.target.closest("button, a, input")) return;
    actions.toggleRowExpansion(e.target);
  });

  bindModalEvents({
    runScan,
    updateShellStatusAndCounts,
    handleStartProject: actions.handleStartProject,
  });

  // Log Drawer
  bindLogDrawerEvents({
    startProject: actions.handleStartProject,
    stopProject: actions.handleStopProject,
    restartProject: actions.handleRestartProject,
    onDrawerStateChange: updateTopConsoleButton,
  });

  // Settings toggles
  systemDarkMedia.addEventListener("change", () => {
    if (state.config.settings.theme === "system") {
      applySettingsToDom(state.config.settings);
    }
  });

  $("setting-always-on-top").addEventListener("change", (e) => {
    persistSettings({ always_on_top: e.target.checked });
  });

  $("setting-launch-at-login")?.addEventListener("change", (e) => {
    persistSettings({ launch_at_login: e.target.checked });
  });

  $("setting-confirm-kill").addEventListener("change", (e) => {
    persistSettings({ confirm_external_kill: e.target.checked });
  });

  $("setting-auto-open").addEventListener("change", (e) => {
    persistSettings({ auto_open_browser: e.target.checked });
  });

  $("btn-open-config-dir").addEventListener("click", async () => {
    try {
      await invoke("open_config_dir");
    } catch (err) {
      showToast(`${t("common.errOpenFolder")}: ${err}`, "error");
    }
  });

  $("btn-copy-config-path").addEventListener("click", async () => {
    const path = state.appInfo.config_path || "%AppData%\\com.portdock.app\\config.json";
    await copyToClipboard(path, t("settings.copiedConfigPath"));
  });

  bindGlobalHotkeys({
    toggleConsoleDrawer: actions.toggleConsoleDrawer,
    triggerScanWithFeedback,
  });

  // Pause polling when hidden to tray
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      clearScanTimer();
    } else if (!state.isWindowHidden) {
      runScan();
    }
  });
}

async function init() {
  bindEvents();

  let initDone = false;
  let windowShownDuringInit = false;

  await listen("window-hidden", () => {
    state.isWindowHidden = true;
    clearScanTimer();
    try {
      if (!localStorage.getItem("portdock-tray-hint-seen")) {
        state.hiddenOnceHintPending = true;
      }
    } catch {
      // Ignore storage restriction
    }
  });

  await listen("window-shown", () => {
    windowShownDuringInit = true;
    state.isWindowHidden = false;
    if (initDone) {
      runScan();
    }
    if (state.hiddenOnceHintPending) {
      state.hiddenOnceHintPending = false;
      try {
        localStorage.setItem("portdock-tray-hint-seen", "1");
      } catch {
        // Ignore storage restriction
      }
      showToast(t("actions.trayHintToast"), "info", { durationMs: 6500 });
    }
  });

  try {
    const [cfg, info] = await Promise.all([
      invoke("get_config"),
      invoke("get_app_info"),
    ]);
    state.config = cfg;
    state.lastCommittedSettings = { ...cfg.settings };
    state.appInfo = info;
    if (info.started_hidden && !windowShownDuringInit) {
      state.isWindowHidden = true;
    }
    const ver = info.version || "0.2.2";
    $("about-version").textContent = `v${ver}`;
    if (info.config_path) {
      $("about-config-path").textContent = info.config_path;
      $("about-config-path").setAttribute("title", info.config_path);
    }
    applySettingsToDom(cfg.settings);
    if (info.config_recovered) {
      const backupLoc = info.config_backup_path || "config.json.bak";
      showToast(t("actions.configRecovered", { path: backupLoc }), "error", {
        durationMs: 8000,
      });
    }
  } catch (err) {
    showToast(t("actions.configLoadErr", { err }), "error");
  }

  await listen("project-log", (event) => {
    enqueueLiveLogEntry(event.payload);
  });

  await listen("project-url", (event) => {
    const payload = event.payload;
    if (!payload) return;
    if (state.managedRunning[payload.project_id]) {
      state.managedRunning[payload.project_id] = {
        ...state.managedRunning[payload.project_id],
        detected_port: payload.port,
        detected_url: payload.url,
      };
    }
    updateShellStatusAndCounts();
    updateLogDrawerStatus();
    renderProjects();
  });

  await listen("project-status", (event) => {
    const payload = event.payload;
    if (!payload) return;
    let crashedProjectId = null;
    if (payload.running) {
      delete state.crashedProjects[payload.project_id];
      const prev = state.managedRunning[payload.project_id];
      state.managedRunning[payload.project_id] = {
        ...(prev || {}),
        pid: payload.pid || prev?.pid || 0,
        expected_port: prev?.expected_port ?? null,
        detected_port: prev?.detected_port ?? null,
        detected_url: prev?.detected_url ?? null,
        started_at_ms: prev?.started_at_ms || Date.now(),
      };
    } else {
      delete state.managedRunning[payload.project_id];
      const proj = state.config.projects.find((p) => p.id === payload.project_id);
      const projName = proj?.name || payload.project_id;
      if (payload.exit_code !== null && payload.exit_code !== undefined && payload.exit_code !== 0) {
        state.crashedProjects[payload.project_id] = {
          exitCode: payload.exit_code,
          at: Date.now(),
        };
        crashedProjectId = payload.project_id;
        state.lastLogProjectId = payload.project_id;
        showToast(
          t("actions.crashToast", { name: projName, code: payload.exit_code }),
          "error",
          {
            action: {
              label: t("radar.viewLog"),
              onClick: () => openLogDrawer(payload.project_id),
            },
          }
        );
      } else if (payload.exit_code === 0 && payload.user_stopped === false) {
        state.lastLogProjectId = payload.project_id;
        showToast(t("actions.cleanExitToast", { name: projName }), "info", {
          action: {
            label: t("radar.viewLog"),
            onClick: () => openLogDrawer(payload.project_id),
          },
        });
      }
    }
    updateShellStatusAndCounts();
    renderLogTabs();
    updateLogDrawerStatus();
    renderProjects();
    if (crashedProjectId) {
      const hasModalOpen =
        !$("project-modal").classList.contains("hidden") ||
        !$("workspace-scan-modal").classList.contains("hidden") ||
        !$("conflict-modal").classList.contains("hidden") ||
        !$("confirm-modal").classList.contains("hidden");
      const isViewingOtherLog =
        Boolean(state.activeLogProjectId) && state.activeLogProjectId !== crashedProjectId;
      if (!hasModalOpen && !isViewingOtherLog) {
        openLogDrawer(crashedProjectId);
      }
    }
    if (!state.isWindowHidden && !document.hidden) {
      runScan();
    }
  });

  await listen("close-confirm-quit", () => {
    if ($("confirm-modal").classList.contains("hidden")) {
      actions.handleQuitAll();
    }
  });

  await listen("tray-start-conflict", (event) => {
    const projId = event.payload;
    if (!projId) return;
    switchTab("projects");
    actions.handleStartProject(projId);
  });

  await listen("tray-start-error", (event) => {
    const payload = event.payload;
    if (!payload) return;
    showToast(
      t("actions.trayStartErr", {
        name: payload.project_name || t("actions.fallbackProjectName"),
        err: payload.message || "",
      }),
      "error"
    );
  });

  initDone = true;
  updateShellStatusAndCounts();
  renderProjects();
  if (!state.isWindowHidden && !document.hidden) {
    await runScan();
  }
}

window.addEventListener("DOMContentLoaded", init);
