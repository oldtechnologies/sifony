import { actionButton, call, codePanel, el, showToast } from "../core.js";

function actionEntry({ title, sub, label, icon, variant, file, run }) {
  const out = el("div", { class: "hidden" });
  const btn = actionButton(label, icon, async () => {
    const res = await run();
    out.replaceChildren(codePanel(file, JSON.stringify(res, null, 2), file));
    out.classList.remove("hidden");
  }, variant);
  return el("div", { class: "action-wrap" },
    el("div", { class: "action-item" },
      el("div", { class: "action-meta" },
        el("div", { class: "action-title", text: title }),
        el("div", { class: "action-sub", text: sub }),
      ),
      btn,
    ),
    out,
  );
}

export async function renderSync({ mount }) {
  const card = el("div", { class: "card" },
    el("div", { class: "action-list" },
      actionEntry({
        title: "Migrate (dry-run)",
        sub: "Preview skills and MCP configs that would be imported from detected agents.",
        label: "Preview",
        icon: "eye",
        variant: "secondary",
        file: "migrate-dry-run.json",
        run: () => call("run_migrate", { dryRun: true, onConflict: "skip" }),
      }),
      actionEntry({
        title: "Migrate from agents",
        sub: "Pull existing skills and MCP configs into Sifony without modifying source files.",
        label: "Migrate",
        icon: "import",
        variant: "primary",
        file: "migrate.json",
        run: async () => {
          const r = await call("run_migrate", { dryRun: false, onConflict: "skip" });
          showToast("Migration complete.");
          return r;
        },
      }),
      actionEntry({
        title: "Sync to agents (copy)",
        sub: "Copy enabled canonical skills and MCP configs to all managed agents.",
        label: "Sync copy",
        icon: "sync",
        variant: "secondary",
        file: "sync-copy.json",
        run: async () => {
          const r = await call("run_sync", { mode: "copy", onConflict: "backup", dryRun: false });
          showToast("Sync complete.");
          return r;
        },
      }),
      actionEntry({
        title: "Sync to agents (symlink)",
        sub: "Link canonical items directly into managed agents so updates apply instantly.",
        label: "Sync link",
        icon: "link",
        variant: "secondary",
        file: "sync-link.json",
        run: async () => {
          const r = await call("run_sync", { mode: "link", onConflict: "backup", dryRun: false });
          showToast("Symlink sync complete.");
          return r;
        },
      }),
      actionEntry({
        title: "Rollback last sync",
        sub: "Restore overwritten files and remove items created by the most recent sync snapshot.",
        label: "Rollback",
        icon: "undo",
        variant: "danger",
        file: "rollback.json",
        run: async () => {
          const r = await call("run_rollback", {});
          showToast("Rollback complete.");
          return r;
        },
      }),
    ),
  );

  mount([card]);
}
