// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

import * as assert from "assert";
import * as vscode from "vscode";
import { profilerHtml } from "../bigipProfilerHtml";
import { scaledTimeout } from "./helper";

suite("BIG-IP profiler webview", () => {
  test("accepts messages from the extension and ignores another origin", async function () {
    this.timeout(scaledTimeout(30_000));
    const nonce = "test";
    const panel = vscode.window.createWebviewPanel(
      "profilerMessageTest",
      "Profiler message test",
      vscode.ViewColumn.One,
      { enableScripts: true },
    );
    try {
      // The page may take the VS Code API only once, so the probe shares it.
      // It reports the status line after every message that the page handled.
      const probe = `<script nonce="${nonce}">
        const api = acquireVsCodeApi();
        window.acquireVsCodeApi = () => api;
        window.addEventListener("load", () => {
          const status = document.getElementById("status");
          window.addEventListener("message", () => api.postMessage(status.textContent));
          window.dispatchEvent(new MessageEvent("message", {
            data: { status: "forged" },
            origin: "https://other.example",
          }));
        });
      </script>`;
      const seen: string[] = [];
      const finished = new Promise<void>((resolve) => {
        panel.webview.onDidReceiveMessage((text: string) => {
          seen.push(text);
          if (seen.length === 1) void panel.webview.postMessage({ status: "from the extension" });
          else resolve();
        });
      });
      panel.webview.html = profilerHtml(nonce).replace("<body>", `<body>${probe}`);
      await finished;
      assert.deepStrictEqual(seen, [
        "Choose an observation or open a captured trace.",
        "from the extension",
      ]);
    } finally {
      panel.dispose();
    }
  });
});
