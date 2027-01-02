import { actionButton, call, codePanel, el, enabledBadge } from "../core.js";

function naButton() {
  return el("button", { class: "btn btn-secondary btn-sm", type: "button", disabled: true, text: "N/A" });
}

export async function renderMcp(ctx) {
  const data = await call("get_hooks_info");

  const targetsCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "Agent connections" }),
        el("div", { class: "card-desc", text: "Connect or disconnect Sifony's local MCP server per agent." }),
      ),
    ),
    el("div", { class: "table-host" }, el("div", { class: "table-area" }, el("table", {},
      el("colgroup", {},
        el("col", { style: "width:22%" }),
        el("col", { style: "width:34%" }),
        el("col", { style: "width:18%" }),
        el("col", { style: "width:26%" }),
      ),
      el("thead", {}, el("tr", {}, el("th", { text: "Agent" }), el("th", { text: "Config file" }), el("th", { text: "Status" }), el("th", { text: "Action" }))),
      el("tbody", {}, data.targets.map((t) => el("tr", {},
        el("td", { style: "font-weight:500", text: t.display_name, title: t.display_name }),
        el("td", { class: "mono muted", text: t.mcp_file || "-", title: t.mcp_file || "" }),
        el("td", {}, enabledBadge(t.detected && t.mcp_file ? t.mcp_has_sifony : null)),
        el("td", {},
          t.detected && t.mcp_file
            ? (t.mcp_has_sifony
                ? actionButton("Disconnect", "trash", async () => {
                    await call("disconnect_agent_mcp", { agentId: t.agent_id });
                    renderMcp(ctx);
                  }, "danger", true)
                : actionButton("Connect", "link", async () => {
                    await call("connect_agent_mcp", { agentId: t.agent_id });
                    renderMcp(ctx);
                  }, "primary", true))
            : naButton(),
        ),
      ))),
    ))),
  );

  const snippetPanel = codePanel("mcp.json", data.mcp_snippet, "MCP config", async () => {});
  const preEl = snippetPanel.querySelector("pre");
  const edEl = snippetPanel.querySelector("textarea");
  snippetPanel.style.flex = "1";
  snippetPanel.style.minHeight = "0";
  snippetPanel.style.display = "flex";
  snippetPanel.style.flexDirection = "column";
  for (const node of [preEl, edEl]) {
    if (node) {
      node.style.maxHeight = "180px";
      node.style.overflowY = "auto";
    }
  }

  const snippetCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "MCP config" }),
        el("div", { class: "card-desc", text: "Server configuration merged into each agent's MCP file." }),
      ),
    ),
    snippetPanel,
  );

  ctx.mount([snippetCard, targetsCard]);
}
