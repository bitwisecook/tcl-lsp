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

/** Managed identity independent of the native REST or tmsh spelling. */
export interface ObjectId {
  authority: string;
  partition: string;
  kind: string;
  name: string;
}

/** Managed monitor expression. Branch on mode before reading quorum or monitor paths. */
export type MonitorPolicy =
  | { mode: "inherit" | "disabled" }
  | { mode: "all_of"; monitors: string[] }
  | { mode: "at_least"; minimum: number; monitors: string[] };

/** One planned estate change and the identities that must be ready first. */
export interface PlanStep {
  id: ObjectId;
  requires: ObjectId[];
  activation: boolean;
}

/** A plan step compared against the observed estate. The reason explains a blocked action. */
export type PreviewStep = PlanStep & {
  action: "create" | "update" | "already_satisfied" | "blocked";
  reason: string | null;
};

/** Candidate target and its share of traffic in basis points. */
export interface WeightedTarget {
  target: ObjectId;
  /** 10,000 basis points equals 100 percent. */
  basis_points: number;
}

/** Ordered canary or blue/green stages for a validated release manifest. */
export interface ApplicationPlan {
  application: string;
  blue_revision: string;
  green_revision: string;
  stages: Array<{
    stage: number;
    promotion: boolean;
    estate_revision: string;
    allocations: Record<string, { ingress: ObjectId; before: WeightedTarget[]; after: WeightedTarget[] }>;
    steps: PlanStep[];
  }>;
}

/** Scope and captured profiler text for one offline replay. */
export interface ReplayInput {
  virtual_path: string;
  rule: string;
  event: string;
  records: string;
  /** Records arrive newest first when true. The default is false. */
  newest_first?: boolean;
}

/** Frame order, observed opcodes, per-stack counts and capture diagnostics. */
export interface Replay {
  frames: unknown[];
  instructions: Array<{ opcode: string; parent: number; line: number }>;
  command_stacks: Array<{ stack: string[]; count: string }>;
  opcode_stacks: Array<{ stack: string[]; count: string }>;
  incomplete_events: number;
  malformed_lines: number[];
  unattributed_records: number;
  capture_notices: number[];
}

/** Settings for launching the local f5-query process. */
export interface Options {
  /** Absolute executable path or program on PATH. Defaults to `f5-query`. */
  executable?: string;
  /** Milliseconds allowed for the subprocess. Defaults to 30,000. */
  timeout?: number;
}

/** An operation rejected by the versioned protocol. Transport failures use ordinary errors. */
export class BindingError extends Error {
  /** Machine-readable rejection code. Inspect the inherited message for context. */
  readonly code: string;
  constructor(code: string, message: string);
}

/**
 * Parse the native monitor expression and return its managed policy.
 *
 * @example
 * ```ts
 * const answer = invoke("monitor_policy", "/Common/tcp");
 * if (answer.mode === "all_of") console.log(answer.monitors);
 * ```
 */
export function invoke(operation: "monitor_policy", input: string, options?: Options): MonitorPolicy;
/** Compare a manifest and optional observations to produce an ordered preview. */
export function invoke(operation: "estate_preview", input: object, options?: Options): PreviewStep[];
/** Validate and plan a release without applying any stage. */
export function invoke(operation: "application_plan", input: object, options?: Options): ApplicationPlan;
/** Replay captured profiler records for the supplied virtual, iRule, and event. */
export function invoke(operation: "profile_replay", input: ReplayInput, options?: Options): Replay;
/** Decode one captured bytecode record supplied as a JSON string. */
export function invoke(operation: "profile_disassemble", input: string, options?: Options): unknown;
