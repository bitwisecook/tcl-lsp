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
//! Builtins that a callback the walk did not follow may have replaced.

use super::{ModuleCommandMutations, RetainedSourceModuleBindings};

impl RetainedSourceModuleBindings {
    /// Whether a command written in `span` names a builtin that this module
    /// rebinds somewhere, at a point an unfollowed callback may have reached.
    ///
    /// `lsort -command`, `after` and a trace run code of the document that the
    /// walk does not place, and that code may be what renames `string`.
    #[must_use]
    pub fn callback_may_replace_a_builtin_in(
        &self,
        span: tcl_lexer::Span,
        mutations: &ModuleCommandMutations,
    ) -> bool {
        let bindings = &self.positioned;
        bindings
            .dispatch_points
            .range(span.start()..span.end())
            .flat_map(|(_, indexes)| indexes)
            .map(|index| &bindings.points[*index])
            .filter(|point| point.state.unclosed_command_world)
            .any(|point| {
                point
                    .original_dispatch_binding()
                    .targets
                    .iter()
                    .any(|target| {
                        target
                            .registry_identity()
                            .is_some_and(|name| !mutations.observed_binding_is_the_builtin(name))
                    })
            })
    }
}
