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
import { BindingError, invoke } from "../js/index.mjs";

for (const path of process.argv.slice(2)) {
  const { operation, input } = JSON.parse(readFileSync(path, "utf8"));
  try {
    console.log(JSON.stringify({ version: 1, result: invoke(operation, input) }));
  } catch (error) {
    if (!(error instanceof BindingError)) throw error;
    console.log(JSON.stringify({ version: 1, error: { code: error.code, message: error.message } }));
  }
}
