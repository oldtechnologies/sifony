import { actionButton, call, codePanel, el, enabledBadge } from "../core.js";

function naButton() {
  return el("button", { class: "btn btn-secondary btn-sm", type: "button", disabled: true, text: "N/A" });
}

export async function renderHooks(ctx) {
  const data = await call("get_hooks_info");

  const targetsCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: "Steering rules" }),
        el("div", { class: "card-desc", text: "Toggle Sifony instructions in each agent's rules file." }),
      ),
    ),
    el("div", { class: "table-host" }, el("div", { class: "table-area" }, el("table", {},
      el("colgroup", {},
        el("col", { style: "width:22%" }),
        el("col", { style: "width:36%" }),
        el("col", { style: "width:16%" }),
        el("col", { style: "width:26%" }),
      ),
      el("thead", {}, el("tr", {}, el("th", { text: "Agent" }), el("th", { text: "Rules file" }), el("th", { text: "Status" }), el("th", { text: "Action" }))),
      el("tbody", {}, data.targets.map((t) => el("tr", {},
        el("td", { style: "font-weight:500", text: t.display_name, title: t.display_name }),
        el("td", { class: "mono muted", text: t.rules_file || "-", title: t.rules_file || "" }),
        el("td", {}, enabledBadge(t.detected && t.rules_file ? t.rules_has_sifony : null)),
        el("td", {},
          t.detected && t.rules_file
            ? (t.rules_has_sifony
                ? actionButton("Disable", "trash", async () => {
                    await call("remove_steering_rules", { agentId: t.agent_id });
                    renderHooks(ctx);
                  }, "danger", true)
                : actionButton("Enable", "plus", async () => {
                    await call("write_steering_rules", { agentId: t.agent_id });
                    renderHooks(ctx);
                  }, "primary", true))
            : naButton(),
        ),
      ))),
    ))),
  );

  const snippetPanel = codePanel("steering", data.steering_snippet, "Steering snippet", async (next) => {
    await call("save_steering_snippet", { content: next });
  });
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
        el("h2", { text: "Steering snippet" }),
        el("div", { class: "card-desc", text: "Instructions added to each agent's rules file to use Sifony." }),
      ),
    ),
    snippetPanel,
  );

  ctx.mount([snippetCard, targetsCard]);
}
