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

use super::*;

fn analyse(source: &str) -> (SourceCommandBindings, Arc<CommandRegistry>) {
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = Arc::clone(context.commands());
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        &registry,
        SourceAnalysisOptions {
            native_compilation: crate::environment_ingress::authoring_native_compilation(),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            ..SourceAnalysisOptions::default()
        },
    );
    (bindings, registry)
}

fn reads(bindings: &SourceCommandBindings, source: &str) -> Vec<SourceVariableAccess> {
    bindings.variable_accesses_in_span(tcl_lexer::Span::new(
        0,
        u32::try_from(source.len().saturating_sub(1)).unwrap(),
    ))
}

#[test]
fn full_depth_array_indices_resolve_every_source_read_after_its_index() {
    let source = include_str!("../../tests/data/native_deep_array_source.tcl");
    let (bindings, registry) = analyse(source);
    let accesses = reads(&bindings, source);
    let elements = accesses
        .iter()
        .filter(|access| access.original_spelling.starts_with("$a("))
        .collect::<Vec<_>>();
    assert_eq!(elements.len(), 2000);
    for access in elements {
        for context in access.context_alternatives() {
            let place = access.place_in_context(context, &registry);
            let index = place.index.as_ref().expect("resolved native element");
            assert_eq!(index.kind, tcl_names::place::IndexKind::Literal);
            assert_eq!(index.value, "x");
        }
    }
}

#[test]
fn evaluated_indices_freeze_values_before_later_parts_and_read_observers() {
    for (source, spelling, key, observed) in [
        (
            "set k old; set a(oldnew) VALUE; set view $a($k[set k new])",
            "$a($k[set k new])",
            "oldnew",
            false,
        ),
        (
            "proc observe {name key op} {upvar 1 $name value; set value old}; set k new; set a(old) VALUE; trace add variable k read observe; set view $a($k)",
            "$a($k)",
            "old",
            false,
        ),
        (
            "proc observe args {}; set k k; set a(k) VALUE; trace add variable a(k) read observe; set view $a($k)",
            "$a($k)",
            "k",
            true,
        ),
        (
            "set k k; set {a($k)} VALUE; set view ${a($k)}",
            "${a($k)}",
            "$k",
            false,
        ),
    ] {
        let (bindings, registry) = analyse(source);
        let all = reads(&bindings, source);
        let access = all
            .iter()
            .find(|access| access.original_spelling == spelling)
            .unwrap();
        for context in access.context_alternatives() {
            let place = access.place_in_context(context, &registry);
            let index = place.index.as_ref().expect("actual element address");
            assert_eq!(index.kind, tcl_names::place::IndexKind::Literal, "{source}");
            assert_eq!(index.value, key, "{source}");
            assert_eq!(place.observed, observed, "{source}");
            if observed {
                assert!(!context.read_produces_value(&place, &registry));
            }
        }
    }
}

#[test]
fn evaluated_element_addresses_relocate_and_disagreements_remain_unknown() {
    let source = "proc f {} {set k k; set a(k) VALUE; set view $a($k)}";
    let (bindings, registry) = analyse(source);
    let all = reads(&bindings, source);
    let access = all
        .iter()
        .find(|access| access.original_spelling == "$a($k)")
        .unwrap();
    let context = &access.context_alternatives()[0];
    let place = access.place_in_context(context, &registry);
    let tcl_names::place::CellOwner::Activation(owner) = &place.cell.as_ref().unwrap().owner else {
        panic!("actual local element owner");
    };
    let mut relocation = crate::var_resolve::VariableProofRelocation::default();
    relocation
        .activations
        .insert(owner.clone(), "relocated-read".to_owned());
    let relocated = access.relocated_variables(&relocation);
    let target = relocated.place_in_context(&relocated.context_alternatives()[0], &registry);
    assert_eq!(
        target.cell.as_ref().unwrap().owner,
        tcl_names::place::CellOwner::Activation("relocated-read".to_owned())
    );
    assert_eq!(target.index.as_ref().unwrap().value, "k");
    assert_eq!(relocated.source, access.source);
    assert_eq!(relocated.original_spelling, access.original_spelling);

    let mut conflicting = access.clone();
    let mut other = place;
    other.index = Some(tcl_names::place::Index::literal("different"));
    conflicting.retain_selected_place(context, &other);
    let unresolved = conflicting.place_in_context(context, &registry);
    assert_eq!(
        unresolved.index.as_ref().unwrap().kind,
        tcl_names::place::IndexKind::Dynamic
    );
    assert!(!context.read_produces_value(&unresolved, &registry));
}
