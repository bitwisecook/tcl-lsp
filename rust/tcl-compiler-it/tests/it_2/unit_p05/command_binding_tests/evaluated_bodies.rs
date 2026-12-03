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

//! Readable evaluated bodies: constructed argv, `apply`, `namespace eval`, `uplevel` and `TclOO`.
//!
//! A body the top level evaluates is observed through a probe call appended
//! after it (`resolves_to`); a body that may run later (a procedure or a
//! method) through the module's command-trust summary (`mutations`).

use super::*;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;

#[test]
fn static_apply_replays_binding_changes_in_default_and_explicit_namespaces() {
    crate::install_surfaces();
    for (source, moved_name) in [
        ("apply {{} {rename set saved_set}}", "::saved_set"),
        (
            "namespace eval ::n {}\napply {{} {rename set saved_set} ::n}",
            "::n::saved_set",
        ),
    ] {
        assert!(
            !mutations(source).has_dynamic_mutation(),
            "a literal apply lambda is exactly replayable: {source}"
        );
        assert!(
            resolves_to(source, moved_name, "::set"),
            "apply body did not move set to {moved_name}: {source}"
        );
    }
}

#[test]
fn static_namespace_eval_replays_binding_changes_in_target_namespace() {
    crate::install_surfaces();
    let source = "namespace eval n { rename set saved_set }";
    assert!(
        !mutations(source).has_dynamic_mutation(),
        "a literal namespace and body are exactly replayable"
    );
    assert!(
        resolves_to(source, "::n::saved_set", "::set"),
        "namespace eval body must run in ::n"
    );
}

#[test]
fn frozen_namespace_eval_inputs_retain_the_actual_entered_rename() {
    crate::install_surfaces();
    for source in [
        "set ns ::n\nnamespace eval $ns {rename set saved_set}",
        "set body {rename set saved_set}\nnamespace eval ::n $body",
        "set old set\nnamespace eval ::n [list rename $old saved_set]",
    ] {
        assert!(resolves_to(source, "::n::saved_set", "::set"), "{source}");
    }
}

#[test]
fn alias_chain_prefix_replays_namespace_eval_in_normalised_namespace() {
    crate::install_surfaces();
    let source = "interp alias {} in_n {} namespace eval n::\n\
                      interp alias {} run_in_n {} in_n\n\
                      run_in_n {rename set saved_set}";
    assert!(!mutations(source).has_dynamic_mutation());
    assert!(
        resolves_to(source, "::n::saved_set", "::set"),
        "the alias chain must supply namespace eval's normalised target"
    );
}

#[test]
fn empty_namespace_eval_prefix_enters_the_global_body() {
    crate::install_surfaces();
    // Pinned C 8.4–9.1 accepts the empty namespace selector as global.
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_registry::model::ingress::resolve_environment(profile).unit_profile();
        let reg = CommandRegistry::build_default().project_for_profile(profile);
        for (body, moved) in [("rename set saved_set", true), ("\"unterminated", false)] {
            let source =
                format!("interp alias {{}} in_empty {{}} namespace eval {{}}\nin_empty {{{body}}}");
            let cu = CompilationUnit::build_for_profile(&source, reg.facts(), false, profile);
            let mutations = scan_module_command_mutations(&cu.ir_module, reg.facts());
            assert!(
                !mutations.has_dynamic_mutation(),
                "{}: {body}",
                profile.name
            );
            assert_eq!(!mutations.trusts("set"), moved, "{}: {body}", profile.name);
        }
    }
}

#[test]
fn absolute_heads_keep_relative_transition_operands_in_the_current_namespace() {
    crate::install_surfaces();
    let source = "namespace eval ::n {::rename ::set saved_set}";
    assert!(
        resolves_to(source, "::n::saved_set", "::set"),
        "absolute head lookup must not replace the command's current namespace"
    );
    assert!(
        !resolves_to(source, "::saved_set", "::set"),
        "the relative destination must not be moved into the global namespace"
    );
}

#[test]
fn absolute_proc_head_keeps_current_namespace_for_discarded_body() {
    crate::install_surfaces();
    let source = "namespace eval ::n {\n\
                 ::proc p {} {::rename ::set saved_set}\n\
                 ::proc p {} {}\n\
             }";
    let (cu, _) = analyse(source);
    assert!(cu.ir_module.redefined_procedures.contains("::n::p"));
    let mutations = mutations(source);
    assert!(
        !mutations.trusts("set"),
        "the discarded body may have run before its redefinition"
    );
    assert!(mutations.trusts("expr"));
}

#[test]
fn consumed_typed_head_is_revalidated_in_future_roots() {
    crate::install_surfaces();
    let source = "proc ::uses_set {} { set x 1 }\n\
             rename ::set ::saved_set";
    let (cu, _) = analyse(source);
    assert!(
        cu.ir_module
            .procedures
            .get(&fixture_id(&cu.ir_module.procedures, "::uses_set"))
            .expect("authored fixture body")
            .body
            .command_binding_sites
            .iter()
            .next()
            .is_some(),
        "structured lowering must retain the consumed set dependency"
    );
    assert!(
        !mutations(source).trusts("set"),
        "the callable procedure may execute after set no longer denotes the compiled identity"
    );
}

#[test]
fn uplevel_global_proc_body_is_recovered_in_its_runtime_namespace() {
    crate::install_surfaces();
    for wrapper in [
        "uplevel #0 {proc p {} {rename expr saved_expr}}",
        "uplevel #0 {eval {proc p {} {rename expr saved_expr}}}",
    ] {
        let source = format!(
            "proc p {{}} {{}}\n\
                 namespace eval ::n {{\n\
                     proc installer {{}} {{ {wrapper} }}\n\
                 }}"
        );
        let (cu, reg) = analyse(&source);
        assert!(
            cu.ir_module.redefined_procedures.contains("::p"),
            "the #0 body is lowered in the same global namespace Tcl selects"
        );
        let mutations = scan_module_command_mutations(&cu.ir_module, reg.facts());
        assert!(
            !mutations.trusts("expr"),
            "the recovered body must mutate global expr, not ::n::expr: {wrapper}"
        );
        assert!(
            !mutations.trusts_proc_binding("::p"),
            "both runtime definitions of ::p make its identity unstable"
        );
    }
}

#[test]
fn unreadable_uplevel_global_proc_body_is_opaque() {
    crate::install_surfaces();
    assert!(
        mutations(
            "namespace eval ::n {\n\
                 proc installer {body} { uplevel #0 {proc p {} $body} }\n\
             }",
        )
        .has_dynamic_mutation(),
        "a misqualified retained procedure cannot borrow an unreadable lexical body"
    );
}

#[test]
fn unavailable_discarded_redefinition_body_keeps_the_domain_opaque() {
    crate::install_surfaces();
    let source = "proc install {replacement} {\n\
                 set p_name {p}\n\
                 proc p {} {}\n\
                 rename p {}\n\
                 proc $p_name {} $replacement\n\
             }\n\
             install {rename set saved_set}\n\
             p";
    let (cu, _) = analyse(source);
    assert!(cu.ir_module.redefined_procedures.contains("::p"));
    assert!(
        mutations(source).has_dynamic_mutation(),
        "a runtime-supplied discarded body may mutate any command binding"
    );
}

#[test]
fn constructed_procedure_roots_discovered_by_a_root_reach_the_next_round() {
    crate::install_surfaces();
    assert!(
        !mutations(
            "namespace eval ::n [list proc installer {} {\
                 proc late {} {rename ::set ::saved_set}\
             }]",
        )
        .trusts("set"),
        "a nested definition discovered while replaying installer must schedule late"
    );
}

#[test]
fn constructed_procedure_redefinitions_retain_every_possible_body() {
    crate::install_surfaces();
    let mutations = mutations(
        "namespace eval ::n [list proc mutate {} {rename ::set ::saved_set}]\n\
             namespace eval ::n [list proc mutate {} {rename ::expr ::saved_expr}]",
    );
    for target in ["set", "expr"] {
        assert!(
            !mutations.trusts(target),
            "every exact replacement body remains a possible future root: {target}"
        );
    }
}

#[test]
fn constructed_namespaced_tcloo_method_uses_runtime_receiver_namespace() {
    crate::install_surfaces();
    let source = "namespace eval ::n { oo::class create C {\
                 method mutate {} {set x 1}\
             } }";
    let (cu, _) = analyse(source);
    assert_eq!(
        cu.ir_module
            .methods
            .get(&fixture_id(&cu.ir_module.methods, "::n::C::mutate"))
            .expect("authored fixture body")
            .execution_namespace,
        tcl_compiler::command_binding::ir::ExecutionNamespace::RuntimeSelected
    );
    assert!(
        mutations(source).has_runtime_selected_frames(),
        "an object-local set may shadow the typed-lowered global builtin"
    );
}

#[test]
fn unretained_tcloo_body_keeps_the_command_domain_opaque() {
    crate::install_surfaces();
    let source = "set ::body {::rename ::set ::saved_set}\n\
             oo::class create C {method mutate {} $::body}";
    let (cu, _) = analyse(source);
    assert!(cu.ir_module.oo_evidence.unretained_executable_roots);
    assert!(
        mutations(source).has_dynamic_mutation(),
        "the optimiser projection must retain closed-lattice opacity"
    );
}

#[test]
fn constructed_tcloo_method_keeps_absolute_command_heads_exact() {
    crate::install_surfaces();
    assert!(
        !mutations(
            "namespace eval ::n [list oo::class create C {\
                 method mutate {} {::rename ::set ::saved_set}\
             }]",
        )
        .trusts("set"),
        "an absolute command and target remain namespace-invariant"
    );
}

#[test]
fn unavailable_direct_or_alias_prefixed_proc_body_is_opaque() {
    crate::install_surfaces();
    for source in [
        "set body {rename expr saved_expr}\nproc p {} $body\np",
        "set body {rename expr saved_expr}\n\
             interp alias {} makep {} proc p\n\
             makep {} $body\n\
             p",
    ] {
        assert!(
            mutations(source).has_dynamic_mutation(),
            "a procedure target without a retained or recovered body is opaque: {source}"
        );
        assert!(
            !mutations(source).trusts("expr"),
            "the unavailable body makes the whole command-trust projection dynamic: {source}"
        );
    }
}
