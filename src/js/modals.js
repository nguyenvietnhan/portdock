import { $, invoke, state, validateEnvInput } from "./state.js";
import {
  closeConfirm,
  closeConflictModal,
  closeWorkspaceScanModal,
  showToast,
  switchTab,
} from "./ui.js";
import {
  applySavedVisibilityToScanList,
  closeProjectModal,
  detectAndPrefill,
  renderProjects,
  syncActivePresetChips,
  syncAdvancedSummaryPreview,
  syncWorkspaceScanToolbar,
} from "./projects.js";
import { t } from "./i18n.js";

export function bindModalEvents({ runScan, updateShellStatusAndCounts, handleStartProject }) {
  // Project Add/Edit ContentDialog
  $("btn-close-modal").addEventListener("click", closeProjectModal);
  $("btn-cancel-modal").addEventListener("click", closeProjectModal);
  $("project-modal").addEventListener("click", (e) => {
    if (e.target === $("project-modal")) closeProjectModal();
  });

  $("btn-pick-folder").addEventListener("click", async () => {
    try {
      const folder = await invoke("pick_folder");
      if (folder) {
        $("proj-path").value = folder;
        const isEditing = Boolean($("proj-id").value.trim());
        await detectAndPrefill(folder, { overwriteFields: !isEditing, fillEmptyFields: true });
      }
    } catch (err) {
      showToast(t("modalProject.pickFolderErr", { err }), "error");
    }
  });

  $("proj-path").addEventListener("blur", () => {
    const folder = $("proj-path").value.trim();
    const isEditing = Boolean($("proj-id").value.trim());
    if (folder) {
      detectAndPrefill(folder, { overwriteFields: false, fillEmptyFields: !isEditing });
    }
  });

  $("proj-command").addEventListener("input", syncActivePresetChips);
  $("proj-stack").addEventListener("input", syncAdvancedSummaryPreview);
  $("proj-notes").addEventListener("input", syncAdvancedSummaryPreview);
  $("proj-env").addEventListener("input", syncAdvancedSummaryPreview);
  $("proj-auto-open").addEventListener("change", syncAdvancedSummaryPreview);

  $("detected-presets").addEventListener("click", (e) => {
    const chip = e.target.closest(".preset-chip");
    if (!chip) return;
    $("proj-command").value = chip.dataset.cmd || "";
    $("proj-port").value = chip.dataset.port || "";
    syncActivePresetChips();
  });

  let isSavingProject = false;
  $("project-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    if (isSavingProject) return;

    const pathVal = $("proj-path").value.trim();
    const nameVal = $("proj-name").value.trim();
    const commandVal = $("proj-command").value.trim();
    const portRaw = $("proj-port").value.trim();
    const envVal = $("proj-env").value.replace(/\r\n/g, "\n").trim();

    if (!pathVal) {
      showToast(t("modalProject.errPathRequired"), "error");
      $("proj-path").focus();
      return;
    }
    if (!nameVal) {
      showToast(t("modalProject.errNameRequired"), "error");
      $("proj-name").focus();
      return;
    }
    if (!commandVal) {
      showToast(t("modalProject.errCommandRequired"), "error");
      $("proj-command").focus();
      return;
    }

    const parsedPort = portRaw ? Number(portRaw) : null;
    if (
      parsedPort !== null &&
      (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535)
    ) {
      showToast(t("modalProject.errPortRange"), "error");
      $("proj-port").focus();
      return;
    }

    const envCheck = validateEnvInput(envVal);
    if (!envCheck.ok) {
      const advEl = $("project-advanced");
      if (advEl) advEl.open = true;
      showToast(envCheck.error, "error");
      $("proj-env").focus();
      return;
    }

    const editId = $("proj-id").value.trim();
    const existingProj = editId ? state.config.projects.find((p) => p.id === editId) : null;
    const project = {
      id: editId,
      name: nameVal,
      path: pathVal,
      command: commandVal,
      port: parsedPort,
      stack: $("proj-stack").value.trim(),
      auto_open: $("proj-auto-open").checked,
      notes: $("proj-notes").value.trim(),
      env: envVal,
      pinned: Boolean(existingProj?.pinned),
    };

    isSavingProject = true;
    const saveBtn = $("btn-save-project");
    if (saveBtn) saveBtn.disabled = true;
    try {
      state.config.projects = await invoke("upsert_project", { project });
      closeProjectModal();
      updateShellStatusAndCounts();
      renderProjects();
      await runScan();
      showToast(t("modalProject.savedToast", { name: project.name }), "success");
    } catch (err) {
      showToast(t("modalProject.saveErr", { err }), "error");
    } finally {
      isSavingProject = false;
      if (saveBtn) saveBtn.disabled = false;
    }
  });

  // Bulk Workspace Scan Modal
  $("btn-close-scan-modal").addEventListener("click", closeWorkspaceScanModal);
  $("btn-cancel-scan").addEventListener("click", closeWorkspaceScanModal);
  $("workspace-scan-modal").addEventListener("click", (e) => {
    if (e.target === $("workspace-scan-modal")) closeWorkspaceScanModal();
  });
  $("scan-results-list").addEventListener("change", syncWorkspaceScanToolbar);
  $("btn-scan-toggle-saved").addEventListener("click", () => {
    state.hideSavedScanItems = !state.hideSavedScanItems;
    applySavedVisibilityToScanList();
  });
  $("btn-scan-toggle-all").addEventListener("click", () => {
    const checkboxes = Array.from(
      $("scan-results-list").querySelectorAll('input[type="checkbox"]:not(:disabled)')
    );
    const shouldCheck = checkboxes.some((cb) => !cb.checked);
    checkboxes.forEach((cb) => {
      cb.checked = shouldCheck;
    });
    syncWorkspaceScanToolbar();
  });

  let isImportingProjects = false;
  $("btn-import-selected").addEventListener("click", async () => {
    if (isImportingProjects) return;
    const selectedIndices = Array.from(
      $("scan-results-list").querySelectorAll('input[type="checkbox"]:checked')
    )
      .map((cb) => Number(cb.dataset.scanIdx))
      .filter((idx) => Number.isInteger(idx) && state.scannedProjects[idx]);

    if (selectedIndices.length === 0) return;

    const batch = selectedIndices.map((idx) => {
      const s = state.scannedProjects[idx];
      return {
        id: "",
        name: s.name,
        path: s.path,
        command: s.command,
        port: s.port || null,
        stack: s.stack,
        auto_open: false,
        notes: "",
        env: "",
        pinned: false,
      };
    });

    isImportingProjects = true;
    const importBtn = $("btn-import-selected");
    if (importBtn) importBtn.disabled = true;
    try {
      const res = await invoke("upsert_projects_batch", { projects: batch });
      const projects = Array.isArray(res) ? res : res?.projects || [];
      const addedCount = Array.isArray(res) ? batch.length : Number(res?.added_count ?? 0);
      state.config.projects = projects;
      closeWorkspaceScanModal();
      switchTab("projects");
      updateShellStatusAndCounts();
      renderProjects();
      await runScan();
      showToast(
        addedCount > 0
          ? t("modalScan.importedToast", { count: addedCount })
          : t("modalScan.importedNoneToast"),
        addedCount > 0 ? "success" : "info"
      );
    } catch (err) {
      showToast(t("modalScan.importErr", { err }), "error");
    } finally {
      isImportingProjects = false;
      syncWorkspaceScanToolbar();
    }
  });

  // Port Conflict Modal
  $("btn-close-conflict-modal").addEventListener("click", closeConflictModal);
  $("btn-conflict-cancel").addEventListener("click", closeConflictModal);
  $("conflict-modal").addEventListener("click", (e) => {
    if (e.target === $("conflict-modal")) closeConflictModal();
  });
  $("btn-conflict-kill-start").addEventListener("click", async () => {
    const target = state.pendingConflictStart;
    closeConflictModal();
    if (target) await handleStartProject(target.id, { killConflict: true });
  });
  $("btn-conflict-force-start").addEventListener("click", async () => {
    const target = state.pendingConflictStart;
    closeConflictModal();
    if (target) await handleStartProject(target.id, { forceSkipCheck: true });
  });

  // Confirm Modal
  $("btn-confirm-cancel").addEventListener("click", closeConfirm);
  $("confirm-modal").addEventListener("click", (e) => {
    if (e.target === $("confirm-modal")) closeConfirm();
  });
  $("btn-confirm-ok").addEventListener("click", async () => {
    const cb = state.confirmCallback;
    closeConfirm();
    if (cb) await cb();
  });
}
