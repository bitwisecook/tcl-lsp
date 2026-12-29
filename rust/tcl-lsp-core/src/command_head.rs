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

//! Which registry command a written head means at a position. Every editor
//! feature asks here, so an imported name gets what its qualified one gets.

use std::borrow::Cow;

use tcl_compiler::analyser::AnalysisResult;
use tcl_registry::{CommandRegistry, CommandSpec};

/// The spec `name` runs at byte `offset`, with the name it is registered
/// under: its own, or that of the command a `namespace import` in effect
/// there brings in (`test` after `namespace import ::tcltest::*`).
pub(crate) fn spec_at<'n, 'r>(
    registry: &'r CommandRegistry,
    name: &'n str,
    analysis: &AnalysisResult,
    offset: u32,
) -> Option<(Cow<'n, str>, &'r CommandSpec)> {
    if let Some(spec) = registry.get(name) {
        return Some((Cow::Borrowed(name), spec));
    }
    if name.contains("::") || analysis.namespace_imports.is_empty() {
        return None;
    }
    let here = crate::definition::namespace_context_at(
        &analysis.global_scope,
        offset,
        &analysis.namespace_overrides,
    );
    [here.as_str(), "::"].into_iter().find_map(|namespace| {
        if !crate::definition::import_may_hold(analysis, namespace, name, offset) {
            return None;
        }
        // The last import to run holds the name.
        analysis
            .namespace_imports
            .iter()
            .rev()
            .filter(|import| import.ns == namespace && import.range.end() <= offset)
            .find_map(|import| {
                let source =
                    tcl_cmd_core::namespace::imported_command_candidate(&import.pattern, name)?;
                let spec = registry.get(&source)?;
                Some((Cow::Owned(source), spec))
            })
    })
}
