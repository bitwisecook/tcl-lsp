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

import { explorerCoreScript } from "./compilerExplorerHtml";

interface CfgEdge {
  from_pc: number;
  to_pc: number;
  kind: "taken" | "fallthrough" | "goto";
  lane: number;
}

declare function drawOrthogonalEdges(
  container: HTMLElement,
  edges: {
    from: HTMLElement;
    to: HTMLElement;
    fromId: string;
    toId: string;
    kind: string;
    lane: number;
    label?: string;
  }[],
  options: {
    svgClass: string;
    edgeClass: string;
    edgeKindClass: string;
    arrowheadClass: string;
    arrowheadIdPrefix: string;
    markerKinds: string[];
    markerForEdge: (edge: { kind: string }) => string;
    gutter: {
      innerX: number;
      laneWidth: number;
      minX: number;
      anchorFromX: string;
      anchorToX: string;
      anchorFromY: string;
      anchorToY: string;
    };
    endpointSelector: string;
    endpointIdAttr: string;
  },
): void;

declare function acquireVsCodeApi(): {
  postMessage(message: { action: string; pc?: number }): void;
};

interface CountStack {
  stack: string[];
  count: string;
}

interface TraceFrame {
  frame: string;
  subject: string;
  parent: number | null;
  first_line: number;
  last_line: number | null;
  flow: string;
  tmm: string;
}

interface TimingRow {
  event: string;
  priority: string | null;
  executions: string | null;
  min_cycles: string | null;
  avg_cycles: string | null;
  max_cycles: string | null;
}

interface TimingObservation {
  timing: { events: TimingRow[]; warning?: string | null };
  execution_deltas: {
    event: string;
    priority: string | null;
    executions: string;
    elapsed_nanoseconds: string;
  }[];
}

export interface CapturedSourceRange {
  start_byte: number;
  end_byte: number;
  start_line: number;
  end_line: number;
}

interface Disassembly {
  source_available?: boolean;
  source_previews?: Record<string, string>;
  literal_hex: string[] | null;
  control_flow?: { blocks: { start_pc: number; end_pc: number }[]; edges: CfgEdge[] };
  instructions: {
    pc: number;
    opcode: number;
    mnemonic: string;
    operand_hex: string;
    operands: { kind: string; value: number }[];
    literal_index: number | null;
    target_pc: number | null;
    fallthrough_pc: number | null;
    source: CapturedSourceRange | null;
    executions: string | null;
  }[];
}

interface Attribution extends Disassembly {
  replay_unsupported: string[];
  exact: number;
  ambiguous: number;
  unmatched: number;
  incomplete: number;
  lines: { line: number; instructions: string }[];
  branches: {
    pc: number;
    line: number | null;
    target_pc: number;
    fallthrough_pc: number;
    taken: string;
    fallthrough: string;
  }[];
}

interface ReplayObservation {
  attribution?: Attribution;
  command_stacks: CountStack[];
  opcode_stacks: CountStack[];
  frames: TraceFrame[];
  instructions?: { opcode: string; parent: number; line: number }[];
  input_order: "oldest_first" | "newest_first";
  incomplete_events: number;
  malformed_lines: number[];
  unattributed_records: number;
  capture_notices: number[];
}

interface ConnectionLeg {
  client_address: string | null;
  client_port: number | null;
  server_address: string | null;
  server_port: number | null;
  bytes_in: string | null;
  bytes_out: string | null;
  packets_in: string | null;
  packets_out: string | null;
}

interface ConnectionObservation {
  warning?: string | null;
  connections: { client_side: ConnectionLeg; server_side: ConnectionLeg }[];
}

type Observation =
  | { kind: "timing"; data: TimingObservation }
  | { kind: "replay"; data: ReplayObservation }
  | { kind: "disassemble"; data: Disassembly }
  | { kind: "connections"; data: ConnectionObservation };

function runProfiler(): void {
  const vscode = acquireVsCodeApi();
  const status = document.getElementById("status")!;
  const content = document.getElementById("content")!;
  let latest: Observation | undefined;
  let unit: "command_stacks" | "opcode_stacks" = "command_stacks";
  let eventIndex = 0;
  let stepIndex = 0;
  const rates = new Map<string, number[]>();
  let selectedPcs = new Set<number>();
  let editedPcs = new Set<number>();
  let lostPcs = new Set<number>();
  let redrawCfg: (() => void) | undefined;
  let updateCfgSource: ((reveal: boolean) => boolean) | undefined;
  let updateSourceRows: ((reveal: boolean) => void) | undefined;
  const show = (value: string | number | null) => (value === null ? "—" : String(value));

  function table(headers: string[], rows: string[][]): HTMLTableElement {
    const table = document.createElement("table");
    const header = table.createTHead().insertRow();
    for (const value of headers) {
      const cell = document.createElement("th");
      cell.textContent = value;
      cell.scope = "col";
      header.append(cell);
    }
    const body = table.createTBody();
    for (const values of rows) {
      const row = body.insertRow();
      for (const value of values) {
        row.insertCell().textContent = value;
      }
    }
    return table;
  }

  function button(label: string, action: () => void): HTMLButtonElement {
    const control = document.createElement("button");
    control.type = "button";
    control.textContent = label;
    control.onclick = action;
    return control;
  }

  function paragraph(text: string): void {
    const line = document.createElement("p");
    line.textContent = text;
    content.append(line);
  }

  function sparkline(points: number[]): SVGSVGElement {
    const namespace = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(namespace, "svg");
    svg.setAttribute("viewBox", "0 0 120 34");
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", "Executions per second over the latest samples");
    const path = document.createElementNS(namespace, "polyline");
    const max = Math.max(1, ...points);
    path.setAttribute(
      "points",
      points
        .map(
          (point, index) =>
            `${2 + (116 * index) / Math.max(1, points.length - 1)},${32 - (30 * point) / max}`,
        )
        .join(" "),
    );
    svg.append(path);
    return svg;
  }

  function renderTiming(data: TimingObservation): void {
    if (data.timing.warning) {
      paragraph(data.timing.warning);
    }
    const output = table(
      [
        "Event",
        "Priority",
        "Executions",
        "Min cycles",
        "Average cycles",
        "Max cycles",
        "Executions/s",
      ],
      data.timing.events.map((row) => {
        const points = rates.get(JSON.stringify([row.event, row.priority])) ?? [];
        return [
          row.event,
          show(row.priority),
          show(row.executions),
          show(row.min_cycles),
          show(row.avg_cycles),
          show(row.max_cycles),
          points.at(-1)?.toFixed(2) ?? "—",
        ];
      }),
    );
    for (const [index, row] of data.timing.events.entries()) {
      const points = rates.get(JSON.stringify([row.event, row.priority]));
      if (points && points.length > 1) {
        output.tBodies[0].rows[index].lastElementChild?.append(sparkline(points));
      }
    }
    content.append(output);
  }

  interface Node {
    label: string;
    count: bigint;
    children: Map<string, Node>;
  }

  function flameGraph(stacks: CountStack[]): HTMLElement {
    const root: Node = { label: "", count: 0n, children: new Map() };
    for (const row of stacks) {
      if (!/^[0-9]+$/.test(row.count) || row.stack.length > 256) {
        continue;
      }
      const count = BigInt(row.count);
      root.count += count;
      let node = root;
      for (const label of row.stack) {
        let child = node.children.get(label);
        if (!child) {
          child = { label, count: 0n, children: new Map() };
          node.children.set(label, child);
        }
        child.count += count;
        node = child;
      }
    }
    const graph = document.createElement("section");
    graph.className = "flame";
    graph.setAttribute("aria-label", "Stack counts by frame");
    if (root.count === 0n) {
      graph.textContent = "No complete stacks in this capture.";
      return graph;
    }
    const rows: HTMLDivElement[] = [];
    const percent = (value: bigint) => Number((value * 100000n) / root.count) / 1000;
    function draw(parent: Node, depth: number, offset: bigint): void {
      for (const node of parent.children.values()) {
        if (!rows[depth]) {
          const row = document.createElement("div");
          row.className = "flame-row";
          rows.push(row);
        }
        const cell = document.createElement("div");
        cell.className = "flame-cell";
        cell.style.left = `${percent(offset)}%`;
        cell.style.width = `${percent(node.count)}%`;
        cell.style.setProperty("--depth", String(depth % 4));
        cell.title = `${node.label} · ${node.count} occurrences`;
        cell.textContent = `${node.label} · ${node.count}`;
        rows[depth].append(cell);
        draw(node, depth + 1, offset);
        offset += node.count;
      }
    }
    draw(root, 0, 0n);
    graph.append(...rows);
    return graph;
  }

  function renderReplay(data: ReplayObservation): void {
    const selector = document.createElement("div");
    for (const [kind, label] of [
      ["command_stacks", "VM commands"],
      ["opcode_stacks", "Opcodes"],
    ] as const) {
      const control = button(label, () => {
        unit = kind;
        render();
      });
      control.setAttribute("aria-pressed", String(unit === kind));
      selector.append(control);
    }
    content.append(selector, flameGraph(data[unit]));
    paragraph(
      `${data.incomplete_events} incomplete events · ${data.malformed_lines.length} malformed records · ${data.unattributed_records} unattributed records · ${data.capture_notices.length} capture notices`,
    );
    if (data.attribution) {
      renderAttribution(data.attribution);
      if (data.attribution.instructions) {
        renderDisassembly(data.attribution, false);
      }
      renderCfg(data.attribution, data.attribution.branches);
    }
    renderSequence(data);
  }

  function renderAttribution(data: Attribution): void {
    const title = document.createElement("h2");
    title.textContent = "Captured handler attribution";
    content.append(title);
    if (data.source_available) {
      const open = document.createElement("button");
      open.textContent = "Open captured handler";
      open.addEventListener("click", () => vscode.postMessage({ action: "source" }));
      content.append(open);
    }
    if (data.replay_unsupported?.length) {
      paragraph(
        `Execution counts are unavailable for replay with ${data.replay_unsupported.join(", ")}.`,
      );
    } else {
      paragraph(
        `${data.exact} exact · ${data.ambiguous} ambiguous · ${data.unmatched} unmatched · ${data.incomplete} incomplete events`,
      );
    }
    if (data.branches.length) {
      content.append(
        table(
          ["Handler line", "Branch PC", "Taken target", "Fall-through", "Taken share"],
          data.branches.map((branch) => {
            const taken = BigInt(branch.taken);
            const total = taken + BigInt(branch.fallthrough);
            const share = branchShare(taken, total);
            return [
              show(branch.line),
              show(branch.pc),
              `PC ${branch.target_pc} · ${branch.taken}`,
              `PC ${branch.fallthrough_pc} · ${branch.fallthrough}`,
              share,
            ];
          }),
        ),
      );
    }
    if (data.lines.length) {
      content.append(
        table(
          ["Handler line", "Mapped instruction executions"],
          data.lines.map((row) => [show(row.line), row.instructions]),
        ),
      );
    }
  }

  function branchShare(count: bigint, total: bigint): string {
    return total === 0n
      ? "—"
      : `${(Number((count * 1000n + total / 2n) / total) / 10).toFixed(1)}%`;
  }

  function literalText(hex: string | undefined): string | undefined {
    if (hex === "") return '""';
    const bytes = hex?.match(/^(?:[0-9a-f]{2}){1,120}$/i) && hex.match(/../g);
    return bytes
      ? JSON.stringify(
          new TextDecoder().decode(Uint8Array.from(bytes, (byte) => Number.parseInt(byte, 16))),
        )
      : undefined;
  }

  function revealRow(row: HTMLElement): void {
    const rect = row.getBoundingClientRect();
    if (rect.top < 0 || rect.bottom > window.innerHeight) {
      row.scrollIntoView({ block: "nearest" });
    }
  }

  function renderCfg(data: Disassembly, branches: Attribution["branches"] = []): void {
    const flow = data.control_flow;
    if (!flow) return;
    const details = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = "Control-flow graph";
    details.append(summary);
    content.append(details);

    details.addEventListener("toggle", () => {
      if (!details.open) return;
      if (redrawCfg) {
        redrawCfg();
        return;
      }
      const graph = document.createElement("div");
      graph.className = "profile-cfg";
      if (branches.length) {
        const note = document.createElement("p");
        note.textContent =
          "Arrow labels show percentages from uniquely resolved branch evaluations.";
        details.append(note);
      }
      details.append(graph);
      const terminalByBlock = new Map(
        flow.blocks.map(({ start_pc, end_pc }) => [start_pc, end_pc]),
      );
      const laneWidth = branches.length ? 46 : 8;
      const outerLane = flow.edges.reduce((max, edge) => Math.max(max, edge.lane), 0);
      const gutter = 24 + laneWidth * outerLane;
      graph.style.paddingInlineStart = `${gutter + (branches.length ? 26 : 12)}px`;
      const counters = new Map(branches.map((branch) => [branch.pc, branch]));
      const nodes = new Map<number, HTMLElement>();
      const branchBadges = new Map<number, HTMLElement>();
      const shownCommands = new Set<string>();
      for (const inst of data.instructions) {
        const range = inst.source;
        if (range) {
          const key = `${range.start_byte}:${range.end_byte}`;
          if (!shownCommands.has(key)) {
            shownCommands.add(key);
            const heading = document.createElement("div");
            heading.className = "profile-cfg-command";
            const preview = data.source_previews?.[key];
            heading.textContent = preview
              ? `Command (line ${range.start_line}): ${preview}`
              : `Command (line ${range.start_line})`;
            graph.append(heading);
          }
        }

        const row = document.createElement("div");
        row.className = "profile-cfg-instruction";
        row.dataset.pc = String(inst.pc);
        row.tabIndex = -1;
        nodes.set(inst.pc, row);
        const offset = document.createElement("span");
        offset.className = "profile-cfg-offset";
        offset.textContent = `(${inst.pc})`;
        row.append(offset, " ");
        if (data.source_available && range) {
          const opcode = button(inst.mnemonic, () =>
            vscode.postMessage({ action: "source", pc: inst.pc }),
          );
          opcode.className = "profile-cfg-link";
          row.append(opcode);
        } else {
          row.append(inst.mnemonic);
        }

        const operands = inst.operands.map(({ value }) => value);
        if (operands.length) {
          row.append(
            " ",
            operands
              .map((value) => (inst.target_pc !== null && value >= 0 ? `+${value}` : String(value)))
              .join(" "),
          );
        }
        if (inst.literal_index !== null) {
          const literal = literalText(data.literal_hex?.[inst.literal_index]);
          if (literal !== undefined) {
            const comment = document.createElement("span");
            comment.className = "profile-cfg-comment";
            comment.textContent = `  # ${literal}`;
            row.append(comment);
          }
        }
        if (inst.target_pc !== null) {
          const target = inst.target_pc;
          const comment = document.createElement("span");
          comment.className = "profile-cfg-comment";
          comment.append("  # ");
          const jump = button(`pc ${target}`, () => {
            const destination = nodes.get(target);
            destination?.focus();
            destination?.scrollIntoView({ block: "nearest" });
          });
          jump.className = "profile-cfg-link";
          comment.append(jump);
          if (inst.fallthrough_pc !== null) {
            comment.title = `Fall-through to pc ${inst.fallthrough_pc}`;
          }
          row.append(comment);
        }
        if (counters.has(inst.pc)) {
          const badge = document.createElement("span");
          badge.className = "source-change";
          badge.hidden = true;
          badge.title = "The displayed percentages apply to the captured source.";
          row.append(badge);
          branchBadges.set(inst.pc, badge);
        }
        graph.append(row);
      }
      const edges = flow.edges.flatMap((edge) => {
        const terminal = terminalByBlock.get(edge.from_pc);
        const from = terminal === undefined ? undefined : nodes.get(terminal);
        const to = nodes.get(edge.to_pc);
        if (!from || !to) return [];
        const branch = terminal === undefined ? undefined : counters.get(terminal);
        let label: string | undefined;
        if (branch && edge.kind !== "goto") {
          const taken = BigInt(branch.taken);
          const fallthrough = BigInt(branch.fallthrough);
          const total = taken + fallthrough;
          if (total > 0n) {
            label = branchShare(edge.kind === "taken" ? taken : fallthrough, total);
            from.setAttribute(
              "aria-description",
              `Taken ${branchShare(taken, total)}. Fall-through ${branchShare(fallthrough, total)}.`,
            );
          }
        }
        return [
          {
            from,
            to,
            fromId: String(terminal),
            toId: String(edge.to_pc),
            kind: edge.kind,
            lane: edge.lane,
            label,
          },
        ];
      });
      updateCfgSource = (reveal) => {
        let first: HTMLElement | undefined;
        for (const [pc, row] of nodes) {
          const selected = selectedPcs.has(pc);
          row.classList.toggle("source-selected", selected);
          if (selected) first ??= row;
        }
        if (reveal && details.open && first) {
          revealRow(first);
        }
        for (const [pc, badge] of branchBadges) {
          badge.textContent = lostPcs.has(pc) ? "Range lost" : editedPcs.has(pc) ? "Edited" : "";
          badge.hidden = !badge.textContent;
        }
        return details.open;
      };
      updateCfgSource(false);
      redrawCfg = () => {
        if (!details.open || typeof drawOrthogonalEdges !== "function") return;
        drawOrthogonalEdges(graph, edges, {
          svgClass: "profile-cfg-edges",
          edgeClass: "profile-cfg-edge",
          edgeKindClass: "profile-cfg-edge-",
          arrowheadClass: "profile-cfg-arrow",
          arrowheadIdPrefix: "profile-cfg-ah",
          markerKinds: ["taken", "fallthrough", "goto"],
          markerForEdge: (edge) => edge.kind,
          gutter: {
            innerX: gutter,
            laneWidth,
            minX: 4,
            anchorFromX: "left-of",
            anchorToX: "left-of",
            anchorFromY: "bottom",
            anchorToY: "top",
          },
          endpointSelector: ".profile-cfg-instruction[data-pc]",
          endpointIdAttr: "pc",
        });
      };
      redrawCfg();
    });
  }

  function renderDisassembly(data: Disassembly, expanded: boolean): void {
    const listing = document.createElement("details");
    listing.open = expanded || selectedPcs.size > 0;
    const summary = document.createElement("summary");
    summary.textContent = `Disassembly · ${data.instructions.length} instructions`;
    listing.append(summary);
    if (data.source_available) {
      listing.append(
        button("Link source file", () => vscode.postMessage({ action: "link-source" })),
      );
    }
    content.append(listing);
    const rows = new Map<number, { row: HTMLTableRowElement; badge: HTMLSpanElement }>();
    const selectionStatus = document.createElement("p");
    selectionStatus.setAttribute("role", "status");
    selectionStatus.hidden = true;
    listing.append(selectionStatus);

    updateSourceRows = (reveal) => {
      if (selectedPcs.size && reveal) {
        listing.open = true;
        populate();
      }
      selectionStatus.hidden = !selectedPcs.size && !editedPcs.size && !lostPcs.size;
      const labels = [];
      if (selectedPcs.size) labels.push(`${selectedPcs.size} matching opcodes`);
      if (editedPcs.size) labels.push(`${editedPcs.size} with edited source`);
      if (lostPcs.size) labels.push(`${lostPcs.size} with lost ranges`);
      selectionStatus.textContent = labels.join(" · ");
      let first: HTMLTableRowElement | undefined;
      for (const [pc, { row, badge }] of rows) {
        const selected = selectedPcs.has(pc);
        row.classList.toggle("source-selected", selected);
        if (selected) first ??= row;
        const label = lostPcs.has(pc) ? "Range lost" : editedPcs.has(pc) ? "Edited" : "";
        if (badge.textContent !== label) {
          badge.textContent = label;
          badge.hidden = !label;
          badge.title = lostPcs.has(pc)
            ? "Opens the original range in captured source."
            : "This opcode and its counts describe the captured source before edits.";
        }
      }
      if (reveal && first) {
        revealRow(first);
      }
    };

    function populate(): void {
      if (!listing.open || listing.querySelector("table")) {
        return;
      }
      const columns = ["PC", "Opcode", "Operands", "Successors", "Source", "Executions"];
      const grid = table(columns, []);
      grid.className = "disassembly";
      function jump(pc: number): void {
        const target = rows.get(pc)?.row;
        target?.focus();
        target?.scrollIntoView({ block: "center" });
      }
      for (const inst of data.instructions) {
        const row = grid.tBodies[0].insertRow();
        row.tabIndex = -1;
        row.setAttribute("aria-label", `PC ${inst.pc} ${inst.mnemonic}`);
        row.insertCell().textContent = String(inst.pc);
        const opcode = row.insertCell();
        opcode.title = `Opcode byte 0x${inst.opcode.toString(16).padStart(2, "0")}`;
        if (data.source_available && inst.source) {
          opcode.append(
            button(inst.mnemonic, () => vscode.postMessage({ action: "source", pc: inst.pc })),
          );
        } else {
          opcode.textContent = inst.mnemonic;
        }
        const operands = row.insertCell();
        operands.textContent =
          inst.operands.map(({ kind, value }) => `${kind} ${value}`).join(", ") || "—";
        if (inst.operand_hex) {
          operands.title = `Bytes ${inst.operand_hex}`;
        }
        if (inst.literal_index !== null) {
          const hex = data.literal_hex?.[inst.literal_index];
          const literal = document.createElement("span");
          literal.textContent = ` · literal ${inst.literal_index}`;
          const text = literalText(hex);
          if (text !== undefined) literal.textContent += ` ${text}`;
          operands.append(literal);
        }
        const targets = row.insertCell();
        if (inst.target_pc !== null) {
          const target = inst.target_pc;
          targets.append(button(`PC ${target}`, () => jump(target)));
        }
        if (inst.fallthrough_pc !== null) {
          const fallthrough = inst.fallthrough_pc;
          targets.append(button(`Fall-through ${fallthrough}`, () => jump(fallthrough)));
        }
        const source = row.insertCell();
        if (inst.source) {
          const range = inst.source;
          source.textContent =
            range.start_line === range.end_line
              ? `Line ${range.start_line}`
              : `Lines ${range.start_line}–${range.end_line}`;
          source.title = `UTF-8 bytes ${range.start_byte}–${range.end_byte} (end exclusive)`;
        } else {
          source.textContent = "—";
        }
        const badge = document.createElement("span");
        badge.className = "source-change";
        badge.hidden = true;
        source.append(badge);
        rows.set(inst.pc, { row, badge });
        row.insertCell().textContent = show(inst.executions);
      }
      listing.append(grid);
      updateSourceRows?.(false);
    }
    listing.addEventListener("toggle", populate);
    populate();
    updateSourceRows(false);
  }

  function renderSequence(data: ReplayObservation): void {
    interface TraceStep {
      label: string;
      line: number;
      depth: number;
    }
    const groups: { root: TraceFrame; steps: TraceStep[] }[] = [];
    const scope = new Map<number, { group: number; depth: number }>();
    for (const [index, frame] of data.frames.entries()) {
      if (frame.frame === "event" && frame.parent === null) {
        scope.set(index, { group: groups.length, depth: 0 });
        groups.push({ root: frame, steps: [] });
      } else if (frame.parent !== null) {
        const parent = scope.get(frame.parent);
        if (parent) {
          scope.set(index, { group: parent.group, depth: parent.depth + 1 });
        }
      }
      const position = scope.get(index);
      if (!position) {
        continue;
      }
      const { group, depth } = position;
      const label = `${frame.frame.replace(/_/g, " ")} · ${frame.subject}`;
      const missing = frame.last_line === null ? " · no recorded exit" : "";
      groups[group].steps.push({
        label: `Entry · ${label}${missing}`,
        depth,
        line: frame.first_line,
      });
      if (frame.last_line !== null) {
        groups[group].steps.push({ label: `Exit · ${label}`, depth, line: frame.last_line });
      }
    }
    for (const instruction of data.instructions ?? []) {
      const parent = scope.get(instruction.parent);
      if (parent) {
        groups[parent.group].steps.push({
          label: `Opcode · ${instruction.opcode}`,
          line: instruction.line,
          depth: parent.depth + 1,
        });
      }
    }

    if (!groups.length) {
      paragraph("No event occurrence could be reconstructed.");
      return;
    }
    const direction = data.input_order === "newest_first" ? -1 : 1;
    groups.sort((a, b) => direction * (a.root.first_line - b.root.first_line));
    const section = document.createElement("section");
    section.className = "replay-sequence";
    const title = document.createElement("h2");
    title.textContent = "Recorded event sequence";
    const label = document.createElement("label");
    const picker = document.createElement("select");
    label.className = "profiler-picker";
    label.append("Event occurrence", picker);
    for (const [index, { root }] of groups.entries()) {
      picker.add(
        new Option(
          `${root.subject} · line ${root.first_line} · TMM ${root.tmm} · ${root.flow}`,
          String(index),
        ),
      );
    }
    picker.selectedIndex = eventIndex;
    const position = document.createElement("p");
    position.setAttribute("role", "status");
    const list = document.createElement("ol");
    list.setAttribute("aria-label", "Trace records in replay order");
    const previous = button("Previous record", () => {
      stepIndex--;
      updateSteps();
    });
    const next = button("Next record", () => {
      stepIndex++;
      updateSteps();
    });
    function updateSteps(): void {
      const steps = groups[eventIndex].steps;
      previous.disabled = stepIndex === 0;
      next.disabled = stepIndex === steps.length - 1;
      position.textContent = `Record ${stepIndex + 1} of ${steps.length} · capture records`;
      const start = Math.max(0, Math.min(stepIndex - 4, steps.length - 9));
      list.start = start + 1;
      list.replaceChildren();
      for (const [offset, { label, line, depth }] of steps.slice(start, start + 9).entries()) {
        const row = document.createElement("li");
        if (start + offset === stepIndex) {
          row.setAttribute("aria-current", "step");
        }
        const lineNumber = document.createElement("span");
        lineNumber.textContent = `Line ${line}`;
        const occurrence = document.createElement("span");
        occurrence.style.setProperty("--frame-depth", String(Math.min(depth, 12)));
        occurrence.textContent = label;
        row.append(lineNumber, occurrence);
        list.append(row);
      }
    }
    function selectEvent(): void {
      groups[eventIndex].steps.sort((a, b) => direction * (a.line - b.line));
      updateSteps();
    }
    picker.onchange = () => {
      eventIndex = picker.selectedIndex;
      stepIndex = 0;
      selectEvent();
    };
    selectEvent();
    section.append(title, label, position, previous, next, list);
    content.append(section);
  }

  function renderConnections(data: ConnectionObservation): void {
    if (data.warning) {
      paragraph(data.warning);
    }
    if (!data.connections.length) {
      paragraph("No connections observed on this port.");
      return;
    }
    const endpoint = (address: string | null, port: number | null) =>
      address === null ? "—" : `${address.includes(":") ? `[${address}]` : address}:${show(port)}`;
    const select = document.createElement("select");
    const label = document.createElement("label");
    label.className = "profiler-picker";
    label.append("Connection ", select);
    const diagram = document.createElement("div");
    diagram.className = "connection-diagram";
    diagram.setAttribute("role", "group");
    diagram.setAttribute("aria-label", "Client, BIG-IP and backend connection");
    for (const [index, { client_side: front, server_side: back }] of data.connections.entries()) {
      select.add(
        new Option(
          `${index + 1}. ${endpoint(front.client_address, front.client_port)} → ${endpoint(back.server_address, back.server_port)}`,
          String(index),
        ),
      );
    }

    function actor(name: string, ...addresses: string[]): HTMLElement {
      const node = document.createElement("div");
      node.className = "connection-actor";
      const title = document.createElement("strong");
      title.textContent = name;
      node.append(title);
      for (const address of addresses) {
        const line = document.createElement("span");
        line.textContent = address;
        node.append(line);
      }
      return node;
    }

    function leg(name: string, traffic: ConnectionLeg, clientFacing: boolean): HTMLElement {
      const node = document.createElement("div");
      node.className = "connection-leg";
      const title = document.createElement("strong");
      title.textContent = name;
      node.append(title);
      for (const forward of [true, false]) {
        const incoming = forward === clientFacing;
        const row = document.createElement("div");
        row.className = "connection-direction";
        const text = document.createElement("span");
        text.textContent = `${show(incoming ? traffic.bytes_in : traffic.bytes_out)} bytes · ${show(incoming ? traffic.packets_in : traffic.packets_out)} packets`;
        const arrow = document.createElement("span");
        arrow.className = "connection-arrow";
        arrow.dataset.direction = forward ? "right" : "left";
        arrow.setAttribute("aria-hidden", "true");
        const direction = clientFacing
          ? forward
            ? "Client to BIG-IP"
            : "BIG-IP to client"
          : forward
            ? "BIG-IP to backend"
            : "Backend to BIG-IP";
        row.setAttribute("role", "group");
        row.setAttribute("aria-label", direction);
        row.append(text, arrow);
        node.append(row);
      }
      return node;
    }

    const updateDiagram = () => {
      const { client_side: front, server_side: back } = data.connections[select.selectedIndex];
      diagram.replaceChildren(
        actor("Client", endpoint(front.client_address, front.client_port)),
        leg("Client side", front, true),
        actor(
          "BIG-IP",
          `Listener ${endpoint(front.server_address, front.server_port)}`,
          `Server-side source ${endpoint(back.client_address, back.client_port)}`,
        ),
        leg("Server side", back, false),
        actor("Backend", endpoint(back.server_address, back.server_port)),
      );
    };
    select.onchange = updateDiagram;
    updateDiagram();
    content.append(label, diagram);
    paragraph(
      "Counters are cumulative for this connection. The API supplies no request timestamps.",
    );

    if (data.connections.length > 1) {
      content.append(
        table(
          ["Client", "BIG-IP listener", "BIG-IP server-side source", "Backend"],
          data.connections.map(({ client_side: front, server_side: back }) => [
            endpoint(front.client_address, front.client_port),
            endpoint(front.server_address, front.server_port),
            endpoint(back.client_address, back.client_port),
            endpoint(back.server_address, back.server_port),
          ]),
        ),
      );
    }
  }

  function render(): void {
    updateSourceRows = undefined;
    redrawCfg = undefined;
    updateCfgSource = undefined;
    content.replaceChildren();
    if (latest?.kind === "timing") {
      renderTiming(latest.data);
    } else if (latest?.kind === "replay") {
      renderReplay(latest.data);
    } else if (latest?.kind === "disassemble") {
      renderDisassembly(latest.data, true);
      renderCfg(latest.data);
    } else if (latest?.kind === "connections") {
      renderConnections(latest.data);
    }
  }

  window.addEventListener("resize", () => redrawCfg?.());
  for (const control of document.querySelectorAll<HTMLButtonElement>("[data-action]")) {
    control.onclick = () => vscode.postMessage({ action: control.dataset.action ?? "" });
  }
  window.addEventListener(
    "message",
    (
      event: MessageEvent<{
        reset?: boolean;
        status?: string;
        observation?: Observation;
        sourceSelection?: number[];
        editedSource?: number[];
        lostSource?: number[];
      }>,
    ) => {
      const {
        reset,
        status: state,
        observation,
        sourceSelection,
        editedSource,
        lostSource,
      } = event.data;
      if (reset) {
        latest = undefined;
        selectedPcs.clear();
        editedPcs.clear();
        lostPcs.clear();
        eventIndex = 0;
        stepIndex = 0;
        rates.clear();
        render();
      }
      if (sourceSelection) {
        const changed =
          sourceSelection.length !== selectedPcs.size ||
          sourceSelection.some((pc) => !selectedPcs.has(pc));
        if (changed) {
          selectedPcs = new Set(sourceSelection);
          updateSourceRows?.(!updateCfgSource?.(true));
        }
      }
      if (editedSource && lostSource) {
        editedPcs = new Set(editedSource);
        lostPcs = new Set(lostSource);
        updateSourceRows?.(false);
        updateCfgSource?.(false);
      }
      if (state) {
        status.textContent = state;
      }
      if (observation?.kind === "timing") {
        const updated = new Set<string>();
        for (const delta of observation.data.execution_deltas) {
          const key = JSON.stringify([delta.event, delta.priority]);
          const points = rates.get(key) ?? [];
          updated.add(key);
          points.push((Number(delta.executions) * 1e9) / Number(delta.elapsed_nanoseconds));
          rates.set(key, points.slice(-60));
        }
        for (const key of rates.keys()) {
          if (!updated.has(key)) {
            rates.delete(key);
          }
        }
      }
      if (observation) {
        latest = observation;
        render();
      }
    },
  );
}

export function profilerHtml(nonce: string): string {
  return `<!DOCTYPE html>
<html lang="en"><head><meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-${nonce}'; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>BIG-IP Profiler</title>
<style>
  body { margin: 20px; font-family: var(--vscode-font-family); color: var(--vscode-foreground); }
  nav { display: flex; flex-wrap: wrap; gap: 8px; padding-bottom: 12px; border-bottom: 1px solid var(--vscode-panel-border); }
  button { margin-right: 4px; padding: 5px 9px; color: var(--vscode-button-foreground); background: var(--vscode-button-background); border: 1px solid var(--vscode-button-border, transparent); }
  button:disabled { opacity: .5; }
  button[aria-pressed="true"], button:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 2px; }
  table { width: 100%; margin-top: 12px; border-collapse: collapse; }
  th, td { padding: 7px; text-align: left; border-bottom: 1px solid var(--vscode-panel-border); }
  td { font-variant-numeric: tabular-nums; }
  svg { display: inline-block; vertical-align: middle; width: 120px; height: 34px; padding-left: 8px; }
  polyline { fill: none; stroke: var(--vscode-charts-blue); stroke-width: 2; }
  .profiler-picker { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .profiler-picker select { max-width: 100%; color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, var(--vscode-panel-border)); padding: 5px 8px; }
  .connection-diagram { display: grid; grid-template-columns: repeat(5, minmax(125px, 1fr)); gap: 10px; align-items: center; overflow-x: auto; margin: 14px 0; padding: 8px 0; }
  .connection-actor, .connection-leg { display: grid; gap: 8px; padding: 10px; text-align: center; overflow-wrap: anywhere; }
  .connection-actor { border: 1px solid var(--vscode-panel-border); background: var(--vscode-editor-background); }
  .connection-direction { display: grid; gap: 3px; font-size: .9em; font-variant-numeric: tabular-nums; }
  .connection-arrow { display: flex; align-items: center; justify-content: flex-end; color: var(--vscode-charts-blue); }
  .connection-arrow[data-direction="left"] { flex-direction: row-reverse; color: var(--vscode-charts-green); }
  .connection-arrow::before { content: ""; flex: 1; border-top: 1px solid currentColor; }
  .connection-arrow::after { content: ""; border-block: 4px solid transparent; border-inline-start: 7px solid currentColor; }
  .connection-arrow[data-direction="left"]::after { transform: rotate(180deg); }
  details { margin: 16px 0; }
  summary { cursor: pointer; }
  .disassembly { font-family: var(--vscode-editor-font-family, monospace); }
  .disassembly th { position: sticky; top: 0; z-index: 1; background: var(--vscode-editor-background); }
  .disassembly .source-selected, .profile-cfg .source-selected { background: var(--vscode-editor-selectionBackground, #315377); }
  .profile-cfg { position: relative; min-width: max-content; margin: 12px 0; font: 13px/20px var(--vscode-editor-font-family, monospace); }
  .profile-cfg-instruction { padding: 1px 8px; min-height: 20px; white-space: pre; }
  .profile-cfg-offset { display: inline-block; min-width: 5ch; text-align: right; color: var(--vscode-editorLineNumber-foreground, var(--vscode-descriptionForeground)); }
  .profile-cfg-command, .profile-cfg-comment { color: var(--vscode-descriptionForeground); }
  .profile-cfg-command { padding: 4px 8px 0; white-space: pre; }
  .profile-cfg-link { padding: 0; margin: 0; border: 0; background: transparent; color: var(--vscode-textLink-foreground, #79baff); font: inherit; cursor: pointer; }
  .profile-cfg-link:hover { text-decoration: underline; }
  .profile-cfg-instruction:focus, .profile-cfg-instruction.oe-endpoint-highlight { outline: 1px solid var(--vscode-focusBorder); }
  .profile-cfg .profile-cfg-edges { position: absolute; inset: 0; width: auto; height: auto; padding: 0; overflow: visible; pointer-events: none; }
  .profile-cfg-edge { fill: none; stroke: var(--vscode-descriptionForeground); stroke-width: 1.5; pointer-events: stroke; }
  .profile-cfg .oe-edge-label { font: 600 11px var(--vscode-font-family, sans-serif); fill: var(--vscode-foreground); stroke: var(--vscode-sideBar-background, var(--vscode-editor-background)); stroke-width: 4; stroke-linejoin: round; paint-order: stroke; }
  .profile-cfg .oe-edge-label[data-edge-kind="taken"] { fill: var(--vscode-charts-green, #7bc783); }
  .profile-cfg .oe-edge-label[data-edge-kind="fallthrough"] { fill: var(--vscode-charts-blue, #79baff); }
  .profile-cfg-edge.highlighted { stroke-width: 3; }
  .profile-cfg-edge-taken { stroke: var(--vscode-charts-green, #7bc783); }
  .profile-cfg-edge-fallthrough { stroke: var(--vscode-charts-blue, #79baff); }
  .profile-cfg-arrow { fill: var(--vscode-descriptionForeground); }
  .profile-cfg-arrow-taken { fill: var(--vscode-charts-green, #7bc783); }
  .profile-cfg-arrow-fallthrough { fill: var(--vscode-charts-blue, #79baff); }
  .source-change { margin-inline-start: .65em; color: var(--vscode-editorWarning-foreground, #efb85c); }
  .disassembly tr:focus { outline: 1px solid var(--vscode-focusBorder); outline-offset: -1px; }
  .replay-sequence h2 { font-size: 1.15em; margin: 22px 0 10px; }
  .replay-sequence ol { padding-left: 34px; }
  .replay-sequence li { padding: 5px 8px; overflow-wrap: anywhere; }
  .replay-sequence li[aria-current="step"] { outline: 1px solid var(--vscode-focusBorder); background: var(--vscode-editor-background); }
  .replay-sequence li span:first-child { display: inline-block; min-width: 7em; color: var(--vscode-descriptionForeground); }
  .replay-sequence li span + span { margin-left: calc(var(--frame-depth) * 0.9em); }
  .flame { margin: 12px 0; }
  .flame-row { position: relative; height: 26px; }
  .flame-cell { position: absolute; box-sizing: border-box; height: 24px; padding: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; border: 1px solid var(--vscode-panel-border); background-color: hsl(calc(31 + var(--depth) * 18) 68% 63%); color: #201509; }
</style></head>
<body><nav aria-label="Profiler views">
<button data-action="timing">Observe timing</button>
<button data-action="connections">Read connections</button>
<button data-action="replay">Open trace</button>
<button data-action="disassemble">Open bytecode</button>
<button data-action="stop">Stop</button>
</nav><p id="status" role="status">Choose an observation or open a captured trace.</p><main id="content"></main>
${explorerCoreScript(nonce)}
<script nonce="${nonce}">(${runProfiler.toString()})();</script></body></html>`;
}
