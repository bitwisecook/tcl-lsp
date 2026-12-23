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

export interface SourceOffsets {
  start: number;
  end: number;
}

interface SourceEdit {
  rangeOffset: number;
  rangeLength: number;
  text: string;
}

// VS Code reports each edit against the previous document, in UTF-16 offsets.
export function rebaseSourceRange(
  range: SourceOffsets,
  editsDescending: readonly SourceEdit[],
): SourceOffsets | undefined {
  let { start, end } = range;
  for (const { rangeOffset: from, rangeLength, text } of editsDescending) {
    const to = from + rangeLength;
    const delta = text.length - rangeLength;
    if (to <= start) {
      start += delta;
      end += delta;
    } else if (from >= end) {
      continue;
    } else if (from < start || to > end || (from === start && to === end)) {
      return undefined;
    } else {
      end += delta;
    }
  }
  return { start, end };
}

export function selectedProgramCounters(
  ranges: ReadonlyMap<number, SourceOffsets>,
  selections: readonly SourceOffsets[],
): number[] {
  const pcs = [];
  for (const [pc, range] of ranges) {
    if (
      range.start < range.end &&
      selections.some(
        ({ start, end }) =>
          start < range.end && (start === end ? start >= range.start : end > range.start),
      )
    ) {
      pcs.push(pc);
    }
  }
  return pcs;
}

export function canMatchProfilerSource(languageId: string): boolean {
  return languageId === "tcl-irule" || languageId === "tcl";
}
