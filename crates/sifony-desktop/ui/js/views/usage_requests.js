// Usage -> Requests view: 2x volume strip + inline-filtered paginated table with Load more.
import { call, createTablePager, el, formatFullTs } from "../core.js";
import {
  buildStackedBarChart,
  buildUsageControls,
  fmtTokens,
  fmtUsd,
} from "./usage_shared.js";

const state = {
  days: 30,
  limit: 50,
  query: "",
};
let renderSeq = 0;

export async function renderUsageRequests(ctx) {
  const seq = ++renderSeq;
  const summary = await call("get_usage_summary", {
    lastDays: state.days,
    agent: null,
    model: null,
    limit: state.limit,
  });
  if (seq !== renderSeq) return;

  const rows = summary.requests || [];
  const daily = summary.daily || [];

  const resetAndReload = () => {
    state.limit = 50;
    renderUsageRequests(ctx);
  };

  const actions = buildUsageControls({
    state,
    onChange: resetAndReload,
    onRefresh: () => renderUsageRequests(ctx),
  });

  const stripCard = el("div", { class: "card usage-strip-card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("h2", { text: `Request volume (${summary.kpis?.requests ?? 0} total)` }),
      el("span", { class: "mono muted", text: `${summary.since} → ${summary.until}` }),
    ),
    buildStackedBarChart({
      daily,
      showLegend: false,
      height: 150,
      maxCssHeight: 150,
      series: [{ label: "Requests", color: "var(--text)", opacity: 0.88, get: (d) => d.requests || 0 }],
      fmtAxis: fmtTokens,
      tooltipLines: (d) => Number(d.requests || 0) > 0
        ? [`${d.requests} requests`, `${fmtTokens(d.total_tokens)} tokens`, `${fmtUsd(d.cost_usd)} spend`]
        : ["No requests"],
    }),
  );

  const filterInput = el("input", {
    type: "text",
    value: state.query,
    placeholder: "Filter requests...",
  });
  const heading = el("h2", { text: `Requests (${summary.total_request_rows ?? rows.length})` });
  const tableHost = el("div", { class: "table-host" });

  function renderTable() {
    const q = filterInput.value.trim().toLowerCase();
    state.query = filterInput.value;
    const visible = q
      ? rows.filter((r) =>
          String(r.model || "").toLowerCase().includes(q)
          || String(r.provider || "").toLowerCase().includes(q)
          || String(r.agent || "").toLowerCase().includes(q)
          || formatFullTs(r.ts).toLowerCase().includes(q),
        )
      : rows;
    heading.textContent = q
      ? `Requests (${visible.length})`
      : `Requests (${summary.total_request_rows ?? rows.length})`;
    tableHost.replaceChildren(createTablePager({
      rows: visible,
      pageSize: 15,
      emptyIcon: "metrics",
      emptyTitle: "No requests found",
      emptyDetail: q ? "Clear the filter to see all loaded requests." : "Try widening the time window.",
      onLoadMore: summary.has_more
        ? () => {
            state.limit += 50;
            ctx.refresh();
          }
        : null,
      columns: [
        { label: "Date", width: "18%", cell: (r) => el("td", { class: "mono muted", text: formatFullTs(r.ts), title: formatFullTs(r.ts) }) },
        { label: "Model", width: "26%", cell: (r) => el("td", { class: "truncate", style: "font-weight:500", text: r.model, title: r.model }) },
        { label: "Provider", width: "12%", cell: (r) => el("td", { class: "muted truncate", text: r.provider, title: r.provider }) },
        { label: "Agent", width: "11%", cell: (r) => el("td", { text: r.agent }) },
        { label: "Cost", width: "8%", cell: (r) => el("td", { class: "mono", text: fmtUsd(r.cost_usd) }) },
        { label: "Input", width: "8%", cell: (r) => el("td", { class: "mono", text: fmtTokens(r.input_tokens) }) },
        { label: "Output", width: "8%", cell: (r) => el("td", { class: "mono", text: fmtTokens(r.output_tokens) }) },
        { label: "Cached", width: "9%", cell: (r) => el("td", { class: "mono", text: fmtTokens(r.cache_read_tokens) }) },
      ],
    }));
  }

  let filterTimer = null;
  filterInput.addEventListener("input", () => {
    clearTimeout(filterTimer);
    filterTimer = setTimeout(renderTable, 120);
  });

  const tableCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        heading,
        el("div", { class: "card-desc", text: "Per-request token usage read from local agent stores." }),
      ),
      el("div", { style: "width:220px" }, filterInput),
    ),
    tableHost,
  );
  renderTable();

  ctx.mount([stripCard, tableCard], actions);
}
