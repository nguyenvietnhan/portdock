import {
  $,
  SVG,
  escapeHtml,
  findLiveMatchForProject,
  formatUptime,
  invoke,
  parseEnvVarKeys,
  resolveLiveUrl,
  sortProjectRows,
  state,
  syncKeyedList,
} from "./state.js";
import { renderInspectorField } from "./radar.js";
import { openDialog, closeDialog, openRowOverflowMenu, showToast } from "./ui.js";
import { getActiveLang, t } from "./i18n.js";

function renderProjectInspector(proj, managedInfo, livePort, liveUrl, isPending) {
  const isManagedRunning = Boolean(managedInfo);
  const envKeys = parseEnvVarKeys(proj.env);
  const envSummary =
    envKeys.length > 0
      ? `${envKeys.join(", ")} (${t("projects.envVarCount", { count: envKeys.length })})`
      : "";
  return `
    <div class="row-inspector">
      <div class="inspector-grid">
        ${renderInspectorField(t("projects.inspDir"), proj.path, { copyable: true })}
        ${renderInspectorField(t("projects.inspCmd"), proj.command, { copyable: true, multiline: true })}
        ${renderInspectorField(t("projects.inspUrl"), liveUrl, { copyable: true })}
        ${renderInspectorField(t("projects.inspStack"), proj.stack, { prose: true })}
        ${envSummary ? renderInspectorField(t("projects.inspEnv"), envSummary) : ""}
        ${renderInspectorField(t("projects.inspNotes"), proj.notes, { multiline: true, prose: true })}
      </div>
      <div class="inspector-actions">
        <button class="btn btn-secondary btn-row" type="button" data-action="open-log" data-project-id="${escapeHtml(proj.id)}">${SVG.terminal}<span>${escapeHtml(t("radar.viewLog"))}</span></button>
        <button class="btn btn-secondary btn-row" type="button" data-action="toggle-pin" data-id="${escapeHtml(proj.id)}">${SVG.pin}<span>${escapeHtml(proj.pinned ? t("projects.unpin") : t("projects.pin"))}</span></button>
        <button class="btn btn-secondary btn-row" type="button" data-action="edit-project" data-id="${escapeHtml(proj.id)}">${SVG.edit}<span>${escapeHtml(t("projects.edit"))}</span></button>
        ${
          isManagedRunning
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="restart-project" data-id="${escapeHtml(proj.id)}" ${isPending ? "disabled" : ""}>${SVG.restart}<span>${escapeHtml(t("common.restart"))}</span></button>`
            : ""
        }
        <button class="btn btn-ghost btn-row" type="button" data-action="open-terminal" data-path="${escapeHtml(proj.path)}">${SVG.terminal}<span>Terminal</span></button>
        <button class="btn btn-ghost btn-row" type="button" data-action="open-editor" data-path="${escapeHtml(proj.path)}">${SVG.code}<span>Editor</span></button>
      </div>
    </div>
  `;
}

export function renderProjects() {
  const tableWrap = $("projects-table-wrap");
  const listEl = $("projects-list");
  const emptyEl = $("projects-empty");
  const q = state.projectsSearch.trim().toLowerCase();
  const lang = getActiveLang();

  const mapped = state.config.projects.map((proj, index) => {
    const { managedInfo, livePort } = findLiveMatchForProject(proj);
    const isRunning = Boolean(managedInfo || livePort);
    const isCrashed = !isRunning && Boolean(state.crashedProjects[proj.id]);
    return { proj, managedInfo, livePort, isRunning, isCrashed, index };
  });

  const filtered = mapped.filter(({ proj, isRunning }) => {
    if (state.projectsFilter === "running" && !isRunning) return false;
    if (state.projectsFilter === "stopped" && isRunning) return false;
    if (!q) return true;
    const hay = [proj.name, proj.stack, proj.path, proj.command, proj.notes, String(proj.port || "")]
      .filter(Boolean)
      .join(" ")
      .toLowerCase();
    return hay.includes(q);
  });

  const items = sortProjectRows(filtered, state.projectsSort);

  if (items.length === 0) {
    syncKeyedList(listEl, []);
    tableWrap.classList.add("hidden");
    emptyEl.classList.remove("hidden");

    const titleEl = $("projects-empty-title");
    const descEl = $("projects-empty-desc");
    const btnEl = $("btn-empty-proj-action");

    if (state.config.projects.length === 0) {
      titleEl.textContent = t("projects.emptyNoneTitle");
      descEl.textContent = t("projects.emptyNoneDesc");
      btnEl.textContent = t("projects.emptyNoneCta");
      btnEl.className = "btn btn-accent";
      btnEl.dataset.emptyAction = "add-project";
    } else {
      titleEl.textContent = t("projects.emptyFilterTitle");
      descEl.textContent = t("projects.emptyFilterDesc");
      btnEl.textContent = t("projects.emptyFilterCta");
      btnEl.className = "btn btn-secondary";
      btnEl.dataset.emptyAction = "reset-filter";
    }
    return;
  }

  tableWrap.classList.remove("hidden");
  emptyEl.classList.add("hidden");

  const entries = items.map(({ proj, managedInfo, livePort }) => {
    const socketKey = `proj:${proj.id}`;
    const activePort = livePort?.port || managedInfo?.detected_port || proj.port || null;
    const liveUrl = resolveLiveUrl(managedInfo, livePort, activePort);
    const isManagedRunning = Boolean(managedInfo);
    const isExternalRunning = !isManagedRunning && Boolean(livePort);
    const crashInfo = !isManagedRunning && !isExternalRunning ? state.crashedProjects[proj.id] : null;
    const isStartPending = state.pendingKeys.has(`start:${proj.id}`) || state.pendingKeys.has(`restart:${proj.id}`);
    const isStopPending = state.pendingKeys.has(`stop:${proj.id}`);
    const isExtKillPending = livePort ? state.pendingKeys.has(`kill:${livePort.port}:${livePort.pid}`) : false;
    const isExpanded = state.expandedProjectId === proj.id;
    const isCopied = state.copiedSocketKey === socketKey;

    const statusClass = isManagedRunning
      ? "is-managed"
      : isExternalRunning
      ? "is-external"
      : crashInfo
      ? "is-crashed"
      : "is-stopped";

    const statusLabel = isManagedRunning
      ? livePort || managedInfo?.detected_url
        ? t("projects.statusRunning")
        : t("projects.statusStarting")
      : isExternalRunning
      ? t("projects.statusExternal")
      : crashInfo
      ? t("projects.statusExited", { code: crashInfo.exitCode })
      : t("projects.statusStopped");

    const uptime = formatUptime(livePort?.started_at_ms || managedInfo?.started_at_ms);
    const uptimeHtml = uptime ? `<span class="meta-slash">/</span>${uptime}` : "";

    const metaSubHtml = livePort
      ? `${livePort.memory_mb.toFixed(1)} MB${uptimeHtml}<span class="meta-slash">/</span>#${livePort.pid}`
      : managedInfo
      ? t("projects.metaStarting", { pid: managedInfo.pid || "..." })
      : crashInfo
      ? t("projects.metaCrashed")
      : "—";

    const copyIcon = isCopied ? SVG.check : SVG.copy;
    const portCell =
      livePort || managedInfo?.detected_url
        ? `<button class="port-socket ${statusClass} ${isCopied ? "is-copied" : ""}" type="button" data-action="copy-socket" data-socket-key="${escapeHtml(socketKey)}" data-url="${escapeHtml(liveUrl)}" title="${escapeHtml(t("common.clickToCopyUrl", { url: liveUrl }))}"><span>:${activePort}</span><span class="copy-glyph" aria-hidden="true">${copyIcon}</span></button>`
        : proj.port
        ? `<span class="port-socket ${crashInfo ? "is-crashed" : "is-stopped"}" title="${escapeHtml(crashInfo ? t("projects.portExpectedCrashed") : t("projects.portExpected"))}">:${proj.port}</span>`
        : `<span class="port-socket ${crashInfo ? "is-crashed" : "is-stopped"}">—</span>`;

    const stackHtml = proj.stack ? `<span class="row-tag">${escapeHtml(proj.stack)}</span>` : "";
    const lanHtml = livePort?.is_lan_exposed
      ? `<span class="row-indicator lan-indicator" title="${escapeHtml(t("radar.lanAria"))}" aria-label="${escapeHtml(t("radar.lanAria"))}">${SVG.lan}</span>`
      : "";
    const noteIconHtml = proj.notes
      ? `<span class="row-indicator note-indicator" title="${escapeHtml(proj.notes)}" aria-label="${escapeHtml(t("projects.noteAria", { note: proj.notes }))}">${SVG.note}</span>`
      : "";
    const pinIconHtml = proj.pinned
      ? `<button class="row-indicator pin-indicator" type="button" data-action="toggle-pin" data-id="${escapeHtml(proj.id)}" title="${escapeHtml(t("projects.unpinTitle"))}" aria-label="${escapeHtml(t("projects.unpinAria", { name: proj.name }))}">${SVG.pin}</button>`
      : "";

    let actionsHtml = "";
    if (isManagedRunning) {
      actionsHtml = `
        <button class="btn btn-secondary btn-row btn-row-icon" type="button" data-action="open-log" data-project-id="${escapeHtml(proj.id)}" title="${escapeHtml(t("projects.viewLogTitle"))}" aria-label="${escapeHtml(t("projects.viewLogTitle"))}">${SVG.terminal}</button>
        ${
          liveUrl
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="open-url" data-url="${escapeHtml(liveUrl)}" title="${escapeHtml(t("common.openInBrowser"))}">${SVG.external}<span>${escapeHtml(t("common.open"))}</span></button>`
            : ""
        }
        <button class="btn btn-quiet-danger btn-row ${isStopPending ? "is-pending" : ""}" type="button" data-action="stop-project" data-id="${escapeHtml(proj.id)}" ${isStopPending ? "disabled" : ""}>
          ${isStopPending ? '<span class="btn-spinner" aria-hidden="true"></span>' : SVG.stop}
          <span>${escapeHtml(t("common.stop"))}</span>
        </button>
      `;
    } else if (isExternalRunning) {
      actionsHtml = `
        ${
          liveUrl
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="open-url" data-url="${escapeHtml(liveUrl)}" title="${escapeHtml(t("common.openInBrowser"))}">${SVG.external}<span>${escapeHtml(t("common.open"))}</span></button>`
            : ""
        }
        <button class="btn btn-quiet-danger btn-row ${isExtKillPending ? "is-pending" : ""}" type="button" data-action="kill-port" data-port="${livePort.port}" data-pid="${livePort.pid}" ${isExtKillPending ? "disabled" : ""}>
          ${isExtKillPending ? '<span class="btn-spinner" aria-hidden="true"></span>' : SVG.stop}
          <span>${escapeHtml(t("common.kill"))}</span>
        </button>
      `;
    } else if (crashInfo) {
      actionsHtml = `
        <button class="btn btn-danger-soft btn-row" type="button" data-action="open-log" data-project-id="${escapeHtml(proj.id)}" title="${escapeHtml(t("projects.viewLogErrTitle"))}">${SVG.terminal}<span>${escapeHtml(t("projects.logShort"))}</span></button>
        <button class="btn btn-tonal btn-row ${isStartPending ? "is-pending" : ""}" type="button" data-action="start-project" data-id="${escapeHtml(proj.id)}" ${isStartPending ? "disabled" : ""}>
          ${isStartPending ? '<span class="btn-spinner" aria-hidden="true"></span>' : SVG.play}
          <span>${escapeHtml(isStartPending ? t("common.starting") : t("common.start"))}</span>
        </button>
      `;
    } else {
      actionsHtml = `
        <button class="btn btn-tonal btn-row ${isStartPending ? "is-pending" : ""}" type="button" data-action="start-project" data-id="${escapeHtml(proj.id)}" ${isStartPending ? "disabled" : ""}>
          ${isStartPending ? '<span class="btn-spinner" aria-hidden="true"></span>' : SVG.play}
          <span>${escapeHtml(isStartPending ? t("common.starting") : t("common.start"))}</span>
        </button>
      `;
    }

    const html = `
      <div class="ledger-row" data-toggle-project="${escapeHtml(proj.id)}">
        <div class="col-port">
          <button class="row-expand-btn" type="button" data-action="toggle-row" aria-expanded="${isExpanded ? "true" : "false"}" aria-label="${escapeHtml(t("projects.rowDetailsAria", { name: proj.name }))}">
            <span class="row-chevron" aria-hidden="true">${SVG.chevronRight}</span>
          </button>
          ${portCell}
        </div>
        <div class="col-main">
          <div class="row-title-line">
            ${pinIconHtml}
            <span class="row-name" title="${escapeHtml(proj.name)}">${escapeHtml(proj.name)}</span>
            ${stackHtml}
            ${lanHtml}
            ${noteIconHtml}
            <span class="mobile-meta status-text ${statusClass}">${escapeHtml(statusLabel)}</span>
          </div>
          <div class="row-cmd" title="${escapeHtml(proj.path)} — $ ${escapeHtml(proj.command)}"><span class="cmd-prefix">$</span>${escapeHtml(proj.command)}</div>
        </div>
        <div class="col-meta">
          <span class="status-text ${statusClass}">${escapeHtml(statusLabel)}</span>
          <span class="meta-sub">${metaSubHtml}</span>
        </div>
        <div class="col-actions">
          ${actionsHtml}
          <button class="btn-icon-subtle btn-row-more" type="button" data-action="proj-menu" data-id="${escapeHtml(proj.id)}" title="${escapeHtml(t("common.moreActions"))}" aria-label="${escapeHtml(t("common.moreActions"))}" aria-haspopup="menu" aria-expanded="false">
            ${SVG.moreHorizontal}
          </button>
        </div>
      </div>
      ${isExpanded ? renderProjectInspector(proj, managedInfo, livePort, liveUrl, isStartPending || isStopPending) : ""}
    `;

    // Note: memory_mb & uptime are intentionally omitted from sig so polling updates only patch .meta-sub text
    const sig = [
      lang,
      proj.name,
      proj.path,
      proj.command,
      proj.port || "",
      proj.stack || "",
      proj.notes || "",
      proj.env || "",
      proj.pinned ? "1" : "0",
      statusLabel,
      liveUrl || "",
      crashInfo ? String(crashInfo.exitCode) : "",
      livePort ? `${livePort.pid}:${livePort.port}:${livePort.is_lan_exposed}` : "",
      managedInfo ? `${managedInfo.pid}:${managedInfo.detected_port || ""}:${managedInfo.detected_url || ""}` : "",
      isExpanded ? "1" : "0",
      isCopied ? "1" : "0",
      isStartPending ? "1" : "0",
      isStopPending ? "1" : "0",
      isExtKillPending ? "1" : "0",
    ].join("|");

    return {
      key: proj.id,
      sig,
      metaSub: metaSubHtml,
      expanded: isExpanded,
      html,
      patch: (el) => {
        if (el.dataset.metaSub !== metaSubHtml) {
          const subEl = el.querySelector(".meta-sub");
          if (subEl) subEl.innerHTML = metaSubHtml;
          el.dataset.metaSub = metaSubHtml;
        }
      },
    };
  });

  syncKeyedList(listEl, entries);
}

// ===== Project Modal & Folder Detection =====
export function syncActivePresetChips() {
  const currentCmd = ($("proj-command")?.value || "").trim();
  const chips = $("detected-presets")?.querySelectorAll(".preset-chip");
  chips?.forEach((chip) => {
    chip.classList.toggle("is-active", (chip.dataset.cmd || "").trim() === currentCmd);
  });
}

export function syncAdvancedSummaryPreview() {
  const previewEl = $("project-advanced-preview");
  if (!previewEl) return;
  const parts = [];
  const stack = ($("proj-stack")?.value || "").trim();
  const notes = ($("proj-notes")?.value || "").trim();
  const envCount = parseEnvVarKeys($("proj-env")?.value || "").length;
  const autoOpen = Boolean($("proj-auto-open")?.checked);
  if (stack) parts.push(stack);
  if (envCount > 0) parts.push(t("modalProject.advancedPreviewEnv", { count: envCount }));
  if (notes) parts.push(t("modalProject.advancedPreviewNotes"));
  if (autoOpen) parts.push(t("modalProject.advancedPreviewAutoOpen"));
  previewEl.textContent =
    parts.length > 0 ? parts.join(" / ") : t("modalProject.advancedPreviewDefault");
}

function renderDetectedPresets(presets) {
  const row = $("detected-presets");
  if (!presets || presets.length === 0) {
    row.innerHTML = "";
    row.classList.add("hidden");
    return;
  }
  row.classList.remove("hidden");
  row.innerHTML =
    `<span class="field-label">${escapeHtml(t("modalProject.presetsLabel"))}</span>` +
    presets
      .map((p) => {
        const portSuffix = p.port ? ` / :${p.port}` : "";
        return `<button type="button" class="preset-chip" data-cmd="${escapeHtml(p.command)}" data-port="${p.port ?? ""}">${escapeHtml(p.label)}: ${escapeHtml(p.command)}${escapeHtml(portSuffix)}</button>`;
      })
      .join("");
  syncActivePresetChips();
}

let detectReqSeq = 0;

export async function detectAndPrefill(
  folderPath,
  { overwriteFields = true, fillEmptyFields = true } = {}
) {
  if (!folderPath) return;
  const reqId = ++detectReqSeq;
  try {
    const detected = await invoke("detect_project", { folder: folderPath });
    if (reqId !== detectReqSeq) return;
    renderDetectedPresets(detected.presets);
    if (overwriteFields || (fillEmptyFields && !$("proj-name").value.trim())) {
      $("proj-name").value = detected.name || "";
    }
    if (overwriteFields || (fillEmptyFields && !$("proj-stack").value.trim())) {
      $("proj-stack").value = detected.stack || "";
    }
    if (overwriteFields) {
      $("proj-command").value = detected.command || "";
      $("proj-port").value = detected.port ? String(detected.port) : "";
    } else if (fillEmptyFields) {
      if (!$("proj-command").value.trim() && detected.command) {
        $("proj-command").value = detected.command;
      }
      if (!$("proj-port").value.trim() && detected.port) {
        $("proj-port").value = String(detected.port);
      }
    }
    syncActivePresetChips();
    syncAdvancedSummaryPreview();
  } catch {
    if (reqId === detectReqSeq) {
      renderDetectedPresets([]);
    }
  }
}

export function openProjectModal(project = null, preDetected = null) {
  detectReqSeq += 1;
  $("project-form").reset();
  renderDetectedPresets([]);
  const isEditing = Boolean(project?.id);
  const advEl = $("project-advanced");
  if (project) {
    $("modal-title").textContent = isEditing
      ? t("modalProject.editTitle")
      : t("modalProject.saveFromPortTitle");
    $("proj-id").value = project.id || "";
    $("proj-name").value = project.name || "";
    $("proj-path").value = project.path || "";
    $("proj-command").value = project.command || "";
    $("proj-port").value = project.port ? String(project.port) : "";
    $("proj-stack").value = project.stack || "";
    $("proj-notes").value = project.notes || "";
    $("proj-env").value = project.env || "";
    $("proj-auto-open").checked = Boolean(project.auto_open);
    if (advEl) {
      advEl.open = Boolean(
        project.notes || project.auto_open || (project.env && project.env.trim())
      );
    }
    syncAdvancedSummaryPreview();
    if (preDetected) {
      renderDetectedPresets(preDetected.presets);
    } else if (project.path) {
      detectAndPrefill(project.path, {
        overwriteFields: false,
        fillEmptyFields: !isEditing,
      });
    }
  } else {
    $("modal-title").textContent = t("modalProject.addTitle");
    $("proj-id").value = "";
    if (advEl) advEl.open = false;
    syncAdvancedSummaryPreview();
  }
  const targetEl = !$("proj-path").value.trim() ? $("proj-path") : $("proj-name");
  openDialog($("project-modal"), targetEl);
}

export function closeProjectModal() {
  detectReqSeq += 1;
  closeDialog($("project-modal"));
}

export async function savePortAsProject(port, pid) {
  const item = state.ports.find((p) => p.port === port && p.pid === pid);
  if (!item) return;
  let detected = null;
  if (item.cwd) {
    try {
      detected = await invoke("detect_project", { folder: item.cwd });
    } catch {
      detected = null;
    }
  }
  openProjectModal(
    {
      id: "",
      name: detected?.name || item.project_name,
      path: item.cwd || "",
      command: detected?.command || item.cmdline || "",
      port: item.port,
      stack: detected?.stack || item.process_name.replace(/\.exe$/i, ""),
      auto_open: false,
      notes: "",
      env: "",
    },
    detected
  );
}

// ===== Bulk Workspace Scanner =====
let isWorkspaceScanning = false;

function formatScanRelativePath(rootDir, itemPath) {
  const normRoot = String(rootDir || "").replace(/[\\/]+$/, "");
  const normItem = String(itemPath || "").replace(/[\\/]+$/, "");
  if (
    normRoot &&
    normItem.length > normRoot.length &&
    normItem.toLowerCase().startsWith(normRoot.toLowerCase())
  ) {
    return normItem.slice(normRoot.length).replace(/^[\\/]+/, "");
  }
  return normItem;
}
export function applySavedVisibilityToScanList() {
  const toggleBtn = $("btn-scan-toggle-saved");
  if (toggleBtn) {
    toggleBtn.textContent = state.hideSavedScanItems
      ? t("modalScan.showSaved")
      : t("modalScan.hideSaved");
  }
  $("scan-results-list")
    ?.querySelectorAll(".scan-item.is-saved")
    .forEach((el) => {
      el.classList.toggle("hidden", state.hideSavedScanItems);
    });
}

export function syncWorkspaceScanToolbar() {
  const checkboxes = Array.from(
    $("scan-results-list").querySelectorAll('input[type="checkbox"]:not(:disabled)')
  );
  const checkedCount = checkboxes.filter((cb) => cb.checked).length;
  const allChecked = checkboxes.length > 0 && checkedCount === checkboxes.length;

  $("btn-scan-toggle-all").textContent = allChecked
    ? t("modalScan.deselectAll")
    : t("modalScan.selectAll");
  $("btn-scan-toggle-all").disabled = checkboxes.length === 0;
  $("btn-import-selected").textContent =
    checkedCount > 0
      ? t("modalScan.importSelectedCount", { count: checkedCount })
      : t("modalScan.importSelectedDefault");
  $("btn-import-selected").disabled = checkedCount === 0;
}

export async function openWorkspaceScanFlow() {
  if (isWorkspaceScanning) return;
  isWorkspaceScanning = true;
  const scanBtn = $("btn-scan-workspace");
  if (scanBtn) scanBtn.disabled = true;
  let dismissLoading = null;
  try {
    const folder = await invoke("pick_folder");
    if (!folder) return;

    dismissLoading = showToast(t("modalScan.loadingToast"), "info", { durationMs: 0 });
    const scanRes = await invoke("scan_workspace_projects", { rootDir: folder });
    dismissLoading();
    dismissLoading = null;

    const results = Array.isArray(scanRes) ? scanRes : scanRes?.items || [];
    const truncated = Boolean(!Array.isArray(scanRes) && scanRes?.truncated);

    const sortedResults = [...results].sort(
      (a, b) => Number(Boolean(a.already_saved)) - Number(Boolean(b.already_saved))
    );
    state.scannedProjects = sortedResults;
    state.hideSavedScanItems = false;

    $("scan-root-path").textContent = folder;
    const newCount = state.scannedProjects.filter((p) => !p.already_saved).length;
    const savedCount = state.scannedProjects.length - newCount;
    const truncNote = truncated ? t("modalScan.truncatedNote") : "";
    $("scan-summary-text").textContent =
      state.scannedProjects.length > 0
        ? t("modalScan.foundSummary", {
            total: state.scannedProjects.length,
            newCount,
            truncNote,
          })
        : t("modalScan.noneSummary", { truncNote });

    const toggleSavedBtn = $("btn-scan-toggle-saved");
    if (toggleSavedBtn) {
      toggleSavedBtn.classList.toggle("hidden", savedCount === 0 || newCount === 0);
    }

    const listEl = $("scan-results-list");
    if (state.scannedProjects.length === 0) {
      listEl.innerHTML = `<div class="scan-item is-saved"><div class="scan-item-main"><span class="scan-item-meta">${escapeHtml(t("modalScan.emptyHint"))}</span></div></div>`;
    } else {
      listEl.innerHTML = state.scannedProjects
        .map((item, idx) => {
          const portTag = item.port ? `:${item.port}` : t("modalScan.unknownPort");
          const savedBadge = item.already_saved ? t("modalScan.alreadySavedSuffix") : "";
          const relPath = formatScanRelativePath(folder, item.path);
          const relHtml =
            relPath && relPath.toLowerCase() !== item.name.toLowerCase()
              ? `<span class="scan-item-relpath">${escapeHtml(relPath)}</span>`
              : "";
          return `
            <label class="scan-item ${item.already_saved ? "is-saved" : ""}">
              <span class="fluent-checkbox scan-item-check">
                <input type="checkbox" data-scan-idx="${idx}" ${item.already_saved ? "disabled" : "checked"} />
                <span class="checkbox-box" aria-hidden="true">
                  <svg class="check-glyph" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="20 6 9 17 4 12"/>
                  </svg>
                </span>
              </span>
              <div class="scan-item-main">
                <div class="scan-item-title">
                  <span class="scan-item-name">${escapeHtml(item.name)}</span>
                  ${relHtml}
                  <span class="scan-item-meta">${escapeHtml(item.stack)}<span class="meta-slash">/</span>${escapeHtml(portTag)}${savedBadge}</span>
                </div>
                <div class="scan-item-cmd" title="${escapeHtml(item.path)} — $ ${escapeHtml(item.command)}">$ ${escapeHtml(item.command)}</div>
              </div>
            </label>
          `;
        })
        .join("");
    }

    applySavedVisibilityToScanList();
    syncWorkspaceScanToolbar();
    openDialog($("workspace-scan-modal"), $("btn-import-selected").disabled ? $("btn-cancel-scan") : $("btn-import-selected"));
  } catch (err) {
    dismissLoading?.();
    showToast(t("modalScan.scanErr", { err }), "error");
  } finally {
    isWorkspaceScanning = false;
    if (scanBtn) scanBtn.disabled = false;
  }
}

export function openProjectRowMenu(anchorBtn, proj, callbacks) {
  const { managedInfo } = findLiveMatchForProject(proj);
  const menuItems = [
    {
      label: t("radar.menuViewLog"),
      icon: SVG.terminal,
      onSelect: () => callbacks.openLog(proj.id),
    },
  ];
  if (managedInfo) {
    menuItems.push({
      label: t("common.restart"),
      icon: SVG.restart,
      onSelect: () => callbacks.restartProject(proj.id),
    });
  }
  menuItems.push(
    {
      label: proj.pinned ? t("projects.unpin") : t("projects.pinMenu"),
      icon: SVG.pin,
      onSelect: () => callbacks.togglePin(proj.id),
    },
    {
      label: t("common.openTerminalHere"),
      icon: SVG.terminal,
      onSelect: () => callbacks.openTool("open_terminal", proj.path, t("common.errOpenTerminal")),
    },
    {
      label: t("common.openInEditor"),
      icon: SVG.code,
      onSelect: () => callbacks.openTool("open_in_editor", proj.path, t("common.errOpenEditor")),
    },
    {
      label: t("common.openFolder"),
      icon: SVG.folder,
      onSelect: () => callbacks.openTool("open_folder", proj.path, t("common.errOpenFolder")),
    },
    { sep: true },
    {
      label: t("projects.editMenu"),
      icon: SVG.edit,
      onSelect: () => openProjectModal(proj),
    },
    {
      label: t("projects.deleteMenu"),
      icon: SVG.trash,
      danger: true,
      onSelect: () => callbacks.deleteProject(proj.id),
    }
  );
  openRowOverflowMenu(anchorBtn, menuItems);
}
