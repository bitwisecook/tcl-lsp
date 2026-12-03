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
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::SourceInvocationBinding;
use tcl_compiler::command_binding::*;
//
//
//
//

fn input() -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    )
}

fn final_binding(source: &str, input: &ResolvedAnalysisInput) -> SourceInvocationBinding {
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name);
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()
    .unwrap();
    let binding = analysis
        .retained_command_realm()
        .unwrap()
        .invocation_at_source("", command.span.start());
    assert_eq!(binding.logical_source_name_advice_input(), Some(input));
    assert!(
        binding
            .original_recorded_head_name_input()
            .is_none_or(|head| {
                head.policy().authority()
                    == tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
            })
    );
    binding
}

#[test]
fn logical_scalar_continuation_keeps_original_values_and_captured_set_operands() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = input();
    for source in [
        "proc foo_hi {} {}; rename foo_hi {}; set suffix _hi; foo$suffix",
        "proc foo_hi {} {}; rename foo_hi {}; interp alias {} write {} set suffix; write _hi; foo$suffix",
        "proc foo_é {} {}; rename foo_é {}; interp alias {} ::écrire {} set suffix; ::écrire _é; foo$suffix",
    ] {
        let binding = final_binding(source, &input);
        assert_eq!(
            binding.selected_slot_diagnostic_presence(),
            SourceCommandSlotPresence::absent(),
            "{source}"
        );
        assert!(binding.variable_context.execution_name_policy.is_none());
        assert!(binding.variable_context.interpreter.is_none());
        assert!(binding.variable_context.execution.is_none());
    }
    for source in [
        "proc foo_hi {} {}; rename foo_hi {}; proc set args {}; set suffix _hi; foo$suffix",
        "proc foo_hi {} {}; rename foo_hi {}; set suffix $unknown; foo$suffix",
        "proc foo_hi {} {}; rename foo_hi {}; mystery; set suffix _hi; foo$suffix",
    ] {
        assert_eq!(
            final_binding(source, &input).selected_slot_diagnostic_presence(),
            SourceCommandSlotPresence::unavailable(),
            "{source}"
        );
    }
}

#[test]
fn logical_original_transfers_preserve_unicode_registry_moves_and_aliases() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    // These are conditional authored continuations, not Native rename or
    // alias execution, abrupt-edge exclusion or successful allocation.
    let input = input();
    for source in [
        "rename proc ::α; ::α subject {} {}; subject",
        "interp alias {} ::α {} proc; ::α subject {} {}; subject",
        "rename proc ::α; interp alias {} ::β {} ::α; ::β subject {} {}; subject",
    ] {
        let binding = final_binding(source, &input);
        assert_eq!(
            binding.selected_slot_diagnostic_presence(),
            SourceCommandSlotPresence::present(),
            "{source}"
        );
        assert!(binding.variable_context.execution_name_policy.is_none());
    }
}

#[test]
fn logical_original_transfers_preserve_moves_deletes_and_scalar_head_values() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = input();
    for (source, presence) in [
        (
            "proc original {} {}; rename original moved; moved",
            SourceCommandSlotPresence::present(),
        ),
        (
            "proc original {} {}; rename original moved; original",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc original {} {}; rename original {}; original",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc original {} {}; rename original ::fresh::nested::moved; ::fresh::nested::moved",
            SourceCommandSlotPresence::present(),
        ),
        (
            "proc foo_hi {} {}; rename foo_hi {}; set suffix _hi; foo$suffix",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc foo_hi {} {}; rename foo_hi {}; set suffix _hi; proc foo_hi {} {}; foo$suffix",
            SourceCommandSlotPresence::present(),
        ),
    ] {
        assert_eq!(
            final_binding(source, &input).selected_slot_diagnostic_presence(),
            presence,
            "{source}"
        );
    }
    let source = "proc foo_hi {} {}; rename foo_hi {}; set suffix _hi; foo$suffix";
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "tcl");
    assert_eq!(
        analysis
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
            .count(),
        1
    );
}

#[test]
fn logical_original_alias_capture_composes_registry_operations_at_the_call() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = input();
    for source in [
        "proc victim {} {}; interp alias {} drop {} rename victim; drop {}; victim",
        "proc foo_hi {} {}; rename foo_hi {}; interp alias {} write {} set suffix; write _hi; foo$suffix",
        "proc victim {} {}; interp alias {} inner {} rename; interp alias {} outer {} inner victim; outer {}; victim",
    ] {
        assert_eq!(
            final_binding(source, &input).selected_slot_diagnostic_presence(),
            SourceCommandSlotPresence::absent(),
            "{source}"
        );
    }
    let source = "interp alias {} ensure {} package require; ensure Tcl";
    let binding = final_binding(source, &input);
    assert_eq!(binding.targets.len(), 1);
    assert!(binding.targets[0].registry_backed);
    assert_eq!(
        binding.targets[0].prepended,
        vec![tcl_compiler::registry_invocation::EffectiveInvocationWord::Literal("require".into())]
    );
    assert!(
        binding
            .original_recorded_head_name_input()
            .is_none_or(|head| {
                head.policy().authority()
                    == tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
            })
    );
}

#[test]
fn logical_original_operation_refusals_do_not_recover_from_reporting_state() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = input();
    for source in [
        "proc victim {} {}; mystery; rename victim {}; victim",
        "proc victim {} {}; rename $which {}; victim",
        "proc victim {} {}; proc rename args {}; rename victim {}; victim",
        "proc victim {} {}; interp alias {} drop foreign rename victim; drop {}; victim",
        "proc victim {} {}; interp alias {} drop {} rename victim; proc rename args {}; drop {}; victim",
        "proc victim {} {}; proc occupied {} {}; rename victim occupied; victim",
        "proc foo_hi {} {}; rename foo_hi {}; set suffix(index) _hi; foo$suffix",
        "proc foo_hi {} {}; rename foo_hi {}; set suffix $unknown; foo$suffix",
        "proc victim {} {}; trace add command victim delete observer; rename victim {}; victim",
        "proc foo_hi {} {}; rename foo_hi {}; trace add variable suffix write observer; set suffix _hi; foo$suffix",
        "interp alias {} cycle {} cycle; proc victim {} {}; victim",
    ] {
        assert_ne!(
            final_binding(source, &input).selected_slot_diagnostic_presence(),
            SourceCommandSlotPresence::absent(),
            "{source}"
        );
    }
}

#[test]
fn logical_source_prefix_words_keep_actual_alias_lineage_without_name_key_policy() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("f5-irules")
        .analyser_profile()
        .clone();
    let profile = profile.intern();
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_none()
    );
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig {
            escapes: tcl_registry::model::ingress::resolve_environment("tcl8.6")
                .analyser_profile()
                .grammar
                .escapes,
            ..tcl_lexer::LexerConfig::for_profile(Some(profile))
        },
    );
    for source in [
        "interp alias {} idx {} string index held; idx 1",
        "interp alias {} inner {} string index held; interp alias {} idx {} inner; idx 1",
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation-only");
        let offset = u32::try_from(source.rfind("idx 1").unwrap()).unwrap();
        let binding = analysis
            .retained_command_realm()
            .unwrap()
            .invocation_at_source("", offset);
        let [target] = binding.targets.as_slice() else {
            panic!("actual single Logical alias target")
        };
        assert!(target.original_prepended_name_inputs().is_none());
    }
}

#[test]
fn logical_captured_prefix_keeps_original_words_without_native_prefix_permission() {
    crate::install_surfaces();
    for source in [
        "interp alias {} branch {} if 1\nbranch {puts $value}",
        "interp alias {} inner {} if 1\ninterp alias {} branch {} inner\nbranch {puts $value}",
    ] {
        let input = input();
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "tcl");
        let head = u32::try_from(source.rfind("branch {").unwrap()).unwrap();
        let binding = analysis
            .retained_command_realm()
            .unwrap()
            .invocation_at_source("", head);
        let [target] = binding.targets.as_slice() else {
            panic!("one actual Logical alias target")
        };
        assert!(target.original_prepended_name_inputs().is_none());
        assert!(binding.proved_handler_target().is_none());
        let mut changed = input.lexer_config();
        changed.strict_quoting = !changed.strict_quoting;
        let mut changed = target.clone();
        changed.prepended[0] =
            tcl_compiler::registry_invocation::EffectiveInvocationWord::Literal("0".to_owned());
    }
}

#[test]
fn logical_dispatch_projection_keeps_exact_targets_without_native_receipts() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = input();
    for (source, captured) in [
        ("package require Tcl", false),
        (
            "interp alias {} ensure {} package require; ensure Tcl",
            true,
        ),
        (
            "interp alias {} ::assuré {} package require; ::assuré Tcl",
            true,
        ),
    ] {
        let binding = final_binding(source, &input);
        let target = binding
            .proved_target()
            .expect("original Logical source target");
        assert!(target.registry_backed, "{source}");
        assert_eq!(
            target.prepended,
            if captured {
                vec![
                    tcl_compiler::registry_invocation::EffectiveInvocationWord::Literal(
                        "require".into(),
                    ),
                ]
            } else {
                Vec::new()
            },
            "{source}",
        );
        assert!(
            binding
                .original_recorded_head_name_input()
                .is_none_or(|head| {
                    head.policy().authority()
                        == tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
                })
        );
        assert!(binding.proved_handler_target().is_none());
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.native_handler_envelope.is_none());
        assert!(binding.variable_context.execution_name_policy.is_none());
        assert!(binding.variable_context.interpreter.is_none());
        assert!(binding.variable_context.execution.is_none());
    }
}

#[test]
fn logical_dispatch_projection_refuses_missing_changed_and_uninterpreted_owners() {
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    use tcl_compiler::command_binding::SourceCommandBindings;
    crate::install_surfaces();

    let input = input();
    let actual = input.context_registry();
    let source = "interp alias {} ensure {} package require; ensure Tcl";
    let offset = u32::try_from(source.rfind("ensure Tcl").unwrap()).unwrap();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        actual.commands().facts(),
        SourceAnalysisOptions::for_logical_source(&input).unwrap(),
    );
    // The caller's reporting name never selects the target. The immutable
    // point retains the original interpreted head at this exact source site.
    assert!(
        bindings
            .invocation_at_source("different", offset)
            .proved_target()
            .is_some()
    );
    let dynamic = final_binding(
        "interp alias {} ensure {} package require; $unknown Tcl",
        &input,
    );
    assert!(dynamic.unknown);
    assert_eq!(
        dynamic.targets,
        [] as [tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
}
