import { call, createTablePager, el, emptyState, icon, statCard } from "../core.js";
import { fmtTokens, hideTooltip, moveTooltip, showTooltip } from "./usage_shared.js";

let activeDays = 7;

function buildBarChart(items) {
  const w = 520;
  const h = 150;
  const padL = 36;
  const padB = 26;
  const padT = 16;
  const chartW = w - padL - 12;
  const chartH = h - padT - padB;
  const maxVal = Math.max(1, ...items.map((i) => i.value));
  const step = chartW / Math.max(1, items.length);
  const barW = Math.min(54, step * 0.56);

  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
  svg.setAttribute("class", "chart-svg");

  const mk = (tag, attrs) => {
    const n = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, String(v));
    return n;
  };

  for (let i = 0; i <= 2; i += 1) {
    const y = padT + (chartH / 2) * i;
    const labelVal = Math.round(maxVal * (1 - i / 2));
    svg.append(mk("line", { x1: padL, x2: w - 12, y1: y, y2: y, stroke: "var(--border)", "stroke-width": 1 }));
    const txt = mk("text", { x: padL - 6, y: y + 4, "text-anchor": "end", fill: "var(--text-muted)", "font-size": 10, "font-family": "var(--font-mono)" });
    txt.textContent = fmtTokens(labelVal);
    svg.append(txt);
  }

  items.forEach((item, idx) => {
    const cx = padL + step * idx + step / 2;
    const bh = Math.max(item.value > 0 ? 4 : 0, Math.round((item.value / maxVal) * chartH));
    const y = padT + chartH - bh;
    svg.append(mk("rect", { x: cx - barW / 2, y, width: barW, height: bh, rx: 5, fill: "var(--text)", opacity: item.value > 0 ? 0.9 : 0.15 }));
    const lbl = mk("text", { x: cx, y: h - 7, "text-anchor": "middle", fill: "var(--text-muted)", "font-size": 11 });
    lbl.textContent = item.label;
    svg.append(lbl);
    if (item.value > 0) {
      const valTxt = mk("text", { x: cx, y: Math.max(11, y - 4), "text-anchor": "middle", fill: "var(--text-secondary)", "font-size": 10, "font-family": "var(--font-mono)" });
      valTxt.textContent = fmtTokens(item.value);
      svg.append(valTxt);
    }
    const hit = mk("rect", { x: padL + step * idx, y: padT, width: step, height: chartH, fill: "transparent", class: "usage-hit-zone" });
    hit.addEventListener("mouseenter", (e) => showTooltip(e, item.label, [fmtTokens(item.value)]));
    hit.addEventListener("mousemove", moveTooltip);
    hit.addEventListener("mouseleave", hideTooltip);
    svg.append(hit);
  });

  return svg;
}

export async function renderMetrics(ctx) {
  const data = await call("get_metrics", { lastDays: activeDays, recentLimit: 25 });
  const s = data.summary || {};
  const c = s.counters || {};
  const rawRate = typeof s.overall_success_rate === "number" ? s.overall_success_rate : 0;
  const clampedRate = Math.min(100, Math.max(0, rawRate));
  const rateText = typeof s.overall_success_rate === "number" ? `${clampedRate.toFixed(1)}%` : "-";
  const totalErrors = Object.values(s.errors_by_type || {}).reduce((acc, n) => acc + Number(n || 0), 0);

  const rangeTabs = el("div", { class: "tabs" },
    [
      { days: 1, label: "1D" },
      { days: 7, label: "1W" },
      { days: 30, label: "1M" },
      { days: 365, label: "1Y" },
    ].map((r) => el("button", {
      class: `tab${activeDays === r.days ? " active" : ""}`,
      type: "button",
      text: r.label,
      onclick: () => { activeDays = r.days; renderMetrics(ctx); },
    })),
  );

  const stats = el("div", { class: "stats-home" },
    statCard("Total", s.total_metrics ?? 0, "metrics", null, `${s.files ?? 0} day file(s)`),
    statCard("Success rate", rateText, "shield", null, `${activeDays}d window`),
    statCard("Hook calls", c.hook_call ?? 0, "hooks", null, "Triggers received"),
    statCard("Saved events", c.record_ok ?? 0, "memory", null, "Written locally"),
    statCard("Skipped", c.record_skip ?? 0, "eye", null, "Read-only ignored"),
    statCard("Errors", totalErrors, "archive", null, "Across operations"),
  );

  const chartCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("h2", { text: "Activity chart" }),
      el("span", { class: "mono muted", text: `${s.since || ""} → ${s.until || ""}` }),
    ),
    buildBarChart([
      { label: "Calls", value: Number(c.hook_call ?? 0) },
      { label: "Saved", value: Number(c.record_ok ?? 0) },
      { label: "Skipped", value: Number(c.record_skip ?? 0) },
      { label: "Pins", value: Number(c.pin_ok ?? 0) },
      { label: "Errors", value: totalErrors },
    ]),
  );

  const hostUsage = Object.entries(s.host_usage || {}).sort((a, b) => b[1] - a[1]);
  const hostCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("h2", { text: "Agent usage" }),
      el("span", { class: "mono muted", text: `${hostUsage.length} agent(s)` }),
    ),
    hostUsage.length
      ? buildBarChart(hostUsage.slice(0, 6).map(([h, n]) => ({ label: h, value: Number(n || 0) })))
      : emptyState("metrics", "No agent usage yet", "Run an agent to see counts."),
  );

  const errors = s.top_errors || [];
  const errorsCard = el("div", { class: "card card-equal" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: `Top errors (${errors.length})` }),
        el("div", { class: "card-desc", text: "Most frequent error buckets recorded locally." }),
      ),
    ),
    createTablePager({
      rows: errors,
      pageSize: 5,
      emptyIcon: "shield",
      emptyTitle: "Zero errors",
      emptyDetail: "No errors recorded in this window.",
      columns: [
        { label: "Error", width: "76%", cell: (e) => el("td", { class: "mono", text: e.error_type || e.kind || JSON.stringify(e), title: e.error_type || e.kind || "" }) },
        { label: "Count", width: "24%", cell: (e) => el("td", { class: "mono", text: e.count ?? "-" }) },
      ],
    }),
  );

  const opRows = Object.entries(s.operations || {}).map(([name, st]) => ({
    name,
    ok: st.ok ?? 0,
    err: st.err ?? 0,
    rate: `${Math.min(100, Math.max(0, Number(st.success_rate ?? 0))).toFixed(1)}%`,
  }));
  const opsCard = el("div", { class: "card card-equal" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: `Operations (${opRows.length})` }),
        el("div", { class: "card-desc", text: "Success and error counts across Sifony commands." }),
      ),
    ),
    createTablePager({
      rows: opRows,
      pageSize: 5,
      emptyIcon: "metrics",
      emptyTitle: "No operations recorded",
      emptyDetail: "Run commands or agents to populate stats.",
      columns: [
        { label: "Operation", width: "36%", cell: (o) => el("td", { class: "mono", text: o.name }) },
        { label: "OK", width: "20%", cell: (o) => el("td", { class: "mono", text: o.ok }) },
        { label: "Errors", width: "20%", cell: (o) => el("td", { class: "mono", text: o.err }) },
        { label: "Rate", width: "24%", cell: (o) => el("td", { class: "mono", text: o.rate }) },
      ],
    }),
  );

  const refreshBtn = el("button", {
    class: "icon-btn refresh-btn-sq",
    type: "button",
    title: "Refresh metrics",
    "aria-label": "Refresh metrics",
    onclick: () => renderMetrics(ctx),
  }, icon("refresh", 14));

  ctx.mount([el("div", { class: "card-scroll" }, stats, el("div", { class: "grid-2", style: "flex-shrink:0" }, chartCard, hostCard), errorsCard, opsCard)], [rangeTabs, refreshBtn]);
}
