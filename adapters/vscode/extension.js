// sifony VSCode / Antigravity / Cursor / forked VSCode extension adapter
// Zero-token, fail-open workspace activity capture into ~/.sifony/logs/YYYY-MM-DD.jsonl
// and/or Obsidian Markdown notes when configured in ~/.sifony/config.json.

'use strict';

const fs = require('fs');
const os = require('os');
const path = require('path');
const vscode = require('vscode');

/** Command identifier registered by the sifony extension. */
const HELLO_COMMAND_ID = 'sifony.helloWorld';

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
    const obsidianFolder = typeof parsed.obsidian_folder === 'string' && parsed.obsidian_folder.trim()
      ? parsed.obsidian_folder.trim()
      : 'Sifony';
    const maxTargetLen = typeof parsed.max_target_len === 'number' && parsed.max_target_len >= 20
      ? parsed.max_target_len
      : 160;
    return { sink, logDir, obsidianVault, obsidianFolder, maxTargetLen };
  } catch (_) {
    return defaults;
  }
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
  fs.appendFile(filePath, payload, 'utf8', () => {});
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
    const nowMs = Date.now();
    const prevMs = lastSaveByFile.get(filePath) || 0;
    if (nowMs - prevMs < SAVE_DEBOUNCE_MS) {
      return;
    }
    if (lastSaveByFile.size >= 500) {
      lastSaveByFile.clear();
    }
    lastSaveByFile.set(filePath, nowMs);

    const cfg = loadSifonyConfig();
    const workspaceFolder = vscode.workspace.getWorkspaceFolder(doc.uri);
    const project = String(workspaceFolder ? workspaceFolder.name : path.basename(path.dirname(filePath)) || 'default').slice(0, 64);
    const rawTarget = workspaceFolder ? path.relative(workspaceFolder.uri.fsPath, filePath) : filePath;
    const target = rawTarget.length > cfg.maxTargetLen
      ? rawTarget.slice(0, cfg.maxTargetLen - 1) + '…'
      : rawTarget;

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
      const mdPath = path.join(cfg.obsidianVault, cfg.obsidianFolder, `${dateStr}.md`);
      const header = `# Sifony Work Memory — ${dateStr}\n\n`;
      const bullet = `- ${timeStr} [vscode/${project}] **save_file**: \`${target}\``;
      appendLineWithHeader(mdPath, bullet, header);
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

  const cmdDisposable = vscode.commands.registerCommand(HELLO_COMMAND_ID, () => {
    vscode.window.showInformationMessage('SIFONY memory collector is active');
  });

  const saveDisposable = vscode.workspace.onDidSaveTextDocument(recordSaveEvent);

  context.subscriptions.push(cmdDisposable, saveDisposable);
}

/**
 * Deactivate the sifony VSCode extension.
 *
 * @returns {void}
 */
function deactivate() {
  lastSaveByFile.clear();
}

module.exports = {
  activate,
  deactivate,
};
