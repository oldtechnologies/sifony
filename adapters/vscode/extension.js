// sifony VSCode / Antigravity / Cursor / forked VSCode extension adapter
// Zero-token, fail-open workspace activity capture into ~/.sifony/logs/YYYY-MM-DD.jsonl
// and/or Obsidian Markdown notes when configured in ~/.sifony/config.json.

'use strict';

const { execFile } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const vscode = require('vscode');

const SHOW_USAGE_CMD = 'sifony.showUsage';
const OPEN_DESKTOP_CMD = 'sifony.openDesktop';

function fmtTok(n) {
  const v = Number(n || 0);
  if (v >= 1e9) return `${(v / 1e9).toFixed(2)}B`;
  if (v >= 1e6) return `${(v / 1e6).toFixed(1)}M`;
  if (v >= 1e3) return `${(v / 1e3).toFixed(1)}K`;
  return String(Math.round(v));
}

function fetchUsageJson(days, cb) {
  execFile('sifony', ['usage', '--last', String(days), '--json'], { timeout: 5000, maxBuffer: 1024 * 1024 }, (err, stdout) => {
    if (err || !stdout) return cb(null);
    try {
      cb(JSON.parse(stdout));
    } catch (_) {
      cb(null);
    }
  });
}

/** Minimum interval (ms) between duplicate save events for the same file. */
const SAVE_DEBOUNCE_MS = 2000;

/** Track last save timestamp per file path to avoid noisy bursts. */
const lastSaveByFile = new Map();

/**
 * Load ~/.sifony/config.json with safe defaults for non-Obsidian and Obsidian users.
 *
 * @returns {{sink: string, logDir: string, obsidianVault: string, obsidianFolder: string, maxTargetLen: number}}
 */
function loadSifonyConfig() {
  const home = process.env.HOME || process.env.USERPROFILE || os.homedir();
  const defaults = {
    sink: 'jsonl',
    logDir: path.join(home, '.sifony', 'logs'),
    obsidianVault: '',
    obsidianFolder: 'Sifony',
    maxTargetLen: 160,
  };
  try {
    const cfgPath = path.join(home, '.sifony', 'config.json');
    if (!fs.existsSync(cfgPath)) {
      return defaults;
    }
    const parsed = JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
    if (!parsed || typeof parsed !== 'object') {
      return defaults;
    }
    const sink = ['jsonl', 'obsidian', 'both'].includes(String(parsed.sink || '').toLowerCase())
      ? String(parsed.sink).toLowerCase()
      : 'jsonl';
    const logDir = typeof parsed.log_dir === 'string' && parsed.log_dir.trim()
      ? parsed.log_dir.trim()
      : defaults.logDir;
    const obsidianVault = typeof parsed.obsidian_vault === 'string'
      ? parsed.obsidian_vault.trim()
      : '';
    const rawFolder = typeof parsed.obsidian_folder === 'string' && parsed.obsidian_folder.trim()
      ? parsed.obsidian_folder.trim()
      : 'Sifony';
    const obsidianFolder = (
      path.isAbsolute(rawFolder) ||
      rawFolder.split(/[\\/]+/).some((seg) => seg === '..')
    )
      ? 'Sifony'
      : rawFolder;
    const maxTargetLen = typeof parsed.max_target_len === 'number' && parsed.max_target_len >= 20
      ? parsed.max_target_len
      : 160;
    return { sink, logDir, obsidianVault, obsidianFolder, maxTargetLen };
  } catch (_) {
    return defaults;
  }
}

/** Patterns for redacting credentials before persisting paths or targets. */
const SECRET_PATTERNS = [
  [/-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----|(?:[ \t]+[A-Za-z0-9+/=]{8,})?(?:[ \t]*(?:\r?\n|(?:\\r)?\\n)(?:[A-Za-z0-9+/=]{1,100}|Proc-Type:[^\r\n\\"]*|DEK-Info:[^\r\n\\"]*))*)/g, '[REDACTED_PRIVATE_KEY]'],
  [/(bearer\s+)[A-Za-z0-9._\-+/=]{4,}/gi, '$1[REDACTED]'],
  [/(authorization["']?\s*[:=]\s*["']?basic\s+)[A-Za-z0-9+/=]{8,}/gi, '$1[REDACTED]'],
  [/([a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^:/\s@]+:)([^@\s/]+)(@)/g, '$1[REDACTED]$3'],
  [/([?&](?:api[_-]?key|token|access_token|secret|password|key)=)([^&\s#]+)/gi, '$1[REDACTED]'],
  [/\b(sk-[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z\-_]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16})\b/g, '[REDACTED]'],
  [/("(?:[a-z0-9_]*(?:api[_-]?key|secret|token|password|passwd|auth|pat))"\s*:\s*")([^"$][^"]*)(")/gi, '$1[REDACTED]$3'],
  [/\b([A-Z0-9_]*(?:API_KEY|SECRET|TOKEN|PASSWORD|PASSWD|PAT)\s*=\s*)([^\s"']+|"[^"]*"|'[^']*')/gi, '$1[REDACTED]'],
];

/** Default sensitive filename patterns skipped by .sifonyignore parity. */
const DEFAULT_IGNORE_RES = [
  /^\.env(\..+)?$/i,
  /\.pem$/i,
  /\.key$/i,
  /\.p12$/i,
  /\.pfx$/i,
  /^id_rsa/i,
  /^id_ed25519/i,
  /secret/i,
];

/** Linear-time glob matcher (* and ? only) — immune to ReDoS. */
function globMatch(pattern, text) {
  const p = String(pattern || '').toLowerCase();
  const s = String(text || '').toLowerCase();
  let pi = 0;
  let si = 0;
  let starIdx = -1;
  let matchIdx = 0;
  while (si < s.length) {
    if (pi < p.length && (p[pi] === '?' || p[pi] === s[si])) {
      pi += 1;
      si += 1;
    } else if (pi < p.length && p[pi] === '*') {
      starIdx = pi;
      matchIdx = si;
      pi += 1;
    } else if (starIdx !== -1) {
      pi = starIdx + 1;
      matchIdx += 1;
      si = matchIdx;
    } else {
      return false;
    }
  }
  while (pi < p.length && p[pi] === '*') {
    pi += 1;
  }
  return pi === p.length;
}

let cachedIgnore = { mtimeMs: -1, patterns: [] };

function loadUserIgnorePatterns() {
  try {
    const home = process.env.HOME || process.env.USERPROFILE || os.homedir();
    const ignorePath = path.join(home, '.sifony', '.sifonyignore');
    if (!fs.existsSync(ignorePath)) {
      cachedIgnore = { mtimeMs: -1, patterns: [] };
      return [];
    }
    const stat = fs.statSync(ignorePath);
    if (stat.mtimeMs === cachedIgnore.mtimeMs) {
      return cachedIgnore.patterns;
    }
    const patterns = fs.readFileSync(ignorePath, 'utf8')
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith('#'));
    cachedIgnore = { mtimeMs: stat.mtimeMs, patterns };
    return patterns;
  } catch (_) {
    return [];
  }
}

const EDGE_PUNCT = new Set(['"', "'", ',', ';', ':', '(', ')']);

function stripEdgePunct(str) {
  let start = 0;
  let end = str.length;
  while (start < end && EDGE_PUNCT.has(str[start])) start += 1;
  while (end > start && EDGE_PUNCT.has(str[end - 1])) end -= 1;
  return str.slice(start, end);
}

function isIgnoredFile(filePath) {
  const candidates = [String(filePath || '')];
  try {
    const resolved = fs.realpathSync(filePath);
    if (resolved && resolved !== candidates[0]) candidates.push(resolved);
  } catch (_) {}
  const patterns = loadUserIgnorePatterns();
  for (const cand of candidates) {
    const raw = cand.replace(/\\/g, '/');
    const base = path.basename(raw);
    if (DEFAULT_IGNORE_RES.some((re) => re.test(base))) return true;
    const tokens = raw.split(/\s+/).map(stripEdgePunct).filter(Boolean);
    if (patterns.some((pat) => globMatch(pat, base) || globMatch(pat, raw) || tokens.some((t) => globMatch(pat, path.basename(t)) || globMatch(pat, t)))) {
      return true;
    }
  }
  return false;
}

/**
 * Redact known secret patterns from a target string.
 *
 * @param {string} text - Raw target string.
 * @returns {string} Redacted string.
 */
function redactSecrets(text) {
  let out = String(text || '');
  for (const [pattern, repl] of SECRET_PATTERNS) {
    out = out.replace(pattern, repl);
  }
  return out;
}

/**
 * Append a line to a file, prepending a header if the file is new or empty.
 *
 * @param {string} filePath - Destination file path.
 * @param {string} line - Line to append (without trailing newline).
 * @param {string|null} header - Optional header for newly created files.
 * @returns {void}
 */
function appendLineWithHeader(filePath, line, header) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  let needsHeader = false;
  if (header) {
    try {
      needsHeader = !fs.existsSync(filePath) || fs.statSync(filePath).size === 0;
    } catch (_) {
      needsHeader = true;
    }
  }
  const payload = (needsHeader ? header : '') + line + '\n';
  fs.appendFileSync(filePath, payload, 'utf8');
}

/**
 * Append a compact O(1) event for a saved workspace document to configured sinks.
 *
 * @param {vscode.TextDocument} doc - Saved text document.
 * @returns {void}
 */
function recordSaveEvent(doc) {
  try {
    if (!doc || doc.isUntitled || doc.uri.scheme !== 'file') {
      return;
    }
    const filePath = doc.uri.fsPath;
    if (isIgnoredFile(filePath)) {
      return;
    }
    const nowMs = Date.now();
    const prevMs = lastSaveByFile.get(filePath) || 0;
    if (nowMs - prevMs < SAVE_DEBOUNCE_MS) {
      return;
    }
    if (lastSaveByFile.size >= 500) {
      for (const [k, ts] of lastSaveByFile) {
        if (nowMs - ts >= SAVE_DEBOUNCE_MS) lastSaveByFile.delete(k);
      }
      if (lastSaveByFile.size >= 500) lastSaveByFile.clear();
    }
    lastSaveByFile.set(filePath, nowMs);

    const cfg = loadSifonyConfig();
    const workspaceFolder = vscode.workspace.getWorkspaceFolder(doc.uri);
    const project = String(workspaceFolder ? workspaceFolder.name : path.basename(path.dirname(filePath)) || 'default').slice(0, 64);
    const rawTarget = workspaceFolder ? path.relative(workspaceFolder.uri.fsPath, filePath) : filePath;
    const redactedTarget = redactSecrets(rawTarget);
    const target = redactedTarget.length > cfg.maxTargetLen
      ? redactedTarget.slice(0, cfg.maxTargetLen - 1) + '…'
      : redactedTarget;

    const now = new Date(nowMs);
    const dateStr = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
    const timeStr = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}:${String(now.getSeconds()).padStart(2, '0')}`;

    if (cfg.sink === 'jsonl' || cfg.sink === 'both') {
      const event = {
        t: Math.floor(nowMs / 1000),
        h: 'vscode',
        p: project,
        a: 'save_file',
        x: target,
        s: 'ok',
      };
      appendLineWithHeader(path.join(cfg.logDir, `${dateStr}.jsonl`), JSON.stringify(event), null);
    }

    if ((cfg.sink === 'obsidian' || cfg.sink === 'both') && cfg.obsidianVault) {
      if (!fs.existsSync(cfg.obsidianVault)) {
        fs.mkdirSync(cfg.obsidianVault, { recursive: true });
      }
      const vaultRoot = fs.realpathSync(cfg.obsidianVault);
      const vaultPrefix = vaultRoot.endsWith(path.sep) ? vaultRoot : vaultRoot + path.sep;
      const targetDir = path.join(vaultRoot, cfg.obsidianFolder);
      // Reject pre-existing symlink targetDir before mkdirSync creates dirs outside vault.
      try {
        const st = fs.lstatSync(targetDir);
        if (st.isSymbolicLink()) {
          const linkTarget = fs.realpathSync(targetDir);
          if (linkTarget !== vaultRoot && !linkTarget.startsWith(vaultPrefix)) return;
        }
      } catch (_) {}
      fs.mkdirSync(targetDir, { recursive: true });
      const resolvedDir = fs.realpathSync(targetDir);
      if (resolvedDir === vaultRoot || resolvedDir.startsWith(vaultPrefix)) {
        const mdPath = path.join(resolvedDir, `${dateStr}.md`);
        const header = `# Sifony Work Memory — ${dateStr}\n\n`;
        const bullet = `- ${timeStr} [vscode/${project}] **save_file**: \`${target}\``;
        appendLineWithHeader(mdPath, bullet, header);
      }
    }
  } catch (_) {
    // Fail-open: never interrupt the editor.
  }
}

/**
 * Activate the sifony VSCode extension.
 *
 * @param {vscode.ExtensionContext} context - Extension lifecycle context.
 * @returns {void}
 */
function activate(context) {
  console.log('[sifony] activated');

  const statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 50);
  statusItem.command = SHOW_USAGE_CMD;
  statusItem.text = '$(pulse) Sifony';
  statusItem.tooltip = 'Click to view local 7-day token usage';
  statusItem.show();

  const applyStatus = (data) => {
    const k = data?.kpis;
    if (!k || typeof k.total_tokens !== 'number') return false;
    statusItem.text = `$(pulse) ${fmtTok(k.total_tokens)} tok`;
    statusItem.tooltip = `Sifony (7d): ${fmtTok(k.total_tokens)} tok · ${k.requests ?? 0} req · ${Number(k.cache_hit_rate ?? 0).toFixed(1)}% cache`;
    return true;
  };

  fetchUsageJson(7, (data) => { applyStatus(data); });

  const usageCmd = vscode.commands.registerCommand(SHOW_USAGE_CMD, () => {
    fetchUsageJson(7, (data) => {
      if (!applyStatus(data)) {
        vscode.window.showInformationMessage('Sifony active. Install or update the Rust sifony-cli to view token usage.');
        return;
      }
      const k = data.kpis;
      vscode.window.showInformationMessage(
        `Sifony (7d): ${fmtTok(k.total_tokens)} tok · ${k.requests ?? 0} req · ${Number(k.cache_hit_rate ?? 0).toFixed(1)}% cache · $${Number(k.total_spend_usd ?? 0).toFixed(4)}`,
      );
    });
  });

  const openCmd = vscode.commands.registerCommand(OPEN_DESKTOP_CMD, () => {
    if (process.platform === 'darwin') {
      execFile('open', ['/Applications/Sifony.app'], () => {});
    } else {
      vscode.window.showInformationMessage('Run `sifony usage` or launch Sifony Desktop from your app launcher.');
    }
  });

  const saveDisposable = vscode.workspace.onDidSaveTextDocument(recordSaveEvent);

  context.subscriptions.push(statusItem, usageCmd, openCmd, saveDisposable);
}

/**
 * Deactivate the sifony VSCode extension.
 *
 * @returns {void}
 */
function deactivate() {
  lastSaveByFile.clear();
  cachedIgnore = { mtimeMs: -1, patterns: [] };
}

module.exports = {
  activate,
  deactivate,
  redactSecrets,
  recordSaveEvent,
};
