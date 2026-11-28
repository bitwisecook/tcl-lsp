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

//! Moved from `tcl-compiler/src/optimiser` (item 264a).

mod branch_folding;
mod chain_fold;
mod closed_consumer;
mod closed_consumer_application;
mod code_sinking;
mod code_sinking_physical_condition_alias_veto_tests;
mod elimination;
mod elimination_source_purity;
mod elimination_source_reads;
mod end_offset;
mod expr_simplify;
mod helpers_expr_simplify;
mod helpers_spans;
mod manager;
mod method_barrier;
mod method_barrier_original_relation_tests;
mod original_report;
mod pass_context;
mod pattern_recognition;
mod propagation;
mod propagation_declared_body;
mod structure_elimination;
mod tail_call;
mod tail_call_original_tail_parser_purpose_tests;
mod tests;
mod unused_procs;
