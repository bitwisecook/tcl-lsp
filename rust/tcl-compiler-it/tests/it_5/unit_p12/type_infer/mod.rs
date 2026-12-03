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

//! Moved from `tcl-compiler/src/type_infer` (item 264a).

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::command_binding::cfg::Block;
use tcl_compiler::command_binding::cfg::Function;
use tcl_compiler::sccp::SccpResult;
use tcl_compiler::ssa::Phi;
use tcl_compiler::ssa::SsaBlock;
use tcl_compiler::ssa::SsaFunction;
use tcl_compiler::ssa::SsaStatement;
use tcl_compiler::type_infer::*;
use tcl_compiler::types::Elements;
use tcl_compiler::types::TypeKind;
use tcl_compiler::types::TypeLattice;
use tcl_compiler::types::type_join;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::TclType;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_dialect::DialectProfile::find("tcl9.0").expect("native Tcl fixture"),
    )
}

mod container_elements;
mod definition_types;
mod expression_types;
mod propagation;
mod scope_alias_metadata_tests;
mod scope_aliases;
mod source_metadata;
