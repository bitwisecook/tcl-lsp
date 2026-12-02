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

//! Moved from `tcl-compiler/src/signature_scan/mod.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::signature_scan::types::SignatureCommandInvocation;
use tcl_compiler::signature_scan::types::SignatureScanResult;
use tcl_compiler::signature_scan::*;
use tcl_registry::CommandRegistry;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;

fn inventory(
    source: &str,
    config: tcl_lexer::LexerConfig,
    dialect: tcl_native_model::InvocationDialect,
    registry: &CommandRegistry,
) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

fn callback(result: &SignatureScanResult) -> &SignatureCommandInvocation {
    result
        .command_invocations
        .iter()
        .find(|invocation| invocation.callback_arity.is_some())
        .unwrap()
}

#[test]
fn original_callback_scan_respects_selected_installer_moves_and_terminal_barriers() {
    crate::install_surfaces();
    // naming.callback.lookup-scope-owner
    // docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::context_for_profile(profile);
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    for (source, expected) in [
        (
            "rename lsort sorter; sorter -command {::cmp fixed} {b a}",
            true,
        ),
        (
            "interp alias {} sorter {} lsort; sorter -command {::cmp fixed} {b a}",
            true,
        ),
        (
            "proc lsort args {}; lsort -command {::cmp fixed} {b a}",
            false,
        ),
        ("rename lsort {}; lsort -command {::cmp fixed} {b a}", false),
    ] {
        let bindings = inventory(source, config, dialect, registry.commands());
        let result = extract_signatures_with_original_bindings(
            source,
            config,
            registry.commands().facts(),
            &bindings,
        );
        let callbacks = result
            .command_invocations
            .iter()
            .filter(|row| row.name == "::cmp" && row.callback_arity.is_some())
            .collect::<Vec<_>>();
        assert_eq!(!callbacks.is_empty(), expected, "{source}");
        for row in callbacks {
            assert!(row.original_callback_prefix.is_some());
            assert!(row.argc.is_none() && !row.rename_safe);
        }
    }
}

#[test]
fn original_callback_header_scan_keeps_readonly_lineage_without_scope() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    for source in [
        "lsort -command {::cmp fixed} {b a}",
        "trace add variable v write {::cmp fixed}",
    ] {
        let result = extract_signatures(source, registry.facts());
        let row = callback(&result);
        assert_eq!(row.original_name_input.as_ref().unwrap().bytes(), b"::cmp");
        assert!(row.original_lookup.is_none());
        assert!(
            row.original_name_input
                .as_ref()
                .unwrap()
                .original_word_key()
                .is_none()
        );
        assert!(!row.rename_safe);
    }
    let result = extract_signatures("trace add variable v write {$head fixed}", registry.facts());
    assert!(
        result
            .command_invocations
            .iter()
            .filter(|row| row.callback_arity.is_some())
            .all(|row| row.original_name_input.is_none() && row.original_lookup.is_none())
    );
}

#[test]
fn original_callback_scan_borrows_only_matching_inventory_scope() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let dialect = tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::of_dialect_name(Some(name)).unwrap(),
        );
        let registry = tcl_registry::model::ingress::static_context_for(name).commands();
        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
        let source = "lsort -command {::cmp fixed} {b a}";
        let bindings = inventory(source, config, dialect, registry);
        let result =
            extract_signatures_with_original_bindings(source, config, registry.facts(), &bindings);
        let row = callback(&result);
        assert_eq!(
            row.original_name_input
                .as_ref()
                .unwrap_or_else(|| panic!("{name}: original callback input"))
                .bytes(),
            b"::cmp",
            "{name}"
        );
        assert_eq!(
            row.original_lookup
                .as_ref()
                .unwrap_or_else(|| panic!("{name}: original callback lookup"))
                .callback_lookup_scope(),
            Some(tcl_registry::ScriptLookupScope::InvokingFrame),
            "{name}"
        );
        assert_eq!(row.callback_baked_args, 1);
        assert!(!row.rename_safe);
        let changed = source.replace("cmp", "bad");
        let mismatched = extract_signatures_with_original_bindings(
            &changed,
            config,
            registry.facts(),
            &bindings,
        );
        assert!(callback(&mismatched).original_lookup.is_none());
        let mut other_config = config;
        other_config.expand_syntax = !other_config.expand_syntax;
        let mismatched = extract_signatures_with_original_bindings(
            source,
            other_config,
            registry.facts(),
            &bindings,
        );
        assert!(callback(&mismatched).original_lookup.is_none());
    }
}
