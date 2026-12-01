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

//! Moved from `tcl-compiler/src/analyser/diagnostics/var_command/original_abstract_factory_context_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::Analyser;
use tcl_core_types::DiagCode;

fn input(
    actual: &str,
    store: Arc<tcl_registry::CommandRegistry>,
) -> tcl_compiler::analyser::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let context = tcl_registry::model::resolve_environment(actual)
        .default_context_registry()
        .with_command_store(store);
    tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    )
}

fn fixture(
    source: &str,
    input: &tcl_compiler::analyser::ResolvedAnalysisInput,
    native: &Arc<tcl_runtime_api::NativeCompilationEntry>,
) -> Analyser {
    let entry = Arc::from(tcl_compiler::command_binding::SourceAnalysisEntry {
        metadata_context:
            tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::SuppliedSource(
                Box::new(input.clone()),
            ),
        native_entry: Some(Arc::clone(native)),
        ..Default::default()
    });
    let mut analyser = Analyser::new()
        .with_resolved_input(input.clone())
        .with_source_analysis_entry(Arc::clone(&entry));
    analyser.result = analyser.analyse(source, input.analyser_profile().name);
    analyser
}

fn emitted(analyser: &Analyser) -> Vec<tcl_compiler::analyser::Diagnostic> {
    analyser
        .result
        .diagnostics
        .iter()
        .filter(|row| row.code == DiagCode::W250)
        .cloned()
        .collect()
}

#[test]
fn original_abstract_factory_advice_keeps_actual_context_alias_and_nested_source() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual registration entry remains separate from conditional factory advice.
    let catalogue = tcl_registry::model::resolve_environment("tcl9.0").default_context_registry();
    let input = input("tcl9.0", Arc::clone(catalogue.commands()));
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(input.unit_profile());
    let native = Arc::new(native);
    for tail in [
        "Base new",
        "Base create object",
        "set result [Base new]",
        "interp alias {} makeAbstract {} Base new; makeAbstract",
    ] {
        let source = format!("oo::abstract create Base {{}}; {tail}");
        let analyser = fixture(&source, &input, &native);
        let rows = emitted(&analyser);
        assert_eq!(rows.len(), 1, "{tail}: {rows:?}");
        assert!(source.get(rows[0].span.as_range()).is_some());
    }
}

#[test]
fn original_abstract_factory_advice_refuses_changed_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Metadata never replaces the independently retained original class/factory owner.
    let source = "oo::abstract create Base {}; Base new";
    let catalogue = tcl_registry::model::resolve_environment("tcl9.0").default_context_registry();
    let current = input("tcl9.0", Arc::clone(catalogue.commands()));
    let older = input("tcl8.6", Arc::clone(catalogue.commands()));
    assert!(Arc::ptr_eq(
        current.borrowed_context_registry().commands(),
        older.borrowed_context_registry().commands()
    ));
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(current.unit_profile());
    let native = Arc::new(native);
    let analyser = fixture(source, &current, &native);
    assert_eq!(emitted(&analyser).len(), 1);
    let unavailable = fixture(source, &older, &native);
    assert_eq!(
        emitted(&unavailable),
        [] as [tcl_compiler::analyser::types::Diagnostic; 0]
    );
}

#[test]
fn original_abstract_factory_advice_preserves_known_class_lifecycle_barriers() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Current source incarnation and factory dependencies remain independent.
    let catalogue = tcl_registry::model::resolve_environment("tcl9.0").default_context_registry();
    let input = input("tcl9.0", Arc::clone(catalogue.commands()));
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(input.unit_profile());
    let native = Arc::new(native);
    for mutation in [
        "rename Base Backup; proc Base args {return custom}",
        "oo::objdefine Base method new {} {return custom}",
        "oo::objdefine Base export new",
    ] {
        let source = format!("oo::abstract create Base {{}}; {mutation}; Base new");
        let analyser = fixture(&source, &input, &native);
        assert!(emitted(&analyser).is_empty(), "{mutation}");
    }
}
