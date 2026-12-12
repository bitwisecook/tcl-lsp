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

import { readFileSync } from "node:fs";
import { BindingError, invoke, type ReplayInput } from "../js/index.mjs";

type Request =
  | { operation: "monitor_policy"; input: string }
  | { operation: "estate_preview"; input: object }
  | { operation: "application_plan"; input: object }
  | { operation: "profile_replay"; input: ReplayInput }
  | { operation: "profile_disassemble"; input: string };

function dispatch(request: Request) {
  switch (request.operation) {
    case "monitor_policy":
      return invoke(request.operation, request.input);
    case "estate_preview":
      return invoke(request.operation, request.input);
    case "application_plan":
      return invoke(request.operation, request.input);
    case "profile_replay":
      return invoke(request.operation, request.input);
    case "profile_disassemble":
      return invoke(request.operation, request.input);
  }
}

for (const path of process.argv.slice(2)) {
  // This cast is for files made by prepare.py. Validate external JSON before using it as Request.
  const request = JSON.parse(readFileSync(path, "utf8")) as Request;
  try {
    console.log(JSON.stringify({ version: 1, result: dispatch(request) }));
  } catch (error) {
    if (!(error instanceof BindingError)) throw error;
    console.log(JSON.stringify({ version: 1, error: { code: error.code, message: error.message } }));
  }
}
