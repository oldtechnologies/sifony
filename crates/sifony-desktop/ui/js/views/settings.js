import { actionButton, call, dropdown, el, icon, showToast, toggleSwitch } from "../core.js";

// Mirrors DEFAULT_IGNORE_PATTERNS in crates/sifony-core/src/lib.rs (always enforced, non-removable).
const REQUIRED_PATTERNS = new Set([
  ".env",
  ".env.*",
  "*.pem",
  "*.key",
  "*.p12",
  "*.pfx",
  "id_rsa*",
  "id_ed25519*",
  "*secret*",
]);

function parsePatterns(raw) {
  const seen = new Set();
  const list = [];
  for (const p of REQUIRED_PATTERNS) {
    seen.add(p.toLowerCase());
    list.push(p);
  }
  for (const line of String(raw || "").split("\n")) {
    const t = line.trim();
    if (!t || t.startsWith("#")) continue;
    if (!seen.has(t.toLowerCase())) {
      seen.add(t.toLowerCase());
      list.push(t);
    }
  }
  return list;
}

export async function renderSettings({ mount }) {
  const data = await call("get_settings");
  const cfg = { ...data.config };
  const patterns = parsePatterns(data.ignore_content);

  const obsidianInstalled = Boolean(data.obsidian_installed);
  let sinkVal = cfg.sink || "jsonl";
  let channelVal = cfg.channel || "stable";
  let logDirVal = cfg.log_dir || "";
  let obsVaultVal = cfg.obsidian_vault || "";

  const maxTargetLen = el("input", {
    type: "number",
    class: "setting-ctrl",
    value: String(cfg.max_target_len ?? 200),
    min: "40",
    max: "2000",
  });

  const makeToggle = (init) => {
    let val = Boolean(init);
    const sw = toggleSwitch(val, () => {
      val = !val;
      sw.classList.toggle("on", val);
      sw.setAttribute("aria-checked", String(val));
      void saveAll();
    });
    return { el: sw, get: () => val };
  };

  const ignoreReads = makeToggle(cfg.ignore_reads);
  const autoUpdate = makeToggle(cfg.auto_update);
  const telemetry = makeToggle(cfg.telemetry);

  async function saveAll() {
    const parsedMax = Number.parseInt(maxTargetLen.value, 10);
    const updated = {
      ...cfg,
      sink: sinkVal,
      channel: channelVal,
      max_target_len: Number.isFinite(parsedMax) ? Math.min(2000, Math.max(40, parsedMax)) : 200,
      log_dir: logDirVal.trim(),
      obsidian_vault: obsVaultVal.trim(),
      obsidian_folder: cfg.obsidian_folder || "Sifony",
      ignore_reads: ignoreReads.get(),
      auto_update: autoUpdate.get(),
      telemetry: telemetry.get(),
    };
    const ignoreContent = patterns.length ? `${patterns.join("\n")}\n` : "";
    try {
      await call("save_settings", { config: updated, ignoreContent });
    } catch (err) {
      showToast(String(err), "err");
    }
  }

  const sink = dropdown([
    { value: "jsonl", label: "Local" },
    { value: "obsidian", label: "Obsidian" },
    { value: "both", label: "Both" },
  ], sinkVal, (v) => { sinkVal = v; if (typeof syncObsRow === "function") syncObsRow(); void saveAll(); }, "116px");
  sink.el.classList.add("setting-ctrl");

  const channel = dropdown([
    { value: "stable", label: "Stable" },
    { value: "beta", label: "Beta" },
  ], channelVal, (v) => { channelVal = v; void saveAll(); }, "116px");
  channel.el.classList.add("setting-ctrl");

  maxTargetLen.addEventListener("change", () => { void saveAll(); });

  const prefRow = (title, sub, control) => el("div", { class: "pref-row" },
    el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: title }), el("div", { class: "pref-sub", text: sub })),
    el("div", { style: "flex-shrink:0" }, control),
  );

  // Folder picker rows with current path in subtitle
  const logDirSub = el("div", { class: "pref-sub mono", text: logDirVal || "~/.sifony/logs" });
  const logDirBtn = actionButton("Browse", "archive", async () => {
    try {
      const chosen = await call("pick_folder", { prompt: "Select log directory" });
      if (chosen) {
        logDirVal = chosen;
        logDirSub.textContent = chosen;
        await saveAll();
      }
    } catch (err) {
      showToast(String(err), "err");
    }
  }, "secondary");

  const vaultSub = el("div", { class: "pref-sub mono", text: obsVaultVal || "No vault selected" });
  const vaultBtn = actionButton("Browse", "archive", async () => {
    try {
      const chosen = await call("pick_folder", { prompt: "Select Obsidian vault folder" });
      if (chosen) {
        obsVaultVal = chosen;
        vaultSub.textContent = chosen;
        await saveAll();
      }
    } catch (err) {
      showToast(String(err), "err");
    }
  }, "secondary");

  const configCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", {},
      el("h2", { class: "card-section-title", text: "General" }),
      el("div", { class: "card-desc", text: "Control how Sifony saves events, updates, and privacy." }),
    ),
    prefRow("Where to save events", "Store work logs in local files, Obsidian notes, or both.", sink.el),
    prefRow("Release channel", "Choose tested stable builds or early beta features.", channel.el),
    prefRow("Max target length", "Limit characters saved per event target to keep logs compact.", maxTargetLen),
    el("div", { class: "pref-row" },
      el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "Log directory" }), logDirSub),
      el("div", { style: "flex-shrink:0" }, logDirBtn),
    ),
    prefRow("Skip read-only actions", "Ignore file views so logs stay small and quick to search.", ignoreReads.el),
    prefRow("Automatic updates", "Check for newer Sifony versions automatically.", autoUpdate.el),
    prefRow("Anonymous usage stats", "Off by default. Turn on only if you want to help improve Sifony.", telemetry.el),
  );

  const obsSubEl = el("div", { class: `pref-sub${obsidianInstalled ? "" : " pref-sub-err"}` });
  const obsBtn = actionButton("Connect", "link", async () => {
    if (!obsidianInstalled) return;
    const connected = sinkVal === "obsidian" || sinkVal === "both";
    sinkVal = connected ? "jsonl" : "both";
    if (sink.setValue) sink.setValue(sinkVal);
    syncObsRow();
    await saveAll();
  }, "secondary");
  if (!obsidianInstalled) obsBtn.disabled = true;

  function syncObsRow() {
    const connected = sinkVal === "obsidian" || sinkVal === "both";
    if (!obsidianInstalled) {
      obsSubEl.textContent = "Obsidian is not installed on this device.";
      obsSubEl.classList.add("pref-sub-err");
      obsBtn.disabled = true;
      obsBtn.classList.remove("btn-danger", "btn-primary");
      obsBtn.classList.add("btn-secondary");
      obsBtn.replaceChildren(icon("link", 14), el("span", { text: "Connect" }));
    } else {
      obsSubEl.classList.remove("pref-sub-err");
      obsSubEl.textContent = connected
        ? "Connected. Mirroring daily events to Obsidian."
        : "Save daily summaries as notes in your Obsidian vault.";
      obsBtn.disabled = false;
      obsBtn.classList.remove("btn-secondary", "btn-danger", "btn-primary");
      if (connected) {
        obsBtn.classList.add("btn-danger");
        obsBtn.replaceChildren(icon("trash", 14), el("span", { text: "Disconnect" }));
      } else {
        obsBtn.classList.add("btn-primary");
        obsBtn.replaceChildren(icon("link", 14), el("span", { text: "Connect" }));
      }
    }
  }
  syncObsRow();

  const obsCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", {},
      el("h2", { class: "card-section-title", text: "Export" }),
      el("div", { class: "card-desc", text: "Optionally mirror daily summaries as Markdown notes in Obsidian (subfolder: Sifony)." }),
    ),
    el("div", { class: "pref-row" },
      el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "Connect to Obsidian" }), obsSubEl),
      el("div", { style: "flex-shrink:0" }, obsBtn),
    ),
    el("div", { class: "pref-row" },
      el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "Vault folder" }), vaultSub),
      el("div", { style: "flex-shrink:0" }, vaultBtn),
    ),
  );

  const chipList = el("div", { class: "chip-list" });
  const patternInput = el("input", { type: "text", placeholder: "Add custom pattern (e.g. *.log, dist/)..." });

  function renderChips() {
    chipList.replaceChildren(
      ...patterns.map((pat, idx) => {
        const isRequired = REQUIRED_PATTERNS.has(pat.toLowerCase());
        return el("span", { class: `chip${isRequired ? " chip-locked" : ""}`, title: isRequired ? "Required safety rule" : "" },
          el("span", { text: pat }),
          isRequired
            ? null
            : el("button", {
                class: "chip-x",
                type: "button",
                title: `Remove ${pat}`,
                "aria-label": `Remove ${pat}`,
                text: "×",
                onclick: () => {
                  patterns.splice(idx, 1);
                  renderChips();
                  void saveAll();
                },
              }),
        );
      }),
    );
  }

  const addPattern = () => {
    const val = patternInput.value.trim();
    if (!val) return;
    if (val === "*" || val === "**" || val === "*/*") {
      showToast("Ignoring everything ('*') is not allowed.", "err");
      return;
    }
    if (!patterns.some((p) => p.toLowerCase() === val.toLowerCase())) {
      patterns.push(val);
      renderChips();
      void saveAll();
    }
    patternInput.value = "";
  };
  patternInput.addEventListener("keydown", (e) => { if (e.key === "Enter") addPattern(); });
  renderChips();

  const ignoreCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", {},
      el("h2", { class: "card-section-title", text: "Ignored files" }),
      el("div", { class: "card-desc", text: "Default secret patterns are locked on. Add your own patterns below." }),
    ),
    chipList,
    el("div", { class: "form-row" }, patternInput, actionButton("Add", "plus", addPattern, "secondary")),
  );

  mount([el("div", { class: "card-scroll" }, configCard, obsCard, ignoreCard)]);
}
