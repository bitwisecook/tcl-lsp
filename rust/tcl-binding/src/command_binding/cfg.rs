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

//! The control-flow graph as binding fills it: [`tcl_ir::cfg`]'s types with
//! their facts slots holding [`BindingReceipts`]' records.

use crate::signature_scan::receipts::BindingReceipts;

pub use tcl_ir::cfg::{
    BlockId, BodyErrorContext, CompiledAt, ConditionOwner, InlineBodyErrorSite, RegionEntry,
};

/// [`tcl_ir::cfg::Block`] carrying binding's facts.
pub type Block = tcl_ir::cfg::Block<BindingReceipts>;
/// [`tcl_ir::cfg::BodyScript`] carrying binding's facts.
pub type BodyScript = tcl_ir::cfg::BodyScript<BindingReceipts>;
/// [`tcl_ir::cfg::CatchEnd`] carrying binding's facts.
pub type CatchEnd = tcl_ir::cfg::CatchEnd<BindingReceipts>;
/// [`tcl_ir::cfg::CfgModule`] carrying binding's facts.
pub type CfgModule = tcl_ir::cfg::CfgModule<BindingReceipts>;
/// [`tcl_ir::cfg::Function`] carrying binding's facts.
pub type Function = tcl_ir::cfg::Function<BindingReceipts>;
/// [`tcl_ir::cfg::LoopNode`] carrying binding's facts.
pub type LoopNode = tcl_ir::cfg::LoopNode<BindingReceipts>;
/// [`tcl_ir::cfg::Terminator`] carrying binding's facts.
pub type Terminator = tcl_ir::cfg::Terminator<BindingReceipts>;
