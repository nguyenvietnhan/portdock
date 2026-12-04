import { $, SVG, computeAccessibleAccentTokens, invoke, state } from "./state.js";
import { applyI18nToDom, getActiveLang, setActiveLang, t } from "./i18n.js";

export const systemDarkMedia = window.matchMedia("(prefers-color-scheme: dark)");
let languageAppliedHook = null;

export function setLanguageChangeHook(fn) {
  languageAppliedHook = fn;
}

// ===== Windows DWM Accent -> System Accent Tokens =====
export function applyWinUiAccent(baseHex, isDark) {
  const root = document.documentElement;
  const tokens = computeAccessibleAccentTokens(baseHex, isDark);
  // Avoid turning grayscale/monochrome Windows accent colors (hsl.s < 8) red by saturation floor.
  if (!tokens) {
    root.style.removeProperty("--accent");
    root.style.removeProperty("--accent-hover");
    root.style.removeProperty("--accent-pressed");
    root.style.removeProperty("--accent-text");
    root.style.removeProperty("--accent-contrast");
    root.style.removeProperty("--term-accent");
    return;
  }
  root.style.setProperty("--term-accent", tokens.termAccent);
  root.style.setProperty("--accent", tokens.accent);
  root.style.setProperty("--accent-hover", tokens.accentHover);
  root.style.setProperty("--accent-pressed", tokens.accentPressed);
  root.style.setProperty("--accent-text", tokens.accentText);
  root.style.setProperty("--accent-contrast", tokens.accentContrast);
}

export function resolveEffectiveTheme(theme) {
  if (theme === "light") return "light";
  if (theme === "dark") return "dark";
  return systemDarkMedia.matches ? "dark" : "light";
}

export function applySettingsToDom(settings) {
  const prevLang = getActiveLang();
  const nextLang = setActiveLang(settings.language || "vi");
  const effective = resolveEffectiveTheme(settings.theme);
  document.documentElement.setAttribute("data-theme", effective);
  try {
    localStorage.setItem("portdock-theme", settings.theme || "system");
  } catch {
    // Ignore storage restriction if any
  }
  applyWinUiAccent(state.appInfo.accent_color, effective === "dark");
  applyI18nToDom(nextLang);

  state.radarSort = settings.radar_sort || "default";
  state.projectsSort = settings.projects_sort || "running-first";

  state.selectControls.language?.setValue(nextLang);
  state.selectControls.theme?.setValue(settings.theme || "system");
  state.selectControls.scanInterval?.setValue(String(settings.scan_interval_ms ?? 1500));
  state.selectControls.closeAction?.setValue(settings.close_action || "tray");
  state.selectControls.preferredEditor?.setValue(settings.preferred_editor || "auto");
  state.selectControls.radarSort?.setValue(state.radarSort);
  state.selectControls.projectsSort?.setValue(state.projectsSort);

  $("setting-always-on-top").checked = Boolean(settings.always_on_top);
  $("setting-confirm-kill").checked = Boolean(settings.confirm_external_kill);
  $("setting-auto-open").checked = Boolean(settings.auto_open_browser);
  const launchEl = $("setting-launch-at-login");
  if (launchEl) launchEl.checked = Boolean(settings.launch_at_login);

  languageAppliedHook?.(nextLang, prevLang !== nextLang);
}

let settingsPersistChain = Promise.resolve();

export function persistSettings(patch, onSaved) {
  if (!state.lastCommittedSettings) {
    state.lastCommittedSettings = { ...state.config.settings };
  }
  const optimistic = { ...state.config.settings, ...patch };
  state.config.settings = optimistic;
  applySettingsToDom(optimistic);

  const run = async () => {
    const prevCommitted = { ...state.lastCommittedSettings };
    const nextPayload = { ...prevCommitted, ...patch };
    try {
      const saved = await invoke("save_settings", { settings: nextPayload });
      const committed = saved || nextPayload;
      state.lastCommittedSettings = { ...committed };
      state.config.settings = committed;
      applySettingsToDom(committed);
      onSaved?.();
    } catch (err) {
      state.config.settings = prevCommitted;
      applySettingsToDom(prevCommitted);
      showToast(t("settings.saveError", { err }), "error");
    }
  };

  settingsPersistChain = settingsPersistChain.then(run, run);
  return settingsPersistChain;
}

// ===== Custom Windows ComboBox & Portal Overflow Menu =====
export function closeActiveSelectMenu(restoreFocus = false) {
  if (state.activeMenuCleanup) {
    state.activeMenuCleanup(restoreFocus);
    state.activeMenuCleanup = null;
  }
}

function positionPortalFlyout(anchorRect, menuEl, widthPx, alignRight = false) {
  menuEl.style.width = `${widthPx}px`;
  const rawLeft = alignRight ? anchorRect.right - widthPx : anchorRect.left;
  const left = Math.max(8, Math.min(rawLeft, window.innerWidth - widthPx - 8));
  menuEl.style.left = `${left}px`;

  const maxAvailH = Math.max(120, window.innerHeight - 16);
  const actualH = Math.min(menuEl.getBoundingClientRect().height || 180, maxAvailH);
  const spaceBelow = window.innerHeight - anchorRect.bottom - 8;
  const spaceAbove = anchorRect.top - 8;

  let preferredTop;
  if (spaceBelow >= actualH) {
    preferredTop = anchorRect.bottom + 4;
  } else if (spaceAbove >= actualH) {
    preferredTop = anchorRect.top - actualH - 4;
  } else if (spaceAbove > spaceBelow) {
    preferredTop = anchorRect.top - actualH - 4;
  } else {
    preferredTop = anchorRect.bottom + 4;
  }

  const clampedTop = Math.max(8, Math.min(preferredTop, window.innerHeight - actualH - 8));
  menuEl.style.top = `${Math.round(clampedTop)}px`;
}

export function mountFluentSelect(containerEl, { options, value, onChange, minWidth = 184 }) {
  let ariaLabel = containerEl.getAttribute("aria-label");
  const ariaLabelledBy = containerEl.getAttribute("aria-labelledby");
  if (ariaLabel) containerEl.removeAttribute("aria-label");
  if (ariaLabelledBy) containerEl.removeAttribute("aria-labelledby");

  const baseId = containerEl.id || `select-${Math.random().toString(36).slice(2, 8)}`;
  const listboxId = `${baseId}-listbox`;

  containerEl.innerHTML = "";
  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "fluent-select-trigger";
  trigger.setAttribute("role", "combobox");
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-haspopup", "listbox");
  if (ariaLabel) trigger.setAttribute("aria-label", ariaLabel);
  if (ariaLabelledBy) trigger.setAttribute("aria-labelledby", ariaLabelledBy);

  const labelSpan = document.createElement("span");
  const chevron = document.createElement("span");
  chevron.className = "chevron";
  chevron.innerHTML = SVG.chevronDown;
  trigger.append(labelSpan, chevron);
  containerEl.appendChild(trigger);

  let currentOptions = options;
  let currentValue = String(value);

  const updateLabel = () => {
    const found = currentOptions.find((o) => String(o.value) === currentValue);
    if (found) {
      labelSpan.textContent = found.label;
      return;
    }
    if (baseId === "select-scan-interval" && /^\d+$/.test(currentValue)) {
      const secs = (Number(currentValue) / 1000).toFixed(1).replace(/\.0$/, "");
      labelSpan.textContent = t("settings.scanIntervalCustom", { secs });
      return;
    }
    labelSpan.textContent = currentValue || currentOptions[0]?.label || "";
  };
  updateLabel();

  const openMenu = () => {
    if (trigger.classList.contains("open")) {
      closeActiveSelectMenu();
      return;
    }
    closeActiveSelectMenu();

    const portal = $("flyout-portal");
    const menu = document.createElement("div");
    menu.className = "fluent-select-menu";
    menu.id = listboxId;
    menu.setAttribute("role", "listbox");
    if (ariaLabel) menu.setAttribute("aria-label", ariaLabel);

    let focusedIdx = Math.max(0, currentOptions.findIndex((o) => String(o.value) === currentValue));

    const optionEls = currentOptions.map((opt, idx) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.id = `${listboxId}-opt-${idx}`;
      btn.className = "fluent-select-option";
      btn.setAttribute("role", "option");
      const isSelected = String(opt.value) === currentValue;
      btn.setAttribute("aria-selected", String(isSelected));
      if (isSelected) btn.classList.add("selected");
      if (idx === focusedIdx) btn.classList.add("focused");

      const textSpan = document.createElement("span");
      textSpan.textContent = opt.label;
      btn.appendChild(textSpan);

      if (isSelected) {
        const checkSpan = document.createElement("span");
        checkSpan.className = "option-check";
        checkSpan.innerHTML = SVG.check;
        btn.appendChild(checkSpan);
      }

      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        currentValue = String(opt.value);
        updateLabel();
        closeActiveSelectMenu();
        trigger.focus();
        onChange(currentValue);
      });
      menu.appendChild(btn);
      return btn;
    });

    portal.appendChild(menu);

    const rect = trigger.getBoundingClientRect();
    const menuWidth = Math.max(rect.width, minWidth);
    positionPortalFlyout(rect, menu, menuWidth, false);

    trigger.classList.add("open");
    trigger.setAttribute("aria-expanded", "true");
    trigger.setAttribute("aria-controls", listboxId);
    if (optionEls[focusedIdx]) {
      trigger.setAttribute("aria-activedescendant", optionEls[focusedIdx].id);
    }

    const setFocused = (nextIdx) => {
      optionEls[focusedIdx]?.classList.remove("focused");
      focusedIdx = (nextIdx + currentOptions.length) % currentOptions.length;
      const nextEl = optionEls[focusedIdx];
      nextEl?.classList.add("focused");
      if (nextEl) {
        trigger.setAttribute("aria-activedescendant", nextEl.id);
        nextEl.scrollIntoView({ block: "nearest" });
      }
    };

    const onOutsideDown = (e) => {
      if (!menu.contains(e.target) && !trigger.contains(e.target)) {
        closeActiveSelectMenu();
      }
    };

    const onKey = (e) => {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setFocused(focusedIdx + 1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setFocused(focusedIdx - 1);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        optionEls[focusedIdx]?.click();
      } else if (e.key === "Tab") {
        closeActiveSelectMenu();
      }
    };

    const onViewportChange = () => closeActiveSelectMenu();

    const bindTimer = setTimeout(() => {
      document.addEventListener("pointerdown", onOutsideDown);
      document.addEventListener("keydown", onKey);
      window.addEventListener("resize", onViewportChange);
      document.querySelector(".content-scroll")?.addEventListener("scroll", onViewportChange);
    }, 0);

    state.activeMenuCleanup = (restoreFocus = false) => {
      clearTimeout(bindTimer);
      menu.remove();
      trigger.classList.remove("open");
      trigger.setAttribute("aria-expanded", "false");
      trigger.removeAttribute("aria-controls");
      trigger.removeAttribute("aria-activedescendant");
      document.removeEventListener("pointerdown", onOutsideDown);
      document.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onViewportChange);
      document.querySelector(".content-scroll")?.removeEventListener("scroll", onViewportChange);
      if (restoreFocus && trigger.isConnected) {
        trigger.focus();
      }
    };
  };

  trigger.addEventListener("click", (e) => {
    e.stopPropagation();
    openMenu();
  });

  trigger.addEventListener("keydown", (e) => {
    if ((e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") && !trigger.classList.contains("open")) {
      e.preventDefault();
      openMenu();
    }
  });

  return {
    setValue(nextVal) {
      currentValue = String(nextVal);
      updateLabel();
    },
    setOptions(nextOptions, nextAriaLabel) {
      currentOptions = nextOptions;
      if (nextAriaLabel) {
        ariaLabel = nextAriaLabel;
        trigger.setAttribute("aria-label", nextAriaLabel);
      }
      updateLabel();
    },
  };
}

export function openRowOverflowMenu(anchorBtn, items) {
  const wasExpanded = anchorBtn.getAttribute("aria-expanded") === "true";
  closeActiveSelectMenu();
  if (wasExpanded) return;

  const portal = $("flyout-portal");
  const menu = document.createElement("div");
  menu.className = "row-overflow-menu";
  menu.setAttribute("role", "menu");

  const menuButtons = [];
  items.forEach((item) => {
    if (item.sep) {
      const sep = document.createElement("div");
      sep.className = "overflow-sep";
      sep.setAttribute("role", "separator");
      menu.appendChild(sep);
      return;
    }
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = item.danger ? "overflow-item danger" : "overflow-item";
    btn.setAttribute("role", "menuitem");
    btn.innerHTML = `${item.icon || ""}<span></span>`;
    btn.querySelector("span").textContent = item.label;
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      closeActiveSelectMenu();
      item.onSelect?.();
    });
    menu.appendChild(btn);
    menuButtons.push(btn);
  });

  portal.appendChild(menu);

  const rect = anchorBtn.getBoundingClientRect();
  positionPortalFlyout(rect, menu, 196, true);

  anchorBtn.setAttribute("aria-expanded", "true");
  requestAnimationFrame(() => menuButtons[0]?.focus());

  const onOutsideDown = (e) => {
    if (!menu.contains(e.target) && !anchorBtn.contains(e.target)) {
      closeActiveSelectMenu();
    }
  };
  const onMenuKeyDown = (e) => {
    if (menuButtons.length === 0) return;
    const currentIdx = menuButtons.indexOf(document.activeElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const next = (currentIdx + 1) % menuButtons.length;
      menuButtons[next]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const prev = (currentIdx - 1 + menuButtons.length) % menuButtons.length;
      menuButtons[prev]?.focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      menuButtons[0]?.focus();
    } else if (e.key === "End") {
      e.preventDefault();
      menuButtons[menuButtons.length - 1]?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeActiveSelectMenu(true);
    } else if (e.key === "Tab") {
      closeActiveSelectMenu();
    }
  };
  const onViewportChange = () => closeActiveSelectMenu();

  menu.addEventListener("keydown", onMenuKeyDown);
  const bindTimer = setTimeout(() => {
    document.addEventListener("pointerdown", onOutsideDown);
    window.addEventListener("resize", onViewportChange);
    document.querySelector(".content-scroll")?.addEventListener("scroll", onViewportChange);
  }, 0);

  state.activeMenuCleanup = (restoreFocus = false) => {
    clearTimeout(bindTimer);
    menu.removeEventListener("keydown", onMenuKeyDown);
    menu.remove();
    anchorBtn.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", onOutsideDown);
    window.removeEventListener("resize", onViewportChange);
    document.querySelector(".content-scroll")?.removeEventListener("scroll", onViewportChange);
    if (restoreFocus && anchorBtn.isConnected) {
      anchorBtn.focus();
    }
  };
}

// ===== InfoBar Toasts =====
export function showToast(message, type = "info", options = {}) {
  const container = $("toast-container");
  while (container.children.length >= 4) {
    const oldest = container.firstElementChild;
    if (oldest?._cleanup) oldest._cleanup();
    oldest?.remove();
  }

  const toast = document.createElement("div");
  toast.className = `infobar-toast ${type}`;

  const iconHtml = type === "success" ? SVG.check : type === "error" ? SVG.close : SVG.info;
  toast.innerHTML = `
    <span class="infobar-badge" aria-hidden="true">${iconHtml}</span>
    <span class="infobar-message"></span>
    ${options.action?.label ? '<button class="infobar-action-btn" type="button"></button>' : ""}
    <button class="infobar-close" type="button" aria-label="${t("common.close")}">${SVG.close}</button>
  `;
  toast.querySelector(".infobar-message").textContent = message;

  const durationMs =
    options.durationMs !== undefined ? options.durationMs : type === "error" ? 6000 : 3500;
  let timer = null;
  let remaining = durationMs;
  let startedAt = Date.now();

  const dismiss = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    toast.remove();
  };
  toast._cleanup = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  };

  if (options.action?.label) {
    const actionBtn = toast.querySelector(".infobar-action-btn");
    actionBtn.textContent = options.action.label;
    actionBtn.addEventListener("click", () => {
      dismiss();
      options.action.onClick?.();
    });
  }

  const schedule = (ms) => {
    if (ms <= 0) return;
    startedAt = Date.now();
    timer = setTimeout(dismiss, ms);
  };

  if (durationMs > 0) {
    schedule(durationMs);
    toast.addEventListener("mouseenter", () => {
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
        remaining = Math.max(400, remaining - (Date.now() - startedAt));
      }
    });
    toast.addEventListener("mouseleave", () => {
      if (timer === null) {
        schedule(remaining);
      }
    });
  }

  toast.querySelector(".infobar-close").addEventListener("click", dismiss);
  container.appendChild(toast);
  return dismiss;
}

// ===== Accessible Dialog Open/Close with Focus Trap & Restore =====
const dialogPrevFocus = new WeakMap();
const dialogTrapHandlers = new WeakMap();

function getFocusableElements(container) {
  return Array.from(
    container.querySelectorAll(
      'button:not([disabled]):not(.hidden), [href], input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
    )
  ).filter((el) => el.offsetParent !== null);
}

export function openDialog(modalEl, initialFocusEl = null) {
  if (!modalEl) return;
  if (modalEl.classList.contains("hidden") && document.activeElement instanceof HTMLElement) {
    dialogPrevFocus.set(modalEl, document.activeElement);
  }
  modalEl.classList.remove("hidden");

  if (!dialogTrapHandlers.has(modalEl)) {
    const trap = (e) => {
      if (e.key !== "Tab") return;
      const focusables = getFocusableElements(modalEl);
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey) {
        if (document.activeElement === first || !modalEl.contains(document.activeElement)) {
          e.preventDefault();
          last.focus();
        }
      } else if (document.activeElement === last || !modalEl.contains(document.activeElement)) {
        e.preventDefault();
        first.focus();
      }
    };
    dialogTrapHandlers.set(modalEl, trap);
    modalEl.addEventListener("keydown", trap);
  }

  setTimeout(() => {
    const target = initialFocusEl || getFocusableElements(modalEl)[0];
    target?.focus();
  }, 20);
}

export function closeDialog(modalEl) {
  if (!modalEl) return;
  modalEl.classList.add("hidden");
  const prev = dialogPrevFocus.get(modalEl);
  dialogPrevFocus.delete(modalEl);
  if (prev && prev.isConnected) {
    prev.focus();
  }
}

export function openConfirm(title, message, okLabel, onConfirm) {
  $("confirm-title").textContent = title;
  $("confirm-message").textContent = message;
  $("btn-confirm-ok").textContent = okLabel || t("common.confirm");
  state.confirmCallback = onConfirm;
  openDialog($("confirm-modal"), $("btn-confirm-cancel"));
}

export function closeConfirm() {
  state.confirmCallback = null;
  closeDialog($("confirm-modal"));
}

export function closeConflictModal() {
  state.pendingConflictStart = null;
  closeDialog($("conflict-modal"));
}

export function closeWorkspaceScanModal() {
  state.scannedProjects = [];
  closeDialog($("workspace-scan-modal"));
}

export async function copyToClipboard(text, label) {
  try {
    await navigator.clipboard.writeText(text);
    showToast(label || t("common.copiedText", { value: text }), "success");
    return true;
  } catch {
    showToast(t("common.copyFailed"), "error");
    return false;
  }
}

// ===== Tab Navigation =====
export function switchTab(tab) {
  closeActiveSelectMenu();
  state.tab = tab;
  document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
    const active = btn.dataset.tab === tab;
    btn.classList.toggle("active", active);
    if (active) {
      btn.setAttribute("aria-current", "page");
    } else {
      btn.removeAttribute("aria-current");
    }
  });
  document.querySelectorAll(".view").forEach((view) => {
    view.classList.toggle("active", view.id === `view-${tab}`);
  });
}
