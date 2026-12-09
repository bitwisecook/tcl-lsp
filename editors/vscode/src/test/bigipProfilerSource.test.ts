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
import { rebaseSourceRange } from "../bigipProfilerSource";

suite("BIG-IP profiler source navigation", () => {
  test("tracks UTF-16 edits in descending prior-document order", () => {
    const range = { start: 10, end: 20 };
    const edits = [
      { rangeOffset: 20, rangeLength: 0, text: "after" },
      { rangeOffset: 17, rangeLength: 1, text: "😀" },
      { rangeOffset: 10, rangeLength: 3, text: "next" },
      { rangeOffset: 4, rangeLength: 0, text: "before" },
    ];
    assert.deepStrictEqual(rebaseSourceRange(range, edits), { start: 16, end: 28 });
  });

  test("does not retarget ranges deleted or replaced across a command boundary", () => {
    const range = { start: 10, end: 20 };
    for (const edit of [
      { rangeOffset: 10, rangeLength: 10, text: "" },
      { rangeOffset: 8, rangeLength: 4, text: "changed" },
      { rangeOffset: 18, rangeLength: 4, text: "changed" },
      { rangeOffset: 10, rangeLength: 10, text: "another command" },
    ]) {
      assert.strictEqual(rebaseSourceRange(range, [edit]), undefined);
    }
  });
});
