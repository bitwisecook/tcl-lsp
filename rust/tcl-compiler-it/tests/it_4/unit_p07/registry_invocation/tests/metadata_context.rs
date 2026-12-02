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

//! Invocation metadata contexts: availability, generation and retained script ordinals.

use super::*;

#[test]
fn retained_script_metadata_keeps_actual_context_and_effective_ordinals() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let generation = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.1");
    for (source, argument, expected) in [
        (
            "trace add variable v write changed",
            4,
            tcl_registry::ScriptTiming::Deferred,
        ),
        (
            "trace remove variable v write changed",
            4,
            tcl_registry::ScriptTiming::ReferenceOnly,
        ),
        (
            "lsort -command compare {b a}",
            1,
            tcl_registry::ScriptTiming::SameInvocation,
        ),
        (
            "interp alias {} install {} trace add variable v write; install changed",
            4,
            tcl_registry::ScriptTiming::Deferred,
        ),
    ] {
        let tokens = last_source_tokens(source);
        let invocation = resolved_tokens_invocation_in_context(generation, &tokens)
            .expect("authentic selected invocation");
        let realm = tokens
            .source_binding
            .as_ref()
            .unwrap()
            .invocation_realm()
            .unwrap();
        assert_eq!(
            invocation.with_metadata_schema(
                generation.commands().facts(),
                generation.into(),
                realm,
                |selected| selected.authored_source_script_timing_at(argument)
            ),
            Some(expected),
            "{source}"
        );
        assert!(
            invocation
                .with_metadata_schema(
                    generation.commands().facts(),
                    foreign.into(),
                    realm,
                    |selected| { selected.authored_source_script_timing_at(argument) }
                )
                .is_none()
        );
    }
}
