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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/project_procedure_roles.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_diagnostics::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_lexer::SourceImage; // p07-parent-use

fn last_command(source: &str, analysis: &AnalysisResult) -> tcl_source::segment::SegmentedCommand {
    tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    )
    .pop()
    .unwrap()
}

#[test]
fn project_procedure_arguments_keep_declaring_formals_and_actual_call_geometry() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "jim"] {
        let library = Analyser::new().analyse(
            "proc reader {name} {upvar 1 $name cell; set cell 1}",
            dialect,
        );
        let providers = vec![OriginalProjectProcedureRoles::capture(&library).unwrap()];
        let source = "reader retained";
        let mut caller = Analyser::new().analyse(source, dialect);
        let command = last_command(source, &caller);
        let roles = original_project_procedure_arguments(source, &caller, &command, &providers)
            .expect(dialect);
        assert_eq!(roles.declaration().metadata().params[0].name, "name");
        assert_eq!(
            roles.bindings(),
            &[
                tcl_syntax::formal_params::FormalByteArgumentBinding::Value {
                    parameter: 0,
                    argument: 0
                }
            ]
        );
        assert!(roles.matches_source(
            &SourceImage::document(source),
            caller.resolved_input.as_ref().unwrap()
        ));
        let mut changed = command.clone();
        changed.texts[1] = "forged".to_owned();
        assert!(
            original_project_procedure_arguments(source, &caller, &changed, &providers).is_none()
        );
        assert!(
            original_project_procedure_arguments(
                &(source.to_owned() + " "),
                &caller,
                &command,
                &providers
            )
            .is_none()
        );
        caller.resolved_input = None;
        assert!(
            original_project_procedure_arguments(source, &caller, &command, &providers).is_none()
        );
    }
}

#[test]
fn project_procedure_arguments_preserve_stronger_occupants_and_barriers() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "jim"] {
        let library = Analyser::new().analyse("proc reader {name} {upvar 1 $name cell; set cell 1}; proc puts {name} {upvar 1 $name cell; set cell 1}", dialect);
        let providers = vec![OriginalProjectProcedureRoles::capture(&library).unwrap()];
        for source in [
            "puts retained",
            "proc reader {value} {}; reader retained",
            if dialect == "jim" {
                "alias reader puts; reader retained"
            } else {
                "interp alias {} reader {} puts; reader retained"
            },
            "proc reader {value} {}; rename reader {}; reader retained",
            "unknown_mutation; reader retained",
            "reader [unknown_operand]",
            "reader $value",
            "reader {*}{retained}",
            "reader ONE TWO",
        ] {
            let caller = Analyser::new().analyse(source, dialect);
            let command = last_command(source, &caller);
            assert!(
                original_project_procedure_arguments(source, &caller, &command, &providers)
                    .is_none(),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn project_procedure_arguments_jim_c_interp_syntax_has_no_alias_descriptor() {
    crate::install_surfaces();
    let source = "interp alias {} reader {} puts; reader retained";
    let analysis = Analyser::new().analyse(source, "jim");
    let input = analysis.resolved_input.as_ref().unwrap();
    let context = input.context_registry();
    let arguments = ["alias", "", "reader", "", "puts"].map(tcl_registry::InvocationWord::Literal);
    let resolution =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("interp"),
                &arguments,
            )
            .with_dialect(tcl_native_model::InvocationDialect::of_profile(
                input.unit_profile(),
            )),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    let selected = resolution
        .resolved()
        .expect("actual Jim interp factory descriptor");
    assert_eq!(
        selected.facts().arity_accepts_frozen_arguments(),
        Some(false)
    );
    assert!(
        selected
            .state_transitions()
            .command_bindings()
            .next()
            .is_none()
    );
    assert!(!analysis.command_aliases.contains_key("reader"));
    assert!(!analysis.command_aliases.contains_key("::reader"));
    // This malformed attempt is not Jim's alias surface. Its descriptor
    // cannot manufacture an alias or a source normal-continuation grant.
    // The separate stronger-occupant test uses actual `alias reader puts`.
}

#[test]
fn project_procedure_arguments_logical_nested_body_keeps_occupancy_guards() {
    crate::install_surfaces();
    let library = Analyser::new().analyse(
        "namespace eval N {proc reader {name} {upvar 1 $name cell; set cell 1}}; proc reader {name} {upvar 1 $name cell; set cell 1}",
        "tcl",
    );
    let both = OriginalProjectProcedureRoles::capture(&library).unwrap();
    let local_library = Analyser::new().analyse(
        "namespace eval N {proc reader {name} {upvar 1 $name cell; set cell 1}}",
        "tcl",
    );
    let local_only = OriginalProjectProcedureRoles::capture(&local_library).unwrap();
    for (source, provider) in [
        (
            "namespace eval N {proc reader {value} {}; proc caller {} {reader retained}}",
            &both,
        ),
        (
            "namespace eval N {proc reader {value} {}; rename reader {}; proc caller {} {reader retained}}",
            &local_only,
        ),
        (
            "namespace eval N {proc reader {value} {}; rename reader {}; unknown_effect; proc caller {} {reader retained}}",
            &both,
        ),
    ] {
        let caller = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.rfind("reader retained").unwrap()).unwrap();
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            &source[offset as usize..source.len() - 2],
            offset,
            caller.body_lexer_config.unwrap().nested(),
        )
        .remove(0);
        assert!(
            original_project_procedure_arguments(
                source,
                &caller,
                &command,
                std::slice::from_ref(provider),
            )
            .is_none(),
            "actual local occupant, deleted local coordinate and earlier unknown remain terminal: {source}"
        );
    }
}

#[test]
fn project_procedure_arguments_keep_priority_ambiguity_and_class_blockers() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6"] {
        let library = Analyser::new().analyse("namespace eval N {proc reader {name} {upvar 1 $name cell; set cell 1}}; proc reader {name} {upvar 1 $name cell; set cell 1}", dialect);
        let providers = vec![OriginalProjectProcedureRoles::capture(&library).unwrap()];
        let source = "namespace eval N {proc reader {value} {}; rename reader {}; proc caller {} {reader retained}}";
        let caller = Analyser::new().analyse(source, dialect);
        let offset = u32::try_from(source.rfind("reader retained").unwrap()).unwrap();
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            &source[offset as usize..source.len() - 2],
            offset,
            caller.body_lexer_config.unwrap().nested(),
        )
        .remove(0);
        let selected = original_project_procedure_arguments(source, &caller, &command, &providers)
            .unwrap_or_else(|| panic!("{dialect}: genuine root fallback after local deletion"));
        assert!(selected.declaration().name().slot().namespace.is_root());
        let caller_source = "reader retained";
        let caller = Analyser::new().analyse(caller_source, dialect);
        let command = last_command(caller_source, &caller);
        let duplicate = vec![providers[0].clone(), providers[0].clone()];
        assert!(
            original_project_procedure_arguments(caller_source, &caller, &command, &duplicate)
                .is_none()
        );
    }
}
