import { call, createTablePager, el, enabledBadge, statCard } from "../core.js";
import { fmtTokens, fmtUsd } from "./usage_shared.js";

function syncBadge(status) {
  const s = String(status || "never").toLowerCase();
  if (s === "synced") return el("span", { class: "badge badge-ok", text: "synced" });
  if (s === "drift") return el("span", { class: "badge badge-warn", text: "drift" });
  return el("span", { class: "badge badge-plain", text: "never" });
}

let homeRenderSeq = 0;

export async function renderOverview({ mount, navigate, versionBadge }) {
  const seq = ++homeRenderSeq;
  const [data, hooksInfo, agents] = await Promise.all([
    call("get_overview"),
    call("get_hooks_info"),
    call("get_agents"),
  ]);
  if (seq !== homeRenderSeq) return;
  versionBadge.textContent = `v${data.version}`;

  const hookById = Object.fromEntries((hooksInfo.targets || []).map((t) => [t.agent_id, t]));
  const connectedHooks = (hooksInfo.targets || []).filter((t) => t.rules_has_sifony).length;

  const stats = el("div", { class: "stats-home" },
    statCard("Events", data.event_count_today, "memory", () => navigate("memory"), "Recorded today"),
    statCard("Pins", data.pin_count, "pins", () => navigate("pins"), "Durable facts saved"),
    statCard("Keys", data.profile_count, "profile", () => navigate("profile"), "Profile entries"),
    statCard("Agents", data.agent_count, "hub", () => navigate("hub"), "Detected locally"),
    statCard("Managed", data.managed_item_count, "backups", () => navigate("hub"), "Synced skills & MCP"),
    statCard("Hooks", connectedHooks, "hooks", () => navigate("hooks"), "Steering rules active"),
  );

  const tableHost = el("div", { class: "table-host" });
  const renderTable = (usage) => {
    const usageById = Object.fromEntries(((usage && usage.top_agents) || []).map((u) => [u.name.toLowerCase(), u]));
    const seen = new Set();
    const rows = [];
    for (const a of agents) {
      if (!a.detected && !usageById[a.id.toLowerCase()]) continue;
      seen.add(a.id.toLowerCase());
      const h = hookById[a.id] || {};
      const u = usageById[a.id.toLowerCase()];
      rows.push({
        id: a.id,
        name: a.display_name || a.id,
        pluginOff: a.plugin_enabled === false,
        hooks: h.detected && h.rules_file ? Boolean(h.rules_has_sifony) : null,
        mcp: h.detected && h.mcp_file ? Boolean(h.mcp_has_sifony) : null,
        requests: u ? u.requests : null,
        tokens: u ? u.tokens : null,
        cost: u ? u.cost_usd : null,
        sync: a.sync_status || "never",
      });
    }
    for (const u of (usage && usage.top_agents) || []) {
      const key = u.name.toLowerCase();
      if (seen.has(key)) continue;
      rows.push({
        id: u.name,
        name: u.name,
        pluginOff: false,
        hooks: null,
        mcp: null,
        requests: u.requests,
        tokens: u.tokens,
        cost: u.cost_usd,
        sync: "never",
      });
    }
    rows.sort((a, b) => (b.tokens || 0) - (a.tokens || 0) || a.name.localeCompare(b.name));

    tableHost.replaceChildren(createTablePager({
      rows,
      pageSize: 15,
      emptyIcon: "hub",
      emptyTitle: "No agents detected",
      emptyDetail: "Install or connect an AI agent to see health and usage here.",
      columns: [
        {
          label: "Agent",
          width: "24%",
          cell: (r) => el("td", { style: "font-weight:500" },
            r.name,
            r.pluginOff ? el("span", { class: "usage-pill est", style: "margin-left:6px", text: "plugin off" }) : null,
          ),
        },
        { label: "Requests", width: "13%", cell: (r) => el("td", { class: "mono", text: r.requests !== null ? fmtTokens(r.requests) : "-" }) },
        { label: "Tokens", width: "13%", cell: (r) => el("td", { class: "mono", text: r.tokens !== null ? fmtTokens(r.tokens) : "-" }) },
        { label: "Spend", width: "12%", cell: (r) => el("td", { class: "mono", text: r.cost !== null ? fmtUsd(r.cost) : "-" }) },
        { label: "Hooks", width: "12%", cell: (r) => el("td", {}, enabledBadge(r.hooks)) },
        { label: "MCP", width: "12%", cell: (r) => el("td", {}, enabledBadge(r.mcp)) },
        { label: "Sync", width: "14%", cell: (r) => el("td", {}, syncBadge(r.sync)) },
      ],
    }));
  };

  renderTable(null);
  const summaryCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "Agent overview" }),
        el("div", { class: "card-desc", text: "Connection status and token usage over the last 30 days." }),
      ),
    ),
    tableHost,
  );

  mount([stats, summaryCard]);

  // Load 30d usage in background so Home renders immediately without waiting on transcript scans.
  call("get_usage_summary", { lastDays: 30, agent: null, model: null, limit: 1 })
    .then((usage) => {
      if (seq === homeRenderSeq) renderTable(usage);
    })
    .catch(() => {});
}
