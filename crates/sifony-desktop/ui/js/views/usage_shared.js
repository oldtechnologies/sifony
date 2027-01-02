// Shared formatting, toolbar controls, floating hover tooltips, and monochrome SVG charts.
import { el, icon } from "../core.js";

const SVG_NS = "http://www.w3.org/2000/svg";

let tooltipEl = null;

function ensureTooltip() {
  if (!tooltipEl) {
    tooltipEl = el("div", { class: "usage-tooltip hidden", role: "tooltip" });
    document.body.append(tooltipEl);
  }
  return tooltipEl;
}

export function showTooltip(event, title, lines = []) {
  const tip = ensureTooltip();
  tip.replaceChildren(
    el("div", { class: "usage-tooltip-title", text: title }),
    ...lines.map((line) => el("div", { class: "usage-tooltip-line", text: line })),
  );
  tip.classList.remove("hidden");
  moveTooltip(event);
}

export function moveTooltip(event) {
  if (!tooltipEl || tooltipEl.classList.contains("hidden")) return;
  const pad = 12;
  const rect = tooltipEl.getBoundingClientRect();
  let x = event.clientX + pad;
  let y = event.clientY - rect.height - pad;
  if (x + rect.width > window.innerWidth - 8) x = event.clientX - rect.width - pad;
  if (y < 8) y = event.clientY + pad;
  tooltipEl.style.left = `${Math.max(8, x)}px`;
  tooltipEl.style.top = `${Math.max(8, y)}px`;
}

export function hideTooltip() {
  if (tooltipEl) tooltipEl.classList.add("hidden");
}

function mk(tag, attrs = {}) {
  const n = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    n.setAttribute(k, String(v));
  }
  return n;
}

export function fmtTokens(n) {
  const v = Number(n || 0);
  const compact = (val, unit) => {
    if (val >= 100) return `${Math.round(val)}${unit}`;
    const s = val.toFixed(1).replace(/\.0$/, "");
    return `${s}${unit}`;
  };
  if (v >= 1_000_000_000) return compact(v / 1_000_000_000, "B");
  if (v >= 1_000_000) return compact(v / 1_000_000, "M");
  if (v >= 1_000) return compact(v / 1_000, "K");
  return String(Math.round(v));
}

export function fmtUsd(n) {
  const v = Number(n || 0);
  if (v === 0) return "$0.00";
  if (v < 0.01) return `$${v.toFixed(4)}`;
  return `$${v.toFixed(2)}`;
}

export function shortDate(ymd) {
  if (!ymd || ymd.length < 10) return ymd || "";
  const [y, m, d] = ymd.split("-").map(Number);
  const dt = new Date(y, (m || 1) - 1, d || 1);
  return dt.toLocaleDateString("en-US", { month: "short", day: "numeric" });
}

export function buildLegend(series) {
  return el("div", { class: "usage-legend" },
    series.map((s) =>
      el("span", { class: "usage-legend-item" },
        el("span", { class: "usage-dot", style: `background:${s.color};opacity:${s.opacity ?? 0.9}` }),
        el("span", { text: s.label }),
      ),
    ),
  );
}

function drawAxes(svg, { w, h, padL, padR, padT, padB, maxVal, daily, fmtAxis }) {
  const chartW = w - padL - padR;
  const chartH = h - padT - padB;
  const ticks = maxVal > 0 && Number.isInteger(maxVal) && maxVal < 4 ? Math.max(1, maxVal) : 4;
  for (let i = 0; i <= ticks; i += 1) {
    const ratio = 1 - i / ticks;
    const y = padT + chartH * (i / ticks);
    svg.append(mk("line", {
      x1: padL,
      x2: w - padR,
      y1: y,
      y2: y,
      stroke: "var(--border)",
      "stroke-width": 1,
      "stroke-dasharray": i === ticks ? "" : "3,3",
    }));
    const t = mk("text", {
      x: padL - 6,
      y: y + 4,
      "text-anchor": "end",
      fill: "var(--text-muted)",
      "font-size": 10,
      "font-family": "var(--font-mono)",
    });
    t.textContent = fmtAxis(maxVal * ratio);
    svg.append(t);
  }
  const n = Math.max(1, daily.length);
  const labelEvery = Math.max(1, Math.ceil(n / 7));
  const step = chartW / n;
  daily.forEach((d, i) => {
    if (i % labelEvery !== 0 && i !== n - 1) return;
    const x = padL + step * i + step / 2;
    const lbl = mk("text", {
      x,
      y: h - 6,
      "text-anchor": "middle",
      fill: "var(--text-muted)",
      "font-size": 10,
    });
    lbl.textContent = shortDate(d.date);
    svg.append(lbl);
  });
}

export function buildStackedBarChart({ daily, series, fmtAxis, height = 185, showLegend = true, maxCssHeight = null, tooltipLines: customTooltip = null }) {
  const w = 560;
  const h = height;
  const padL = 48;
  const padR = 12;
  const padT = 12;
  const padB = 24;
  const chartW = w - padL - padR;
  const chartH = h - padT - padB;
  const svg = mk("svg", { viewBox: `0 0 ${w} ${h}`, class: "usage-chart-svg" });
  if (maxCssHeight) svg.style.maxHeight = `${maxCssHeight}px`;

  const totals = daily.map((d) => series.reduce((acc, s) => acc + Math.max(0, Number(s.get(d) || 0)), 0));
  const maxVal = Math.max(1e-9, ...totals);
  const displayMax = maxVal <= 1e-8 ? 1 : maxVal;

  drawAxes(svg, { w, h, padL, padR, padT, padB, maxVal: displayMax, daily, fmtAxis });

  const n = Math.max(1, daily.length);
  const step = chartW / n;
  const barW = Math.max(3, Math.min(26, step * 0.68));

  daily.forEach((d, idx) => {
    const x = padL + step * idx + (step - barW) / 2;
    let yCursor = padT + chartH;
    const tooltipLines = [];

    series.forEach((s) => {
      const val = Math.max(0, Number(s.get(d) || 0));
      if (val <= 0) return;
      tooltipLines.push(`${s.label}: ${fmtAxis(val)}`);
      const bh = Math.max(2, (val / displayMax) * chartH);
      const y = Math.max(padT, yCursor - bh);
      svg.append(mk("rect", {
        x: x.toFixed(1),
        y: y.toFixed(1),
        width: barW.toFixed(1),
        height: Math.max(1, yCursor - y).toFixed(1),
        rx: 2,
        fill: s.color,
        opacity: s.opacity ?? 0.9,
      }));
      yCursor = y;
    });

    // Invisible full-height hit zone so hovering anywhere in a day column works smoothly.
    const hit = mk("rect", {
      x: (padL + step * idx).toFixed(1),
      y: padT,
      width: step.toFixed(1),
      height: chartH,
      fill: "transparent",
      class: "usage-hit-zone",
    });
    const lines = customTooltip
      ? customTooltip(d)
      : (tooltipLines.length ? tooltipLines : ["No data"]);
    hit.addEventListener("mouseenter", (e) => showTooltip(e, shortDate(d.date), lines));
    hit.addEventListener("mousemove", moveTooltip);
    hit.addEventListener("mouseleave", hideTooltip);
    svg.append(hit);
  });

  const nodes = [svg];
  if (showLegend && series.length > 1) nodes.push(buildLegend(series));
  return el("div", { class: "usage-chart-wrap" }, nodes);
}

export function buildMiniVolumeStrip(daily) {
  const w = 880;
  const h = 108;
  const pad = 4;
  const svg = mk("svg", { viewBox: `0 0 ${w} ${h}`, class: "usage-mini-strip" });
  const maxReq = Math.max(1, ...daily.map((d) => Number(d.requests || 0)));
  const n = Math.max(1, daily.length);
  const step = (w - pad * 2) / n;
  const barW = Math.max(4, Math.min(34, step * 0.72));

  daily.forEach((d, i) => {
    const req = Number(d.requests || 0);
    if (req > 0) {
      const bh = Math.max(4, (req / maxReq) * (h - 10));
      const x = pad + step * i + (step - barW) / 2;
      const y = h - 4 - bh;
      svg.append(mk("rect", {
        x: x.toFixed(1),
        y: y.toFixed(1),
        width: barW.toFixed(1),
        height: bh.toFixed(1),
        rx: 2,
        fill: "var(--text)",
        opacity: 0.85,
      }));
    }
    const hit = mk("rect", {
      x: (pad + step * i).toFixed(1),
      y: 0,
      width: step.toFixed(1),
      height: h,
      fill: "transparent",
      class: "usage-hit-zone",
    });
    const lines = req > 0
      ? [`${req} requests`, `${fmtTokens(d.total_tokens)} tokens`, `${fmtUsd(d.cost_usd)} spend`]
      : ["No requests"];
    hit.addEventListener("mouseenter", (e) => showTooltip(e, shortDate(d.date), lines));
    hit.addEventListener("mousemove", moveTooltip);
    hit.addEventListener("mouseleave", hideTooltip);
    svg.append(hit);
  });
  return svg;
}

export function buildUsageControls({ state, onChange, onRefresh }) {
  const ranges = [
    { days: 1, label: "1D" },
    { days: 7, label: "1W" },
    { days: 30, label: "1M" },
    { days: 365, label: "1Y" },
  ];

  const tabs = el("div", { class: "tabs" },
    ranges.map((r) => el("button", {
      class: `tab${state.days === r.days ? " active" : ""}`,
      type: "button",
      text: r.label,
      onclick: () => { state.days = r.days; onChange(); },
    })),
  );

  const refreshBtn = el("button", {
    class: "icon-btn refresh-btn-sq",
    type: "button",
    title: "Refresh usage",
    "aria-label": "Refresh usage",
    onclick: onRefresh,
  }, icon("refresh", 14));

  return [tabs, refreshBtn];
}
