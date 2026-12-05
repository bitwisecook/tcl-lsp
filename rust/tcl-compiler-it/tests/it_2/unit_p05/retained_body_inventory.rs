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

//! Moved from `tcl-compiler/src/command_binding/retained_body_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::SourceCommandBindings;
// p05-parent-use
// p05-parent-use
use std::sync::Arc;
// p05-parent-use
// p05-parent-use
use tcl_binding::native::RetainedSourceBodyInventory;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::ExecutedScriptSource;
use tcl_names::origin::SourceOriginId;

fn script(bindings: &SourceCommandBindings, source: &str) -> ExecutedScriptSource {
    ExecutedScriptSource::contiguous(Arc::clone(bindings.source_origin().unwrap()), source, 0)
        .unwrap()
}

// Implementation contract: naming.source.namespace-inventory-selection-sharing
// docs/design/analysis/name-resolution-proofs/source-namespace-inventory-selection-sharing.md
#[test]
fn original_body_projection_selects_exact_namespace_inventory_and_keeps_body_ranges() {
    crate::install_surfaces();
    let source = "namespace eval a {set x VALUE; set y $x; expr {1 + 2}; expr {3 + 4}}; namespace eval b {expr {5 + 6}}";
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings =
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), registry.facts());
    let whole = script(&bindings, source);
    let preparations = bindings.expression_preparations_for_script(&whole);
    assert_eq!(preparations.len(), 3, "{preparations:?}");
    let namespace = preparations[0].namespace_key.clone();
    assert_eq!(preparations[1].namespace_key, namespace);
    assert_ne!(preparations[2].namespace_key, namespace);
    let owner = RetainedSourceBodyInventory::from(bindings);
    let first_text = "expr {1 + 2}";
    let second_text = "expr {3 + 4}";
    let first_body = ExecutedScriptSource::contiguous(
        Arc::clone(&whole.origin),
        first_text,
        u32::try_from(source.find(first_text).unwrap()).unwrap(),
    )
    .unwrap();
    let second_body = ExecutedScriptSource::contiguous(
        Arc::clone(&whole.origin),
        second_text,
        u32::try_from(source.find(second_text).unwrap()).unwrap(),
    )
    .unwrap();
    let first = owner
        .selected_source_in_context(&first_body, &namespace)
        .unwrap();
    let second = owner
        .clone()
        .selected_source_in_context(&second_body, &namespace)
        .unwrap();
    assert_eq!(
        first.expression_preparations_for_script(&first_body),
        vec![preparations[0].clone()]
    );
    assert_eq!(
        second.expression_preparations_for_script(&second_body),
        vec![preparations[1].clone()]
    );
    // The full namespace inventory intentionally includes other body ranges.
    assert_eq!(
        first.expression_preparations_for_script(&whole),
        preparations[..2]
    );
}

// Implementation contract: naming.source.namespace-inventory-selection-sharing
// docs/design/analysis/name-resolution-proofs/source-namespace-inventory-selection-sharing.md
#[test]
fn original_body_projection_children_cannot_restore_filtered_or_foreign_origins() {
    crate::install_surfaces();
    let source = "namespace eval a {expr {1 + 2}}; namespace eval b {expr {3 + 4}}";
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let whole = script(&bindings, source);
    let preparations = bindings.expression_preparations_for_script(&whole);
    assert_eq!(preparations.len(), 2);
    let owner = RetainedSourceBodyInventory::from(bindings);
    let a = owner
        .selected_source_in_context(&whole, &preparations[0].namespace_key)
        .unwrap();
    let b = owner
        .selected_source_in_context(&whole, &preparations[1].namespace_key)
        .unwrap();
    assert_eq!(
        b.expression_preparations_for_script(&whole),
        vec![preparations[1].clone()]
    );
    let child = a
        .selected_source_in_context(&whole, &preparations[1].namespace_key)
        .unwrap();
    assert_eq!(
        child.expression_preparations_for_script(&whole),
        [] as [tcl_binding::command_binding::SourceExpressionPreparation; 0]
    );
    let foreign_text = "expr {9 + 10}";
    let foreign_origin = Arc::new(SourceOriginId::authored(&Arc::from(foreign_text)));
    let foreign = ExecutedScriptSource::contiguous(foreign_origin, foreign_text, 0).unwrap();
    let absent = owner
        .selected_source_in_context(&foreign, &preparations[0].namespace_key)
        .unwrap();
    assert_eq!(
        absent.expression_preparations_for_script(&foreign),
        [] as [tcl_binding::command_binding::SourceExpressionPreparation; 0]
    );
    assert_eq!(
        a.expression_preparations_for_script(&whole),
        vec![preparations[0].clone()]
    );
}

// Implementation contract: naming.source.namespace-inventory-selection-sharing
// docs/design/analysis/name-resolution-proofs/source-namespace-inventory-selection-sharing.md
#[test]
fn original_body_projection_uses_actual_native_namespace_incarnation() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let profile = context.commands().profile().unwrap();
    let (_first_runtime, first_entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let (_second_runtime, second_entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let first_namespace = SourceNamespaceKey::from_native_entry(&first_entry).unwrap();
    let second_namespace = SourceNamespaceKey::from_native_entry(&second_entry).unwrap();
    assert_eq!(first_namespace.display(), second_namespace.display());
    assert_ne!(first_namespace, second_namespace);
    let source = "set x VALUE; expr {1 + 2}";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        context.commands().facts(),
        tcl_binding::command_binding::SourceAnalysisOptions {
            native_entry: Some(&first_entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..Default::default()
        },
    );
    let whole = script(&bindings, source);
    let frozen = RetainedSourceBodyInventory::from(bindings);
    let current = frozen
        .selected_source_in_context(&whole, &first_namespace)
        .unwrap();
    assert_eq!(current.expression_preparations_for_script(&whole).len(), 1);
    let foreign = frozen
        .selected_source_in_context(&whole, &second_namespace)
        .unwrap();
    assert_eq!(
        foreign.expression_preparations_for_script(&whole),
        [] as [tcl_binding::command_binding::SourceExpressionPreparation; 0]
    );
}
