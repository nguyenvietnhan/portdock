import { $, state } from "./state.js";
import {
  closeActiveSelectMenu,
  closeConfirm,
  closeConflictModal,
  closeWorkspaceScanModal,
  switchTab,
} from "./ui.js";
import { closeProjectModal, openProjectModal } from "./projects.js";
import { closeLogDrawer } from "./logs.js";

export function bindGlobalHotkeys({ toggleConsoleDrawer, triggerScanWithFeedback }) {
  // Keyboard arrow navigation for ARIA tablists
  document.addEventListener("keydown", (e) => {
    const tabBtn = e.target.closest?.('[role="tab"]');
    if (!tabBtn) return;
    const tablist = tabBtn.closest('[role="tablist"]');
    if (!tablist) return;
    const tabs = Array.from(tablist.querySelectorAll('[role="tab"]:not([disabled])'));
    if (tabs.length < 2) return;
    const idx = tabs.indexOf(tabBtn);
    if (idx === -1) return;
    let nextIdx = -1;
    if (e.key === "ArrowRight") nextIdx = (idx + 1) % tabs.length;
    else if (e.key === "ArrowLeft") nextIdx = (idx - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") nextIdx = 0;
    else if (e.key === "End") nextIdx = tabs.length - 1;
    if (nextIdx >= 0) {
      e.preventDefault();
      tabs[nextIdx].focus();
      tabs[nextIdx].click();
    }
  });

  // Native desktop UX: suppress WebView browser menu & bind productivity hotkeys
  document.addEventListener("contextmenu", (e) => {
    if (e.target.closest("input, textarea, .log-body, .row-path, .row-cmd, .inspector-val")) {
      return;
    }
    e.preventDefault();
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (state.activeMenuCleanup) {
        closeActiveSelectMenu(true);
      } else if (!$("conflict-modal").classList.contains("hidden")) {
        closeConflictModal();
      } else if (!$("confirm-modal").classList.contains("hidden")) {
        closeConfirm();
      } else if (!$("workspace-scan-modal").classList.contains("hidden")) {
        closeWorkspaceScanModal();
      } else if (!$("project-modal").classList.contains("hidden")) {
        closeProjectModal();
      } else if (!$("log-drawer").classList.contains("hidden")) {
        closeLogDrawer();
      }
      return;
    }

    const hasModalOpen =
      !$("project-modal").classList.contains("hidden") ||
      !$("workspace-scan-modal").classList.contains("hidden") ||
      !$("conflict-modal").classList.contains("hidden") ||
      !$("confirm-modal").classList.contains("hidden");

    if ((e.ctrlKey && !e.altKey && (e.key === "r" || e.key === "R")) || e.key === "F5") {
      e.preventDefault();
      if (hasModalOpen) return;
      triggerScanWithFeedback();
      return;
    }

    if (e.ctrlKey && !e.altKey && (e.key === "p" || e.key === "P")) {
      e.preventDefault();
      return;
    }

    if (!hasModalOpen && e.ctrlKey && !e.altKey && (e.code === "Backquote" || e.key === "`")) {
      e.preventDefault();
      toggleConsoleDrawer();
      return;
    }

    if (!hasModalOpen && e.ctrlKey && !e.altKey && ["1", "2", "3"].includes(e.key)) {
      e.preventDefault();
      const tabMap = { 1: "radar", 2: "projects", 3: "settings" };
      switchTab(tabMap[e.key]);
      return;
    }

    if (!hasModalOpen && e.ctrlKey && !e.altKey && (e.key === "n" || e.key === "N")) {
      e.preventDefault();
      switchTab("projects");
      openProjectModal(null);
      return;
    }

    if (e.ctrlKey && !e.altKey && (e.key === "f" || e.key === "F" || e.key === "k" || e.key === "K")) {
      e.preventDefault();
      if (hasModalOpen) return;
      const drawer = $("log-drawer");
      if (drawer && !drawer.classList.contains("hidden") && drawer.contains(document.activeElement)) {
        $("log-search").focus();
        $("log-search").select();
        return;
      }
      if (state.tab === "radar") {
        $("radar-search").focus();
        $("radar-search").select();
      } else if (state.tab === "projects") {
        $("projects-search").focus();
        $("projects-search").select();
      }
    }
  });
}
