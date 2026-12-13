// sifony VSCode / Antigravity / Cursor / forked VSCode extension adapter
// Pass-through adapter — no external API calls, no blocking.

import * as vscode from "vscode";

/** Command identifier registered by the sifony extension. */
const HELLO_COMMAND_ID = "sifony.helloWorld";

/**
 * Activate the sifony VSCode extension.
 *
 * @param context - Extension lifecycle context provided by the host IDE.
 */
export function activate(context: vscode.ExtensionContext): void {
  console.log("[sifony] activated");

  const disposable = vscode.commands.registerCommand(HELLO_COMMAND_ID, () => {
    vscode.window.showInformationMessage("SIFONY extension is active");
  });

  context.subscriptions.push(disposable);
}

/**
 * Deactivate the sifony VSCode extension.
 */
export function deactivate(): void {}
