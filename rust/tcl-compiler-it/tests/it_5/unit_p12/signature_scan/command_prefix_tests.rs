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

//! Moved from `tcl-compiler/src/signature_scan/command_prefix.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::AppendedArity;
use tcl_registry::AppendedAritySet;
use tcl_registry::CommandRegistry;

fn trace_callback_arity(source: &str) -> tcl_registry::AppendedArity {
    let registry = CommandRegistry::build_default();
    let result = tcl_compiler::signature_scan::extract_signatures(source, registry.facts());
    let callbacks: Vec<_> = result
        .command_invocations
        .iter()
        .filter(|row| row.original_callback_prefix.is_some() && row.callback_arity.is_some())
        .collect();
    assert_eq!(callbacks.len(), 1);
    callbacks[0]
        .original_callback_prefix
        .as_ref()
        .unwrap()
        .appended_arity()
        .unwrap()
}

#[test]
fn source_aware_callback_resolution_preserves_execution_arity_alternatives() {
    crate::install_surfaces();
    assert_eq!(
        trace_callback_arity("trace add execution target enter callback\n"),
        AppendedArity::Exactly(2)
    );
    assert_eq!(
        trace_callback_arity("trace add execution target leave callback\n"),
        AppendedArity::Exactly(4)
    );
    assert_eq!(
        trace_callback_arity("trace add execution target {enter leave} callback\n"),
        AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&[2, 4]))
    );
}

#[test]
fn source_aware_callback_resolution_abstains_on_dynamic_and_malformed_lists() {
    crate::install_surfaces();
    assert_eq!(
        trace_callback_arity(
            "set operations {enter leave}\ntrace add execution target $operations callback\n"
        ),
        AppendedArity::Unknown
    );
    assert_eq!(
        trace_callback_arity("trace add execution target \"{enter\" callback\n"),
        AppendedArity::Unknown
    );
}
