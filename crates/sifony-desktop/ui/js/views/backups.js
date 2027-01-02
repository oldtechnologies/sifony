import { actionButton, call, codePanel, createTablePager, dropdown, el, formatFullTs, icon, showToast, toggleSwitch } from "../core.js";

const BACKUP_HIST_KEY = "sifony-recent-backups";

function loadBackupHistory() {
  try {
    const raw = localStorage.getItem(BACKUP_HIST_KEY);
    const arr = raw ? JSON.parse(raw) : [];
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

function saveBackupHistory(entry) {
  const next = [entry, ...loadBackupHistory()].slice(0, 20);
  try { localStorage.setItem(BACKUP_HIST_KEY, JSON.stringify(next)); } catch {}
}

export async function renderBackups({ mount }) {
  const outPath = el("input", { type: "text", placeholder: "e.g. sifony-backup.tar.gz" });
  const restorePath = el("input", { type: "text", placeholder: "e.g. sifony-backup.tar.gz" });
  const policySel = dropdown([
    { value: "skip", label: "Skip conflicts" },
    { value: "backup", label: "Backup conflicts" },
    { value: "overwrite", label: "Overwrite conflicts" },
  ], "skip");
  const outWrap = el("div", { class: "hidden" });
  const histHost = el("div", { class: "table-host" });
  let includeLogs = false;

  const showOut = (title, obj) => {
    outWrap.replaceChildren(codePanel(title, JSON.stringify(obj, null, 2), title));
    outWrap.classList.remove("hidden");
  };

  function renderHistory() {
    const rows = loadBackupHistory();
    histHost.replaceChildren(createTablePager({
      rows,
      pageSize: 5,
      emptyIcon: "backups",
      emptyTitle: "No backups yet",
      emptyDetail: "Create a backup above to keep a local history here.",
      columns: [
        { label: "Created", width: "22%", cell: (b) => el("td", { class: "mono muted", text: formatFullTs(b.ts) }) },
        { label: "Archive", width: "42%", cell: (b) => el("td", { class: "mono", text: b.path, title: b.path }) },
        { label: "Logs", width: "14%", cell: (b) => el("td", { text: b.includeLogs ? "Included" : "Skipped" }) },
        {
          label: "Action",
          width: "22%",
          align: "right",
          cell: (b) => el("td", {}, actionButton("Use", "import", () => {
            restorePath.value = b.path;
            showToast("Loaded archive path into Restore.");
          }, "secondary", true)),
        },
      ],
    }));
  }

  const logSwitch = toggleSwitch(includeLogs, () => {
    includeLogs = !includeLogs;
    logSwitch.classList.toggle("on", includeLogs);
    logSwitch.setAttribute("aria-checked", String(includeLogs));
  }, "Include daily logs");

  const notice = el("div", { class: "hero-strip" },
    el("div", { class: "hero-left" },
      el("div", { class: "stat-icon ok" }, icon("shield", 16)),
      el("div", {},
        el("div", { class: "hero-title", text: "Safe portable backups" }),
        el("div", { class: "hero-sub", text: "Secrets are removed automatically before saving. Restore blocks unsafe paths." }),
      ),
    ),
  );

  const createCard = el("div", { class: "card" },
    el("h2", { text: "Export backup" }),
    el("label", { class: "field" }, "Archive file path", outPath),
    el("div", { class: "pref-row" },
      el("div", {}, el("div", { class: "pref-title", text: "Include daily logs" }), el("div", { class: "pref-sub", text: "Adds past work logs with your settings, pins, and skills" })),
      logSwitch,
    ),
    el("div", { class: "card-foot" },
      actionButton("Create backup", "export", async () => {
        const path = outPath.value.trim();
        const res = await call("run_backup", { outPath: path, includeLogs });
        saveBackupHistory({ ts: Math.floor(Date.now() / 1000), path, includeLogs });
        showOut("backup-result.json", res);
        renderHistory();
        showToast("Backup created.");
      }, "primary"),
    ),
  );

  const restoreCard = el("div", { class: "card" },
    el("h2", { text: "Restore backup" }),
    el("label", { class: "field" }, "Archive file (.tar.gz)", restorePath),
    el("label", { class: "field" }, "If a file already exists", policySel.el),
    el("div", { class: "card-foot form-row-2" },
      actionButton("Dry-run", "eye", async () => showOut("restore-dry-run.json", await call("run_restore", { archivePath: restorePath.value, onConflict: policySel.value, dryRun: true })), "secondary"),
      actionButton("Restore now", "import", async () => {
        showOut("restore-result.json", await call("run_restore", { archivePath: restorePath.value, onConflict: policySel.value, dryRun: false }));
        showToast("Restore complete.");
      }, "primary"),
    ),
  );

  const historyCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "Recent backups" }),
        el("div", { class: "card-desc", text: "Secret-redacted archives saved under ~/.sifony/backups." }),
      ),
    ),
    histHost,
  );
  renderHistory();

  mount([notice, el("div", { class: "grid-2", style: "flex-shrink:0" }, createCard, restoreCard), historyCard, outWrap]);
}
