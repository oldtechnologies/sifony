import { actionButton, call, copyText, createTablePager, el, formatFullTs, openModal, showToast } from "../core.js";

export async function renderPins(ctx) {
  const pins = await call("get_pins", { limit: 100 });

  const openNewPin = () => {
    const pinText = el("input", { type: "text", placeholder: "Decision or fact to keep across sessions..." });
    const pinProj = el("input", { type: "text", placeholder: "Project (optional)" });
    const pinTags = el("input", { type: "text", placeholder: "tags, comma-separated" });
    openModal({
      title: "New pin",
      submitLabel: "Save",
      submitIcon: "save",
      body: el("div", { class: "stack" },
        el("label", { class: "field" }, "Decision or fact", pinText),
        el("div", { class: "form-row-2" },
          el("label", { class: "field" }, "Project", pinProj),
          el("label", { class: "field" }, "Tags", pinTags),
        ),
      ),
      onSubmit: async () => {
        if (!pinText.value.trim()) {
          showToast("Pin text cannot be empty.", "err");
          return false;
        }
        const tags = pinTags.value.split(",").map((s) => s.trim()).filter(Boolean);
        await call("add_pin", { text: pinText.value, project: pinProj.value || null, tags });
        showToast("Pin saved.");
        renderPins(ctx);
      },
    });
    pinText.focus();
  };

  const listCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" },
      el("div", {},
        el("h2", { text: `Saved pins (${pins.length})` }),
        el("div", { class: "card-desc", text: "Durable facts and decisions recalled across agents." }),
      ),
    ),
    createTablePager({
      rows: pins,
      pageSize: 15,
      emptyIcon: "pins",
      emptyTitle: "No pins yet",
      emptyDetail: "Click + New to save decisions or facts for every agent.",
      columns: [
        { label: "Saved", width: "20%", cell: (p) => el("td", { class: "mono muted", text: formatFullTs(p.t), title: formatFullTs(p.t) }) },
        { label: "Fact", width: "40%", cell: (p) => el("td", { class: "copyable", text: p.x, title: `${p.x} (click to copy)`, onclick: () => copyText(p.x, "Pin copied") }) },
        { label: "Project", width: "14%", cell: (p) => el("td", { class: "mono muted", text: p.p || "-", title: p.p || "" }) },
        { label: "Tags", width: "13%", cell: (p) => el("td", { class: "mono muted", text: (p.g || []).map((t) => `#${t}`).join(" ") || "-" }) },
        {
          label: "Action",
          width: "13%",
          align: "right",
          cell: (p) => el("td", {}, actionButton("Unpin", "trash", async () => {
            await call("remove_pin", { pinId: p.id });
            showToast(`Removed ${p.id}.`);
            renderPins(ctx);
          }, "danger", true)),
        },
      ],
    }),
  );

  ctx.mount([listCard], [actionButton("New", "plus", openNewPin, "primary", true)]);
}
