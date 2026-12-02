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

//! Moved from `tcl-compiler/src/command_binding/original_namespace_path.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_dialect::TclVersion;

fn analyse(source: &str, version: TclVersion) -> SourceCommandBindings {
    let context = tcl_registry::model::ingress::static_context_for(version.dialect_profile_name());
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        context.commands().facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..SourceAnalysisOptions::default()
        },
    )
}

/// The proved target of a call to `head` appended after `source`.
fn path_target(source: &str, head: &str, version: TclVersion) -> Option<String> {
    let full = format!("{source}; {head}");
    let bindings = analyse(&full, version);
    bindings
        .invocation_at_source(head, u32::try_from(full.rfind(head).unwrap()).unwrap())
        .proved_target()
        .map(|target| target.command.clone())
}

#[test]
fn original_namespace_path_keeps_whole_lists_and_existing_identities() {
    crate::install_surfaces();
    // naming.namespace.original-counted-path-transfer
    // docs/design/analysis/name-resolution-proofs/namespace-original-counted-path-transfer.md
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let source = "namespace eval A {proc only_a {} {}; proc both {} {}}; namespace eval B {proc both {} {}}; namespace path {::B ::A ::B}";
        assert_eq!(
            path_target(source, "only_a", version).as_deref(),
            Some("::A::only_a"),
            "{version:?}"
        );
        assert_eq!(
            path_target(source, "both", version).as_deref(),
            Some("::B::both"),
            "{version:?}: the first path element wins"
        );
        // The empty List is a reached clear operation, not a missing value.
        let cleared =
            "namespace eval A {proc only_a {} {}}; namespace path {::A}; namespace path {}";
        assert_ne!(
            path_target(cleared, "only_a", version).as_deref(),
            Some("::A::only_a"),
            "{version:?}"
        );
    }
}

#[test]
fn original_namespace_path_declines_missing_malformed_and_dynamic_elements() {
    crate::install_surfaces();
    // naming.namespace.original-counted-path-transfer
    // docs/design/analysis/name-resolution-proofs/namespace-original-counted-path-transfer.md
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        for source in [
            "namespace eval A {proc only_a {} {}}; namespace path {::A ::missing}",
            "namespace eval A {proc only_a {} {}}; namespace path $unknown",
            "namespace eval A {proc only_a {} {}}; namespace path \"{\"",
        ] {
            assert!(
                path_target(source, "only_a", version).is_none(),
                "{version:?}: {source}"
            );
        }
    }
}
