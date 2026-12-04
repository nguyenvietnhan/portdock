import test from "node:test";
import assert from "node:assert/strict";
import {
  escapeHtml,
  normalizePath,
  formatUptime,
  stripAnsi,
  formatLogTextHtml,
  linkifyLocalUrls,
  resolveLiveUrl,
  contrastRatio,
  computeAccessibleAccentTokens,
  findLiveMatchForProject,
  isSystemProtectedPort,
  getRadarSourceMeta,
  sortProjectRows,
  countStderrLogs,
  resolveConsoleToggleTarget,
  parseEnvVarKeys,
  validateEnvInput,
} from "../src/js/state.js";
import {
  MESSAGES,
  SUPPORTED_LANGS,
  formatSpawnerLabel,
  t,
} from "../src/js/i18n.js";

test("escapeHtml escapes special HTML characters and handles nullish values", () => {
  assert.equal(escapeHtml(null), "");
  assert.equal(escapeHtml(undefined), "");
  assert.equal(
    escapeHtml(`<script>alert("xss" & '1')</script>`),
    "&lt;script&gt;alert(&quot;xss&quot; &amp; &#39;1&#39;)&lt;/script&gt;"
  );
});

test("normalizePath normalizes slashes, case, and trailing backslashes", () => {
  assert.equal(normalizePath("V:/Projects/MyApp///"), "v:\\projects\\myapp");
  assert.equal(normalizePath("V:\\"), "v:\\");
  assert.equal(normalizePath(""), "");
});

test("formatUptime formats sub-minute, minute, and hour durations", () => {
  const now = 1_700_000_000_000;
  assert.equal(formatUptime(0, now), "");
  assert.equal(formatUptime(now - 25_000, now), "<1m");
  assert.equal(formatUptime(now - 180_000, now), "3m");
  assert.equal(formatUptime(now - 3_900_000, now), "1h 5m");
});

test("stripAnsi and formatLogTextHtml safely render SGR colors and linkify localhost URLs", () => {
  const raw = "\x1b[32mReady\x1b[0m at \x1b[36mhttp://localhost:5173/app\x1b[0m <img onerror=alert(1)>";
  assert.equal(
    stripAnsi(raw),
    "Ready at http://localhost:5173/app <img onerror=alert(1)>"
  );

  const html = formatLogTextHtml(raw);
  assert.match(html, /<span class="ansi-green">Ready<\/span>/);
  assert.match(
    html,
    /<button type="button" class="log-url-link" data-action="open-url" data-url="http:\/\/localhost:5173\/app">http:\/\/localhost:5173\/app<\/button>/
  );
  assert.ok(!html.includes("<img"), "Raw HTML tags must be escaped");
  assert.ok(html.includes("&lt;img onerror=alert(1)&gt;"));
});

test("findLiveMatchForProject isolates monorepo projects sharing the same folder", () => {
  const projWeb = { id: "web", path: "C:\\Projects\\monorepo", port: 5173 };
  const projApi = { id: "api", path: "C:\\Projects\\monorepo", port: 8000 };

  const mockState = {
    managedRunning: {
      web: { pid: 1001, expected_port: 5173, detected_port: 5173, detected_url: "http://localhost:5173" },
    },
    ports: [
      {
        port: 5173,
        pid: 1002,
        cwd: "C:\\Projects\\monorepo",
        managed_project_id: "web",
        saved_project_id: "web",
      },
    ],
  };

  const webMatch = findLiveMatchForProject(projWeb, mockState);
  assert.equal(webMatch.managedInfo?.pid, 1001);
  assert.equal(webMatch.livePort?.port, 5173);

  // projApi shares the same cwd, so it must NOT steal projWeb's managed port 5173
  const apiMatch = findLiveMatchForProject(projApi, mockState);
  assert.equal(apiMatch.managedInfo, null);
  assert.equal(apiMatch.livePort, undefined);

  // If an external process runs in the same folder on port 8000 without saved_project_id, projApi matches it
  mockState.ports.push({
    port: 8000,
    pid: 2002,
    cwd: "C:\\Projects\\monorepo",
    managed_project_id: null,
    saved_project_id: null,
  });
  const apiExternalMatch = findLiveMatchForProject(projApi, mockState);
  assert.equal(apiExternalMatch.livePort?.port, 8000);
});

test("isSystemProtectedPort protects PID 0, PID 4, and portdock.exe", () => {
  assert.equal(isSystemProtectedPort({ pid: 0, process_name: "Idle" }), true);
  assert.equal(isSystemProtectedPort({ pid: 4, process_name: "System" }), true);
  assert.equal(isSystemProtectedPort({ pid: 1234, process_name: "PortDock.exe" }), true);
  assert.equal(isSystemProtectedPort({ pid: 1234, process_name: "node.exe" }), false);
});

test("getRadarSourceMeta distinguishes managed, system, orphan warning, and external tools", () => {
  assert.deepEqual(getRadarSourceMeta({ source: "managed", category: "dev", spawner: "PortDock" }), {
    label: "PortDock",
    statusClass: "is-managed",
    socketClass: "is-managed",
  });
  assert.deepEqual(getRadarSourceMeta({ source: "external", category: "system", spawner: "Bên ngoài" }), {
    label: "Hệ thống",
    statusClass: "is-system",
    socketClass: "is-system",
  });
  assert.deepEqual(getRadarSourceMeta({ source: "external", category: "dev", spawner: "Mồ côi" }), {
    label: "Mồ côi",
    statusClass: "is-warning",
    socketClass: "is-warning",
  });
  assert.deepEqual(getRadarSourceMeta({ source: "external", category: "dev", spawner: "Cursor" }), {
    label: "Cursor",
    statusClass: "is-external",
    socketClass: "is-external",
  });
});

test("sortProjectRows orders running -> crashed -> stopped with pinned precedence", () => {
  const rows = [
    { proj: { id: "a", name: "Zeta", pinned: false }, isRunning: false, isCrashed: false, index: 0 },
    { proj: { id: "b", name: "Beta", pinned: false }, isRunning: false, isCrashed: true, index: 1 },
    { proj: { id: "c", name: "Alpha", pinned: false }, isRunning: true, isCrashed: false, index: 2 },
    { proj: { id: "d", name: "Gamma", pinned: true }, isRunning: true, isCrashed: false, index: 3 },
    { proj: { id: "e", name: "Delta", pinned: true }, isRunning: false, isCrashed: false, index: 4 },
  ];

  assert.deepEqual(
    sortProjectRows(rows, "running-first").map((r) => r.proj.id),
    ["d", "c", "b", "e", "a"]
  );
  assert.deepEqual(
    sortProjectRows(rows, "name-asc").map((r) => r.proj.id),
    ["e", "d", "c", "b", "a"]
  );
  assert.deepEqual(
    sortProjectRows(rows, "saved-order").map((r) => r.proj.id),
    ["d", "e", "a", "b", "c"]
  );
});

test("countStderrLogs counts only stderr entries", () => {
  assert.equal(countStderrLogs([]), 0);
  assert.equal(
    countStderrLogs([
      { stream: "stdout", text: "ready" },
      { stream: "stderr", text: "error 1" },
      { stream: "system", text: "stopped" },
      { stream: "stderr", text: "error 2" },
    ]),
    2
  );
});

test("resolveConsoleToggleTarget selects lastLogProjectId, then crashed, then running", () => {
  const baseProjects = [{ id: "p1" }, { id: "p2" }, { id: "p3" }];
  assert.equal(
    resolveConsoleToggleTarget({
      lastLogProjectId: "p2",
      crashedProjects: { p1: { exitCode: 1 } },
      managedRunning: { p3: { pid: 10 } },
      config: { projects: baseProjects },
    }),
    "p2"
  );
  assert.equal(
    resolveConsoleToggleTarget({
      lastLogProjectId: "deleted",
      crashedProjects: { p1: { exitCode: 1 } },
      managedRunning: { p3: { pid: 10 } },
      config: { projects: baseProjects },
    }),
    "p1"
  );
  assert.equal(
    resolveConsoleToggleTarget({
      lastLogProjectId: null,
      crashedProjects: {},
      managedRunning: { p3: { pid: 10 } },
      config: { projects: baseProjects },
    }),
    "p3"
  );
  assert.equal(
    resolveConsoleToggleTarget({
      lastLogProjectId: null,
      crashedProjects: {},
      managedRunning: {},
      config: { projects: baseProjects },
    }),
    null
  );
});

test("formatLogTextHtml skips ANSI 256-color and truecolor parameters cleanly", () => {
  const truecolor = "\x1b[38;2;0;31;4mTruecolorText\x1b[0m";
  const htmlTrue = formatLogTextHtml(truecolor);
  assert.ok(!htmlTrue.includes("ansi-red"), `Unexpected ansi-red: ${htmlTrue}`);
  assert.ok(!htmlTrue.includes("ansi-underline"), `Unexpected ansi-underline: ${htmlTrue}`);
  assert.ok(htmlTrue.includes("TruecolorText"));

  const c256 = "\x1b[38;5;208;1mBold256\x1b[0m";
  const html256 = formatLogTextHtml(c256);
  assert.match(html256, /<span class="ansi-bold">Bold256<\/span>/);
});

test("linkifyLocalUrls normalizes 0.0.0.0 and [::] to localhost, handles uppercase and trailing punctuation", () => {
  const outAny = linkifyLocalUrls("Uvicorn running on http://0.0.0.0:8000 (Press CTRL+C)");
  assert.match(
    outAny,
    /<button type="button" class="log-url-link" data-action="open-url" data-url="http:\/\/localhost:8000">http:\/\/0\.0\.0\.0:8000<\/button>/
  );

  const outV6 = linkifyLocalUrls("See http://[::]:5173/api, HTTP://LOCALHOST:3000.");
  assert.match(
    outV6,
    /<button type="button" class="log-url-link" data-action="open-url" data-url="http:\/\/localhost:5173\/api">http:\/\/\[::\]:5173\/api<\/button>,/
  );
  assert.match(
    outV6,
    /<button type="button" class="log-url-link" data-action="open-url" data-url="HTTP:\/\/LOCALHOST:3000">HTTP:\/\/LOCALHOST:3000<\/button>\./
  );
});

test("resolveLiveUrl preserves https scheme when port matches livePort", () => {
  assert.equal(
    resolveLiveUrl(
      { detected_port: 5173, detected_url: "https://localhost:5173" },
      { port: 5173, url: "http://localhost:5173" },
      5173
    ),
    "https://localhost:5173"
  );
  assert.equal(
    resolveLiveUrl(
      { detected_port: 8000, detected_url: "https://localhost:8000" },
      { port: 5173, url: "http://localhost:5173" },
      5173
    ),
    "http://localhost:5173"
  );
});

test("computeAccessibleAccentTokens guarantees WCAG AA >= 4.5:1 across all Windows 11 standard accents", () => {
  const win11Accents = [
    "#ffb900", // Gold
    "#00cc6a", // Bright Mint
    "#00b7c3", // Teal
    "#498205", // Lime
    "#10893e", // Green
    "#f7630c", // Orange
    "#0078d4", // Windows Blue
    "#8764b8", // Purple
    "#e74856", // Red
    "#e3008c", // Magenta
  ];

  for (const hex of win11Accents) {
    const light = computeAccessibleAccentTokens(hex, false);
    assert.ok(light, `Expected tokens for ${hex} light`);
    assert.ok(
      contrastRatio(light.accent, light.accentContrast) >= 4.5,
      `${hex} light btn contrast too low: ${contrastRatio(light.accent, light.accentContrast)}`
    );
    assert.ok(
      contrastRatio(light.accentHover, light.accentContrast) >= 4.5,
      `${hex} light hover contrast too low`
    );
    assert.ok(
      contrastRatio(light.accentPressed, light.accentContrast) >= 4.5,
      `${hex} light pressed contrast too low`
    );
    assert.ok(
      contrastRatio(light.accentText, "#f8f9fb") >= 4.5,
      `${hex} light text contrast too low: ${contrastRatio(light.accentText, "#f8f9fb")}`
    );

    const dark = computeAccessibleAccentTokens(hex, true);
    assert.ok(dark, `Expected tokens for ${hex} dark`);
    assert.ok(
      contrastRatio(dark.accent, dark.accentContrast) >= 4.5,
      `${hex} dark btn contrast too low: ${contrastRatio(dark.accent, dark.accentContrast)}`
    );
    assert.ok(
      contrastRatio(dark.accentHover, dark.accentContrast) >= 4.5,
      `${hex} dark hover contrast too low`
    );
    assert.ok(
      contrastRatio(dark.accentPressed, dark.accentContrast) >= 4.5,
      `${hex} dark pressed contrast too low`
    );
    assert.ok(
      contrastRatio(dark.accentText, "#181a1f") >= 4.5,
      `${hex} dark text contrast too low: ${contrastRatio(dark.accentText, "#181a1f")}`
    );
    assert.ok(
      contrastRatio(dark.termAccent, "#131417") >= 4.5,
      `${hex} dark terminal accent contrast too low`
    );
  }
});

test("parseEnvVarKeys and validateEnvInput handle comments, export prefix, dedup, and invalid lines", () => {
  const validRaw = "\uFEFF\n# comment\n  export PORT = \"4000\"\nexported=1\nHEX=#ff0000\nfoo=1\nFOO=2\nEMPTY=\n";
  const check = validateEnvInput(validRaw);
  assert.equal(check.ok, true);
  assert.deepEqual(check.keys, ["PORT", "exported", "HEX", "FOO", "EMPTY"]);
  assert.deepEqual(parseEnvVarKeys(validRaw), ["PORT", "exported", "HEX", "FOO", "EMPTY"]);

  const noEq = validateEnvInput("PORT=3000\nBROKEN_LINE");
  assert.equal(noEq.ok, false);
  assert.match(noEq.error, /Dòng 2/);

  const emptyKey = validateEnvInput("=value");
  assert.equal(emptyKey.ok, false);
  assert.match(emptyKey.error, /Dòng 1/);

  const badKey = validateEnvInput("BAD KEY=123");
  assert.equal(badKey.ok, false);
  assert.match(badKey.error, /Dòng 1/);

  // parseEnvVarKeys stays tolerant for live preview while typing incomplete lines
  assert.deepEqual(parseEnvVarKeys("PORT=4000\nTYPING_INCOMPLETE"), ["PORT"]);
});

test("i18n dictionaries keep complete vi/en key and placeholder parity and localize dynamic helpers", () => {
  assert.deepEqual(SUPPORTED_LANGS, ["vi", "en"]);
  const viKeys = Object.keys(MESSAGES.vi).sort();
  const enKeys = Object.keys(MESSAGES.en).sort();
  assert.deepEqual(enKeys, viKeys);

  const extractPlaceholders = (str) =>
    Array.from(String(str).matchAll(/\{([A-Za-z0-9_]+)\}/g), (m) => m[1]).sort();

  for (const key of viKeys) {
    assert.ok(String(MESSAGES.vi[key]).trim().length > 0, `Empty vi translation for ${key}`);
    assert.ok(String(MESSAGES.en[key]).trim().length > 0, `Empty en translation for ${key}`);
    assert.deepEqual(
      extractPlaceholders(MESSAGES.en[key]),
      extractPlaceholders(MESSAGES.vi[key]),
      `Placeholder mismatch for ${key}`
    );
  }

  assert.equal(t("actions.startedToast", { name: "Vite" }, "vi"), 'Đã khởi chạy "Vite".');
  assert.equal(t("actions.startedToast", { name: "Vite" }, "en"), 'Started "Vite".');
  assert.equal(formatSpawnerLabel("Bên ngoài", "en"), "External");
  assert.equal(formatSpawnerLabel("Mồ côi", "en"), "Orphan");
  assert.equal(getRadarSourceMeta({ spawner: "Mồ côi" }, "en").label, "Orphan");
  assert.equal(getRadarSourceMeta({ spawner: "Bên ngoài" }, "en").label, "External");

  const enNoEq = validateEnvInput("PORT=3000\nBROKEN_LINE", "en");
  assert.equal(enNoEq.ok, false);
  assert.match(enNoEq.error, /^Env line 2/);
});
