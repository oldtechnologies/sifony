import { actionButton, call, el, icon, showToast } from "../core.js";

const SITE_URL = "https://www.sifony.com";

const LINKS = [
  { title: "GitHub repository", desc: "Source code, issues, and pull requests.", url: "https://github.com/oldtechnologies/sifony" },
  { title: "Discussions", desc: "Ask questions and share ideas with others.", url: "https://github.com/oldtechnologies/sifony/discussions" },
  { title: "Releases", desc: "Download builds and read release changelogs.", url: "https://github.com/oldtechnologies/sifony/releases" },
  { title: "Security policy", desc: "Report vulnerabilities safely and privately.", url: "https://github.com/oldtechnologies/sifony/blob/master/SECURITY.md" },
];

function cap(s) {
  if (!s) return "Stable";
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function normalizeVer(raw) {
  if (!raw) return "";
  const cleaned = String(raw).trim().replace(/^sifony\s+/i, "").replace(/^v/i, "");
  return cleaned ? `v${cleaned}` : "";
}

function parseTuple(raw) {
  const cleaned = String(raw || "").trim().replace(/^sifony\s+/i, "").replace(/^v/i, "");
  const m = cleaned.match(/^(\d+)\.(\d+)\.(\d+)/);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

function isNewer(latest, current) {
  const a = parseTuple(latest);
  const b = parseTuple(current);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] > b[i];
  }
  return false;
}

function setBtnState(btn, label, iconName) {
  btn.replaceChildren(icon(iconName, 14), el("span", { text: label }));
}

function setBtnSpinning(btn, label = "Updating") {
  btn.disabled = true;
  btn.replaceChildren(el("span", { class: "spinner", "aria-hidden": "true" }), el("span", { text: label }));
}

async function openUrl(url) {
  try {
    await call("open_external_url", { url });
  } catch (err) {
    showToast(String(err), "err");
  }
}

function formatExtInfo(extensions = []) {
  const installed = extensions.filter((e) => e.installed);
  if (!installed.length) return { text: "Not installed", title: "", version: null };
  const hosts = installed.map((e) => e.host);
  const bestVer = installed
    .map((e) => e.version)
    .filter(Boolean)
    .sort((a, b) => (isNewer(b, a) ? 1 : isNewer(a, b) ? -1 : 0))[0] || null;
  const label = installed.length === 1 ? `Installed in ${hosts[0]}` : "Multiple IDEs";
  return {
    text: bestVer ? `${label} · v${bestVer}` : label,
    title: hosts.join(", "),
    version: bestVer,
  };
}

function formatCliBase(env) {
  if (!env?.cli_installed) return "Not installed locally";
  const ver = normalizeVer(env.cli_version);
  return ver ? `Managed via ${env.cli_manager} · ${ver}` : `Managed via ${env.cli_manager}`;
}

export async function renderAbout({ mount, versionBadge, autoInstallUpdate = false, clearAutoInstall = null }) {
  const [data, env] = await Promise.all([
    call("get_overview"),
    call("get_about_env"),
  ]);
  versionBadge.textContent = `v${data.version}`;

  const titleLink = el("button", {
    class: "hero-link",
    type: "button",
    title: `Open ${SITE_URL}`,
    text: `Sifony v${data.version}`,
    onclick: () => openUrl(SITE_URL),
  });

  const orgLink = el("button", {
    class: "hero-link hero-link-accent",
    type: "button",
    title: "Open https://www.oldtechnologies.com",
    text: "Old Technologies",
    onclick: () => openUrl("https://www.oldtechnologies.com"),
  });

  const hero = el("div", { class: "card", style: "flex-shrink:0" },
    el("div", { class: "row", style: "gap:14px;align-items:center" },
      el("img", { class: "logo logo-light", src: "logo-light.png", alt: "Sifony", width: "48", height: "48" }),
      el("img", { class: "logo logo-dark", src: "logo-dark.png", alt: "Sifony", width: "48", height: "48" }),
      el("div", { style: "min-width:0" },
        el("h2", { class: "card-section-title" }, titleLink),
        el("div", { class: "card-desc" },
          "Local-first, zero-token context hub for your AI agents. Built by ",
          orgLink,
          ".",
        ),
      ),
    ),
  );

  // Version (UI) row — uses native Tauri updater for signed in-place swap & relaunch.
  const uiBase = `${cap(data.config?.channel || "stable")} channel · v${data.version}`;
  const versionSub = el("div", { class: "pref-sub", text: uiBase });
  let uiUpdateVersion = null;
  const runUiInstall = async () => {
    setBtnSpinning(versionBtn, "Updating");
    versionSub.textContent = `${uiBase} · downloading and installing...`;
    try {
      await call("install_app_update");
      // On success Tauri relaunches automatically before returning.
    } catch (err) {
      versionBtn.disabled = false;
      setBtnState(versionBtn, uiUpdateVersion ? "Update" : "Check", uiUpdateVersion ? "import" : "refresh");
      versionSub.textContent = `${uiBase} · update failed`;
      showToast(String(err), "err");
    }
  };
  const withMinDelay = async (promise, ms = 350) => {
    const start = Date.now();
    const res = await promise;
    const wait = ms - (Date.now() - start);
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    return res;
  };

  const versionBtn = actionButton("Check", "refresh", async () => {
    if (uiUpdateVersion) {
      await runUiInstall();
      return;
    }
    setBtnSpinning(versionBtn, "Checking");
    versionSub.textContent = `${uiBase} · checking...`;
    try {
      const upd = await withMinDelay(call("check_app_update"), 350);
      if (upd?.version) {
        uiUpdateVersion = upd.version;
        versionSub.textContent = `${uiBase} · update v${upd.version} available`;
        setBtnState(versionBtn, "Update", "import");
      } else {
        versionSub.textContent = `${uiBase} · up to date`;
        setBtnState(versionBtn, "Check", "refresh");
      }
    } catch (err) {
      versionSub.textContent = `${uiBase} · check failed`;
      setBtnState(versionBtn, "Check", "refresh");
      showToast(String(err), "err");
    } finally {
      versionBtn.disabled = false;
    }
  }, "secondary", true);
  versionBtn.classList.add("about-btn");
  if (autoInstallUpdate) {
    if (clearAutoInstall) clearAutoInstall();
    setTimeout(() => { void runUiInstall(); }, 150);
  }

  // CLI row
  let curEnv = env;
  let cliHasUpdate = false;
  const cliSub = el("div", { class: "pref-sub", text: formatCliBase(curEnv), title: curEnv.cli_path || "" });
  const cliOutput = el("div", { class: "mono muted cli-output", hidden: true });
  const cliBtn = actionButton("Check", "refresh", async () => {
    if (!curEnv.cli_installed) return;
    if (cliHasUpdate) {
      setBtnSpinning(cliBtn, "Updating");
      cliSub.textContent = `${formatCliBase(curEnv)} · updating...`;
      cliOutput.hidden = false;
      cliOutput.textContent = `Running ${curEnv.cli_upgrade_cmd || "CLI update"}...`;
      try {
        const res = await withMinDelay(call("run_cli_update"), 400);
        cliOutput.textContent = res.output;
        if (!res.ok) showToast("CLI update failed.", "err");
        curEnv = await call("get_about_env");
        cliSub.textContent = res.ok ? `${formatCliBase(curEnv)} · done` : `${formatCliBase(curEnv)} · failed`;
        cliSub.title = curEnv.cli_path || "";
        if (res.ok) {
          cliHasUpdate = false;
          setBtnState(cliBtn, "Check", "refresh");
        } else {
          setBtnState(cliBtn, "Update", "import");
        }
      } catch (err) {
        cliOutput.textContent = String(err);
        cliSub.textContent = `${formatCliBase(curEnv)} · failed`;
        setBtnState(cliBtn, "Update", "import");
        showToast(String(err), "err");
      } finally {
        cliBtn.disabled = !curEnv.cli_installed || !curEnv.cli_upgrade_cmd;
      }
      return;
    }
    setBtnSpinning(cliBtn, "Checking");
    cliSub.textContent = `${formatCliBase(curEnv)} · checking...`;
    try {
      const res = await withMinDelay(call("check_for_updates"), 350);
      const base = formatCliBase(curEnv);
      if (res.error) {
        cliSub.textContent = `${base} · check failed`;
        setBtnState(cliBtn, "Check", "refresh");
        showToast(res.error, "err");
      } else if (res.latest_version && isNewer(res.latest_version, curEnv.cli_version)) {
        cliHasUpdate = Boolean(curEnv.cli_upgrade_cmd);
        cliSub.textContent = `${base} · update v${res.latest_version} available`;
        setBtnState(cliBtn, cliHasUpdate ? "Update" : "Check", cliHasUpdate ? "import" : "refresh");
      } else {
        cliSub.textContent = `${base} · up to date`;
        setBtnState(cliBtn, "Check", "refresh");
      }
    } catch (err) {
      cliSub.textContent = `${formatCliBase(curEnv)} · check failed`;
      setBtnState(cliBtn, "Check", "refresh");
      showToast(String(err), "err");
    } finally {
      cliBtn.disabled = !curEnv.cli_installed;
    }
  }, "secondary", true);
  cliBtn.classList.add("about-btn");
  if (!curEnv.cli_installed) cliBtn.disabled = true;

  // Extension row
  let extInfo = formatExtInfo(curEnv.extensions);
  let extHasUpdate = false;
  const extSub = el("div", { class: "pref-sub", text: extInfo.text, title: extInfo.title });
  const extOutput = el("div", { class: "mono muted cli-output", hidden: true });
  const extInstalled = curEnv.extensions.some((e) => e.installed);
  const extBtn = actionButton("Check", "refresh", async () => {
    if (!curEnv.extensions.some((e) => e.installed)) return;
    if (extHasUpdate) {
      setBtnSpinning(extBtn, "Updating");
      extSub.textContent = `${extInfo.text} · updating...`;
      extOutput.hidden = false;
      extOutput.textContent = "Updating extension...";
      try {
        const res = await withMinDelay(call("run_extension_update"), 400);
        extOutput.textContent = res.output;
        if (!res.ok) showToast("Extension update did not install a newer version.", "err");
        curEnv = await call("get_about_env");
        extInfo = formatExtInfo(curEnv.extensions);
        extSub.textContent = res.ok ? `${extInfo.text} · updated` : `${extInfo.text} · no update installed`;
        extSub.title = extInfo.title;
        if (res.ok) {
          extHasUpdate = false;
          setBtnState(extBtn, "Check", "refresh");
        } else {
          setBtnState(extBtn, "Update", "import");
        }
      } catch (err) {
        extOutput.textContent = String(err);
        extSub.textContent = `${extInfo.text} · failed`;
        setBtnState(extBtn, "Update", "import");
        showToast(String(err), "err");
      } finally {
        extBtn.disabled = !curEnv.extensions.some((e) => e.installed);
      }
      return;
    }
    setBtnSpinning(extBtn, "Checking");
    extSub.textContent = `${extInfo.text} · checking...`;
    try {
      const res = await withMinDelay(call("check_for_updates"), 350);
      if (res.error) {
        extSub.textContent = `${extInfo.text} · check failed`;
        setBtnState(extBtn, "Check", "refresh");
        showToast(res.error, "err");
      } else if (res.latest_version && extInfo.version && isNewer(res.latest_version, extInfo.version)) {
        extHasUpdate = true;
        extSub.textContent = `${extInfo.text} · update v${res.latest_version} available`;
        setBtnState(extBtn, "Update", "import");
      } else {
        extSub.textContent = `${extInfo.text} · up to date`;
        setBtnState(extBtn, "Check", "refresh");
      }
    } catch (err) {
      extSub.textContent = `${extInfo.text} · check failed`;
      setBtnState(extBtn, "Check", "refresh");
      showToast(String(err), "err");
    } finally {
      extBtn.disabled = !curEnv.extensions.some((e) => e.installed);
    }
  }, "secondary", true);
  extBtn.classList.add("about-btn");
  if (!extInstalled) extBtn.disabled = true;

  const infoCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("h2", { class: "card-section-title", text: "Project details" }),
    el("div", { class: "pref-row" },
      el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "Version" }), versionSub),
      el("div", { style: "flex-shrink:0" }, versionBtn),
    ),
    el("div", { class: "pref-row-group" },
      el("div", { class: "pref-row" },
        el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "CLI" }), cliSub),
        el("div", { style: "flex-shrink:0" }, cliBtn),
      ),
      cliOutput,
    ),
    el("div", { class: "pref-row-group" },
      el("div", { class: "pref-row" },
        el("div", { style: "min-width:0" }, el("div", { class: "pref-title", text: "Extension" }), extSub),
        el("div", { style: "flex-shrink:0" }, extBtn),
      ),
      extOutput,
    ),
    el("div", { class: "pref-row" },
      el("div", {}, el("div", { class: "pref-title", text: "License" }), el("div", { class: "pref-sub", text: "Open source, free forever" })),
      el("span", { class: "mono muted", text: "MIT" }),
    ),
    el("div", { class: "pref-row" },
      el("div", {}, el("div", { class: "pref-title", text: "Author" }), el("div", { class: "pref-sub", text: "Maintained by Old Technologies" })),
      el("span", { class: "mono muted", text: "oldtechnologies" }),
    ),
  );

  const linksCard = el("div", { class: "card", style: "flex-shrink:0" },
    el("h2", { class: "card-section-title", text: "Resources" }),
    el("div", { class: "action-list" }, LINKS.map((l) => {
      const btn = actionButton("Open", "arrowRight", () => openUrl(l.url), "secondary", true);
      btn.classList.add("about-btn");
      return el("div", { class: "action-item" },
        el("div", { class: "action-meta" },
          el("div", { class: "action-title", text: l.title }),
          el("div", { class: "action-sub", text: l.desc }),
        ),
        btn,
      );
    })),
  );

  mount([el("div", { class: "card-scroll" }, hero, infoCard, linksCard)]);
}
