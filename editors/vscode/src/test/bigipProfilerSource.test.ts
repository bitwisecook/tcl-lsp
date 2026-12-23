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
import {
  canMatchProfilerSource,
  rebaseSourceRange,
  selectedProgramCounters,
} from "../bigipProfilerSource";
import { tclLanguageIdForPath } from "../languageIds";

suite("BIG-IP profiler source navigation", () => {
  test("matches source for files VS Code opens as iRules or Tcl", () => {
    for (const path of ["a.irul", "a.irule", "a.irules", "a.tcl"]) {
      assert.ok(canMatchProfilerSource(tclLanguageIdForPath(path) ?? ""), path);
    }
    assert.ok(!canMatchProfilerSource(tclLanguageIdForPath("bigip.conf") ?? ""));
  });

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
  test("returns all selected opcodes and follows only surviving ranges after edits", () => {
    const ranges = new Map([
      [0, { start: 10, end: 20 }],
      [2, { start: 10, end: 20 }],
      [4, { start: 20, end: 25 }],
      [6, { start: 29, end: 34 }],
    ]);
    assert.deepStrictEqual(selectedProgramCounters(ranges, [{ start: 18, end: 20 }]), [0, 2]);
    assert.deepStrictEqual(selectedProgramCounters(ranges, [{ start: 20, end: 20 }]), [4]);
    assert.deepStrictEqual(
      selectedProgramCounters(ranges, [
        { start: 17, end: 22 },
        { start: 29, end: 30 },
      ]),
      [0, 2, 4, 6],
    );

    const edits = [
      { rangeOffset: 29, rangeLength: 5, text: "" },
      { rangeOffset: 15, rangeLength: 1, text: "new" },
      { rangeOffset: 0, rangeLength: 0, text: "prefix" },
    ];
    for (const [pc, range] of ranges) {
      const shifted = rebaseSourceRange(range, edits);
      if (shifted) ranges.set(pc, shifted);
      else ranges.delete(pc);
    }
    assert.deepStrictEqual(selectedProgramCounters(ranges, [{ start: 21, end: 27 }]), [0, 2]);
    assert.deepStrictEqual(selectedProgramCounters(ranges, [{ start: 37, end: 38 }]), []);
  });
});
