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

/**
 * The test panel: the tcltest cases of the workspace, with run buttons in the
 * panel and beside each test.
 *
 * The language server lists the tests of a file (`tcl-lsp.listTests`), so an
 * unsaved edit moves the buttons with it. A run starts the same server binary
 * as `tcl-lsp-server --tcltest`, once for each file, and reads its JSON lines
 * (./tclTestProtocol).
 */

import { ChildProcess, spawn } from "child_process";
import * as path from "path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { isTclLanguage } from "./languageIds";
import {
  LineSplitter,
  neededShells,
  parseRunnerEvent,
  PROTOCOL_VERSION,
  runnerArguments,
  RunnerEvent,
  TEST_SHELLS,
  TestResultEvent,
} from "./tclTestProtocol";

interface ListedTest {
  readonly name: string;
  readonly description: string | null;
  readonly range: JsonRange;
  readonly selectionRange: JsonRange;
}

interface JsonRange {
  readonly start: { readonly line: number; readonly character: number };
  readonly end: { readonly line: number; readonly character: number };
}

const REFRESH_DELAY_MS = 400;
/** A runner that ignores its closed input is killed after this time. */
const STOP_GRACE_MS = 3_000;

export function registerTestPanel(
  context: vscode.ExtensionContext,
  client: LanguageClient,
  serverPath: string,
): vscode.TestController {
  const panel = new TestPanel(client, serverPath);
  context.subscriptions.push(panel);
  return panel.controller;
}

export class TestPanel implements vscode.Disposable {
  readonly controller: vscode.TestController;
  private readonly disposables: vscode.Disposable[] = [];
  private readonly refreshTimers = new Map<string, NodeJS.Timeout>();
  /** The latest request for each file, so that a late answer is dropped. */
  private readonly generations = new Map<string, number>();
  private watchers: vscode.Disposable[] = [];
  private profile: vscode.TestRunProfile | undefined;

  constructor(
    private readonly client: LanguageClient,
    private readonly serverPath: string,
    controllerId = "tclTests",
  ) {
    this.controller = vscode.tests.createTestController(controllerId, "Tcl Tests");
    this.disposables.push(this.controller);
    this.controller.resolveHandler = (item) => (item ? this.listTests(item) : this.findTestFiles());
    this.controller.refreshHandler = () => this.findTestFiles();
    // Tests are programs of the workspace, so they wait for its trust.
    if (vscode.workspace.isTrusted) {
      this.offerRuns();
    } else {
      this.disposables.push(vscode.workspace.onDidGrantWorkspaceTrust(() => this.offerRuns()));
    }
    this.disposables.push(
      vscode.workspace.onDidOpenTextDocument((document) => this.scheduleRefresh(document)),
      vscode.workspace.onDidChangeTextDocument((event) => {
        if (event.contentChanges.length > 0) {
          this.scheduleRefresh(event.document);
        }
      }),
      vscode.workspace.onDidChangeWorkspaceFolders(() => void this.findTestFiles()),
      vscode.workspace.onDidChangeConfiguration((event) => {
        if (event.affectsConfiguration("tclLsp.testing.include")) {
          void this.findTestFiles();
        }
      }),
    );
    vscode.workspace.textDocuments.forEach((document) => this.scheduleRefresh(document));
  }

  dispose(): void {
    this.refreshTimers.forEach((timer) => clearTimeout(timer));
    vscode.Disposable.from(...this.watchers, ...this.disposables).dispose();
  }

  private offerRuns(): void {
    this.profile ??= this.controller.createRunProfile(
      "Run",
      vscode.TestRunProfileKind.Run,
      (request, token) => this.run(request, token),
      true,
    );
  }

  private async findTestFiles(): Promise<void> {
    vscode.Disposable.from(...this.watchers).dispose();
    this.watchers = [];
    const found = new Set<string>();
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      const globs = vscode.workspace
        .getConfiguration("tclLsp.testing", folder)
        .get<string[]>("include", ["**/*.test"]);
      for (const glob of globs) {
        const pattern = new vscode.RelativePattern(folder, glob);
        const watcher = vscode.workspace.createFileSystemWatcher(pattern);
        this.watchers.push(
          watcher,
          watcher.onDidCreate((uri) => this.fileItem(uri)),
          watcher.onDidChange((uri) => this.refreshSaved(uri)),
          watcher.onDidDelete((uri) => this.controller.items.delete(uri.toString())),
        );
        for (const uri of await vscode.workspace.findFiles(pattern)) {
          found.add(uri.toString());
          this.fileItem(uri);
        }
      }
    }
    const open = new Set(vscode.workspace.textDocuments.map((doc) => doc.uri.toString()));
    this.controller.items.forEach((item) => {
      if (!found.has(item.id) && !open.has(item.id)) {
        this.controller.items.delete(item.id);
      }
    });
  }

  private fileItem(uri: vscode.Uri): vscode.TestItem {
    const id = uri.toString();
    let item = this.controller.items.get(id);
    if (!item) {
      const several = (vscode.workspace.workspaceFolders?.length ?? 0) > 1;
      item = this.controller.createTestItem(id, vscode.workspace.asRelativePath(uri, several), uri);
      item.canResolveChildren = true;
      this.controller.items.add(item);
    }
    return item;
  }

  /** A file that changed on disk. An open one refreshes from its document. */
  private refreshSaved(uri: vscode.Uri): void {
    const item = this.controller.items.get(uri.toString());
    if (item && item.children.size > 0) {
      void this.listTests(item);
    }
  }

  private scheduleRefresh(document: vscode.TextDocument): void {
    if (document.uri.scheme !== "file" || !isTclLanguage(document.languageId)) {
      return;
    }
    const id = document.uri.toString();
    clearTimeout(this.refreshTimers.get(id));
    this.refreshTimers.set(
      id,
      setTimeout(() => {
        this.refreshTimers.delete(id);
        void this.refreshOpen(document.uri);
      }, REFRESH_DELAY_MS),
    );
  }

  /** Lists an open file's tests. Any Tcl file with a test joins the panel. */
  private async refreshOpen(uri: vscode.Uri): Promise<void> {
    const item = this.controller.items.get(uri.toString());
    if (item) {
      await this.listTests(item);
      return;
    }
    const tests = await this.requestTests(uri);
    if (tests && tests.length > 0) {
      this.setTests(this.fileItem(uri), tests);
    }
  }

  private async listTests(item: vscode.TestItem): Promise<void> {
    if (!item.uri || item.parent) {
      return;
    }
    const tests = await this.requestTests(item.uri);
    if (tests) {
      this.setTests(item, tests);
    }
  }

  private async requestTests(uri: vscode.Uri): Promise<ListedTest[] | undefined> {
    const id = uri.toString();
    const generation = (this.generations.get(id) ?? 0) + 1;
    this.generations.set(id, generation);
    try {
      const tests = await this.client.sendRequest<ListedTest[] | null>("workspace/executeCommand", {
        command: "tcl-lsp.listTests",
        arguments: [id],
      });
      return this.generations.get(id) === generation ? (tests ?? undefined) : undefined;
    } catch {
      // A server that is starting or stopping has no answer. The next edit,
      // or a refresh of the panel, asks again.
      return undefined;
    }
  }

  private setTests(file: vscode.TestItem, tests: readonly ListedTest[]): void {
    const seen = new Map<string, number>();
    file.children.replace(
      tests.map((test) => {
        const count = (seen.get(test.name) ?? 0) + 1;
        seen.set(test.name, count);
        const id = testId(test.name, count);
        const item =
          file.children.get(id) ?? this.controller.createTestItem(id, test.name, file.uri);
        item.description = test.description ?? undefined;
        item.range = new vscode.Range(
          test.selectionRange.start.line,
          test.selectionRange.start.character,
          test.range.end.line,
          test.range.end.character,
        );
        return item;
      }),
    );
  }

  async run(
    request: vscode.TestRunRequest,
    token: vscode.CancellationToken,
    shell?: string,
  ): Promise<void> {
    const run = this.controller.createTestRun(request);
    const needed = new Map<string, number>();
    try {
      for (const [file, wanted] of await this.selection(request)) {
        if (token.isCancellationRequested) {
          break;
        }
        await this.runFile(run, file, wanted, token, needed, shell);
      }
    } finally {
      run.end();
    }
    if (needed.size > 0 && !token.isCancellationRequested) {
      void this.offerShell(request, needed);
    }
  }

  /** The files of a request, each with its wanted tests, or all of them. */
  private async selection(
    request: vscode.TestRunRequest,
  ): Promise<Map<vscode.TestItem, Set<vscode.TestItem> | undefined>> {
    const selected = new Map<vscode.TestItem, Set<vscode.TestItem> | undefined>();
    const excluded = new Set(request.exclude ?? []);
    const included: vscode.TestItem[] = [];
    if (request.include) {
      included.push(...request.include);
    } else {
      this.controller.items.forEach((item) => included.push(item));
    }
    for (const item of included) {
      if (!item.parent) {
        selected.set(item, undefined);
      } else if (!selected.has(item.parent)) {
        selected.set(item.parent, new Set([item]));
      } else {
        selected.get(item.parent)?.add(item);
      }
    }
    for (const [file, wanted] of selected) {
      if (excluded.has(file)) {
        selected.delete(file);
        continue;
      }
      if (file.children.size === 0) {
        await this.listTests(file);
      }
      const rest = new Set<vscode.TestItem>(wanted);
      if (!wanted) {
        file.children.forEach((test) => rest.add(test));
      }
      const before = rest.size;
      excluded.forEach((test) => rest.delete(test));
      if (wanted || rest.size < before) {
        selected.set(file, rest);
      }
      if (rest.size === 0 && before > 0) {
        selected.delete(file);
      }
    }
    return selected;
  }

  private async runFile(
    run: vscode.TestRun,
    file: vscode.TestItem,
    wanted: ReadonlySet<vscode.TestItem> | undefined,
    token: vscode.CancellationToken,
    needed: Map<string, number>,
    shell: string | undefined,
  ): Promise<void> {
    const uri = file.uri;
    if (!uri) {
      return;
    }
    const pending = new Set<vscode.TestItem>(wanted);
    if (!wanted) {
      file.children.forEach((test) => pending.add(test));
    }
    pending.forEach((test) => run.enqueued(test));

    const document = vscode.workspace.textDocuments.find(
      (doc) => doc.uri.toString() === uri.toString(),
    );
    if (document?.isDirty && !(await document.save())) {
      const message = new vscode.TestMessage("The file could not be saved, so it was not run.");
      this.errored(run, file, pending, message);
      return;
    }

    const config = vscode.workspace.getConfiguration("tclLsp.testing", uri);
    const args = runnerArguments({
      file: uri.fsPath,
      cwd: path.dirname(uri.fsPath),
      names: wanted ? [...new Set([...wanted].map((test) => test.label))] : undefined,
      shell: shell ?? config.get<string>("shell", TEST_SHELLS[0]),
      shellPath: shell ? "" : config.get<string>("shellPath", ""),
      tcltestOptions: config.get<string[]>("options", []),
    });
    const reporter = new FileReporter(this.controller, run, file, pending, needed);
    run.started(file);
    if (wanted?.size === 1) {
      pending.forEach((test) => run.started(test));
    }
    const exit = await this.spawnRunner(args, token, reporter);
    if (token.isCancellationRequested) {
      pending.forEach((test) => run.skipped(test));
      return;
    }
    const problem = reporter.problem(exit);
    if (problem) {
      this.errored(run, file, pending, new vscode.TestMessage(problem));
    } else {
      pending.forEach((test) => run.skipped(test));
    }
  }

  private errored(
    run: vscode.TestRun,
    file: vscode.TestItem,
    pending: ReadonlySet<vscode.TestItem>,
    message: vscode.TestMessage,
  ): void {
    run.errored(file, message);
    pending.forEach((test) => run.errored(test, message));
  }

  private spawnRunner(
    args: readonly string[],
    token: vscode.CancellationToken,
    reporter: FileReporter,
  ): Promise<number | string> {
    return new Promise((resolve) => {
      let child: ChildProcess;
      try {
        child = spawn(this.serverPath, args, { windowsHide: true });
      } catch (error) {
        resolve(error instanceof Error ? error.message : String(error));
        return;
      }
      let killTimer: NodeJS.Timeout | undefined;
      // The runner stops its shell when its input closes. To kill the runner
      // first would leave the shell running.
      const cancelled = token.onCancellationRequested(() => {
        child.stdin?.end();
        killTimer = setTimeout(() => child.kill(), STOP_GRACE_MS);
      });
      const finish = (exit: number | string) => {
        cancelled.dispose();
        clearTimeout(killTimer);
        resolve(exit);
      };
      const events = new LineSplitter((line) => reporter.line(line));
      child.stdin?.on("error", () => undefined);
      child.stdout?.setEncoding("utf8").on("data", (chunk: string) => events.push(chunk));
      child.stderr?.setEncoding("utf8").on("data", (chunk: string) => reporter.stderr(chunk));
      child.on("error", (error) => finish(error.message));
      child.on("close", (code, signal) => {
        events.end();
        finish(code ?? `The test runner was stopped (${signal}).`);
      });
    });
  }

  private async offerShell(
    request: vscode.TestRunRequest,
    needed: ReadonlyMap<string, number>,
  ): Promise<void> {
    const shells = [...needed.keys()];
    const actions = new Map(shells.map((shell) => [`Run with ${shell}`, shell]));
    const choice = await vscode.window.showInformationMessage(
      `${neededShells(needed).join(", and ")}. The setting tclLsp.testing.shell selects it.`,
      ...actions.keys(),
    );
    const shell = choice && actions.get(choice);
    if (shell) {
      const source = new vscode.CancellationTokenSource();
      await this.run(request, source.token, shell);
      source.dispose();
    }
  }
}

function testId(name: string, count: number): string {
  return count === 1 ? name : `${name}#${count}`;
}

/** Puts the events of one file's run on the panel. */
class FileReporter {
  private readonly errors: string[] = [];
  private readonly reported = new Map<string, number>();
  private fileError: string | undefined;

  constructor(
    private readonly controller: vscode.TestController,
    private readonly run: vscode.TestRun,
    private readonly file: vscode.TestItem,
    private readonly pending: Set<vscode.TestItem>,
    private readonly needed: Map<string, number>,
  ) {}

  line(line: string): void {
    const event = parseRunnerEvent(line);
    if (event) {
      this.event(event);
    } else {
      this.output(`${line}\n`);
    }
  }

  stderr(text: string): void {
    this.errors.push(text);
    this.output(text);
  }

  /** Why the run has no result for its remaining tests, if that is an error. */
  problem(exit: number | string): string | undefined {
    if (typeof exit === "string") {
      return exit;
    }
    if (this.fileError) {
      return this.fileError;
    }
    return exit > 1 ? this.errors.join("").trim() || "The tests could not be run." : undefined;
  }

  private event(event: RunnerEvent): void {
    switch (event.event) {
      case "start":
        if (event.version !== PROTOCOL_VERSION) {
          this.fileError = `The test runner answers in version ${event.version}, which this extension does not know.`;
        }
        this.output(
          `${this.file.label}: ${event.shell ?? "tclsh"} ${event.tclsh ?? ""}, ` +
            `Tcl ${event.tcl ?? "?"}, tcltest ${event.tcltest ?? "?"}\n`,
        );
        break;
      case "test":
        this.result(event);
        break;
      case "output":
        this.output(
          event.text.endsWith("\n") ? event.text : `${event.text}\n`,
          event.test ? this.file.children.get(event.test) : undefined,
        );
        break;
      case "fileEnd":
        this.fileError ??= event.error;
        this.output(
          `${this.file.label}: ${event.passed} passed, ${event.failed} failed, ${event.skipped} skipped\n`,
        );
        break;
    }
  }

  private result(event: TestResultEvent): void {
    const test = this.item(event);
    this.pending.delete(test);
    switch (event.status) {
      case "passed":
        this.run.passed(test, event.durationMs);
        break;
      case "failed":
        this.run.failed(test, this.messages(event, test), event.durationMs);
        break;
      case "skipped":
        this.run.skipped(test);
        if (event.needsShell) {
          this.needed.set(event.needsShell, (this.needed.get(event.needsShell) ?? 0) + 1);
        }
        if (event.constraints) {
          this.output(`${event.name} skipped: ${event.constraints}\n`, test);
        }
        break;
    }
  }

  /** The panel's item for a result. A computed name gets its item here. */
  private item(event: TestResultEvent): vscode.TestItem {
    const count = (this.reported.get(event.name) ?? 0) + 1;
    this.reported.set(event.name, count);
    const known =
      this.file.children.get(testId(event.name, count)) ?? this.file.children.get(event.name);
    if (known) {
      return known;
    }
    const item = this.controller.createTestItem(event.name, event.name, this.file.uri);
    item.description = event.description;
    if (event.line !== undefined) {
      item.range = new vscode.Range(event.line - 1, 0, event.line - 1, 0);
    }
    this.file.children.add(item);
    return item;
  }

  private messages(event: TestResultEvent, test: vscode.TestItem): vscode.TestMessage[] {
    const failures = event.failures?.length
      ? event.failures
      : [{ kind: "other", message: "The test failed." }];
    return failures.map((failure) => {
      const text = failure.errorInfo ? `${failure.message}\n${failure.errorInfo}` : failure.message;
      const message =
        failure.expected !== undefined && failure.actual !== undefined
          ? vscode.TestMessage.diff(text, failure.expected, failure.actual)
          : new vscode.TestMessage(text);
      if (test.uri && test.range) {
        message.location = new vscode.Location(test.uri, test.range.start);
      }
      return message;
    });
  }

  private output(text: string, test?: vscode.TestItem): void {
    this.run.appendOutput(text.replace(/\r?\n/g, "\r\n"), undefined, test);
  }
}
