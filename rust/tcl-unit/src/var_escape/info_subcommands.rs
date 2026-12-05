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

//! Fixed Tcl 9.0 original-source fixtures for introspection tests.

#[cfg(test)]
pub(crate) fn original_info_invocation(
    source: &str,
) -> Option<tcl_binding::registry_invocation::ResolvedStatementInvocation> {
    let context = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let registry = context.commands();
    let unit = crate::compilation_unit::CompilationUnit::build_for_profile(
        source,
        registry.facts(),
        false,
        context
            .commands()
            .facts()
            .profile()
            .expect("fixture context retains its selected Tcl profile"),
    );
    let metadata = tcl_binding::registry_invocation::InvocationMetadataContext::for_module(
        registry.facts(),
        &unit.ir_module,
    )?;
    tcl_binding::registry_invocation::resolved_statement_invocation_with_metadata_context(
        registry.facts(),
        Some(metadata),
        unit.ir_module.top_level.statements.first()?,
    )
}

#[cfg(test)]
pub const FRAME_INSPECTING_SUBCOMMANDS: &[&str] = &[
    "level",
    "frame",
    "vars",
    "locals",
    "coroutine",
    "errorstack",
];
#[cfg(test)]
pub const INTERPRETER_GLOBAL_SUBCOMMANDS: &[&str] = &[
    "body",
    "args",
    "default",
    "commands",
    "procs",
    "class",
    "functions",
    "cmdtype",
    "patchlevel",
    "tclversion",
    "nameofexecutable",
    "sharedlibextension",
    "library",
    "hostname",
    "script",
    "cmdcount",
    "complete",
    "cancel",
    "loaded",
    "object",
    "constant",
    "constants",
    "consts",
    "globals",
    "exists",
];
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_and_safe_sets_are_disjoint() {
        for f in FRAME_INSPECTING_SUBCOMMANDS {
            assert!(
                !INTERPRETER_GLOBAL_SUBCOMMANDS.contains(f),
                "{f} appears in both sets"
            );
        }
    }
}
