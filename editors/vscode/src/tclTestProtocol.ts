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
 * The runner's side of the test panel: its arguments, and the JSON lines it
 * answers with (`tcl test --json`). Free of the `vscode` API, so it is testable
 * outside an extension host.
 */

/** The shells a suite can need, as `tclLsp.testing.shell` spells them. */
export const TEST_SHELLS = ["tclsh", "tcltest", "wish", "tktest"] as const;

export type TestShell = (typeof TEST_SHELLS)[number];

export interface TestFailure {
  readonly kind: string;
  readonly message: string;
  readonly expected?: string;
  readonly actual?: string;
  readonly match?: string;
  readonly errorInfo?: string;
}

export interface TestResultEvent {
  readonly event: "test";
  readonly file: string;
  /** From 1. Absent when the test is not in the file that was run. */
  readonly line?: number;
  readonly name: string;
  readonly description?: string;
  readonly status: "passed" | "failed" | "skipped";
  readonly durationMs?: number;
  readonly constraints?: string;
  /** The shell with the C commands that this test was skipped for. */
  readonly needsShell?: string;
  readonly failures?: readonly TestFailure[];
}

export type RunnerEvent =
  | {
      readonly event: "start";
      readonly version: number;
      readonly shell?: string;
      readonly tclsh?: string;
      readonly tcl?: string;
      readonly tcltest?: string;
    }
  | { readonly event: "file"; readonly file: string }
  | TestResultEvent
  | {
      readonly event: "output";
      readonly file?: string;
      readonly test?: string;
      readonly stream?: "stdout" | "stderr";
      readonly text: string;
    }
  | {
      readonly event: "fileEnd";
      readonly file: string;
      readonly passed: number;
      readonly failed: number;
      readonly skipped: number;
      readonly error?: string;
    }
  | {
      readonly event: "end";
      readonly passed: number;
      readonly failed: number;
      readonly skipped: number;
    };

export const PROTOCOL_VERSION = 1;

/** Splits a stream into whole lines, whatever the chunks are. */
export class LineSplitter {
  private rest = "";

  constructor(private readonly onLine: (line: string) => void) {}

  push(chunk: string): void {
    const lines = (this.rest + chunk).split("\n");
    this.rest = lines.pop() ?? "";
    lines.forEach((line) => this.emit(line));
  }

  end(): void {
    this.emit(this.rest);
    this.rest = "";
  }

  private emit(line: string): void {
    const text = line.endsWith("\r") ? line.slice(0, -1) : line;
    if (text) {
      this.onLine(text);
    }
  }
}

/** The event on a line, or `undefined` for text that is not one. */
export function parseRunnerEvent(line: string): RunnerEvent | undefined {
  try {
    const value = JSON.parse(line) as RunnerEvent | null;
    return typeof value?.event === "string" ? value : undefined;
  } catch {
    return undefined;
  }
}

export interface RunnerOptions {
  readonly file: string;
  readonly cwd: string;
  /** The tests to run, or `undefined` for the whole file. */
  readonly names?: readonly string[];
  readonly shell: string;
  /** An executable that is used in place of `shell`. */
  readonly shellPath: string;
  /** Options for tcltest itself, such as `-constraints`. */
  readonly tcltestOptions: readonly string[];
}

/** Windows refuses a command line of more than 32,767 characters. */
const MAX_NAMES_LENGTH = 16_000;

export function runnerArguments(options: RunnerOptions): string[] {
  const shellPath = options.shellPath.trim();
  const args = ["--tcltest", "--json", "--stop-on-eof", "--cwd", options.cwd];
  args.push(...(shellPath ? ["--tclsh", shellPath] : ["--shell", options.shell]));
  const names = options.names ?? [];
  // A longer list runs the whole file, which has every wanted test too.
  if (names.reduce((length, name) => length + name.length + 10, 0) <= MAX_NAMES_LENGTH) {
    names.forEach((name) => args.push("--name", name));
  }
  args.push(options.file);
  if (options.tcltestOptions.length > 0) {
    args.push("--", ...options.tcltestOptions);
  }
  return args;
}

/** `12 tests need the tcltest shell`, per shell, for tests skipped for one. */
export function neededShells(counts: ReadonlyMap<string, number>): string[] {
  return [...counts].map(([shell, count]) =>
    count === 1 ? `1 test needs the ${shell} shell` : `${count} tests need the ${shell} shell`,
  );
}
