import { actionButton, call, codePanel, createEventsPager, el, openModal, showToast } from "../core.js";

let memoryLimit = 50;

export async function renderMemory({ mount }) {
  const heading = el("h2", { text: "Recent events" });
  const subEl = el("div", { class: "card-desc", text: "Recent events captured locally. Click any target to copy." });
  const queryInput = el("input", { type: "text", placeholder: "Filter events..." });
  const tableHost = el("div", { class: "table-host" });
  const exportWrap = el("div", { class: "hidden" });

  // Mount card header once so queryInput keeps focus while typing.
  const listCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {}, heading, subEl),
      el("div", { style: "width:280px" }, queryInput),
    ),
    tableHost,
  );

  let debounceTimer = null;
  let loadSeq = 0;

  async function loadEvents() {
    const seq = ++loadSeq;
    try {
      const events = await call("get_events", {
        limit: memoryLimit,
        query: queryInput.value || null,
        host: null,
        days: 30,
      });
      if (seq !== loadSeq) return;
      const canLoadMore = events.length >= memoryLimit && memoryLimit < 200;
      tableHost.replaceChildren(createEventsPager(events, 15, canLoadMore ? async () => {
        memoryLimit = Math.min(200, memoryLimit + 50);
        await loadEvents();
      } : null));
    } catch (err) {
      if (seq === loadSeq) showToast(String(err), "err");
    }
  }

  queryInput.addEventListener("input", () => {
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(loadEvents, 180);
  });

  const openNewModal = () => {
    const noteInput = el("input", { type: "text", placeholder: "Write a note to remember..." });
    const noteProject = el("input", { type: "text", placeholder: "Project (optional)" });
    openModal({
      title: "New memory note",
      submitLabel: "Save",
      submitIcon: "save",
      body: el("div", { class: "stack" },
        el("label", { class: "field" }, "Note", noteInput),
        el("label", { class: "field" }, "Project", noteProject),
      ),
      onSubmit: async () => {
        if (!noteInput.value.trim()) {
          showToast("Note cannot be empty.", "err");
          return false;
        }
        await call("add_note", { input: { note: noteInput.value, project: noteProject.value || null, status: "ok", host: "desktop" } });
        showToast("Note recorded.");
        await loadEvents();
      },
    });
    noteInput.focus();
  };

  const openImportModal = () => {
    const importPath = el("input", { type: "text", placeholder: "Path to JSON or JSONL file" });
    openModal({
      title: "Import events",
      submitLabel: "Import",
      submitIcon: "import",
      body: el("label", { class: "field" }, "Source file path", importPath),
      onSubmit: async () => {
        if (!importPath.value.trim()) {
          showToast("Enter a file path.", "err");
          return false;
        }
        const res = await call("import_memory", { srcPath: importPath.value, dedup: true });
        showToast(`Imported ${res.imported || 0}, skipped ${res.skipped || 0}.`);
        await loadEvents();
      },
    });
    importPath.focus();
  };

  const toolsCard = el("div", { class: "card card-compact", style: "flex-shrink:0" },
    el("div", { class: "action-list" },
      el("div", { class: "action-wrap" },
        el("div", { class: "action-item" },
          el("div", { class: "action-meta" },
            el("div", { class: "action-title", text: "Import events" }),
            el("div", { class: "action-sub", text: "Load JSON or JSONL memory logs with automatic deduplication." }),
          ),
          actionButton("Import", "import", openImportModal, "secondary"),
        ),
      ),
      el("div", { class: "action-wrap" },
        el("div", { class: "action-item" },
          el("div", { class: "action-meta" },
            el("div", { class: "action-title", text: "Export events" }),
            el("div", { class: "action-sub", text: "Generate a Markdown preview of your recent memory history." }),
          ),
          actionButton("Export", "export", async () => {
            const md = await call("export_memory", { fmt: "md", days: 30, limit: 100 });
            exportWrap.replaceChildren(codePanel("export.md", md, "Markdown export"));
            exportWrap.classList.remove("hidden");
          }, "secondary"),
        ),
        exportWrap,
      ),
      el("div", { class: "action-wrap" },
        el("div", { class: "action-item" },
          el("div", { class: "action-meta" },
            el("div", { class: "action-title", text: "Compact logs" }),
            el("div", { class: "action-sub", text: "Preview archiving logs older than 30 days into compressed .gz storage." }),
          ),
          actionButton("Compact", "archive", async () => {
            const res = await call("run_compact", { keepDays: 30, dryRun: true });
            showToast(`Dry-run: ${res.archived_files || 0} files (${res.archived_events || 0} events).`);
          }, "secondary"),
        ),
      ),
    ),
  );

  mount([toolsCard, listCard], [actionButton("New", "plus", openNewModal, "primary", true)]);
  await loadEvents();
}
