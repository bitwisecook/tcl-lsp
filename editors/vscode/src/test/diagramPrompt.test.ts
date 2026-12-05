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

// tcl-lsp — diagram prompt contract test.

import * as assert from "assert";
import { buildDiagramPrompt } from "../chat/commands/diagram";

suite("Diagram prompt contract", () => {
  test("preserves the complete tcl-diagram payload shape for the model", () => {
    const payload = {
      events: [
        {
          name: "HTTP_REQUEST",
          priority: 400,
          multiplicity: "once",
          flow: [
            {
              kind: "if",
              branches: [{ condition: "path == /", body: [{ kind: "action", label: "pool web" }] }],
            },
          ],
        },
      ],
      procedures: [
        {
          name: "helper",
          params: ["request"],
          flow: [{ kind: "return", value: "request" }],
        },
      ],
    };
    const serialized = JSON.stringify(payload, null, 2);
    const prompt = buildDiagramPrompt("when HTTP_REQUEST { helper $r }", serialized, "");

    assert.ok(prompt.includes("## Structured flow data (authoritative"));
    assert.ok(prompt.includes(serialized), "prompt must embed the exact structured JSON payload");
    assert.ok(prompt.includes('"priority": 400'));
    assert.ok(prompt.includes('"multiplicity": "once"'));
    assert.ok(prompt.includes('"procedures": ['));
    assert.ok(prompt.includes('"params": [\n        "request"\n      ]'));
    assert.ok(prompt.includes('"branches": ['));
  });
});
