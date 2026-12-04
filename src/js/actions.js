import {
  $,
  SVG,
  invoke,
  isSystemProtectedPort,
  resolveConsoleToggleTarget,
  state,
  syncSearchControls,
} from "./state.js";
import {
  copyToClipboard,
  openConfirm,
  openDialog,
  showToast,
  switchTab,
} from "./ui.js";
import { renderRadar } from "./radar.js";
import { renderProjects } from "./projects.js";
import { closeLogDrawer, openLogDrawer, updateLogDrawerStatus } from "./logs.js";
import { formatSpawnerLabel, t } from "./i18n.js";

export function createActionHandlers({ runScan, updateShellStatusAndCounts }) {
  async function toggleConsoleDrawer() {
    if (state.activeLogProjectId) {
      closeLogDrawer();
      return;
    }
    const targetId = resolveConsoleToggleTarget(state);
    if (!targetId) {
      showToast(t("actions.consoleEmpty"), "info");
      return;
    }
    await openLogDrawer(targetId);
  }

  async function handleCopySocket(socketKey, url) {
    const ok = await copyToClipboard(url, t("common.copiedText", { value: url }));
    if (!ok) return;
    if (state.copiedSocketTimer) clearTimeout(state.copiedSocketTimer);
    state.copiedSocketKey = socketKey;
    renderRadar();
    renderProjects();
    state.copiedSocketTimer = setTimeout(() => {
      state.copiedSocketKey = null;
      renderRadar();
      renderProjects();
    }, 1200);
  }

  async function handleKillPort(port, pid) {
    const pendingKey = `kill:${port}:${pid}`;
    if (state.pendingKeys.has(pendingKey)) return;

    const item = state.ports.find((p) => p.port === port && p.pid === pid);
    const managedId = item?.managed_project_id || null;
    const shouldConfirm =
      !managedId &&
      (state.config.settings.confirm_external_kill || item?.category === "system");

    const doKill = async () => {
      if (state.pendingKeys.has(pendingKey)) return;
      state.pendingKeys.add(pendingKey);
      renderRadar();
      renderProjects();
      try {
        const res = await invoke("kill_port", {
          pid,
          port,
          managedProjectId: managedId,
        });
        showToast(res.message, res.port_freed ? "success" : "error");
        await runScan();
      } catch (err) {
        showToast(t("actions.killErr", { err }), "error");
      } finally {
        state.pendingKeys.delete(pendingKey);
        renderRadar();
        renderProjects();
      }
    };

    if (shouldConfirm) {
      const label = item?.project_name || `PID ${pid}`;
      const extraWarning =
        item?.category === "system" ? t("actions.killSystemExtra") : "";
      openConfirm(
        t("actions.killConfirmTitle", { port }),
        t("actions.killConfirmBody", { label, pid, port, extra: extraWarning }),
        t("actions.killConfirmOk"),
        doKill
      );
    } else {
      await doKill();
    }
  }

  async function handleStartProject(id, { killConflict = false, forceSkipCheck = false } = {}) {
    const proj = state.config.projects.find((p) => p.id === id);
    if (!proj) return;
    if (
      state.pendingKeys.has(`start:${id}`) ||
      state.pendingKeys.has(`restart:${id}`) ||
      state.pendingKeys.has(`stop:${id}`)
    ) {
      return;
    }

    const pendingKey = `start:${id}`;
    state.pendingKeys.add(pendingKey);
    renderProjects();
    updateShellStatusAndCounts();
    updateLogDrawerStatus();

    try {
      if (!killConflict && !forceSkipCheck && proj.port) {
        try {
          const conflict = await invoke("check_port_conflict", { port: proj.port });
          if (conflict && conflict.managed_project_id !== id) {
            state.pendingConflictStart = { id, port: proj.port };
            const isProtected = isSystemProtectedPort(conflict);
            const killStartBtn = $("btn-conflict-kill-start");
            if (killStartBtn) {
              killStartBtn.disabled = isProtected;
              killStartBtn.title = isProtected ? t("modalConflict.protectedHint") : "";
            }
            $("conflict-message").textContent = isProtected
              ? t("modalConflict.protectedMsg", {
                  port: conflict.port,
                  project: conflict.project_name,
                  proc: conflict.process_name,
                  pid: conflict.pid,
                  target: proj.name,
                })
              : t("modalConflict.externalMsg", {
                  port: conflict.port,
                  project: conflict.project_name,
                  proc: conflict.process_name,
                  pid: conflict.pid,
                  spawner: formatSpawnerLabel(conflict.spawner),
                  target: proj.name,
                });
            openDialog(
              $("conflict-modal"),
              isProtected ? $("btn-conflict-force-start") : $("btn-conflict-kill-start")
            );
            return;
          }
        } catch {
          // Proceed cleanly if pre-flight check itself fails.
        }
      }

      delete state.crashedProjects[id];
      state.lastLogProjectId = id;
      await invoke("start_project", { id, killConflict });
      if (state.activeLogProjectId) {
        await openLogDrawer(id);
      } else {
        showToast(t("actions.startedToast", { name: proj.name }), "success", {
          action: {
            label: t("radar.viewLog"),
            onClick: () => openLogDrawer(id),
          },
        });
      }
      await runScan();
    } catch (err) {
      showToast(t("actions.startErr", { err }), "error");
    } finally {
      state.pendingKeys.delete(pendingKey);
      renderProjects();
      updateShellStatusAndCounts();
      updateLogDrawerStatus();
    }
  }

  async function handleStopProject(id) {
    const pendingKey = `stop:${id}`;
    if (
      state.pendingKeys.has(pendingKey) ||
      state.pendingKeys.has(`restart:${id}`) ||
      state.pendingKeys.has(`start:${id}`)
    ) {
      return;
    }
    state.pendingKeys.add(pendingKey);
    renderProjects();
    updateLogDrawerStatus();
    try {
      const res = await invoke("stop_project", { id });
      showToast(res.message, res.port_freed ? "success" : "error");
      await runScan();
    } catch (err) {
      showToast(t("actions.stopErr", { err }), "error");
    } finally {
      state.pendingKeys.delete(pendingKey);
      renderProjects();
      updateLogDrawerStatus();
    }
  }

  async function handleRestartProject(id) {
    if (!state.managedRunning[id]) {
      return handleStartProject(id);
    }
    const pendingKey = `restart:${id}`;
    if (
      state.pendingKeys.has(pendingKey) ||
      state.pendingKeys.has(`start:${id}`) ||
      state.pendingKeys.has(`stop:${id}`)
    ) {
      return;
    }
    const proj = state.config.projects.find((p) => p.id === id);
    delete state.crashedProjects[id];
    state.lastLogProjectId = id;
    state.pendingKeys.add(pendingKey);
    renderProjects();
    updateShellStatusAndCounts();
    updateLogDrawerStatus();
    try {
      await invoke("restart_project", { id });
      if (state.activeLogProjectId) {
        await openLogDrawer(id);
      } else {
        showToast(
          t("actions.restartedToast", {
            name: proj?.name || t("actions.fallbackProjectName"),
          }),
          "success",
          {
            action: {
              label: t("radar.viewLog"),
              onClick: () => openLogDrawer(id),
            },
          }
        );
      }
      await runScan();
    } catch (err) {
      showToast(t("actions.restartErr", { err }), "error");
    } finally {
      state.pendingKeys.delete(pendingKey);
      renderProjects();
      updateShellStatusAndCounts();
      updateLogDrawerStatus();
    }
  }

  function setStopAllPending(pending) {
    state.isStoppingAll = pending;
    [$("btn-stop-all"), $("btn-stop-all-projects")].forEach((btn) => {
      if (!btn) return;
      btn.disabled = pending;
      btn.classList.toggle("is-pending", pending);
      const labelKey = pending ? "common.stopping" : "common.stopAll";
      const iconHtml = pending
        ? '<span class="btn-spinner" aria-hidden="true"></span>'
        : SVG.stop;
      btn.innerHTML = `${iconHtml}<span data-i18n="${labelKey}">${t(labelKey)}</span>`;
    });
  }

  async function executeStopAllProjects() {
    if (state.isStoppingAll) return;
    setStopAllPending(true);
    try {
      const stopped = await invoke("stop_all_projects");
      showToast(
        stopped > 0
          ? t("actions.stopAllDone", { count: stopped })
          : t("actions.stopAllNone"),
        "success"
      );
      await runScan();
    } catch (err) {
      showToast(t("actions.stopAllErr", { err }), "error");
    } finally {
      setStopAllPending(false);
    }
  }

  function handleStopAllProjects() {
    const activeCount = Object.keys(state.managedRunning).length;
    if (activeCount >= 2) {
      openConfirm(
        t("actions.stopAllConfirmTitle", { count: activeCount }),
        t("actions.stopAllConfirmBody", { count: activeCount }),
        t("actions.stopAllConfirmOk"),
        executeStopAllProjects
      );
      return;
    }
    executeStopAllProjects();
  }

  async function handleQuitAll() {
    const activeCount = Object.keys(state.managedRunning).length;
    if (activeCount > 0) {
      openConfirm(
        t("actions.quitConfirmTitle"),
        t("actions.quitConfirmBody", { count: activeCount }),
        t("actions.quitConfirmOk"),
        async () => {
          await invoke("quit_and_stop_all");
        }
      );
    } else {
      await invoke("quit_and_stop_all");
    }
  }

  function handleDeleteProject(id) {
    const proj = state.config.projects.find((p) => p.id === id);
    if (!proj) return;
    openConfirm(
      t("actions.deleteConfirmTitle", { name: proj.name }),
      t("actions.deleteConfirmBody"),
      t("actions.deleteConfirmOk"),
      async () => {
        try {
          state.config.projects = await invoke("delete_project", { id });
          delete state.crashedProjects[id];
          if (state.expandedProjectId === id) state.expandedProjectId = null;
          if (state.lastLogProjectId === id) state.lastLogProjectId = null;
          if (state.activeLogProjectId === id) closeLogDrawer();
          updateShellStatusAndCounts();
          renderProjects();
          await runScan();
          showToast(t("actions.deletedToast", { name: proj.name }), "success");
        } catch (err) {
          showToast(t("actions.deleteErr", { err }), "error");
        }
      }
    );
  }

  async function handleTogglePin(id) {
    const proj = state.config.projects.find((p) => p.id === id);
    if (!proj) return;
    try {
      state.config.projects = await invoke("toggle_project_pin", { id });
      updateShellStatusAndCounts();
      renderProjects();
      const updated = state.config.projects.find((p) => p.id === id);
      showToast(
        updated?.pinned
          ? t("actions.pinnedToast", { name: proj.name })
          : t("actions.unpinnedToast", { name: proj.name }),
        "info"
      );
    } catch (err) {
      showToast(t("actions.pinErr", { err }), "error");
    }
  }

  function gotoSavedProject(id) {
    if (!id) return;
    state.projectsFilter = "all";
    document.querySelectorAll("[data-proj-filter]").forEach((b) => {
      const active = b.dataset.projFilter === "all";
      b.classList.toggle("active", active);
      b.setAttribute("aria-selected", String(active));
    });
    state.projectsSearch = "";
    $("projects-search").value = "";
    syncSearchControls($("projects-search"), $("projects-search-clear"), $("projects-search-kbd"));
    state.expandedProjectId = id;
    switchTab("projects");
    renderProjects();
    requestAnimationFrame(() => {
      const targetRow = $("projects-list")?.querySelector(`[data-toggle-project="${CSS.escape(id)}"]`);
      targetRow?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    });
  }

  async function invokePathTool(cmd, path, errorPrefix) {
    try {
      await invoke(cmd, { path });
    } catch (err) {
      showToast(`${errorPrefix}: ${err}`, "error");
    }
  }

  async function openExternalUrl(url) {
    try {
      await invoke("open_url", { url });
    } catch (err) {
      showToast(t("common.errOpenBrowser", { err }), "error");
    }
  }

  function toggleRowExpansion(target) {
    if (window.getSelection()?.toString()) return false;
    const radarRow = target.closest("[data-toggle-radar]");
    if (radarRow) {
      const key = radarRow.dataset.toggleRadar;
      state.expandedRadarKey = state.expandedRadarKey === key ? null : key;
      renderRadar();
      return true;
    }
    const projRow = target.closest("[data-toggle-project]");
    if (projRow) {
      const id = projRow.dataset.toggleProject;
      state.expandedProjectId = state.expandedProjectId === id ? null : id;
      renderProjects();
      return true;
    }
    return false;
  }

  return {
    toggleConsoleDrawer,
    handleCopySocket,
    handleKillPort,
    handleStartProject,
    handleStopProject,
    handleRestartProject,
    handleStopAllProjects,
    handleQuitAll,
    handleDeleteProject,
    handleTogglePin,
    gotoSavedProject,
    invokePathTool,
    openExternalUrl,
    toggleRowExpansion,
  };
}
