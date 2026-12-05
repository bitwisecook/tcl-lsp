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

//! `tcl_lowering::lowering`'s moved tests (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use std::collections::{HashMap, HashSet};
pub(crate) use tcl_binding::command_binding::ir::MethodKind;
pub(crate) use tcl_binding::command_binding::ir::{
    CommandBindingSite, CommandTokens, Module, Procedure, Script, Statement,
};
pub(crate) use tcl_binding::command_binding::{TrustedPackageLoader};
pub(crate) use tcl_binding::native::{RetainedSourceBodyInventory};
pub(crate) use tcl_binding::command_binding::{SourceAnalysisOptions, SourceCommandBindings};
pub(crate) use tcl_lexer::TokenType;
pub(crate) use tcl_lowering::lowering::*;
pub(crate) use tcl_model::alias::CommandAliasMap;
pub(crate) use tcl_registry::CommandRegistry;
pub(crate) use tcl_registry::events::IrulesExecutionContext;
pub(crate) use tcl_source::segment::SegmentedCommand;
pub(crate) use tcl_syntax::word_rules::WordValueRules;

mod authored_source_bodies;
mod body_cache_eligible_tests;
mod execution_regions;
mod hooks;
mod native_body_context_tests;
mod original_script_purpose_tests;
mod passive_metadata_tests;
mod source_body_syntax;
mod structured;
mod tests;

/// Selects one uniquely labelled authored method fixture through the public
/// inventory (the in-crate original is the `#[cfg(test)]`
/// `MethodInventory::unique_display`).
pub(crate) trait UniqueMethodDisplay {
    fn unique_display(
        &self,
        label: &str,
    ) -> Option<(
        tcl_binding::command_binding::ir::ProcedureId,
        &tcl_binding::command_binding::ir::MethodDef,
    )>;
}

impl UniqueMethodDisplay for tcl_binding::command_binding::ir::MethodInventory {
    fn unique_display(
        &self,
        label: &str,
    ) -> Option<(
        tcl_binding::command_binding::ir::ProcedureId,
        &tcl_binding::command_binding::ir::MethodDef,
    )> {
        let mut matches = self
            .into_iter()
            .filter(|(_, method)| method.reporting_label() == label);
        let (id, method) = matches.next()?;
        matches.next().is_none().then_some((*id, method))
    }
}
