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

export type MonitorPolicy =
  | { mode: "inherit" | "disabled" }
  | { mode: "all_of"; monitors: string[] }
  | { mode: "at_least"; minimum: number; monitors: string[] };

export interface PlanStep {
  id: ObjectId;
  requires: ObjectId[];
  activation: boolean;
}

export type PreviewStep = PlanStep & {
  action: "create" | "update" | "already_satisfied" | "blocked";
  reason: string | null;
};

export interface WeightedTarget {
  target: ObjectId;
  basis_points: number;
}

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

export interface ReplayInput {
  virtual_path: string;
  rule: string;
  event: string;
  records: string;
  newest_first?: boolean;
}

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

export interface Options {
  executable?: string;
  timeout?: number;
}

export class BindingError extends Error {
  readonly code: string;
  constructor(code: string, message: string);
}

export function invoke(operation: "monitor_policy", input: string, options?: Options): MonitorPolicy;
export function invoke(operation: "estate_preview", input: object, options?: Options): PreviewStep[];
export function invoke(operation: "application_plan", input: object, options?: Options): ApplicationPlan;
export function invoke(operation: "profile_replay", input: ReplayInput, options?: Options): Replay;
export function invoke(operation: "profile_disassemble", input: string, options?: Options): unknown;
