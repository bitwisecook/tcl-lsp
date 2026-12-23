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

import flamegraph from "d3-flame-graph";
import { select } from "d3-selection";

function renderCountFlame(element, stacks) {
  const branch = (name) => ({ name, count: 0n, own: 0n, children: new Map() });
  const root = branch("All stacks");
  let depth = 0;
  for (const { count: raw, stack } of stacks) {
    if (!/^[0-9]{1,20}$/.test(raw) || stack.length === 0 || stack.length > 256) continue;
    const count = BigInt(raw);
    if (count === 0n) continue;
    depth = Math.max(depth, stack.length);
    root.count += count;
    let node = root;
    for (const label of stack) {
      if (!node.children.has(label)) node.children.set(label, branch(label));
      node = node.children.get(label);
      node.count += count;
    }
    node.own += count;
  }
  if (root.count === 0n) {
    element.textContent = "No complete stacks in this capture.";
    return;
  }
  const total = Number(root.count);
  const toFrame = (node) => ({
    name: `${node.name} · ${node.count}`,
    value: Number(node.own) / total,
    children: [...node.children.values()].map(toFrame),
  });
  const singleRoot = root.children.size === 1;
  const tree = singleRoot ? root.children.values().next().value : root;
  const cellHeight = 24;
  const chart = flamegraph()
    .width(Math.max(1, element.clientWidth))
    .height((depth + Number(!singleRoot)) * cellHeight)
    .cellHeight(cellHeight)
    .minFrameSize(1)
    .transitionDuration(0)
    .selfValue(true)
    .tooltip(null)
    .label((frame) => `${frame.data.name} occurrences`);
  select(element).datum(toFrame(tree)).call(chart);
  return () => chart.width(Math.max(1, element.clientWidth)).update();
}

globalThis.renderBigipCountFlame = renderCountFlame;
