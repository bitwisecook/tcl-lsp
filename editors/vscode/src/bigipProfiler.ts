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

import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { randomBytes } from "node:crypto";
import { createInterface } from "node:readline";
import * as vscode from "vscode";
import { profilerHtml } from "./bigipProfilerHtml";

type Action = "timing" | "connections" | "replay";

async function profileArgs(action: Action): Promise<string[] | undefined> {
  const input = (prompt: string, placeHolder: string) =>
    vscode.window.showInputBox({ prompt, placeHolder, ignoreFocusOut: true });
  if (action === "replay") {
    const file = (await vscode.window.showOpenDialog({ canSelectMany: false }))?.[0];
    if (!file || file.scheme !== "file") {
      return undefined;
    }
    const virtual = await input("Captured virtual server", "/Common/checkout");
    if (!virtual) {
      return undefined;
    }
    const rule = await input("Captured iRule", "/Common/checkout_rule");
    if (!rule) {
      return undefined;
    }
    const event = await input("Captured event", "HTTP_REQUEST");
    if (!event) {
      return undefined;
    }
    const order = await vscode.window.showQuickPick(["Oldest first", "Newest first"], {
      placeHolder: "Order in the capture file",
    });
    if (!order) {
      return undefined;
    }
    return [
      "profile",
      "replay",
      "--file",
      file.fsPath,
      "--virtual-path",
      virtual,
      "--rule",
      rule,
      "--event",
      event,
      ...(order === "Newest first" ? ["--newest-first"] : []),
    ];
  }
  if (!vscode.workspace.isTrusted) {
    await vscode.window.showWarningMessage("Live BIG-IP observations require a trusted workspace.");
    return undefined;
  }
  const host = await input(
    "BIG-IP management hostname or configured CLI alias",
    "bigip.example.net",
  );
  if (!host) {
    return undefined;
  }
  const target =
    action === "timing"
      ? await input("Full iRule path", "/Common/checkout_rule")
      : await input("Client-side listener port", "443");
  if (!target) {
    return undefined;
  }
  return [
    "profile",
    action,
    target,
    "--host",
    host,
    "--no-prompt",
    ...(action === "timing" ? ["--samples", "120"] : []),
  ];
}

interface SourceTiming {
  source_matches?: boolean;
  timing: { events: { event: string; executions: string | null; avg_cycles: string | null }[] };
}

async function eventDecorations(
  uri: vscode.Uri,
  data: SourceTiming,
): Promise<vscode.DecorationOptions[]> {
  if (!data.source_matches) {
    return [];
  }
  const symbols = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
    "vscode.executeDocumentSymbolProvider",
    uri,
  );
  const handlers = new Map<string, vscode.Range[]>();
  const pending = [...(symbols ?? [])];
  while (pending.length) {
    const symbol = pending.pop()!;
    pending.push(...(symbol.children ?? []));
    if (symbol.kind === vscode.SymbolKind.Event && symbol.selectionRange) {
      const ranges = handlers.get(symbol.name) ?? [];
      ranges.push(symbol.selectionRange);
      handlers.set(symbol.name, ranges);
    }
  }
  const counts = new Map<string, number>();
  for (const row of data.timing.events) {
    counts.set(row.event, (counts.get(row.event) ?? 0) + 1);
  }
  return data.timing.events.flatMap((row) => {
    const ranges = handlers.get(row.event);
    if (ranges?.length !== 1 || counts.get(row.event) !== 1) {
      return [];
    }
    return [
      {
        range: ranges[0],
        renderOptions: {
          after: {
            contentText: `  ${row.executions ?? "—"} executions · ${row.avg_cycles ?? "—"} avg cycles`,
          },
        },
      },
    ];
  });
}

export function openBigipProfiler(): void {
  const sourceEditor = vscode.window.activeTextEditor;
  const decoration = vscode.window.createTextEditorDecorationType({
    after: { color: new vscode.ThemeColor("editorCodeLens.foreground"), margin: "0 0 0 12px" },
  });
  const clearSource = () => sourceEditor?.setDecorations(decoration, []);
  const edits = vscode.workspace.onDidChangeTextDocument(({ document }) => {
    if (document === sourceEditor?.document) {
      clearSource();
    }
  });
  const panel = vscode.window.createWebviewPanel(
    "tclLsp.bigipProfiler",
    "BIG-IP Profiler",
    vscode.ViewColumn.Beside,
    { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [] },
  );
  panel.webview.html = profilerHtml(randomBytes(18).toString("base64"));
  let child: ChildProcessWithoutNullStreams | undefined;
  let request = 0;
  let activeAction: Action | undefined;
  function stop(status: string): void {
    request++;
    child?.kill();
    child = undefined;
    clearSource();
    void panel.webview.postMessage({ status });
  }
  panel.onDidChangeViewState(({ webviewPanel }) => {
    if (!webviewPanel.visible && activeAction === "timing" && child) {
      stop("Timing paused while the profiler is hidden.");
    }
  });
  panel.onDidDispose(() => {
    request++;
    child?.kill();
    edits.dispose();
    decoration.dispose();
  });
  panel.webview.onDidReceiveMessage(async (message: { action?: string }) => {
    const action = message?.action;
    if (action === "stop") {
      stop("Stopped");
      return;
    }
    if (action !== "timing" && action !== "connections" && action !== "replay") {
      return;
    }
    const current = ++request;
    child?.kill();
    child = undefined;
    clearSource();
    const args = await profileArgs(action);
    if (!args || current !== request) {
      return;
    }
    const document = sourceEditor?.document;
    const sourceVersion = document?.version;
    const canVerifySource =
      action === "timing" &&
      document &&
      !document.isDirty &&
      document.uri.scheme === "file" &&
      ["f5-irules", "tcl"].includes(document.languageId);
    if (canVerifySource) {
      args.push("--source", document.uri.fsPath);
    }
    let annotation = 0;
    void panel.webview.postMessage({ reset: true, status: "Reading…" });
    const running = spawn("f5-query", args, { windowsHide: true });
    child = running;
    activeAction = action;
    running.stdin.end();
    let stderr = "";
    let bytes = 0;
    let failed = false;
    running.stderr.setEncoding("utf8").on("data", (chunk: string) => {
      stderr = (stderr + chunk).slice(0, 2048);
    });
    running.stdout.on("data", (chunk: Buffer) => {
      bytes += chunk.length;
      if (bytes > 32 * 1024 * 1024 && current === request) {
        failed = true;
        running.kill();
        void panel.webview.postMessage({ status: "The profiler output exceeded 32 MiB." });
      }
    });
    createInterface({ input: running.stdout }).on("line", (line) => {
      if (failed || current !== request) {
        return;
      }
      try {
        const value = JSON.parse(line);
        if (value?.schema_version !== 1 || value.kind !== action || !value.data) {
          throw new Error("Unexpected profiler output.");
        }
        void panel.webview.postMessage({ observation: value, status: "Observation received" });
        if (canVerifySource && document.version === sourceVersion) {
          const latest = ++annotation;
          void eventDecorations(document.uri, value.data as SourceTiming).then(
            (ranges) => {
              if (
                request === current &&
                annotation === latest &&
                document.version === sourceVersion
              ) {
                sourceEditor?.setDecorations(decoration, ranges);
              }
            },
            () => {
              if (request === current && annotation === latest) {
                clearSource();
              }
            },
          );
        }
      } catch {
        failed = true;
        running.kill();
        void panel.webview.postMessage({
          status: "The installed f5-query returned an incompatible profiling response.",
        });
      }
    });
    running.on("error", () => {
      failed = true;
      if (current === request) {
        void panel.webview.postMessage({
          status: "The profiler requires a build of f5-query with the profile command on PATH.",
        });
      }
    });
    running.on("close", (code) => {
      if (current !== request) {
        return;
      }
      child = undefined;
      if (failed || code !== 0) {
        clearSource();
      }
      if (!failed) {
        void panel.webview.postMessage({
          status: code === 0 ? "Complete" : stderr.trim() || "The profiling command failed.",
        });
      }
    });
  });
}
