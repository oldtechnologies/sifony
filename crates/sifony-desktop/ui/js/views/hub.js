import { call, createTablePager, el, showToast, statusBadge, toggleSwitch } from "../core.js";

export async function renderHub(ctx) {
  const [agents, items] = await Promise.all([call("get_agents"), call("get_hub_items")]);

  const agentsCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("h2", { text: `Agents (${agents.filter((a) => a.detected).length}/${agents.length} detected)` }),
    ),
    el("div", { class: "agent-grid" }, agents.map((a) =>
      el("div", { class: `agent-card${a.detected ? " active" : ""}` },
        el("div", { class: "agent-meta" },
          el("div", { class: "agent-name", text: a.display_name || a.id }),
          el("div", { class: "agent-sub mono" },
            a.id,
            a.plugin_enabled === false
              ? el("span", { class: "usage-pill est", style: "margin-left:6px", text: "plugin off" })
              : null,
          ),
        ),
        toggleSwitch(a.managed, async () => {
          try {
            await call("toggle_agent_managed", { agentId: a.id, managed: !a.managed });
            renderHub(ctx);
          } catch (err) {
            showToast(String(err), "err");
          }
        }, a.managed ? "Pause sync" : "Enable sync", !a.detected),
      ),
    )),
  );

  const filterInput = el("input", { type: "text", placeholder: "Filter items..." });
  const itemsHeading = el("h2", { text: `Shared context (${items.length})` });
  const itemsHost = el("div", { class: "table-host" });

  function renderItems() {
    const q = filterInput.value.trim().toLowerCase();
    const visible = q
      ? items.filter((i) =>
          String(i.name || "").toLowerCase().includes(q)
          || String(i.kind || "").toLowerCase().includes(q)
          || (i.found_in || []).join(" ").toLowerCase().includes(q),
        )
      : items;
    itemsHeading.textContent = `Shared context (${visible.length})`;
    itemsHost.replaceChildren(createTablePager({
      rows: visible,
      pageSize: 15,
      emptyIcon: "hooks",
      emptyTitle: "No items found",
      emptyDetail: q ? "Clear the filter to see all items." : "Use Sync to import skills and MCP configs.",
      columns: [
        { label: "Kind", width: "10%", cell: (i) => el("td", {}, el("span", { class: "badge badge-plain mono", text: i.kind })) },
        { label: "Name", width: "36%", cell: (i) => el("td", { style: "font-weight:500", text: i.name, title: i.name }) },
        { label: "Status", width: "16%", cell: (i) => el("td", {}, statusBadge(i.status)) },
        { label: "Agents", width: "38%", cell: (i) => el("td", { class: "mono muted", text: (i.found_in || []).join(", ") || "-", title: (i.found_in || []).join(", ") }) },
      ],
    }));
  }

  let filterTimer = null;
  filterInput.addEventListener("input", () => {
    clearTimeout(filterTimer);
    filterTimer = setTimeout(renderItems, 120);
  });
  const itemsCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        itemsHeading,
        el("div", { class: "card-desc", text: "Skills, plugins, and MCP servers across detected agents." }),
      ),
      el("div", { style: "width:220px" }, filterInput),
    ),
    itemsHost,
  );
  renderItems();

  ctx.mount([agentsCard, itemsCard]);
}
