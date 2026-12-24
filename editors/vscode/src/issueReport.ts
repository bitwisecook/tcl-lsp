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
 * **Tcl: Generate Issue Report** — the server's `tcl-lsp.generateIssueReport`
 * for the active document and cursor, opened as an untitled Markdown buffer.
 *
 * The server writes the whole report, the text this buffer shows included, so
 * it reads the same as `tcl report FILE:LINE:COL` from the command line.
 * Platform-neutral: both the node and the browser entry register it with
 * their own way of reaching the server.
 */

import { env, Uri, window, workspace } from "vscode";
import type { TextEditor } from "vscode";

export const GENERATE_ISSUE_REPORT = "tcl-lsp.generateIssueReport";

const NEW_ISSUE_URL = "https://github.com/bitwisecook/tcl-lsp/issues/new?template=bug_report.md";

/** What the server answers: the report, its bundle, and what to tell the user. */
export interface IssueReport {
  markdown: string;
  bundle: Record<string, unknown>;
  notice: string;
}

/** The command's one argument. */
export interface IssueReportRequest {
  uri: string;
  position?: { line: number; character: number };
  includeLibraries: boolean;
}

/**
 * The active Tcl document at its cursor; without one, the first workspace
 * folder, which the server reports on without a file.
 */
export function issueReportRequest(
  editor: TextEditor | undefined,
  isTcl: (languageId: string) => boolean,
): IssueReportRequest | undefined {
  if (editor && isTcl(editor.document.languageId)) {
    const { line, character } = editor.selection.active;
    return {
      uri: editor.document.uri.toString(),
      position: { line, character },
      includeLibraries: false,
    };
  }
  const folder = workspace.workspaceFolders?.[0];
  return folder ? { uri: folder.uri.toString(), includeLibraries: false } : undefined;
}

/**
 * Ask the server for a report, open it, and say what it contains. Returns the
 * report, or undefined when there was nothing to report on.
 */
export async function generateIssueReport(
  send: (command: string, args: unknown[]) => Promise<unknown>,
  isTcl: (languageId: string) => boolean,
): Promise<IssueReport | undefined> {
  const request = issueReportRequest(window.activeTextEditor, isTcl);
  if (!request) {
    window.showWarningMessage("Open a Tcl file or folder to report on.");
    return undefined;
  }
  const report = (await send(GENERATE_ISSUE_REPORT, [request])) as IssueReport | null;
  if (!report?.markdown) {
    window.showWarningMessage("The Tcl language server could not build a report for this file.");
    return undefined;
  }
  const document = await workspace.openTextDocument({
    content: report.markdown,
    language: "markdown",
  });
  await window.showTextDocument(document, { preview: false });
  void window.showWarningMessage(report.notice, "Open New Issue").then((choice) => {
    if (choice) {
      void env.openExternal(Uri.parse(NEW_ISSUE_URL));
    }
  });
  return report;
}
