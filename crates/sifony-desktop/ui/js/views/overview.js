import { call, createEventsPager, el, statCard } from "../core.js";

let homeLimit = 50;

export async function renderOverview({ mount, navigate, versionBadge, refresh }) {
  const [data, recent, hooksInfo] = await Promise.all([
    call("get_overview"),
    call("get_events", { limit: homeLimit, days: 30 }),
    call("get_hooks_info"),
  ]);
  versionBadge.textContent = `v${data.version}`;
  const connectedHooks = (hooksInfo.targets || []).filter((t) => t.rules_has_sifony).length;

  const stats = el("div", { class: "stats-home" },
    statCard("Events", data.event_count_today, "memory", () => navigate("memory"), "Recorded today"),
    statCard("Pins", data.pin_count, "pins", () => navigate("pins"), "Durable facts saved"),
    statCard("Keys", data.profile_count, "profile", () => navigate("profile"), "Profile entries"),
    statCard("Agents", data.agent_count, "hub", () => navigate("hub"), "Detected locally"),
    statCard("Managed", data.managed_item_count, "backups", () => navigate("hub"), "Synced skills & MCP"),
    statCard("Hooks", connectedHooks, "hooks", () => navigate("hooks"), "Steering rules active"),
  );

  const recentCard = el("div", { class: "card card-fill" },
    el("div", { class: "card-head" }, el("h2", { text: "Recent activity" })),
    createEventsPager(recent, 15, async () => {
      homeLimit = Math.min(200, homeLimit + 50);
      renderOverview({ mount, navigate, versionBadge, refresh });
    }),
  );

  mount([stats, recentCard]);
}
