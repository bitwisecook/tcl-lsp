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

//! `tcl_compiler::cfg_builder`'s moved tests (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use rustc_hash::{FxHashMap, FxHashSet};
pub(crate) use std::collections::{BTreeSet, HashMap};
pub(crate) use std::sync::Arc;
pub(crate) use tcl_compiler::cfg_builder::global_write_info::GlobalWriteInfo;
pub(crate) use tcl_compiler::cfg_builder::upvar_info::UpvarInfo;
pub(crate) use tcl_compiler::cfg_builder::*;
pub(crate) use tcl_compiler::command_binding::ModuleCommandBindings;
pub(crate) use tcl_compiler::command_binding::cfg::{
    Block, BlockId, CfgModule, Function, LoopNode, Terminator,
};
pub(crate) use tcl_compiler::command_binding::ir::{
    CommandBindingSite, CommandTokens, Module, Script, Statement,
};
pub(crate) use tcl_compiler::expr_ast::ExprNode;
pub(crate) use tcl_lexer::{Span, TokenType};
pub(crate) use tcl_registry::hooks::LoweringHookId;
pub(crate) use tcl_registry::{CommandRegistry, EffectiveRegistrySemantics, Traits};

mod cfg_lower;
mod execution_regions;
mod global_write_info;
mod tests;
mod upvar_info;
