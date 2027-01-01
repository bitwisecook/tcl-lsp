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
import { profilerHtml, type CapturedSourceRange } from "./bigipProfilerHtml";
import {
  canMatchProfilerSource,
  rebaseSourceRange,
  selectedProgramCounters,
  type SourceOffsets,
} from "./bigipProfilerSource";

const PROFILER_CLI_REQUIRED =
  "The profiler needs f5-query 2.2.8 or later on PATH: https://github.com/bitwisecook/f5-cli/releases";

type Action = "timing" | "connections" | "replay" | "disassemble";

async function profileArgs(action: Action): Promise<string[] | undefined> {
  const input = (prompt: string, placeHolder: string) =>
    vscode.window.showInputBox({ prompt, placeHolder, ignoreFocusOut: true });
  if (action === "disassemble") {
    const bytecode = (
      await vscode.window.showOpenDialog({
        canSelectMany: false,
        openLabel: "Disassemble captured bytecode",
      })
    )?.[0];
    return bytecode?.scheme === "file" ? ["profile", "disassemble", bytecode.fsPath] : undefined;
  }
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
    const mode = await vscode.window.showQuickPick(
      ["Replay trace", "Replay with deployed bytecode"],
      {
        placeHolder: "Open capture",
      },
    );
    if (!mode) {
      return undefined;
    }
    const bytecode =
      mode === "Replay with deployed bytecode"
        ? (
            await vscode.window.showOpenDialog({
              canSelectMany: false,
              openLabel: "Use matching bytecode",
            })
          )?.[0]
        : undefined;
    if (mode === "Replay with deployed bytecode" && bytecode?.scheme !== "file") {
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
      ...(bytecode ? ["--bytecode", bytecode.fsPath] : []),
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

interface CapturedHandler {
  handler_source: string;
  lines: { line: number; instructions: string }[];
  ranges: Map<number, CapturedSourceRange>;
}

interface LinkedHandler {
  document: vscode.TextDocument;
  eol: vscode.EndOfLine;
  originalText: string;
  originalRanges: Map<number, SourceOffsets>;
  ranges: Map<number, SourceOffsets>;
}

function withDocumentEol(value: string, eol: vscode.EndOfLine): string {
  return value.replace(/\r?\n/g, eol === vscode.EndOfLine.CRLF ? "\r\n" : "\n");
}

function sourceOffsets(
  document: vscode.TextDocument,
  handler: CapturedHandler,
): Map<number, SourceOffsets> {
  const bytes = Buffer.from(handler.handler_source);
  const boundaries = new Set<number>();
  for (const span of handler.ranges.values()) {
    boundaries.add(span.start_byte);
    boundaries.add(span.end_byte);
  }
  const offsets = new Map<number, number>();
  let previous = 0;
  let offset = 0;
  for (const byte of [...boundaries].sort((left, right) => left - right)) {
    const segment = bytes.subarray(previous, byte).toString("utf8");
    offset += withDocumentEol(segment, document.eol).length;
    if (segment.startsWith("\n") && previous > 0 && bytes[previous - 1] === 13) {
      offset--;
    }
    offsets.set(byte, offset);
    previous = byte;
  }
  return new Map(
    Array.from(handler.ranges, ([pc, span]) => [
      pc,
      { start: offsets.get(span.start_byte)!, end: offsets.get(span.end_byte)! },
    ]),
  );
}

function sourceSelection(document: vscode.TextDocument, range: SourceOffsets): vscode.Selection {
  return new vscode.Selection(document.positionAt(range.start), document.positionAt(range.end));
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
  let captured:
    | {
        uri: vscode.Uri;
        handler: CapturedHandler;
        offsets?: Map<number, SourceOffsets>;
      }
    | undefined;
  let linked: LinkedHandler | undefined;
  const sourceScheme = `bigip-profiler-${randomBytes(12).toString("hex")}`;
  const provider = vscode.workspace.registerTextDocumentContentProvider(sourceScheme, {
    provideTextDocumentContent(uri) {
      return captured?.uri.toString() === uri.toString() ? captured.handler.handler_source : "";
    },
  });
  const clearSource = () => sourceEditor?.setDecorations(decoration, []);
  function publishSelection(editor: vscode.TextEditor): void {
    if (!captured) {
      return;
    }
    const document = editor.document;
    let ranges: ReadonlyMap<number, SourceOffsets> | undefined;
    if (document === linked?.document) {
      ranges = linked.ranges;
    } else if (document.uri.toString() === captured.uri.toString()) {
      if (document.getText() === withDocumentEol(captured.handler.handler_source, document.eol)) {
        captured.offsets ??= sourceOffsets(document, captured.handler);
        ranges = captured.offsets;
      }
    }
    const sourceSelection = ranges
      ? selectedProgramCounters(
          ranges,
          editor.selections.map(({ start, end }) => ({
            start: document.offsetAt(start),
            end: document.offsetAt(end),
          })),
        )
      : [];
    void panel.webview.postMessage({ sourceSelection });
  }
  function publishSourceChanges(): void {
    const editedSource: number[] = [];
    const lostSource: number[] = [];
    if (linked) {
      const text = linked.document.getText();
      for (const [pc, original] of linked.originalRanges) {
        const range = linked.ranges.get(pc);
        if (!range) {
          lostSource.push(pc);
        } else if (
          text.slice(range.start, range.end) !==
          linked.originalText.slice(original.start, original.end)
        ) {
          editedSource.push(pc);
        }
      }
    }
    void panel.webview.postMessage({ editedSource, lostSource });
  }
  const edits = vscode.workspace.onDidChangeTextDocument(({ document, contentChanges }) => {
    if (document === sourceEditor?.document) {
      clearSource();
    }
    if (document === linked?.document) {
      if (document.eol !== linked.eol) {
        linked.ranges.clear();
      } else {
        const changes = [...contentChanges].sort(
          (left, right) => right.rangeOffset - left.rangeOffset,
        );
        for (const [pc, range] of linked.ranges) {
          const updated = rebaseSourceRange(range, changes);
          if (updated) {
            linked.ranges.set(pc, updated);
          } else {
            linked.ranges.delete(pc);
          }
        }
      }
      publishSourceChanges();
      const editor = vscode.window.activeTextEditor;
      if (editor?.document === document) {
        publishSelection(editor);
      }
    }
  });
  const closed = vscode.workspace.onDidCloseTextDocument((document) => {
    if (document === linked?.document) {
      linked = undefined;
      publishSourceChanges();
      void panel.webview.postMessage({ sourceSelection: [] });
    }
  });
  const selections = vscode.window.onDidChangeTextEditorSelection(({ textEditor }) => {
    publishSelection(textEditor);
  });
  const activeEditor = vscode.window.onDidChangeActiveTextEditor((editor) => {
    if (editor) {
      publishSelection(editor);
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
    captured = undefined;
    linked = undefined;
    provider.dispose();
    edits.dispose();
    closed.dispose();
    selections.dispose();
    activeEditor.dispose();
    decoration.dispose();
  });
  panel.webview.onDidReceiveMessage(async (message: { action?: string; pc?: number }) => {
    const action = message?.action;
    if (action === "link-source" && captured) {
      const current = captured;
      try {
        const file = (
          await vscode.window.showOpenDialog({
            canSelectMany: false,
            openLabel: "Link Tcl source",
          })
        )?.[0];
        if (file?.scheme !== "file" || current !== captured) {
          return;
        }
        const document = await vscode.workspace.openTextDocument(file);
        if (current !== captured) {
          return;
        }
        const text = document.getText();
        const handler = withDocumentEol(current.handler.handler_source, document.eol);
        const offset = text.indexOf(handler);
        if (!handler || offset < 0 || text.indexOf(handler, offset + 1) >= 0) {
          void panel.webview.postMessage({
            status: "The captured handler must match one range in the selected file.",
          });
          return;
        }
        const originalRanges = sourceOffsets(document, current.handler);
        const ranges = new Map(
          Array.from(originalRanges, ([pc, range]) => [
            pc,
            { start: range.start + offset, end: range.end + offset },
          ]),
        );
        linked = { document, eol: document.eol, originalText: handler, originalRanges, ranges };
        publishSourceChanges();
        const editor = await vscode.window.showTextDocument(document, {
          viewColumn: sourceEditor?.viewColumn ?? vscode.ViewColumn.One,
          preview: false,
          preserveFocus: true,
        });
        if (current === captured && linked?.document === document) {
          publishSelection(editor);
          void panel.webview.postMessage({
            status: `Tracking source edits in ${file.path.split("/").at(-1)}.`,
          });
        }
      } catch {
        void panel.webview.postMessage({ status: "Unable to link the selected file." });
      }
      return;
    }
    if (action === "source" && captured) {
      const { uri, handler } = captured;
      const span = message.pc === undefined ? undefined : handler.ranges.get(message.pc);
      if (message.pc !== undefined && !span) {
        return;
      }
      try {
        const linkedRange = message.pc === undefined ? undefined : linked?.ranges.get(message.pc);
        if (linked && linkedRange) {
          await vscode.window.showTextDocument(linked.document, {
            viewColumn: sourceEditor?.viewColumn ?? vscode.ViewColumn.One,
            preview: false,
            selection: sourceSelection(linked.document, linkedRange),
          });
          return;
        }
        const document = await vscode.workspace.openTextDocument(uri);
        if (captured?.uri !== uri) {
          return;
        }
        let range: SourceOffsets | undefined;
        if (
          message.pc !== undefined &&
          document.getText() === withDocumentEol(handler.handler_source, document.eol)
        ) {
          captured.offsets ??= sourceOffsets(document, handler);
          range = captured.offsets.get(message.pc);
        }
        const selection = range && sourceSelection(document, range);
        if (span && !selection) {
          void panel.webview.postMessage({ status: "The captured source range is unavailable." });
          return;
        }
        const editor = await vscode.window.showTextDocument(document, {
          viewColumn: sourceEditor?.viewColumn ?? vscode.ViewColumn.One,
          preview: true,
          selection,
        });
        if (
          captured?.uri === uri &&
          document.lineCount === handler.handler_source.split("\n").length
        ) {
          editor.setDecorations(
            decoration,
            handler.lines.flatMap(({ line, instructions }) =>
              Number.isInteger(line) && line > 0 && line <= document.lineCount
                ? [
                    {
                      range: document.lineAt(line - 1).range,
                      renderOptions: { after: { contentText: `  ${instructions} instructions` } },
                    },
                  ]
                : [],
            ),
          );
        }
      } catch {
        void panel.webview.postMessage({ status: "Unable to open the captured handler." });
      }
      return;
    }
    if (action === "stop") {
      stop("Stopped");
      return;
    }
    if (
      action !== "timing" &&
      action !== "connections" &&
      action !== "replay" &&
      action !== "disassemble"
    ) {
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
      canMatchProfilerSource(document.languageId);
    if (canVerifySource) {
      args.push("--source", document.uri.fsPath);
    }
    captured = undefined;
    linked = undefined;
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
        const listing = action === "disassemble" ? value.data : value.data.attribution;
        if (typeof listing?.handler_source === "string") {
          const { handler_source, ...publicData } = listing;
          const ranges = new Map<number, CapturedSourceRange>();
          const source_previews: Record<string, string> = {};
          const bytes = Buffer.from(handler_source);
          for (const row of publicData.instructions ?? []) {
            if (row.source) {
              const { start_byte, end_byte } = row.source;
              ranges.set(row.pc, row.source);
              const key = `${start_byte}:${end_byte}`;
              if (source_previews[key] === undefined) {
                let end = Math.min(end_byte, start_byte + 100);
                while (end < end_byte && (bytes[end] & 0xc0) === 0x80) {
                  end--;
                }
                const raw = bytes.subarray(start_byte, end).toString("utf8");
                const firstLine = raw.split(/\r?\n/, 1)[0];
                const text =
                  end < end_byte || firstLine.length < raw.length ? `${firstLine}…` : firstLine;
                source_previews[key] = JSON.stringify(text);
              }
            }
          }
          captured = {
            uri: vscode.Uri.from({
              scheme: sourceScheme,
              path: `/${current}/Captured handler.tcl`,
            }),
            handler: { handler_source, lines: publicData.lines ?? [], ranges },
          };
          if (action === "disassemble") {
            value.data = { ...publicData, source_available: true, source_previews };
          } else {
            value.data.attribution = { ...publicData, source_available: true, source_previews };
          }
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
          status: PROFILER_CLI_REQUIRED,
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
          status:
            code === 0
              ? "Complete"
              : stderr.includes("unrecognized subcommand 'profile'")
                ? PROFILER_CLI_REQUIRED
                : stderr.trim() || "The profiling command failed.",
        });
      }
    });
  });
}
