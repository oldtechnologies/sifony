// Usage -> Activity view: Metrics-matching 3x2 statCard grid + 6 monochrome charts with daily averages.
import { call, el, statCard } from "../core.js";
import {
  buildStackedBarChart,
  buildUsageControls,
  fmtTokens,
  fmtUsd,
} from "./usage_shared.js";

const state = {
  days: 30,
};
let renderSeq = 0;

export async function renderUsageActivity(ctx) {
  const seq = ++renderSeq;
  const summary = await call("get_usage_summary", {
    lastDays: state.days,
    agent: null,
    model: null,
    limit: 50,
  });
  if (seq !== renderSeq) return;

  const k = summary.kpis || {};
  const daily = summary.daily || [];
  const dayCount = Math.max(1, daily.length || summary.last_days || state.days);
  const avgSpend = Number(k.total_spend_usd || 0) / dayCount;
  const avgReq = Number(k.requests || 0) / dayCount;
  const avgTok = Number(k.total_tokens || 0) / dayCount;
  const avgCached = Number(k.cache_read_tokens || 0) / dayCount;
  const avgOut = (Number(k.output_tokens || 0) + Number(k.reasoning_tokens || 0)) / dayCount;

  const actions = buildUsageControls({
    state,
    onChange: () => renderUsageActivity(ctx),
    onRefresh: () => renderUsageActivity(ctx),
  });

  const stats = el("div", { class: "stats-home" },
    statCard("Spend", fmtUsd(k.total_spend_usd), "metrics", null, `${summary.last_days ?? state.days}d window`),
    statCard("Requests", fmtTokens(k.requests), "requests", null, "Recorded calls"),
    statCard("Total tokens", fmtTokens(k.total_tokens), "activity", null, "All models combined"),
    statCard("Cache hit rate", `${Number(k.cache_hit_rate || 0).toFixed(1)}%`, "shield", null, "Prompt cache ratio"),
    statCard("Input tokens", fmtTokens(k.input_tokens), "import", null, "Uncached prompt"),
    statCard("Output tokens", fmtTokens(k.output_tokens), "export", null, `Blended ${fmtUsd(k.blended_per_1m)}/1M`),
  );

  const chartsRow1 = el("div", { class: "grid-2", style: "flex-shrink:0" },
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Daily spend" }),
        el("span", { class: "mono muted", text: `${fmtUsd(avgSpend)}/d avg` }),
      ),
      buildStackedBarChart({
        daily,
        showLegend: false,
        series: [{ label: "Spend", color: "var(--text)", opacity: 0.9, get: (d) => d.cost_usd || 0 }],
        fmtAxis: fmtUsd,
      }),
    ),
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Request volume" }),
        el("span", { class: "mono muted", text: `${fmtTokens(avgReq)}/d avg` }),
      ),
      buildStackedBarChart({
        daily,
        showLegend: false,
        series: [{ label: "Requests", color: "var(--text)", opacity: 0.9, get: (d) => d.requests || 0 }],
        fmtAxis: fmtTokens,
      }),
    ),
  );

  const chartsRow2 = el("div", { class: "grid-2", style: "flex-shrink:0" },
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Token breakdown" }),
        el("span", { class: "mono muted", text: `${fmtTokens(avgTok)}/d avg` }),
      ),
      buildStackedBarChart({
        daily,
        series: [
          { label: "Prompt", color: "var(--text)", opacity: 0.9, get: (d) => (d.input_tokens || 0) + (d.cache_read_tokens || 0) + (d.cache_write_tokens || 0) },
          { label: "Completion", color: "var(--text-secondary)", opacity: 0.62, get: (d) => d.output_tokens || 0 },
          { label: "Reasoning", color: "var(--text-muted)", opacity: 0.38, get: (d) => d.reasoning_tokens || 0 },
        ],
        fmtAxis: fmtTokens,
      }),
    ),
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Prompt caching" }),
        el("span", { class: "mono muted", text: `${fmtTokens(avgCached)}/d avg` }),
      ),
      buildStackedBarChart({
        daily,
        series: [
          { label: "Cached", color: "var(--text)", opacity: 0.9, get: (d) => d.cache_read_tokens || 0 },
          { label: "Uncached", color: "var(--text-muted)", opacity: 0.42, get: (d) => d.uncached_input_tokens || 0 },
        ],
        fmtAxis: fmtTokens,
      }),
    ),
  );

  const chartsRow3 = el("div", { class: "grid-2", style: "flex-shrink:0" },
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Cache hit" }),
        el("span", { class: "mono muted", text: `${Number(k.cache_hit_rate || 0).toFixed(1)}% avg` }),
      ),
      buildStackedBarChart({
        daily,
        showLegend: false,
        series: [{ label: "Cache hit", color: "var(--text)", opacity: 0.9, get: (d) => d.cache_hit_rate || 0 }],
        fmtAxis: (v) => `${Number(v || 0).toFixed(0)}%`,
      }),
    ),
    el("div", { class: "card stack" },
      el("div", { class: "card-head" },
        el("h2", { text: "Output tokens" }),
        el("span", { class: "mono muted", text: `${fmtTokens(avgOut)}/d avg` }),
      ),
      buildStackedBarChart({
        daily,
        showLegend: false,
        series: [{ label: "Output", color: "var(--text)", opacity: 0.9, get: (d) => (d.output_tokens || 0) + (d.reasoning_tokens || 0) }],
        fmtAxis: fmtTokens,
      }),
    ),
  );

  ctx.mount([el("div", { class: "card-scroll" }, stats, chartsRow1, chartsRow2, chartsRow3)], actions);
}
