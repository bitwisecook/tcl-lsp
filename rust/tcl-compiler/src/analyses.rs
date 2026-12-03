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
//! Analysis result records.
//!
//! The output structures the dataflow analyses produce for diagnostics,
//! codegen and the optimiser. The value lattice they compute over is
//! `tcl_values::lattice`; the algorithms live in their own modules (`sccp`,
//! `type_infer`, `taint`, …).

/// A branch whose condition was determined by SCCP.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstantBranch {
    /// CFG block name containing the branch.
    pub block: String,
    /// Condition expression text.
    pub condition: String,
    /// Constant-evaluated condition result.
    pub value: bool,
    /// Target block when condition is true.
    pub taken_target: String,
    /// Target block when condition is false.
    pub not_taken_target: String,
}

/// A dead store: a variable definition that is never read.
#[derive(Debug, Clone, PartialEq)]
pub struct DeadStore {
    /// CFG block name.
    pub block: String,
    /// Statement index within the block.
    pub statement_index: usize,
    /// Variable name.
    pub variable: String,
    /// SSA version of the dead definition.
    pub version: u32,
}

/// A variable read before it was set.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadBeforeSet {
    /// CFG block name.
    pub block: String,
    /// Statement index within the block.
    pub statement_index: usize,
    /// Variable name.
    pub variable: String,
}

/// An unused variable (defined but never read anywhere).
#[derive(Debug, Clone, PartialEq)]
pub struct UnusedVariable {
    /// CFG block name of the definition.
    pub block: String,
    /// Statement index within the block.
    pub statement_index: usize,
    /// Variable name.
    pub variable: String,
}
