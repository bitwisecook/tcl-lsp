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

//! The analysis vocabulary (compiler split step 5): the types analysis
//! results are made of, below the analyser and binding. It holds no
//! algorithms.
//!
//! - [`analyses`]: the dataflow analyses' result records.
//! - [`bounded_set`]: the bounded small-set primitive behind the lattice
//!   carriers whose dedup is plain equality.
//! - [`completion`]: the completion-code lattice and the completion
//!   obligations a script body carries.
//! - [`input`]: what a driver supplies to an analysis: the resolved profile,
//!   availability and lexer configuration, the entry frame, the workspace
//!   source modules and the analyser's naming and recovery settings.
//! - [`procedure`]: procedure declaration records and [`procedure::ProcDef`].
//! - [`class_def`] and [`class_members`]: class declaration records,
//!   [`class_def::ClassDef`] and its members.
//! - [`receipts`]: the receipt parameter binding implements for the records
//!   that carry its proofs.
//! - [`scope`]: scope kinds, variable records and registry-defined symbols.
//! - [`declaration_records`]: namespace import, forget and export records
//!   and package preference declarations.
//! - [`diagnostic`]: the code fixes diagnostics offer and their safety.
//! - [`side_effects`]: what a command invocation reads and writes.
//! - [`target_contract`]: the target-family capabilities and operation
//!   legalisation contracts backends register.
//! - [`class_factories`]: the manufacturer layouts metaclasses publish and the
//!   workspace indices built from them.

pub mod alias;
pub mod analyses;
pub mod analysis_control;
pub mod bounded_set;
pub mod class_def;
pub mod class_factories;
pub mod class_members;
pub mod commit_state;
pub mod completion;
pub mod declaration_records;
pub mod diagnostic;
pub mod environment_ingress;
pub mod host_event;
pub mod input;
pub mod procedure;
pub mod receipts;
pub mod scope;
pub mod semantic_optimisation;
pub mod side_effects;
pub mod target_contract;
pub mod types;
