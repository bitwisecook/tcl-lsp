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
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { activate, getDocUri, scaledTimeout, sleep } from "./helper";
import {
  LineSplitter,
  neededShells,
  parseRunnerEvent,
  runnerArguments,
  RunnerOptions,
  TEST_SHELLS,
} from "../tclTestProtocol";
import { TestPanel } from "../tclTests";

suite("Test runner protocol", () => {
  const options: RunnerOptions = {
    file: "/w/a.test",
    cwd: "/w",
    shell: "tcltest",
    shellPath: "",
    tcltestOptions: [],
  };
  const common = ["--tcltest", "--json", "--stop-on-eof", "--cwd", "/w"];

  test("arguments name the shell, the tests and tcltest's own options", () => {
    assert.deepStrictEqual(
      runnerArguments({ ...options, names: ["a b"], tcltestOptions: ["-verbose", "p"] }),
      [...common, "--shell", "tcltest", "--name", "a b", "/w/a.test", "--", "-verbose", "p"],
    );
    assert.deepStrictEqual(runnerArguments({ ...options, shellPath: " /opt/tclsh9.0 " }), [
      ...common,
      "--tclsh",
      "/opt/tclsh9.0",
      "/w/a.test",
    ]);
  });

  test("a list of names that is too long runs the whole file", () => {
    const names = Array.from({ length: 4000 }, (_, i) => `long-${i}`);
    assert.ok(!runnerArguments({ ...options, names }).includes("--name"));
  });

  test("lines are whole whatever the chunks are", () => {
    const lines: string[] = [];
    const splitter = new LineSplitter((line) => lines.push(line));
    ['{"event":', '"file"}\r\n\n{"ev', 'ent":"end"}\nrest'].forEach((chunk) =>
      splitter.push(chunk),
    );
    splitter.end();
    assert.deepStrictEqual(lines, ['{"event":"file"}', '{"event":"end"}', "rest"]);
  });

  test("text that is not an event is told apart", () => {
    assert.strictEqual(parseRunnerEvent('{"event":"end","passed":1}')?.event, "end");
    for (const text of ["plain", "12", "null", '{"a":1}']) {
      assert.strictEqual(parseRunnerEvent(text), undefined);
    }
  });

  test("the setting offers the shells that the runner knows", () => {
    const manifest = JSON.parse(
      fs.readFileSync(path.resolve(__dirname, "../../package.json"), "utf8"),
    ) as { contributes: { configuration: { properties: Record<string, { enum?: string[] }> }[] } };
    const setting = manifest.contributes.configuration
      .map((section) => section.properties["tclLsp.testing.shell"])
      .find((property) => property);
    assert.deepStrictEqual(setting?.enum, [...TEST_SHELLS]);
    assert.deepStrictEqual(neededShells(new Map([["tcltest", 12]])), [
      "12 tests need the tcltest shell",
    ]);
  });
});

suite("Test panel", () => {
  const uri = getDocUri("tcltestPanel.test");
  let controller: vscode.TestController;

  function names(): string[] {
    const found: string[] = [];
    controller.items.get(uri.toString())?.children.forEach((test) => found.push(test.label));
    return found;
  }

  async function until(what: string, done: () => boolean): Promise<void> {
    const deadline = Date.now() + scaledTimeout(20_000);
    while (!done()) {
      assert.ok(Date.now() < deadline, `timed out waiting for ${what}: ${names().join(", ")}`);
      await sleep(50);
    }
  }

  suiteSetup(async () => {
    await activate(uri);
    const extension = vscode.extensions.getExtension("bitwisecook.tcl-lsp");
    controller = (extension?.exports as { testController: vscode.TestController }).testController;
    await until("the listed tests", () => names().length >= 3);
  });

  test("lists the tests of an open file with their places", () => {
    const listed = names().filter((name) => name.startsWith("panel-1."));
    assert.deepStrictEqual(listed, ["panel-1.1", "panel-1.2", "panel-1.3"]);
    const test = controller.items.get(uri.toString())?.children.get("panel-1.1");
    assert.strictEqual(test?.description, "doubles a number");
    assert.deepStrictEqual(test?.range?.start, new vscode.Position(5, 5));
    assert.strictEqual(test?.range?.end.line, 7);
  });

  test("follows an unsaved edit", async () => {
    const document = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(document);
    await editor.edit((edit) => edit.insert(new vscode.Position(4, 0), "test new-1 {} {} {}\n"));
    await until("the new test", () => names().includes("new-1"));
    await vscode.commands.executeCommand("undo");
    await until("the undone test", () => !names().includes("new-1"));
    assert.strictEqual(document.isDirty, false);
  });
});

/** A stand-in for `tcl-lsp-server --tcltest`: it records its arguments and prints lines. */
suite("Test panel runs", () => {
  const uri = getDocUri("tcltestPanel.test");
  const listed = ["panel-1.1", "panel-1.2", "panel-1.3"].map((name, index) => {
    const line = 5 + index * 4;
    const range = { start: { line, character: 5 }, end: { line: line + 2, character: 1 } };
    return { name, description: null, range, selectionRange: range };
  });
  let directory: string;
  let panel: TestPanel;
  let results: string[];
  let output: string;
  /** The stop button of the run. */
  let stop: vscode.CancellationTokenSource;

  function runner(script: string): string {
    const file = path.join(directory, `runner-${Date.now()}-${Math.random()}`);
    const header = `#!/bin/sh\nprintf '%s\\n' "$@" > '${directory}/arguments'\n`;
    fs.writeFileSync(file, header + script, { mode: 0o755 });
    return file;
  }

  function printing(events: object[], exit: number): string {
    const lines = events.map((event) => JSON.stringify(event)).join("\n");
    return `cat <<'JSON'\n${lines}\nJSON\nexit ${exit}\n`;
  }

  function open(script: string): vscode.TestItem {
    const client = { sendRequest: async () => listed } as unknown as LanguageClient;
    panel = new TestPanel(client, runner(script), `tclTests-${Math.random()}`);
    const file = panel.controller.createTestItem(uri.toString(), "tcltestPanel.test", uri);
    file.canResolveChildren = true;
    panel.controller.items.add(file);
    results = [];
    output = "";
    stop = new vscode.CancellationTokenSource();
    const record = (state: string) => (test: vscode.TestItem, detail?: unknown) => {
      const messages = Array.isArray(detail) ? (detail as vscode.TestMessage[]) : [];
      const diff = messages.map((m) => ` ${m.expectedOutput}/${m.actualOutput}`).join("");
      results.push(`${state} ${test.label}${diff}`);
    };
    panel.controller.createTestRun = () =>
      ({
        token: stop.token,
        enqueued: () => undefined,
        started: () => undefined,
        passed: record("passed"),
        failed: record("failed"),
        skipped: record("skipped"),
        errored: record("errored"),
        appendOutput: (text: string) => (output += text),
        end: () => results.push("end"),
      }) as unknown as vscode.TestRun;
    return file;
  }

  function argumentsOfRunner(): string[] {
    return fs.readFileSync(path.join(directory, "arguments"), "utf8").trimEnd().split("\n");
  }

  const never = new vscode.CancellationTokenSource().token;

  suiteSetup(() => {
    directory = fs.mkdtempSync(path.join(os.tmpdir(), "tcl-test-panel-"));
  });
  suiteTeardown(() => fs.rmSync(directory, { recursive: true, force: true }));
  teardown(() => panel.dispose());

  test("shows each result of a file, computed names too", async () => {
    const result = { event: "test", file: uri.fsPath, durationMs: 0.3 };
    const file = open(
      printing(
        [
          { event: "start", version: 1, shell: "tclsh", tclsh: "/t", tcl: "9.0.3", tcltest: "2.5" },
          { ...result, line: 6, name: "panel-1.1", description: "", status: "passed" },
          {
            ...result,
            line: 10,
            name: "panel-1.2",
            description: "",
            status: "failed",
            failures: [{ kind: "result", message: "wrong", expected: "9", actual: "8" }],
          },
          {
            ...result,
            line: 14,
            name: "panel-1.3",
            description: "",
            status: "skipped",
            constraints: "neverTrue",
          },
          { ...result, line: 19, name: "panel-2.1", description: "", status: "passed" },
          { event: "fileEnd", file: uri.fsPath, passed: 2, failed: 1, skipped: 1 },
          { event: "end", passed: 2, failed: 1, skipped: 1 },
        ],
        1,
      ),
    );
    await panel.run(new vscode.TestRunRequest([file]), never);
    assert.deepStrictEqual(results, [
      "passed panel-1.1",
      "failed panel-1.2 9/8",
      "skipped panel-1.3",
      "passed panel-2.1",
      "end",
    ]);
    assert.strictEqual(file.children.get("panel-2.1")?.range?.start.line, 18);
    assert.ok(output.includes("Tcl 9.0.3"), output);
    assert.ok(!argumentsOfRunner().includes("--name"));
  });

  test("runs one test by its name", async () => {
    const file = open(printing([{ event: "end", passed: 0, failed: 0, skipped: 0 }], 0));
    await panel.controller.resolveHandler?.(file);
    const test = file.children.get("panel-1.2");
    assert.ok(test);
    await panel.run(new vscode.TestRunRequest([test]), never);
    const args = argumentsOfRunner();
    assert.strictEqual(args[args.indexOf("--name") + 1], "panel-1.2");
    assert.strictEqual(args.filter((arg) => arg === "--name").length, 1);
    assert.deepStrictEqual(results, ["skipped panel-1.2", "end"]);
  });

  test("offers to run again with the shell that skipped tests need", async () => {
    const skipped = {
      event: "test",
      file: uri.fsPath,
      line: 14,
      name: "panel-1.3",
      description: "",
      status: "skipped",
      durationMs: 0,
      constraints: "testobj",
      needsShell: "tcltest",
    };
    const lines = printing([skipped, { event: "end", passed: 0, failed: 0, skipped: 1 }], 0);
    // The second run waits for the stop button.
    const file = open(`case "$*" in *"--shell tcltest"*) cat > /dev/null;; esac\n${lines}`);
    const show = vscode.window.showInformationMessage;
    let offered: string[] = [];
    const again = new Promise<void>((resolve) => {
      const recorded = panel.controller.createTestRun;
      panel.controller.createTestRun = (request) => {
        const run = recorded(request);
        if (offered.length > 0) {
          setTimeout(() => stop.cancel(), 300);
          run.end = resolve;
        }
        return run;
      };
    });
    vscode.window.showInformationMessage = (async (message: string, action: string) => {
      offered = [message, action];
      return action;
    }) as unknown as typeof show;
    try {
      await panel.run(new vscode.TestRunRequest([file]), never);
      await again;
    } finally {
      vscode.window.showInformationMessage = show;
    }
    assert.strictEqual(offered[1], "Run with tcltest");
    assert.ok(offered[0].startsWith("1 "), offered[0]);
    const args = argumentsOfRunner();
    assert.strictEqual(args[args.indexOf("--shell") + 1], "tcltest");
  });

  test("shows why a file could not run", async () => {
    const file = open("echo 'no tclsh was found' >&2\nexit 2\n");
    await panel.run(new vscode.TestRunRequest([file]), never);
    assert.deepStrictEqual(results.slice(0, 2), ["errored tcltestPanel.test", "errored panel-1.1"]);
    assert.ok(output.includes("no tclsh was found"));
  });

  test("cancels a run by closing the input of the runner", async () => {
    const file = open("cat > /dev/null\necho stopped\nexit 1\n");
    const source = new vscode.CancellationTokenSource();
    setTimeout(() => source.cancel(), 300);
    await panel.run(new vscode.TestRunRequest([file]), source.token);
    assert.ok(output.includes("stopped"), "the runner was killed before it could stop its shell");
    assert.deepStrictEqual(results, [
      "skipped panel-1.1",
      "skipped panel-1.2",
      "skipped panel-1.3",
      "end",
    ]);
  });
});
