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

use bpf_tcl_ir::ir::Term;
use bpf_tcl_ir::{BpfDiag, compile_module};
use tcl_registry::CommandRegistry;
use tcl_registry::bpf_op::BpfOpKind;

use tcl_dialect::model::{Family, PackageFloor, SurfaceQuery};

use tcl_dialect::{NumberSyntax, TclVersion};

use tcl_syntax::number::{runtime_syntax, set_runtime_syntax};

#[test]
fn declaration_scalars_use_original_word_values_and_decline_dynamic_names() {
    crate::install_surfaces();
    let module = compile_module(
        r"profile \x74cp
when \x58DP priority \x35 {drop}",
    )
    .unwrap();
    assert_eq!(module.programs[0].event_id.spec().name, "XDP");
    assert_eq!(module.programs[0].priority, 5);
    for (source, expected) in [
        (
            "profile $name {field f 0 8}\nwhen XDP {drop}",
            BpfDiag::BadProfile,
        ),
        (
            "profile p {field $name 0 8}\nwhen XDP {drop}",
            BpfDiag::BadProfile,
        ),
        (
            "template $name {} {drop}\nwhen XDP {drop}",
            BpfDiag::BadTemplate,
        ),
        ("when XDP {loop 1 $name {drop}}", BpfDiag::BadArity),
    ] {
        assert_eq!(
            compile_module(source).unwrap_err().code,
            expected,
            "{source}"
        );
    }
}

#[test]
fn capability_and_attach_operands_use_original_static_scalar_values() {
    crate::install_surfaces();
    let module = compile_module(
        r#"allow \x6coad8
attach \x78dp "eth\x30"
when XDP {pass}"#,
    )
    .unwrap();
    let attach = module.programs[0].attach.as_ref().unwrap();
    assert_eq!(attach.kind, "xdp");
    assert_eq!(attach.target, "eth0");
    let literal = compile_module("attach xdp {veth$0}\nwhen XDP {pass}").unwrap();
    assert_eq!(
        literal.programs[0].attach.as_ref().unwrap().target,
        "veth$0"
    );
    for (source, code) in [
        (
            r"deny \x64rop
when XDP {drop}",
            BpfDiag::CapabilityDenied,
        ),
        ("allow $verb\nwhen XDP {pass}", BpfDiag::CapabilityDenied),
        ("attach $kind eth0\nwhen XDP {pass}", BpfDiag::BadAttach),
        ("attach xdp $target\nwhen XDP {pass}", BpfDiag::BadAttach),
        (
            "attach xdp [string cat eth0]\nwhen XDP {pass}",
            BpfDiag::BadAttach,
        ),
    ] {
        assert_eq!(compile_module(source).unwrap_err().code, code, "{source}");
    }
}

#[test]
fn literal_body_forms_keep_their_actual_content_base() {
    crate::install_surfaces();
    for source in [
        "when XDP pass\n",
        "when XDP {pass}\n",
        "when XDP \"pass\"\n",
    ] {
        let module = compile_module(source).expect("unchanged literal body");
        assert_eq!(
            module.programs[0].source_base as usize,
            source.find("pass").unwrap()
        );
    }
}

#[test]
fn template_parameters_use_original_list_fields_and_defer_unused_loop_validation() {
    crate::install_surfaces();
    // The parameter list `{{a b} c\ d}` splits into the original fields
    // `a b` and `c d`, so each is bindable by exactly that name.
    compile_module(
        "template names {{a b} c\\ d} {pass}\nwhen XDP {use names \"a b=1\" \"c d=2\"}\n",
    )
    .expect("both original parameter names bind");
    assert!(
        compile_module("template names {{a b} c\\ d} {pass}\nwhen XDP {use names a=1}\n").is_err(),
        "a piece of a braced parameter is not a parameter"
    );
    compile_module("template unused {} {loop nope i {pass}}\nwhen XDP {pass}\n")
        .expect("unused template count remains unevaluated");
    compile_module("template used {} {loop 1 i {setint x 0}}\nwhen XDP {use used; pass}\n")
        .expect("reached template loops use their own original body");
}

/// Regression and mutation proof: loading the BPF command pack alone is
/// intentionally profile-less. The front end must instead obtain
/// the cached, profile-stamped registry so every downstream registry fact
/// describes BPF's exact Tcl 9.0 embedding.
#[test]
fn rooted_framework_heads_use_selected_registry_descriptors() {
    crate::install_surfaces();
    let module =
        compile_module("::template verdict {} {::drop}\n::when SOCKET_FILTER {::use verdict}\n")
            .expect("root-qualified source heads select the same closed DSL descriptors");
    assert_eq!(module.programs.len(), 1);
    assert!(
        module.programs[0]
            .program
            .blocks
            .iter()
            .any(|block| { matches!(block.term, Term::Return { .. }) })
    );
}

#[test]
fn rooted_policy_operand_cannot_bypass_selected_descriptor() {
    crate::install_surfaces();
    for source in ["deny ::drop\n::drop\n", "::deny drop\n::drop\n"] {
        let error = compile_module(source).expect_err("selected drop descriptor is denied");
        assert_eq!(error.code, BpfDiag::CapabilityDenied, "{source}: {error:?}");
    }
}

#[test]
fn an_unselected_head_is_never_taken_for_a_declaration() {
    crate::install_surfaces();
    // An unknown original head stays a stray statement, whatever the report
    // label it might be given: it is not stripped as a `when` declaration.
    let error = compile_module("not_bpf SOCKET_FILTER {drop}\n").unwrap_err();
    assert_ne!(error.code, BpfDiag::CapabilityDenied);
    assert!(compile_module("not_bpf SOCKET_FILTER {drop}\nwhen XDP {pass}\n").is_err());
}

#[test]
fn bpf_frontend_uses_the_profile_stamped_tcl90_registry() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let profile = registry.profile().expect("BPF registry has a profile");
    assert_eq!(profile.name, "bpf");
    assert_eq!(
        profile.surface_query(),
        SurfaceQuery::core(Family::Tcl, "9.0").with_packages(&[PackageFloor::named("bpf")])
    );
    assert_eq!(registry.runtime_version(), Some(TclVersion::V9_0));
    assert_eq!(registry.numbers(), NumberSyntax::Tcl90);
    assert_eq!(registry.octal_fold_policy(), Some(false));
    assert!(registry.bpf_op("when").is_some(), "BPF pack is loaded");

    // Mutant: a registry built without loading the profile has the same
    // command pack but no profile, so it cannot carry BPF's release
    // facts through the registry.
    let mut unstamped = CommandRegistry::build_default();
    unstamped.load_bpf();
    assert!(unstamped.profile().is_none());
}

/// Every BPF source numeral must read through the BPF profile, never the
/// ambient grammar a Tcl 8.x interpreter installed on this worker thread.
#[test]
fn bpf_source_numbers_ignore_an_ambient_tcl85_runtime() {
    crate::install_surfaces();
    let original_syntax = runtime_syntax();
    set_runtime_syntax(NumberSyntax::Tcl85);

    let cases = [
        ("when priority", "when XDP priority 0d10 { pass }\n"),
        (
            "loop count",
            "when XDP {\n  loop 0o2 index { setint value {$index + 1} }\n  pass\n}\n",
        ),
        (
            "template binding",
            "template init {value} { setint result {$value} }\n\
             when XDP {\n  use init value=1_000\n  pass\n}\n",
        ),
        (
            "profile field offset and width",
            "profile custom { field first 0d0 0d8 }\nwhen XDP { pass }\n",
        ),
        (
            "expression literal",
            "when XDP {\n  setint value {0d10 + 1_000}\n  pass\n}\n",
        ),
    ];
    let failures: Vec<&str> = cases
        .into_iter()
        .filter_map(|(surface, source)| compile_module(source).err().map(|_| surface))
        .collect();

    set_runtime_syntax(original_syntax);
    assert!(
        failures.is_empty(),
        "BPF Tcl 9.0 numeral grammar was not used by: {}",
        failures.join(", ")
    );
}

/// The profile must reach structured conditions in every nested BPF source
/// body; otherwise `lower_to_ir` reads an ambient Tcl 8.x grammar before
/// the typed BPF lowerer can apply its target grammar.
#[test]
fn bpf_structured_bodies_ignore_an_ambient_tcl85_runtime() {
    crate::install_surfaces();
    let original_syntax = runtime_syntax();
    set_runtime_syntax(NumberSyntax::Tcl85);

    let cases = [
        (
            "top-level structured body",
            "if {0d10} { accept } else { drop }\n",
        ),
        (
            "when body",
            "when XDP {\n  if {0d10} { pass } else { drop }\n}\n",
        ),
        (
            "template body",
            "template branch {} { if {0d10} { pass } else { drop } }\n\
             when XDP {\n  use branch\n}\n",
        ),
        (
            "loop body",
            "when XDP {\n  loop 0d1 index { if {0d10} { pass } else { drop } }\n}\n",
        ),
    ];
    let failures: Vec<&str> = cases
        .into_iter()
        .filter_map(|(surface, source)| compile_module(source).err().map(|_| surface))
        .collect();

    set_runtime_syntax(original_syntax);
    assert!(
        failures.is_empty(),
        "BPF Tcl 9.0 structured lowering inherited Tcl 8.5 for: {}",
        failures.join(", ")
    );
}

#[test]
fn accept_all_compiles_to_one_program() {
    crate::install_surfaces();
    let src = "when SOCKET_FILTER priority 100 {\n  setbuf pkt ctx\n  accept\n}\n";
    let module = compile_module(src).expect("should compile");
    assert_eq!(module.programs.len(), 1);
    let decl = &module.programs[0];
    assert_eq!(decl.event, "SOCKET_FILTER");
    assert_eq!(decl.priority, 100);
    // Entry block ends in a Return (the `accept`).
    let entry = &decl.program.blocks[0];
    assert!(matches!(entry.term, Term::Return { .. }));
}

#[test]
fn drop_all_raw_dsl() {
    crate::install_surfaces();
    let module = compile_module("drop\n").expect("should compile");
    assert_eq!(module.programs.len(), 1);
    assert_eq!(module.programs[0].event, "SOCKET_FILTER");
}

#[test]
fn stray_top_level_statement_after_when_is_rejected() {
    crate::install_surfaces();
    // A stray top-level statement alongside a `when` block
    // must not be silently dropped — it is a hard error.
    let err = compile_module("when SOCKET_FILTER { setbuf pkt ctx\n accept }\ndrop\n").unwrap_err();
    assert_eq!(err.code, BpfDiag::StrayTopLevel);
    assert!(
        err.msg.contains("drop"),
        "message names the stray stmt: {}",
        err.msg
    );
}

#[test]
fn declarations_alongside_when_are_still_accepted() {
    crate::install_surfaces();
    // A recognised declaration (`profile`) beside a `when` block is fine.
    let src = "profile xdp\nwhen XDP { setbuf pkt ctx\n accept }\n";
    // Either compiles or fails for an unrelated reason — but NOT StrayTopLevel.
    if let Err(e) = compile_module(src) {
        assert_ne!(
            e.code,
            BpfDiag::StrayTopLevel,
            "a declaration must not be treated as stray: {}",
            e.msg
        );
    }
}

#[test]
fn plain_set_is_rejected() {
    crate::install_surfaces();
    let err = compile_module("when SOCKET_FILTER { set x 5\n accept }\n").unwrap_err();
    assert_eq!(err.code, BpfDiag::OutOfSubset);
}

#[test]
fn unknown_event_is_rejected() {
    crate::install_surfaces();
    let err = compile_module("when WAT { accept }\n").unwrap_err();
    assert_eq!(err.code, BpfDiag::BadEvent);
}

#[test]
fn every_registry_described_event_now_compiles() {
    crate::install_surfaces();
    // With TC and cgroup codegen implemented, every event the registry
    // describes is codegen-ready — `resolve_event`'s
    // "described, but codegen not ready" branch
    // (`BpfDiag::BadEvent` naming the event precisely rather than
    // claiming it unknown) has no live event to fire on today. It stays
    // reachable generically (dispatched off `BpfCodegen::Described`, not
    // a hardcoded event name) for whenever a future event's schema lands
    // ahead of its codegen, as TC/cgroup's did.
    // `drop` (not `pass`) is the one verdict every current program type
    // accepts (a socket filter has no `pass` — it uses `accept`).
    for name in bpf_tcl_ir::event::known_event_names() {
        let src = format!("when {name} {{ drop }}\n");
        compile_module(&src).unwrap_or_else(|e| panic!("{name} should compile: {}", e.msg));
    }
}

#[test]
fn next_is_a_valid_handler_outcome() {
    crate::install_surfaces();
    // A handler may end a path with `next` (explicit continuation).
    let src = "when XDP { setbuf p ctx\n pktlen n p\n if {$n < 20} { next }\n pass }\n";
    let module = compile_module(src).expect("next compiles");
    assert_eq!(module.programs.len(), 1);
}

#[test]
fn event_aliases_cannot_split_a_chain_or_bypass_priority_conflicts() {
    crate::install_surfaces();
    for (first, second) in [
        ("xdp", "XDP"),
        ("SOCKET", "SOCKET_FILTER"),
        ("tc", "TC_INGRESS"),
    ] {
        let source =
            format!("when {first} priority 10 {{next}}\nwhen {second} priority 10 {{drop}}\n");
        let error = compile_module(&source).unwrap_err();
        assert_eq!(error.code, BpfDiag::AmbiguousComposition, "{source}");
        let source =
            format!("when {first} priority 10 {{next}}\nwhen {second} priority 20 {{drop}}\n");
        let module = compile_module(&source).unwrap();
        assert_eq!(module.programs[0].event, first);
        assert_eq!(module.programs[1].event, second);
        assert_eq!(module.programs[0].event_id, module.programs[1].event_id);
        let chains = bpf_tcl_ir::compose::event_chains(&module);
        assert_eq!(chains.len(), 1);
        assert_eq!(chains[0].handler_indices, [0, 1]);
        assert_eq!(chains[0].priorities, [10, 20]);
    }
}

#[test]
fn display_labels_do_not_reselect_chain_or_loader_event_metadata() {
    crate::install_surfaces();
    let mut module =
        compile_module("when xdp priority 10 {next}\nwhen XDP priority 20 {pass}\n").unwrap();
    let selected = module.programs[0].event_id;
    module.programs[0].event = "SOCKET_FILTER".into();
    let chains = bpf_tcl_ir::compose::event_chains(&module);
    assert_eq!(chains.len(), 1);
    assert_eq!(chains[0].event_id, selected);
    let plan = bpf_tcl_ir::loader::DeploymentPlan::from_module("owned", &module);
    assert_eq!(plan.programs[0].event, "SOCKET_FILTER");
    assert_eq!(plan.programs[0].event_id, selected);
    assert_eq!(plan.programs[0].event_id.spec().name, "XDP");
    assert_eq!(plan.programs[0].pin, "/sys/fs/bpf/bpftcl/owned/xdp_0");
}

#[test]
fn distinct_tc_events_keep_separate_identity_despite_the_shared_elf_section() {
    crate::install_surfaces();
    let module =
        compile_module("when TC_INGRESS priority 10 {drop}\nwhen TC_EGRESS priority 10 {drop}\n")
            .unwrap();
    assert_ne!(module.programs[0].event_id, module.programs[1].event_id);
    assert_eq!(
        module.programs[0].event_id.spec().elf_section,
        module.programs[1].event_id.spec().elf_section
    );
    assert_eq!(bpf_tcl_ir::compose::event_chains(&module).len(), 2);
}

#[test]
fn two_handlers_sharing_a_priority_are_ambiguous() {
    crate::install_surfaces();
    // Same event, same explicit priority -> non-deterministic composition.
    let src = "when XDP priority 10 { pass }\nwhen XDP priority 10 { drop }\n";
    let err = compile_module(src).unwrap_err();
    assert_eq!(err.code, BpfDiag::AmbiguousComposition);
}

#[test]
fn two_handlers_with_distinct_priorities_compose() {
    crate::install_surfaces();
    let src = "when XDP priority 10 { next }\nwhen XDP priority 20 { pass }\n";
    let module = compile_module(src).expect("distinct priorities compose");
    // Lower priority first.
    assert_eq!(module.programs[0].priority, 10);
    assert_eq!(module.programs[1].priority, 20);
    let chains = bpf_tcl_ir::compose::event_chains(&module);
    assert_eq!(chains.len(), 1);
    assert_eq!(chains[0].handler_indices, vec![0, 1]);
}

#[test]
fn port_filter_compiles() {
    crate::install_surfaces();
    let src = "when SOCKET_FILTER {\n\
               setbuf pkt ctx\n\
               pktlen len pkt\n\
               if {$len < 36} { accept }\n\
               load16 dport pkt 36\n\
               if {$dport == 22} { drop }\n\
               accept\n\
               }\n";
    let module = compile_module(src).expect("port filter should compile");
    assert_eq!(module.programs.len(), 1);
    assert!(module.programs[0].program.blocks.len() >= 3);
}

#[test]
fn bpf_conditional_syntax_preserves_nested_static_branches() {
    crate::install_surfaces();
    let source = "when SOCKET_FILTER {setint x 2; if {$x == 1} then {accept} elseif {$x == 2} {if {$x > 0} {drop} else {accept}} {accept}}";
    let module = compile_module(source).expect("static BPF conditional syntax");
    assert!(module.programs[0].program.blocks.len() >= 5);
}

#[test]
fn bpf_conditional_does_not_admit_dynamic_words_or_tcl_replacement() {
    crate::install_surfaces();
    for body in [
        "setint x 1; if $x {accept}",
        "setint x 1; if {$x} $body",
        "setint x 1; if {*}{$x} {accept}",
        "setint x 1; if {$x} then",
        "rename if oldif; if {1} {accept}",
        "proc if args {return}; if {1} {accept}",
    ] {
        let source = format!("when SOCKET_FILTER {{{body}}}");
        assert!(
            compile_module(&source).is_err(),
            "unsupported BPF source: {source}"
        );
    }
}

/// Registry/lowering drift gate: every BPF-dialect command carries a
/// typed `bpf_op` descriptor, and the
/// lowerer/capability policy dispatch on that descriptor — never on a
/// command-name switch. This walks the *actual* registered BPF command set
/// and proves each command is describable, so a newly registered command
/// without a descriptor fails here rather than being silently mishandled.
#[test]
fn every_registered_bpf_command_has_a_descriptor() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let bpf_names: Vec<&str> = registry
        .command_names()
        .filter(|n| registry.bpf_op(n).is_some())
        .collect();
    assert!(
        bpf_names.len() >= 25,
        "expected the full BPF command surface, found {}",
        bpf_names.len()
    );
    for name in bpf_names {
        let op = registry.bpf_op(name).expect("descriptor present");
        // The classification the capability policy relies on must be
        // internally consistent: a verdict terminates, a gated op has a
        // packet/map effect, and the two are disjoint.
        match op.kind {
            BpfOpKind::Verdict(_) => assert!(
                op.effects.is_verdict() && !op.effects.is_gated(),
                "{name} is a verdict but misclassified"
            ),
            BpfOpKind::PacketLoad { .. }
            | BpfOpKind::PacketLen
            | BpfOpKind::MapGet
            | BpfOpKind::MapHas
            | BpfOpKind::MapSet => assert!(
                op.effects.is_gated(),
                "{name} accesses packet/map but is not gated"
            ),
            _ => {}
        }
    }
}

/// Every codegen-ready event resolvable through the registry maps to a
/// program type and the framework front-end compiles a handler for it —
/// proving the event space is registry-described end to end (no
/// string-match arm). Schema-described-but-not-ready events (TC, cgroup)
/// resolve their spec and are rejected with a *precise* diagnostic, never
/// treated as unknown.
#[test]
fn every_registry_event_is_handled_by_its_schema() {
    crate::install_surfaces();
    for event in tcl_registry::bpf_op::BPF_EVENTS {
        if event.is_codegen_ready() {
            assert!(
                bpf_tcl_ir::event::event_to_prog_type(event.name).is_some(),
                "ready event {} has no program type",
                event.name
            );
            // Its default verdict's verb is a valid handler body.
            let verb = event.default_verdict.verb();
            let src = format!("when {} {{ {verb} }}\n", event.name);
            compile_module(&src)
                .unwrap_or_else(|e| panic!("event {} handler failed: {e}", event.name));
        } else {
            assert!(
                bpf_tcl_ir::event::event_is_described(event.name),
                "non-ready event {} should be described",
                event.name
            );
            let src = format!(
                "when {} {{ {} }}\n",
                event.name,
                event.default_verdict.verb()
            );
            let err = compile_module(&src).expect_err("described event must not compile yet");
            assert_eq!(err.code, BpfDiag::BadEvent);
            assert!(
                err.msg.contains("codegen"),
                "described-event message should mention codegen: {}",
                err.msg
            );
        }
    }
}
