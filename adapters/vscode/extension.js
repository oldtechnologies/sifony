// sift VSCode / Antigravity / Cursor / forked VSCode extension adapter
// Zero-token, fail-open workspace activity capture into ~/.sift/logs/YYYY-MM-DD.jsonl

'use strict';

const fs = require('fs');
const os = require('os');
const path = require('path');
const vscode = require('vscode');

/** Command identifier registered by the sift extension. */
const HELLO_COMMAND_ID = 'sift.helloWorld';

/** Minimum interval (ms) between duplicate save events for the same file. */
const SAVE_DEBOUNCE_MS = 2000;

/** Track last save timestamp per file path to avoid noisy bursts. */
const lastSaveByFile = new Map();

/**
 * Resolve sift log directory from ~/.sift/config.json or default ~/.sift/logs.
 *
 * @returns {string} Path to the daily JSONL log directory.
 */
function resolveLogDir() {
  const home = process.env.HOME || process.env.USERPROFILE || os.homedir();
  const defaultDir = path.join(home, '.sift', 'logs');
  try {
    const cfgPath = path.join(home, '.sift', 'config.json');
    if (fs.existsSync(cfgPath)) {
      const parsed = JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
      if (parsed && typeof parsed.log_dir === 'string' && parsed.log_dir.trim()) {
        return parsed.log_dir.trim();
      }
    }
  } catch (_) {
    // Fail open to default log directory.
  }
  return defaultDir;
}

/**
 * Append a compact O(1) JSONL event for a saved workspace document.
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

    const workspaceFolder = vscode.workspace.getWorkspaceFolder(doc.uri);
    const project = workspaceFolder ? workspaceFolder.name : path.basename(path.dirname(filePath));
    const relTarget = workspaceFolder ? path.relative(workspaceFolder.uri.fsPath, filePath) : filePath;

    const now = new Date(nowMs);
    const dateStr = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
    const logDir = resolveLogDir();
    fs.mkdirSync(logDir, { recursive: true });

    const event = {
      t: Math.floor(nowMs / 1000),
      h: 'vscode',
      p: String(project || 'default').slice(0, 64),
      a: 'save_file',
      x: String(relTarget).slice(0, 160),
      s: 'ok',
    };

    fs.appendFile(path.join(logDir, `${dateStr}.jsonl`), JSON.stringify(event) + '\n', 'utf8', () => {});
  } catch (_) {
    // Fail-open: never interrupt the editor.
  }
}

/**
 * Activate the sift VSCode extension.
 *
 * @param {vscode.ExtensionContext} context - Extension lifecycle context.
 * @returns {void}
 */
function activate(context) {
  console.log('[sift] activated');

  const cmdDisposable = vscode.commands.registerCommand(HELLO_COMMAND_ID, () => {
    vscode.window.showInformationMessage('SIFT memory collector is active');
  });

  const saveDisposable = vscode.workspace.onDidSaveTextDocument(recordSaveEvent);

  context.subscriptions.push(cmdDisposable, saveDisposable);
}

/**
 * Deactivate the sift VSCode extension.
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
