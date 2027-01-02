import { call, el, icon, openModal, statusBadge } from "./core.js";
import { setupPalette } from "./palette.js";
import { renderAbout } from "./views/about.js";
import { renderBackups } from "./views/backups.js";
import { renderHooks } from "./views/hooks.js";
import { renderHub } from "./views/hub.js";
import { renderMcp } from "./views/mcp.js";
import { renderMemory } from "./views/memory.js";
import { renderMetrics } from "./views/metrics.js";
import { renderOverview } from "./views/overview.js";
import { renderPins } from "./views/pins.js";
import { renderProfile } from "./views/profile.js";
import { renderSettings } from "./views/settings.js";
import { renderSync } from "./views/sync.js";
import { renderUsageActivity } from "./views/usage_activity.js";
import { renderUsageRequests } from "./views/usage_requests.js";

const currentWin = window.__TAURI__?.window?.getCurrentWindow?.();
const content = document.getElementById("content");
const viewTitle = document.getElementById("view-title");
const viewSubtitle = document.getElementById("view-subtitle");
const viewActions = document.getElementById("view-actions");
const versionBadge = document.getElementById("version-badge");
const navEl = document.getElementById("nav");
const sidebar = document.getElementById("sidebar");
const sidebarToggle = document.getElementById("sidebar-toggle");
const toolbar = document.getElementById("toolbar");
const trafficClearance = document.getElementById("traffic-clearance");
const themeToggle = document.getElementById("theme-toggle");

const NAV_SECTIONS = [
  {
    title: "Workspace",
    items: [
      { id: "overview", label: "Home", sub: "Status, activity, and health checks", icon: "overview", render: renderOverview },
      { id: "memory", label: "Memory", sub: "Search, record, import, compact, and export events", icon: "memory", render: renderMemory },
      { id: "pins", label: "Pins", sub: "Durable decisions and facts shared across agents", icon: "pins", render: renderPins },
      { id: "profile", label: "Profile", sub: "Your introduction card shared with every AI agent", icon: "profile", render: renderProfile },
    ],
  },
  {
    title: "Hub",
    items: [
      { id: "hub", label: "Agents", sub: "Detected agents, skills, and plugins", icon: "hub", render: renderHub },
      { id: "backups", label: "Backups", sub: "Portable secret-redacted archives", icon: "backups", render: renderBackups },
      { id: "hooks", label: "Hooks", sub: "Steering rules across detected agents", icon: "hooks", render: renderHooks },
      { id: "mcp", label: "MCP", sub: "Connect Sifony MCP server across agents", icon: "mcp", render: renderMcp },
      { id: "sync", label: "Sync", sub: "Migrate, sync, and roll back agent configs", icon: "sync", render: renderSync },
    ],
  },
  {
    title: "Usage",
    items: [
      { id: "usage_activity", label: "Activity", sub: "Cross-agent token usage, cache hit rate, and trends", icon: "activity", render: renderUsageActivity },
      { id: "usage_requests", label: "Requests", sub: "Inspect local requests across connected agents", icon: "requests", render: renderUsageRequests },
      { id: "metrics", label: "Metrics", sub: "Local usage, success rates, and errors", icon: "metrics", render: renderMetrics },
    ],
  },
  {
    title: "System",
    items: [
      { id: "settings", label: "Settings", sub: "Configure sinks, channels, and ignore rules", icon: "settings", render: renderSettings },
    ],
  },
];

const VIEWS = Object.fromEntries([
  ...NAV_SECTIONS.flatMap((s) => s.items.map((i) => [i.id, i])),
  ["about", { id: "about", label: "About", sub: "Application info, links, and license", render: renderAbout }],
]);
let currentView = "overview";
let pendingAutoUpdate = false;
let autoUpdateSubmitting = false;

function mount(nodes, actions = [], restoreScroll = null) {
  viewActions.replaceChildren(...(Array.isArray(actions) ? actions : [actions]));
  content.replaceChildren(...(Array.isArray(nodes) ? nodes : [nodes]));
  if (restoreScroll) {
    const next = content.querySelectorAll(".card-scroll, .table-area, pre.code");
    restoreScroll.forEach((top, i) => {
      if (next[i]) next[i].scrollTop = top;
    });
  }
}

async function navigate(view, { silent = false } = {}) {
  if (!VIEWS[view]) return;
  currentView = view;
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.view === view);
  });
  viewTitle.textContent = VIEWS[view].label;
  viewSubtitle.textContent = VIEWS[view].sub;
  const savedScroll = silent
    ? Array.from(content.querySelectorAll(".card-scroll, .table-area, pre.code"), (n) => n.scrollTop)
    : null;
  if (!silent) {
    viewActions.replaceChildren();
    content.replaceChildren(el("div", { class: "empty", text: "Loading..." }));
  }
  const autoInstallUpdate = view === "about" && pendingAutoUpdate;
  if (autoInstallUpdate) pendingAutoUpdate = false;
  try {
    await VIEWS[view].render({
      mount: (nodes, actions) => mount(nodes, actions, savedScroll),
      navigate,
      versionBadge,
      refresh: () => navigate(view, { silent: true }),
      autoInstallUpdate,
      clearAutoInstall: () => { pendingAutoUpdate = false; },
    });
  } catch (err) {
    mount(el("div", { class: "card stack" }, statusBadge("err"), el("div", { text: String(err) })));
  }
}

function buildNav() {
  navEl.replaceChildren(
    ...NAV_SECTIONS.map((section) =>
      el("div", { class: "nav-section" },
        el("div", { class: "nav-section-title", text: section.title }),
        section.items.map((item) =>
          el("button", {
            class: `nav-item${item.id === currentView ? " active" : ""}`,
            "data-view": item.id,
            type: "button",
            title: item.label,
            onclick: () => navigate(item.id),
          }, el("span", { class: "icon-inline" }, icon(item.icon, 17)), el("span", { class: "nav-label", text: item.label })),
        ),
      ),
    ),
  );
}

const THEMES = ["system", "light", "dark"];
const THEME_ICONS = { system: "monitor", light: "sun", dark: "moon" };

function applyTheme(mode) {
  if (mode === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", mode);
  themeToggle.replaceChildren(icon(THEME_ICONS[mode] || "monitor", 15));
  themeToggle.title = `Theme: ${mode[0].toUpperCase() + mode.slice(1)} (click to cycle)`;
  try { localStorage.setItem("sifony-theme", mode); } catch {}
}

function cycleTheme() {
  const cur = THEMES.indexOf(document.documentElement.getAttribute("data-theme") || "system");
  applyTheme(THEMES[(cur + 1) % THEMES.length]);
}

let savedTheme = "system";
try { savedTheme = localStorage.getItem("sifony-theme") || "system"; } catch {}
applyTheme(THEMES.includes(savedTheme) ? savedTheme : "system");

sidebarToggle.append(icon("panelLeft", 15));
document.getElementById("search-pill-icon").append(icon("search", 13));
document.getElementById("palette-search-icon").append(icon("search", 14));

sidebarToggle.addEventListener("click", () => sidebar.classList.toggle("collapsed"));
document.getElementById("about-trigger").addEventListener("click", () => navigate("about"));
themeToggle.addEventListener("click", cycleTheme);

toolbar.addEventListener("mousedown", (e) => {
  if (e.button === 0 && !e.target.closest("button, input, kbd")) {
    currentWin?.startDragging?.().catch(() => {});
  }
});

if (currentWin?.listen) {
  currentWin.isFullscreen?.().then((fs) => trafficClearance.classList.toggle("collapsed", Boolean(fs))).catch(() => {});
  currentWin.listen("tauri://resize", () => {
    currentWin.isFullscreen?.().then((fs) => trafficClearance.classList.toggle("collapsed", Boolean(fs))).catch(() => {});
  }).catch(() => {});
}

async function jumpToSection(view, query) {
  await navigate(view);
  const needle = query.trim().toLowerCase();
  const candidates = Array.from(content.querySelectorAll("h2, .action-title, .pref-title, .stat-label"));
  const hit = candidates.find((el) => el.tagName === "H2" && el.textContent.trim().toLowerCase() === needle)
    || candidates.find((el) => el.textContent.trim().toLowerCase() === needle)
    || candidates.find((el) => el.textContent.toLowerCase().includes(needle));
  const target = hit?.closest(".card, .action-wrap, .pref-row, .stat") || hit;
  if (!target) return;
  target.scrollIntoView({ behavior: "smooth", block: "center" });
  target.classList.remove("section-highlight");
  void target.offsetWidth;
  target.classList.add("section-highlight");
  setTimeout(() => target.classList.remove("section-highlight"), 1500);
}

const SECTION_INDEX = [
  { view: "overview", label: "Agent overview", hint: "Home", match: "Agent overview" },
  { view: "memory", label: "Recent events", hint: "Memory", match: "Recent events" },
  { view: "memory", label: "Import events", hint: "Memory", match: "Import events" },
  { view: "memory", label: "Export events", hint: "Memory", match: "Export events" },
  { view: "memory", label: "Compact logs", hint: "Memory", match: "Compact logs" },
  { view: "pins", label: "Saved pins", hint: "Pins", match: "Saved pins" },
  { view: "profile", label: "About you", hint: "Profile", match: "About you" },
  { view: "profile", label: "Context card", hint: "Profile", match: "Context card" },
  { view: "hub", label: "Shared context", hint: "Agents", match: "Shared context" },
  { view: "backups", label: "Export backup", hint: "Backups", match: "Export backup" },
  { view: "backups", label: "Restore backup", hint: "Backups", match: "Restore backup" },
  { view: "backups", label: "Recent backups", hint: "Backups", match: "Recent backups" },
  { view: "hooks", label: "Steering rules", hint: "Hooks", match: "Steering rules" },
  { view: "hooks", label: "Steering snippet", hint: "Hooks", match: "Steering snippet" },
  { view: "mcp", label: "Agent MCP connections", hint: "MCP", match: "Agent MCP connections" },
  { view: "mcp", label: "MCP config", hint: "MCP", match: "MCP config" },
  { view: "sync", label: "Migrate (dry-run)", hint: "Sync", match: "Migrate (dry-run)" },
  { view: "sync", label: "Migrate from agents", hint: "Sync", match: "Migrate from agents" },
  { view: "sync", label: "Sync to agents (copy)", hint: "Sync", match: "Sync to agents (copy)" },
  { view: "sync", label: "Sync to agents (symlink)", hint: "Sync", match: "Sync to agents (symlink)" },
  { view: "sync", label: "Rollback last sync", hint: "Sync", match: "Rollback last sync" },
  { view: "usage_activity", label: "Daily spend", hint: "Activity", match: "Daily spend" },
  { view: "usage_activity", label: "Request volume", hint: "Activity", match: "Request volume" },
  { view: "usage_activity", label: "Token breakdown", hint: "Activity", match: "Token breakdown" },
  { view: "usage_activity", label: "Prompt caching", hint: "Activity", match: "Prompt caching" },
  { view: "usage_activity", label: "Cache hit", hint: "Activity", match: "Cache hit" },
  { view: "usage_activity", label: "Output tokens", hint: "Activity", match: "Output tokens" },
  { view: "usage_requests", label: "Requests table", hint: "Requests", match: "Requests (" },
  { view: "metrics", label: "Activity chart", hint: "Metrics", match: "Activity chart" },
  { view: "metrics", label: "Agent usage", hint: "Metrics", match: "Agent usage" },
  { view: "metrics", label: "Operations", hint: "Metrics", match: "Operations" },
  { view: "metrics", label: "Top errors", hint: "Metrics", match: "Top errors" },
  { view: "settings", label: "General settings", hint: "Settings", match: "General" },
  { view: "settings", label: "Release channel", hint: "Settings", match: "Release channel" },
  { view: "settings", label: "Export (Obsidian)", hint: "Settings", match: "Export" },
  { view: "settings", label: "Ignored files", hint: "Settings", match: "Ignored files" },
  { view: "settings", label: "Log directory", hint: "Settings", match: "Log directory" },
  { view: "settings", label: "Max target length", hint: "Settings", match: "Max target length" },
  { view: "settings", label: "Anonymous usage stats", hint: "Settings", match: "Anonymous usage stats" },
];

setupPalette({
  defaultLabels: ["Go to Home", "Refresh current page", "Release channel"],
  actions: [
    ...NAV_SECTIONS.flatMap((s) => s.items.map((i) => ({ label: `Go to ${i.label}`, hint: s.title, run: () => navigate(i.id) }))),
    ...SECTION_INDEX.map((s) => ({ label: s.label, hint: s.hint, run: () => jumpToSection(s.view, s.match) })),
    { label: "About Sifony", hint: "App", run: () => navigate("about") },
    { label: "Refresh current page", hint: "Action", run: () => navigate(currentView, { silent: true }) },
    { label: "Cycle theme (System / Light / Dark)", hint: "Theme", run: cycleTheme },
    { label: "Toggle sidebar", hint: "View", run: () => sidebar.classList.toggle("collapsed") },
  ],
});

buildNav();
navigate("overview");

// Check for desktop app updates on launch when auto_update is enabled.
setTimeout(async () => {
  try {
    const s = await call("get_settings");
    if (!s?.config?.auto_update) return;
    const upd = await call("check_app_update");
    if (!upd?.version) return;
    openModal({
      title: "Update available",
      submitLabel: "Update",
      submitIcon: "import",
      body: [
        el("div", {
          style: "font-size:14px;color:var(--text-secondary);line-height:1.5",
          text: `Sifony v${upd.version} is ready to install (you are on v${upd.current_version}).`,
        }),
      ],
      onSubmit: async () => {
        if (autoUpdateSubmitting || pendingAutoUpdate) return;
        autoUpdateSubmitting = true;
        pendingAutoUpdate = true;
        try {
          await navigate("about");
        } finally {
          autoUpdateSubmitting = false;
        }
      },
    });
  } catch {
    // Offline or no published updater manifest yet stays silent on startup.
  }
}, 1500);

// Auto-refresh active view silently on window focus (skip Settings so edits/scroll never jump).
let lastFocusRefresh = Date.now();
window.addEventListener("focus", () => {
  if (currentView !== "settings" && Date.now() - lastFocusRefresh > 10_000) {
    lastFocusRefresh = Date.now();
    navigate(currentView, { silent: true });
  }
});

// Cmd+R / Ctrl+R refreshes current page silently without header button chrome.
window.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "r") {
    e.preventDefault();
    navigate(currentView, { silent: true });
  }
});
