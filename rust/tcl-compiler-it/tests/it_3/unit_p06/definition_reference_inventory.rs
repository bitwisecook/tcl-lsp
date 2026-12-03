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

//! Moved from `tcl-compiler/src/command_binding/definition_reference_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
//
//
//
//

fn analyse(source: &str) -> SourceCommandBindings {
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let profile = owner
        .commands()
        .profile()
        .expect("explicit Tcl 8.6 fixture");
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        owner.commands().facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
}

fn metadata_only(
    references: &[SourceDefinitionMethodReference],
) -> Vec<&SourceDefinitionMethodReference> {
    references
        .iter()
        .filter(|reference| {
            reference
                .method_entry()
                .is_none_or(|entry| entry.declaration() != reference.invocation())
        })
        .collect()
}

#[test]
fn metadata_names_keep_their_definition_phase_and_retired_class() {
    crate::install_surfaces();
    let source = "oo::class create C {export ghost; method ghost {} {return GHOST}; method Upper {} {return FIRST}; export Upper; method Upper {} {return SECOND}; unexport Upper}; rename C retired; oo::class create C {method Upper {} {return THIRD}; export Upper}";
    let bindings = analyse(source);
    let inventories = bindings
        .definition_method_reference_inventories()
        .collect::<Vec<_>>();
    assert_eq!(inventories.len(), 2);
    let references = inventories
        .iter()
        .map(|(_, references)| references.expect("closed native metadata"))
        .collect::<Vec<_>>();
    assert_eq!(references[0].len(), 6);
    assert_eq!(references[1].len(), 2);
    let metadata = references
        .iter()
        .map(|refs| metadata_only(refs))
        .collect::<Vec<_>>();
    assert_eq!(metadata[0].len(), 3);
    assert_eq!(metadata[0][0].name(), "ghost");
    assert!(metadata[0][0].method_entry().is_none());
    for (reference, body) in [
        (metadata[0][1], "return FIRST"),
        (metadata[0][2], "return SECOND"),
        (metadata[1][0], "return THIRD"),
    ] {
        assert_eq!(
            reference
                .method_entry()
                .unwrap()
                .body()
                .text
                .try_text()
                .unwrap(),
            body
        );
        assert_eq!(
            reference.receiver(),
            tcl_compiler::command_binding::SourceMethodReceiver::Instance
        );
        assert_eq!(
            bindings.definition_method_reference_at(
                &reference.invocation().source,
                reference.operand(),
            ),
            Some(reference),
        );
    }
    assert_ne!(inventories[0].0.identity, inventories[1].0.identity);
    assert_eq!(
        bindings.definition_method_references_for_class(inventories[0].0),
        Some(references[0]),
    );
}

#[test]
fn method_declaration_operand_retains_its_original_private_worker() {
    crate::install_surfaces();
    let bindings = analyse("oo::class create C {method ping {} {return ORIGINAL}}");
    let (_, references) = bindings
        .definition_method_reference_inventories()
        .next()
        .unwrap();
    let references = references.expect("original native method declaration");
    assert_eq!(references.len(), 1);
    let reference = &references[0];
    let entry = reference
        .method_entry()
        .expect("the newly declared original method");
    assert_eq!(entry.declaration(), reference.invocation());
    assert_eq!(entry.name(), reference.name());
    assert_eq!(entry.body().text.try_text().unwrap(), "return ORIGINAL");
    assert_eq!(
        reference.worker().command.trim_start_matches("::"),
        "oo::define::method"
    );
    assert_eq!(
        bindings
            .definition_method_reference_at(&reference.invocation().source, reference.operand()),
        Some(reference)
    );
}

#[test]
fn replaced_private_metadata_worker_cannot_supply_reference_coverage() {
    crate::install_surfaces();
    let bindings = analyse(
        "proc ::oo::define::export args {return CUSTOM}; oo::class create C {method Upper {} {return OK}; export Upper}",
    );
    assert!(
        bindings
            .definition_method_reference_inventories()
            .next()
            .is_none()
    );
}

#[test]
fn standalone_exports_keep_the_original_method_and_written_operand() {
    crate::install_surfaces();
    for invocation in ["oo::define C export Upper", "oo::define C {export Upper}"] {
        let source =
            format!("oo::class create C {{method Upper {{}} {{return ORIGINAL}}}}; {invocation}");
        let bindings = analyse(&source);
        let (class, references) = bindings
            .definition_method_reference_inventories()
            .next()
            .unwrap();
        let references = references.expect("original standalone worker and class");
        assert_eq!(references.len(), 2);
        let metadata = metadata_only(references);
        assert_eq!(metadata.len(), 1);
        let reference = metadata[0];
        assert_eq!(reference.name(), "Upper");
        assert_eq!(
            reference
                .method_entry()
                .unwrap()
                .body()
                .text
                .try_text()
                .unwrap(),
            "return ORIGINAL"
        );
        assert_eq!(reference.class().identity, class.identity);
        assert_eq!(
            bindings.definition_method_reference_at(
                &reference.invocation().source,
                reference.operand()
            ),
            Some(reference)
        );
    }
}

#[test]
fn standalone_missing_names_do_not_borrow_later_declarations() {
    crate::install_surfaces();
    let bindings = analyse(
        "oo::class create C {method Upper {} {return ORIGINAL}}; oo::define C {export absent}",
    );
    let (_, references) = bindings
        .definition_method_reference_inventories()
        .next()
        .unwrap();
    let metadata = metadata_only(references.unwrap());
    let reference = metadata[0];
    assert_eq!(reference.name(), "absent");
    assert!(reference.method_entry().is_none());
}

#[test]
fn a_renamed_class_keeps_its_original_allocation_for_standalone_metadata() {
    crate::install_surfaces();
    let bindings = analyse(
        "oo::class create C {method Upper {} {return ORIGINAL}}; rename C saved; oo::define saved {export Upper}; oo::class create C {method Upper {} {return NEW}}",
    );
    let inventories = bindings
        .definition_method_reference_inventories()
        .collect::<Vec<_>>();
    assert_eq!(inventories.len(), 2);
    let metadata = metadata_only(inventories[0].1.unwrap());
    let reference = metadata[0];
    assert_eq!(
        reference
            .method_entry()
            .unwrap()
            .body()
            .text
            .try_text()
            .unwrap(),
        "return ORIGINAL"
    );
    assert_ne!(reference.class().identity, inventories[1].0.identity);
}

#[test]
fn metadata_coverage_keeps_empty_observations_and_declines_conflicts() {
    crate::install_surfaces();
    let bindings = analyse("oo::class create C {}");
    let class = bindings
        .definition_method_reference_inventories()
        .next()
        .expect("accepted actual class")
        .0
        .clone();
    assert_eq!(
        bindings.definition_method_references_for_class(&class),
        Some(&[][..])
    );
}

#[test]
fn standalone_dynamic_or_replaced_workers_withdraw_complete_coverage() {
    crate::install_surfaces();
    for invocation in [
        "set name Upper; oo::define C export $name",
        "proc ::oo::define::export args {return CUSTOM}; oo::define C {export Upper}",
        "oo::define C {unknown_definition; export Upper}",
    ] {
        let source = format!(
            "oo::class create C {{method Upper {{}} {{return ORIGINAL}}; export Upper}}; {invocation}"
        );
        let bindings = analyse(&source);
        let (_, references) = bindings
            .definition_method_reference_inventories()
            .next()
            .unwrap();
        assert!(references.is_none(), "{invocation}");
    }
}
