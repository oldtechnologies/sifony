import { el } from "./core.js";

export function setupPalette({ actions, defaultLabels = [] }) {
  const trigger = document.getElementById("palette-trigger");
  const backdrop = document.getElementById("palette-backdrop");
  const input = document.getElementById("palette-input");
  const list = document.getElementById("palette-list");

  const defaults = defaultLabels.length
    ? defaultLabels.map((lbl) => actions.find((a) => a.label === lbl)).filter(Boolean)
    : actions.slice(0, 3);

  let matches = defaults;
  let selectedIdx = 0;

  function renderList(q = "") {
    const term = q.trim().toLowerCase();
    matches = term
      ? actions.filter((a) => a.label.toLowerCase().includes(term) || a.hint.toLowerCase().includes(term))
      : defaults;
    selectedIdx = Math.min(selectedIdx, Math.max(0, matches.length - 1));
    list.replaceChildren(
      ...(matches.length
        ? matches.map((a, idx) =>
            el(
              "button",
              {
                class: `palette-item${idx === selectedIdx ? " selected" : ""}`,
                type: "button",
                onmouseenter: () => {
                  selectedIdx = idx;
                  updateActive();
                },
                onclick: () => { close(); a.run(); },
              },
              el("span", { text: a.label }),
              el("span", { class: "badge badge-plain", text: a.hint }),
            ),
          )
        : [el("div", { class: "empty", style: "padding:12px", text: "No matching actions." })]),
    );
  }

  function updateActive() {
    list.querySelectorAll(".palette-item").forEach((btn, idx) => {
      btn.classList.toggle("selected", idx === selectedIdx);
      if (idx === selectedIdx) btn.scrollIntoView({ block: "nearest" });
    });
  }

  function open() {
    input.value = "";
    selectedIdx = 0;
    renderList("");
    backdrop.classList.remove("hidden");
    input.focus();
  }

  function close() {
    backdrop.classList.add("hidden");
  }

  input.addEventListener("input", () => { selectedIdx = 0; renderList(input.value); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape") close();
    else if (e.key === "ArrowDown" && matches.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx + 1) % matches.length;
      updateActive();
    } else if (e.key === "ArrowUp" && matches.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx - 1 + matches.length) % matches.length;
      updateActive();
    } else if (e.key === "Enter" && matches[selectedIdx]) {
      const target = matches[selectedIdx];
      close();
      target.run();
    }
  });
  backdrop.addEventListener("click", (e) => { if (e.target === backdrop) close(); });
  trigger.addEventListener("click", open);

  window.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (backdrop.classList.contains("hidden")) open();
      else close();
    } else if (e.key === "Escape" && !backdrop.classList.contains("hidden")) {
      close();
    }
  });
}
