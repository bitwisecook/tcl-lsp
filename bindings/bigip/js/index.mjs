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

import { spawnSync } from "node:child_process";

/** A rejected BIG-IP operation, with a stable code and diagnostic. */
export class BindingError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

/**
 * Execute an offline request using f5-query.
 * @param {string} operation Registered operation name.
 * @param {unknown} input Operation-specific data.
 * @param {{executable?: string, timeout?: number}} [options] Process settings.
 * @returns {unknown} Parsed result.
 */
export function invoke(operation, input, { executable = "f5-query", timeout = 30000 } = {}) {
  const run = spawnSync(executable, ["binding"], {
    input: JSON.stringify({ version: 1, operation, input }),
    encoding: "utf8",
    timeout,
    maxBuffer: 64 * 1024 * 1024,
  });
  if (run.error) throw run.error;
  if (run.status !== 0) throw new Error(run.stderr.trim() || "f5-query binding failed");
  const envelope = JSON.parse(run.stdout);
  if (envelope?.version !== 1 || ("result" in envelope) === ("error" in envelope)) {
    throw new Error("Invalid BIG-IP response envelope");
  }
  if (envelope.error) throw new BindingError(envelope.error.code, envelope.error.message);
  return envelope.result;
}
