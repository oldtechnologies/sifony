// Shared IPC, DOM, redesigned monochrome icon set, and reusable UI primitives.

const invoke = window.__TAURI__?.core?.invoke;
const toastEl = document.getElementById("toast");
let toastTimer = null;

// Unified Lucide-style icons (24x24, 1.75px stroke).
export const ICONS = {
  panelLeft: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  overview: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V20h14V9.5"/><path d="M9.5 20v-6h5v6"/>',
  memory: '<path d="M9.5 3a3 3 0 0 0-3 3v.5A3 3 0 0 0 4 9.5a3 3 0 0 0 1 2.24A3 3 0 0 0 4 14a3 3 0 0 0 2.5 2.96V18a3 3 0 0 0 3 3h1a1.5 1.5 0 0 0 1.5-1.5v-15A1.5 1.5 0 0 0 10.5 3h-1z"/><path d="M14.5 3a3 3 0 0 1 3 3v.5A3 3 0 0 1 20 9.5a3 3 0 0 1-1 2.24A3 3 0 0 1 20 14a3 3 0 0 1-2.5 2.96V18a3 3 0 0 1-3 3h-1a1.5 1.5 0 0 1-1.5-1.5v-15A1.5 1.5 0 0 1 13.5 3h1z"/>',
  pins: '<path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/>',
  profile: '<circle cx="12" cy="8" r="3.5"/><path d="M5 20a7 7 0 0 1 14 0"/>',
  hub: '<rect x="3" y="4" width="6" height="6" rx="1.5"/><rect x="15" y="4" width="6" height="6" rx="1.5"/><rect x="9" y="14" width="6" height="6" rx="1.5"/><path d="M6 10v2h12v-2M12 12v2"/>',
  hooks: '<polyline points="8 7 3 12 8 17"/><polyline points="16 7 21 12 16 17"/><line x1="13.5" y1="5" x2="10.5" y2="19"/>',
  backups: '<path d="M21 8v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8"/><path d="M21 8H3l2-4h14z"/><path d="M10 12h4"/>',
  metrics: '<polyline points="3 17 8 12 12 15 17 8 21 11"/><polyline points="17 8 21 8 21 12"/>',
  activity: '<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>',
  requests: '<line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.09a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.09a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  refresh: '<path d="M20 11a8 8 0 1 0-2.3 5.7"/><polyline points="20 4 20 11 13 11"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32 1.41-1.41"/>',
  moon: '<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>',
  monitor: '<rect x="2.5" y="3.5" width="19" height="13" rx="2"/><line x1="8" y1="20.5" x2="16" y2="20.5"/><line x1="12" y1="16.5" x2="12" y2="20.5"/>',
  copy: '<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  trash: '<polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6M14 11v6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/>',
  check: '<polyline points="20 6 9 17 4 12"/>',
  save: '<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/>',
  undo: '<path d="M3 7v6h6"/><path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"/>',
  play: '<polygon points="6 4 20 12 6 20 6 4"/>',
  archive: '<polyline points="21 8 21 21 3 21 3 8"/><rect x="1" y="3" width="22" height="5"/><line x1="10" y1="12" x2="14" y2="12"/>',
  arrowRight: '<line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/>',
  shield: '<path d="M12 21.5s7.5-3.8 7.5-9.5V5.5L12 2.5 4.5 5.5V12c0 5.7 7.5 9.5 7.5 9.5z"/><polyline points="9 12 11 14 15 10"/>',
  import: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/>',
  export: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/>',
  sync: '<polyline points="23 4 23 10 17 10"/><polyline points="1 20 1 14 7 14"/><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"/>',
  link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a14 14 0 0 1 0 18a14 14 0 0 1 0-18z"/>',
  eye: '<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/>',
  sliders: '<line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/>',
  chevronDown: '<polyline points="6 9 12 15 18 9"/>',
  mcp: '<rect x="3" y="4" width="18" height="6" rx="1.5"/><rect x="3" y="14" width="18" height="6" rx="1.5"/><circle cx="7" cy="7" r="1"/><circle cx="7" cy="17" r="1"/>',
};

export function icon(name, size = 15) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.75");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = ICONS[name] || "";
  return svg;
}

export function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") node.className = v;
    else if (k === "text") node.textContent = String(v);
    else if (k.startsWith("on") && typeof v === "function") node.addEventListener(k.slice(2), v);
    else if (k === "checked" || k === "selected" || k === "disabled") node[k] = Boolean(v);
    else node.setAttribute(k, String(v));
  }
  for (const child of children.flat()) {
    if (child === undefined || child === null || child === false) continue;
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

export function showToast(msg, kind = "ok") {
  toastEl.textContent = msg;
  toastEl.className = `toast ${kind}`;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toastEl.classList.add("hidden"), 3400);
}

export async function call(cmd, args = {}) {
  if (!invoke) throw new Error("Tauri IPC unavailable");
  return invoke(cmd, args);
}

export async function copyText(text, label = "Copied", opts = {}) {
  try {
    await navigator.clipboard.writeText(String(text));
    if (!opts.silent) showToast(`${label} to clipboard.`);
    return true;
  } catch {
    if (!opts.silent) showToast("Copy failed.", "err");
    return false;
  }
}

export function formatShortTs(ts) {
  return formatFullTs(ts);
}

export function formatFullTs(ts) {
  if (!ts) return "-";
  try {
    const d = new Date(ts * 1000);
    const mon = d.toLocaleString("en-US", { month: "short" });
    const day = String(d.getDate()).padStart(2, "0");
    const yr = String(d.getFullYear());
    const hh = String(d.getHours()).padStart(2, "0");
    const mm = String(d.getMinutes()).padStart(2, "0");
    return `${mon} ${day}, ${yr} ${hh}:${mm}`;
  } catch {
    return "-";
  }
}

export function formatTs(ts) {
  return formatShortTs(ts);
}

export function statusBadge(status) {
  const s = String(status || "").trim().toLowerCase();
  if (s === "managed") return el("span", { class: "badge badge-ok", text: "MANAGED" });
  if (s === "local") return el("span", { class: "badge badge-plain", text: "LOCAL" });
  if (s === "unsupported") return el("span", { class: "badge badge-warn", text: "UNSUPPORTED" });
  if (s === "synced") return el("span", { class: "badge badge-ok", text: "SYNCED" });
  if (s === "drift") return el("span", { class: "badge badge-err", text: "DRIFT" });
  if (s === "never") return el("span", { class: "badge badge-plain", text: "NEVER" });
  if (s === "ok" || s === "success" || s === "present" || s === "applied") {
    return el("span", { class: "badge badge-ok", text: "SUCCESS" });
  }
  if (s === "err" || s === "error" || s === "fail" || s === "failure" || s === "missing") {
    return el("span", { class: "badge badge-err", text: "FAILURE" });
  }
  return el("span", { class: "badge badge-warn", text: "UNKNOWN" });
}

export function enabledBadge(state) {
  if (state === true) return el("span", { class: "badge badge-ok", text: "ENABLED" });
  if (state === false) return el("span", { class: "badge badge-warn", text: "DISABLED" });
  return el("span", { class: "badge badge-warn", text: "UNKNOWN" });
}

// Generic reusable paginated table (info left · Load more center · Prev/Next right).
export function createTablePager({ rows, columns, emptyIcon = "memory", emptyTitle = "No items", emptyDetail = "", pageSize = 15, onLoadMore = null }) {
  let page = 0;
  const totalPages = Math.max(1, Math.ceil(rows.length / pageSize));
  const tableArea = el("div", { class: "table-area" });
  const info = el("span", { class: "pager-info" });
  const prevBtn = el("button", { class: "btn btn-secondary btn-sm", type: "button", text: "Prev" });
  const loadMoreBtn = onLoadMore && rows.length > 0
    ? el("button", { class: "btn btn-secondary btn-sm", type: "button", text: "Load more", onclick: onLoadMore })
    : el("span", {});
  const nextBtn = el("button", { class: "btn btn-secondary btn-sm", type: "button", text: "Next" });
  const pager = el("div", { class: "pager" },
    info,
    el("div", { class: "pager-center" }, loadMoreBtn),
    el("div", { class: "pager-btns" }, prevBtn, nextBtn),
  );
  const wrap = el("div", { class: "pager-wrap" }, tableArea, pager);

  function render() {
    if (!rows.length) {
      tableArea.replaceChildren(emptyState(emptyIcon, emptyTitle, emptyDetail));
      info.textContent = "0 items";
      prevBtn.disabled = true;
      nextBtn.disabled = true;
      return;
    }
    const start = page * pageSize;
    const slice = rows.slice(start, start + pageSize);
    tableArea.replaceChildren(
      el("div", { class: "table-wrap" }, el("table", {},
        el("colgroup", {}, columns.map((c) => el("col", { style: `width:${c.width}` }))),
        el("thead", {}, el("tr", {}, columns.map((c) => el("th", { text: c.label })))),
        el("tbody", {}, slice.map((row) => el("tr", {}, columns.map((c) => c.cell(row))))),
      )),
    );
    info.textContent = `${start + 1}-${Math.min(rows.length, start + pageSize)} of ${rows.length} · Page ${page + 1}/${totalPages}`;
    prevBtn.disabled = page === 0;
    nextBtn.disabled = page >= totalPages - 1;
  }

  prevBtn.addEventListener("click", () => { if (page > 0) { page -= 1; render(); } });
  nextBtn.addEventListener("click", () => { if (page < totalPages - 1) { page += 1; render(); } });
  render();
  return wrap;
}

// Reusable paginated events table built on createTablePager.
export function createEventsPager(events, pageSize = 15, onLoadMore = null) {
  return createTablePager({
    rows: events,
    pageSize,
    onLoadMore,
    emptyIcon: "memory",
    emptyTitle: "No events found",
    emptyDetail: "Events appear here as your AI agents run.",
    columns: [
      { label: "Time", width: "20%", cell: (ev) => el("td", { class: "mono muted", text: formatFullTs(ev.t), title: formatFullTs(ev.t) }) },
      { label: "Host", width: "13%", cell: (ev) => el("td", { text: ev.h || "-", title: ev.h || "" }) },
      { label: "Action", width: "15%", cell: (ev) => el("td", { class: "mono", text: ev.a || "-", title: ev.a || "" }) },
      {
        label: "Target",
        width: "39%",
        cell: (ev) => el("td", {
          class: "mono copyable",
          text: ev.x || "-",
          title: ev.x ? `${ev.x} (click to copy)` : "",
          onclick: () => ev.x && copyText(ev.x, "Target copied"),
        }),
      },
      { label: "Status", width: "13%", cell: (ev) => el("td", {}, statusBadge(ev.s)) },
    ],
  });
}

export function statCard(label, value, iconName = null, onClick = null, sub = "") {
  const tag = onClick ? "button" : "div";
  const attrs = { class: "stat" };
  if (onClick) {
    attrs.type = "button";
    attrs.onclick = onClick;
  }
  return el(
    tag,
    attrs,
    iconName ? el("div", { class: "stat-icon" }, icon(iconName, 18)) : null,
    el("div", { class: "stat-body" },
      el("div", { class: "stat-label", text: label }),
      el("div", { class: "stat-value", text: value }),
      sub ? el("div", { class: "stat-sub", text: sub }) : null,
    ),
  );
}

export function emptyState(iconName, title, detail = "") {
  return el("div", { class: "empty-state" },
    el("div", { class: "empty-icon" }, icon(iconName, 15)),
    el("div", { style: "font-weight:600;color:var(--text-secondary)", text: title }),
    detail ? el("div", { text: detail }) : null,
  );
}

export function codePanel(_label, text, copyLabel = "Content", onSave = null) {
  let value = String(text ?? "");
  let editing = false;
  const wrap = el("div", { class: "code-panel" });
  const btn = el("button", {
    class: "code-copy-btn",
    type: "button",
    title: `Copy ${copyLabel}`,
    "aria-label": `Copy ${copyLabel}`,
  }, icon("copy", 13));
  const pre = el("pre", { class: `code${onSave ? " is-editable" : ""}`, text: value, title: onSave ? "Click to edit" : "" });
  const editor = el("textarea", { class: "code-edit hidden" });
  editor.value = value;

  function setEditing(next) {
    editing = next;
    pre.classList.toggle("hidden", editing);
    editor.classList.toggle("hidden", !editing);
    btn.replaceChildren(icon(editing ? "check" : "copy", 13));
    btn.title = editing ? `Save ${copyLabel}` : `Copy ${copyLabel}`;
    btn.setAttribute("aria-label", btn.title);
    if (editing) {
      editor.value = value;
      editor.focus();
    }
  }

  async function save() {
    if (!onSave) return;
    try {
      await onSave(editor.value);
      value = editor.value;
      pre.textContent = value;
      setEditing(false);
    } catch (err) {
      showToast(String(err), "err");
    }
  }

  btn.addEventListener("click", () => {
    if (editing) void save();
    else void copyText(value, `${copyLabel} copied`);
  });

  if (onSave) {
    pre.addEventListener("click", () => setEditing(true));
    editor.addEventListener("blur", (e) => {
      if (e.relatedTarget === btn) return;
      if (editing) void save();
    });
    editor.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        setEditing(false);
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void save();
      } else if (e.key === "Enter" && !e.shiftKey) {
        const pos = editor.selectionStart;
        const before = editor.value.slice(0, pos);
        const after = editor.value.slice(editor.selectionEnd);
        const lineStart = before.lastIndexOf("\n") + 1;
        const curLine = before.slice(lineStart);
        if (curLine === "- " || curLine === "-") {
          e.preventDefault();
          editor.value = `${before.slice(0, lineStart)}${after}`;
          editor.selectionStart = editor.selectionEnd = lineStart;
        } else if (curLine.startsWith("- ")) {
          e.preventDefault();
          editor.value = `${before}\n- ${after}`;
          editor.selectionStart = editor.selectionEnd = pos + 3;
        }
      }
    });
  }

  wrap.append(btn, pre, editor);
  return wrap;
}

export function toggleSwitch(checked, onToggle, title = "Toggle", disabled = false) {
  return el("button", {
    class: `switch${checked && !disabled ? " on" : ""}`,
    type: "button",
    role: "switch",
    "aria-checked": String(Boolean(checked && !disabled)),
    disabled,
    title: disabled ? "Not detected on this device" : title,
    onclick: disabled ? undefined : onToggle,
  });
}

export function actionButton(label, iconName, onClick, variant = "secondary", small = false) {
  const safeClick = async (e) => {
    try {
      await onClick(e);
    } catch (err) {
      showToast(String(err), "err");
    }
  };
  return el(
    "button",
    { class: `btn btn-${variant}${small ? " btn-sm" : ""}`, type: "button", onclick: safeClick },
    icon(iconName, small ? 13 : 14),
    el("span", { text: label }),
  );
}

export function dropdown(options, initialValue, onChange = null, width = "100%") {
  let value = initialValue ?? options[0]?.value ?? "";
  const wrap = el("div", { class: "dropdown", style: `width:${width}` });
  const labelEl = el("span", { class: "truncate", text: options.find((o) => o.value === value)?.label ?? String(value) });
  const trigger = el("button", { class: "dropdown-trigger", type: "button", "aria-haspopup": "listbox", "aria-expanded": "false" }, labelEl, icon("chevronDown", 14));
  const menu = el("div", { class: "dropdown-menu hidden", role: "listbox" });

  function close() {
    wrap.classList.remove("open");
    menu.classList.add("hidden");
    trigger.setAttribute("aria-expanded", "false");
    document.removeEventListener("click", onOutside);
  }
  function onOutside(e) {
    if (!wrap.contains(e.target)) close();
  }
  function renderItems() {
    menu.replaceChildren(...options.map((o) =>
      el("button", {
        class: `dropdown-item${o.value === value ? " selected" : ""}`,
        type: "button",
        role: "option",
        "aria-selected": String(o.value === value),
        onclick: () => {
          value = o.value;
          labelEl.textContent = o.label;
          close();
          if (onChange) onChange(value);
        },
      }, el("span", { text: o.label }), o.value === value ? icon("check", 13) : null),
    ));
  }
  trigger.addEventListener("click", (e) => {
    e.stopPropagation();
    const open = menu.classList.contains("hidden");
    if (open) {
      renderItems();
      wrap.classList.add("open");
      menu.classList.remove("hidden");
      trigger.setAttribute("aria-expanded", "true");
      document.addEventListener("click", onOutside);
    } else {
      close();
    }
  });
  wrap.append(trigger, menu);
  return {
    el: wrap,
    get value() { return value; },
    setValue(v) {
      value = v;
      labelEl.textContent = options.find((o) => o.value === value)?.label ?? String(value);
    },
  };
}

export function refreshButton(onClick) {
  return actionButton("Refresh", "refresh", onClick, "secondary", true);
}

export function openModal({ title, body, submitLabel = "Save", submitIcon = "save", onSubmit }) {
  const close = () => {
    window.removeEventListener("keydown", onKey);
    backdrop.remove();
  };
  const onKey = (e) => { if (e.key === "Escape") close(); };
  window.addEventListener("keydown", onKey);

  const submitBtn = actionButton(submitLabel, submitIcon, async () => {
    const ok = await onSubmit();
    if (ok !== false) close();
  }, "primary", true);

  const backdrop = el("div", {
    class: "modal-backdrop",
    role: "dialog",
    "aria-modal": "true",
    onclick: (e) => { if (e.target === backdrop) close(); },
  },
    el("div", { class: "modal" },
      el("div", { class: "modal-head" },
        el("h3", { text: title }),
        el("button", { class: "btn btn-secondary btn-sm", type: "button", text: "Close", onclick: close }),
      ),
      body,
      el("div", { class: "modal-foot" },
        el("button", { class: "btn btn-secondary btn-sm", type: "button", text: "Cancel", onclick: close }),
        submitBtn,
      ),
    ),
  );
  document.body.append(backdrop);
  return { close, backdrop };
}
