import { actionButton, call, codePanel, el, openModal, showToast } from "../core.js";

const QUICK_FIELDS = [
  { key: "name", label: "Name", placeholder: "Your name" },
  { key: "role", label: "Role", placeholder: "What you do (e.g. Developer)" },
  { key: "stack", label: "Tools & languages", placeholder: "e.g. Rust, Python, TypeScript" },
  { key: "style", label: "Reply style", placeholder: "e.g. Short and direct" },
];

function circularMeter(pct) {
  const clamped = Math.min(100, Math.max(0, pct));
  const color = clamped > 85 ? "#ef4444" : clamped >= 60 ? "#eab308" : "#22c55e";
  const r = 8;
  const circ = 2 * Math.PI * r;
  const dash = (clamped / 100) * circ;
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("width", "20");
  svg.setAttribute("height", "20");
  svg.setAttribute("viewBox", "0 0 22 22");
  svg.setAttribute("aria-hidden", "true");
  const mk = (attrs) => {
    const c = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    for (const [k, v] of Object.entries(attrs)) c.setAttribute(k, String(v));
    return c;
  };
  svg.append(mk({ cx: 11, cy: 11, r, fill: "none", stroke: "var(--border-strong)", "stroke-width": 2.5 }));
  svg.append(mk({
    cx: 11,
    cy: 11,
    r,
    fill: "none",
    stroke: color,
    "stroke-width": 2.5,
    "stroke-linecap": "round",
    "stroke-dasharray": `${dash.toFixed(2)} ${circ.toFixed(2)}`,
    transform: "rotate(-90 11 11)",
  }));
  return svg;
}

export async function renderProfile(ctx) {
  const [profile, cardMd] = await Promise.all([call("get_profile", {}), call("get_profile_card", {})]);
  const byKey = Object.fromEntries(profile.filter((e) => !e.p).map((e) => [e.k, e.v]));

  const autoSaveField = async (f, input) => {
    const val = input.value.trim();
    if (!val || val === (byKey[f.key] || "")) return;
    try {
      await call("save_profile_entry", { key: f.key, value: val, project: null });
      byKey[f.key] = val;
      showToast(`Saved ${f.label.toLowerCase()}.`);
      renderProfile(ctx);
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const quickInputs = QUICK_FIELDS.map((f) => {
    const input = el("input", { type: "text", value: byKey[f.key] || "", placeholder: f.placeholder });
    input.addEventListener("blur", () => autoSaveField(f, input));
    input.addEventListener("mouseleave", () => {
      if (document.activeElement !== input) autoSaveField(f, input);
    });
    return { ...f, input };
  });

  const openNewKeyModal = () => {
    const profKey = el("input", { type: "text", placeholder: "e.g. timezone" });
    const profVal = el("input", { type: "text", placeholder: "e.g. UTC+5:30" });
    const profProj = el("input", { type: "text", placeholder: "Project (optional)" });
    openModal({
      title: "New profile key",
      submitLabel: "Save",
      submitIcon: "save",
      body: el("div", { class: "stack" },
        el("label", { class: "field" }, "Key", profKey),
        el("label", { class: "field" }, "Value", profVal),
        el("label", { class: "field" }, "Project", profProj),
      ),
      onSubmit: async () => {
        if (!profKey.value.trim() || !profVal.value.trim()) {
          showToast("Key and value are required.", "err");
          return false;
        }
        await call("save_profile_entry", { key: profKey.value, value: profVal.value, project: profProj.value || null });
        showToast("Profile key added.");
        renderProfile(ctx);
      },
    });
    profKey.focus();
  };

  const introCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("h2", { text: "About you" }),
    ),
    el("div", { class: "form-row-2" }, quickInputs.map((f) => el("label", { class: "field" }, f.label, f.input))),
  );

  const MAX_CARD_BYTES = 1024;
  const encoder = new TextEncoder();
  const clampUtf8Bytes = (text, maxBytes) => {
    const s = String(text || "");
    if (encoder.encode(s).length <= maxBytes) return s;
    let used = 0;
    let out = "";
    for (const ch of s) {
      const len = encoder.encode(ch).length;
      if (used + len > maxBytes) break;
      out += ch;
      used += len;
    }
    return out;
  };

  let lastSavedMd = cardMd || "";
  const meterHost = el("div", { class: "row" });
  const updateMeter = (text) => {
    const usedBytes = encoder.encode(text || "").length;
    const pct = Math.min(100, Math.round((usedBytes / MAX_CARD_BYTES) * 100));
    meterHost.replaceChildren(circularMeter(pct), el("span", { class: "mono muted", text: `${usedBytes}/${MAX_CARD_BYTES}` }));
  };
  updateMeter(lastSavedMd);

  const previewPanel = codePanel("profile.md", lastSavedMd || "(empty)", "Context card", async (next) => {
    if (next === lastSavedMd) return;
    const clamped = clampUtf8Bytes(next, MAX_CARD_BYTES);
    await call("save_profile_card", { content: clamped });
    lastSavedMd = clamped;
    updateMeter(clamped);
    showToast(clamped.length < next.length ? "Saved (trimmed to 1024 limit)." : "Context card saved.");
  });
  const preEl = previewPanel.querySelector("pre");
  const edEl = previewPanel.querySelector("textarea");
  if (edEl) {
    edEl.addEventListener("input", () => {
      const clamped = clampUtf8Bytes(edEl.value, MAX_CARD_BYTES);
      if (clamped !== edEl.value) {
        const pos = Math.min(edEl.selectionStart || 0, clamped.length);
        edEl.value = clamped;
        edEl.setSelectionRange(pos, pos);
      }
      updateMeter(edEl.value);
    });
  }
  previewPanel.style.flex = "1";
  previewPanel.style.minHeight = "180px";
  previewPanel.style.display = "flex";
  previewPanel.style.flexDirection = "column";
  for (const node of [preEl, edEl]) {
    if (node) {
      node.style.maxHeight = "none";
      node.style.flex = "1";
      node.style.overflowY = "auto";
    }
  }

  const previewCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "Context card" }),
        el("div", { class: "card-desc", text: "Shared automatically with every AI agent at session start." }),
      ),
      meterHost,
    ),
    previewPanel,
  );

  ctx.mount([introCard, previewCard], [actionButton("New", "plus", openNewKeyModal, "primary", true)]);
}
