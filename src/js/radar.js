import {
  $,
  SVG,
  escapeHtml,
  formatUptime,
  getRadarSourceMeta,
  isSystemProtectedPort,
  state,
  syncKeyedList,
} from "./state.js";
import { copyToClipboard, openRowOverflowMenu } from "./ui.js";
import { getActiveLang, t } from "./i18n.js";

export function renderInspectorField(label, value, { copyable = false, multiline = false, prose = false } = {}) {
  if (!value) return "";
  const extraClass = `${multiline ? " is-multiline" : ""}${prose ? " is-prose" : ""}`;
  if (copyable) {
    return `
      <div class="inspector-item">
        <span class="inspector-label">${escapeHtml(label)}</span>
        <button type="button" class="inspector-val is-copyable${extraClass}" data-action="copy-text" data-copy-value="${escapeHtml(value)}" data-copy-label="${escapeHtml(t("common.copiedLabel", { label }))}" title="${escapeHtml(t("common.clickToCopy"))}">${escapeHtml(value)}</button>
      </div>
    `;
  }
  return `
    <div class="inspector-item">
      <span class="inspector-label">${escapeHtml(label)}</span>
      <span class="inspector-val${extraClass}" title="${escapeHtml(value)}">${escapeHtml(value)}</span>
    </div>
  `;
}

function renderRadarInspector(item) {
  const binds =
    item.bind_addrs && item.bind_addrs.length > 0
      ? item.bind_addrs.join(", ")
      : item.local_addr;
  const sourceMeta = getRadarSourceMeta(item);
  const parentText = `${item.parent_name || t("common.unknown")} (PPID ${item.ppid || 0})`;
  const canSave = !item.saved_project_id && item.category !== "system";
  const showGotoSaved = Boolean(item.saved_project_id && !item.managed_project_id);

  return `
    <div class="row-inspector">
      <div class="inspector-grid">
        ${renderInspectorField(t("radar.inspUrl"), item.url, { copyable: true })}
        ${renderInspectorField(t("radar.inspBinds"), binds)}
        ${renderInspectorField(t("radar.inspSpawner"), `${sourceMeta.label} / ${parentText}`, { prose: true })}
        ${renderInspectorField(t("radar.inspExe"), item.exe_path || item.process_name, { copyable: true })}
        ${renderInspectorField(t("radar.inspCwd"), item.cwd, { copyable: true })}
        ${renderInspectorField(t("radar.inspCmd"), item.cmdline, { copyable: true, multiline: true })}
      </div>
      <div class="inspector-actions">
        ${
          item.managed_project_id
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="open-log" data-project-id="${escapeHtml(item.managed_project_id)}">${SVG.terminal}<span>${escapeHtml(t("radar.viewLog"))}</span></button>`
            : ""
        }
        ${
          showGotoSaved
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="goto-project" data-id="${escapeHtml(item.saved_project_id)}">${SVG.folder}<span>${escapeHtml(t("radar.openInProjects"))}</span></button>`
            : ""
        }
        ${
          canSave
            ? `<button class="btn btn-secondary btn-row" type="button" data-action="save-from-port" data-port="${item.port}" data-pid="${item.pid}">${SVG.bookmark}<span>${escapeHtml(t("radar.saveProject"))}</span></button>`
            : ""
        }
        ${
          item.cmdline
            ? `<button class="btn btn-ghost btn-row" type="button" data-action="copy-text" data-copy-value="${escapeHtml(item.cmdline)}" data-copy-label="${escapeHtml(t("radar.copiedCmd"))}">${SVG.copy}<span>${escapeHtml(t("radar.copyCmd"))}</span></button>`
            : ""
        }
      </div>
    </div>
  `;
}

export function renderRadar() {
  const tableWrap = $("radar-table-wrap");
  const listEl = $("radar-list");
  const emptyEl = $("radar-empty");
  const lang = getActiveLang();

  if (!state.hasCompletedInitialScan && state.ports.length === 0) {
    tableWrap.classList.remove("hidden");
    emptyEl.classList.add("hidden");
    syncKeyedList(listEl, [
      {
        key: "__loading__",
        sig: `loading:${lang}`,
        expanded: false,
        html: `<div class="ledger-loading-row">${escapeHtml(t("radar.loadingRow"))}</div>`,
      },
    ]);
    return;
  }

  const rawQuery = state.radarSearch.trim();
  const q = rawQuery.toLowerCase();

  const filtered = state.ports.filter((item) => {
    if (!q) return true;
    const hay = [
      String(item.port),
      String(item.pid),
      item.project_name,
      item.saved_project_name,
      item.process_name,
      item.spawner,
      item.cwd,
      item.cmdline,
      item.local_addr,
      (item.bind_addrs || []).join(" "),
    ]
      .filter(Boolean)
      .join(" ")
      .toLowerCase();
    return hay.includes(q);
  });

  if (state.radarSort === "port-asc") {
    filtered.sort((a, b) => a.port - b.port || a.pid - b.pid);
  } else if (state.radarSort === "ram-desc") {
    filtered.sort((a, b) => b.memory_mb - a.memory_mb || a.port - b.port);
  } else {
    const radarRank = (item) =>
      item.source === "managed" ? 0 : item.category === "system" ? 2 : 1;
    filtered.sort(
      (a, b) => radarRank(a) - radarRank(b) || a.port - b.port || a.pid - b.pid
    );
  }

  if (filtered.length === 0) {
    syncKeyedList(listEl, []);
    tableWrap.classList.add("hidden");
    emptyEl.classList.remove("hidden");

    const titleEl = $("radar-empty-title");
    const descEl = $("radar-empty-desc");
    const btnEl = $("btn-empty-radar-action");
    const secBtnEl = $("btn-empty-radar-secondary");

    if (q) {
      titleEl.textContent = t("radar.emptySearchTitle", { query: rawQuery });
      descEl.textContent = t("radar.emptySearchDesc");
      btnEl.textContent = t("common.clearSearch");
      btnEl.dataset.emptyAction = "clear-search";
      secBtnEl.classList.add("hidden");
    } else if (!state.showAllPorts && state.totalPorts > 0) {
      titleEl.textContent = t("radar.emptySystemTitle");
      descEl.textContent = t("radar.emptySystemDesc", { count: state.totalPorts });
      btnEl.textContent = t("radar.emptyNoneCta");
      btnEl.dataset.emptyAction = "go-projects";
      secBtnEl.textContent = t("radar.emptySystemCta", { count: state.totalPorts });
      secBtnEl.classList.remove("hidden");
    } else {
      titleEl.textContent = t("radar.emptyNoneTitle");
      descEl.textContent = t("radar.emptyNoneDesc");
      btnEl.textContent = t("radar.emptyNoneCta");
      btnEl.dataset.emptyAction = "go-projects";
      secBtnEl.classList.add("hidden");
    }
    return;
  }

  tableWrap.classList.remove("hidden");
  emptyEl.classList.add("hidden");

  const entries = filtered.map((item) => {
    const rowKey = `${item.port}:${item.pid}`;
    const socketKey = `radar:${rowKey}`;
    const isManaged = item.source === "managed";
    const isSystem = item.category === "system";
    const isProtected = isSystemProtectedPort(item);
    const procShort = item.process_name.replace(/\.exe$/i, "");
    const uptime = formatUptime(item.started_at_ms);
    const isExpanded = state.expandedRadarKey === rowKey;
    const isCopied = state.copiedSocketKey === socketKey;
    const isKillPending = state.pendingKeys.has(`kill:${item.port}:${item.pid}`);

    const sourceMeta = getRadarSourceMeta(item);
    const savedNote =
      item.saved_project_id && !isManaged
        ? `<span class="meta-slash">/</span><span class="meta-saved">${escapeHtml(t("radar.savedBadge"))}</span>`
        : "";

    const lanHtml = item.is_lan_exposed
      ? `<span class="row-indicator lan-indicator" title="${escapeHtml(t("radar.lanTooltip", { addrs: (item.bind_addrs || []).join(", ") }))}" aria-label="${escapeHtml(t("radar.lanAria"))}">${SVG.lan}</span>`
      : "";

    const secondaryLineHtml = item.cwd
      ? `<div class="row-path" title="${escapeHtml(item.cwd)}">${escapeHtml(item.cwd)}</div>`
      : item.cmdline
      ? `<div class="row-cmd" title="${escapeHtml(item.cmdline)}"><span class="cmd-prefix">$</span>${escapeHtml(item.cmdline)}</div>`
      : "";

    const uptimeHtml = uptime ? `<span class="meta-slash">/</span>${uptime}` : "";
    const metaSubHtml = `${item.memory_mb.toFixed(1)} MB${uptimeHtml}<span class="meta-slash">/</span>#${item.pid}`;
    const copyIcon = isCopied ? SVG.check : SVG.copy;
    const killLabel = isManaged ? t("common.stop") : t("common.kill");
    const killTitle = isProtected
      ? t("radar.killProtectedTitle")
      : isManaged
      ? t("radar.killManagedTitle")
      : t("radar.killExternalTitle");

    const html = `
      <div class="ledger-row" data-toggle-radar="${escapeHtml(rowKey)}">
        <div class="col-port">
          <button class="row-expand-btn" type="button" data-action="toggle-row" aria-expanded="${isExpanded ? "true" : "false"}" aria-label="${escapeHtml(t("radar.rowDetailsAria", { name: item.project_name, port: item.port }))}">
            <span class="row-chevron" aria-hidden="true">${SVG.chevronRight}</span>
          </button>
          <button class="port-socket ${sourceMeta.socketClass} ${isCopied ? "is-copied" : ""}" type="button" data-action="copy-socket" data-socket-key="${escapeHtml(socketKey)}" data-url="${escapeHtml(item.url)}" title="${escapeHtml(t("common.clickToCopyUrl", { url: item.url }))}">
            <span>:${item.port}</span>
            <span class="copy-glyph" aria-hidden="true">${copyIcon}</span>
          </button>
        </div>
        <div class="col-main">
          <div class="row-title-line">
            <span class="row-name" title="${escapeHtml(item.project_name)}">${escapeHtml(item.project_name)}</span>
            <span class="row-tag">${escapeHtml(procShort)}</span>
            ${lanHtml}
            <span class="mobile-meta status-text ${sourceMeta.statusClass}">${escapeHtml(sourceMeta.label)}<span class="meta-slash">/</span>#${item.pid}</span>
          </div>
          ${secondaryLineHtml}
        </div>
        <div class="col-meta">
          <span class="status-text ${sourceMeta.statusClass}">${escapeHtml(sourceMeta.label)}${savedNote}</span>
          <span class="meta-sub">${metaSubHtml}</span>
        </div>
        <div class="col-actions">
          ${
            !isSystem
              ? `<button class="btn btn-secondary btn-row" type="button" data-action="open-url" data-url="${escapeHtml(item.url)}" title="${escapeHtml(t("common.openInBrowser"))}">${SVG.external}<span>${escapeHtml(t("common.open"))}</span></button>`
              : ""
          }
          <button class="btn btn-quiet-danger btn-row ${isKillPending ? "is-pending" : ""}" type="button" data-action="kill-port" data-port="${item.port}" data-pid="${item.pid}" ${isKillPending || isProtected ? "disabled" : ""} title="${escapeHtml(killTitle)}">
            ${isKillPending ? '<span class="btn-spinner" aria-hidden="true"></span>' : SVG.stop}
            <span>${escapeHtml(killLabel)}</span>
          </button>
          <button class="btn-icon-subtle btn-row-more" type="button" data-action="radar-menu" data-port="${item.port}" data-pid="${item.pid}" title="${escapeHtml(t("common.moreActions"))}" aria-label="${escapeHtml(t("common.moreActions"))}" aria-haspopup="menu" aria-expanded="false">
            ${SVG.moreHorizontal}
          </button>
        </div>
      </div>
      ${isExpanded ? renderRadarInspector(item) : ""}
    `;

    // Note: memory_mb & uptime are intentionally omitted from sig so polling updates only patch .meta-sub text
    const sig = [
      lang,
      item.source,
      item.category,
      item.project_name,
      item.process_name,
      item.spawner || "",
      item.is_lan_exposed ? "1" : "0",
      (item.bind_addrs || []).join(","),
      item.url || "",
      item.cwd || "",
      item.cmdline || "",
      item.saved_project_id || "",
      item.managed_project_id || "",
      isExpanded ? "1" : "0",
      isCopied ? "1" : "0",
      isKillPending ? "1" : "0",
    ].join("|");

    return {
      key: rowKey,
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

export function openRadarRowMenu(anchorBtn, item, callbacks) {
  const canSave = !item.saved_project_id && item.category !== "system";
  const menuItems = [];
  if (item.managed_project_id) {
    menuItems.push({
      label: t("radar.menuViewLog"),
      icon: SVG.terminal,
      onSelect: () => callbacks.openLog(item.managed_project_id),
    });
    menuItems.push({
      label: t("common.restart"),
      icon: SVG.restart,
      onSelect: () => callbacks.restartProject(item.managed_project_id),
    });
    menuItems.push({ sep: true });
  } else if (item.saved_project_id) {
    menuItems.push({
      label: t("radar.menuOpenInProjects"),
      icon: SVG.folder,
      onSelect: () => callbacks.gotoProject(item.saved_project_id),
    });
    menuItems.push({ sep: true });
  }
  if (item.category === "system") {
    menuItems.push({
      label: t("common.openInBrowser"),
      icon: SVG.external,
      onSelect: () => callbacks.openUrl(item.url),
    });
  }
  if (canSave) {
    menuItems.push({
      label: t("radar.menuSaveAsProject"),
      icon: SVG.bookmark,
      onSelect: () => callbacks.saveFromPort(item.port, item.pid),
    });
  }
  if (item.cwd) {
    menuItems.push({
      label: t("common.openTerminalHere"),
      icon: SVG.terminal,
      onSelect: () => callbacks.openTool("open_terminal", item.cwd, t("common.errOpenTerminal")),
    });
    menuItems.push({
      label: t("common.openInEditor"),
      icon: SVG.code,
      onSelect: () => callbacks.openTool("open_in_editor", item.cwd, t("common.errOpenEditor")),
    });
    menuItems.push({
      label: t("common.openFolder"),
      icon: SVG.folder,
      onSelect: () => callbacks.openTool("open_folder", item.cwd, t("common.errOpenFolder")),
    });
  }
  if (menuItems.length > 0) menuItems.push({ sep: true });
  menuItems.push({
    label: t("radar.menuCopyUrl"),
    icon: SVG.copy,
    onSelect: () => copyToClipboard(item.url, t("common.copiedText", { value: item.url })),
  });
  menuItems.push({
    label: t("radar.menuCopyPid", { pid: item.pid }),
    icon: SVG.copy,
    onSelect: () => copyToClipboard(String(item.pid), t("radar.copiedPid", { pid: item.pid })),
  });
  openRowOverflowMenu(anchorBtn, menuItems);
}
