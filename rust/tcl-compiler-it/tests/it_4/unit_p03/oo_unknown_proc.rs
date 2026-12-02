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

//! Moved from `tcl-compiler/src/analyser/oo/tests/unknown_proc.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_compiler::signature_scan::types::ParamDef;

fn param(name: &str) -> ParamDef {
    ParamDef {
        name: name.to_string(),
        has_default: false,
        default_value: None,
    }
}

fn logical_unknown_input(
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> tcl_compiler::analyser::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    )
}

fn logical_unknown_analyser() -> Analyser {
    let input = logical_unknown_input(tcl_registry::model::ingress::context_for_profile(
        tcl_dialect::DialectProfile::plain_tcl(),
    ));
    assert!(input.has_logical_source_name_context());
    Analyser::new().with_resolved_input(input)
}

/// Depth coverage: `walk_unknown_stmt` recurses once per nested
/// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch`/`Block`/`UpFrame`
/// body, with no depth cap of its own. Transitively bounded to
/// `MAX_LOWER_NEST_DEPTH`
/// (256) by the lowering pass today, so this is defence-in-depth /
/// consistency with every other full-tree walker in this crate, not a
/// currently-reproducible crash. 1000 levels of *source* nesting is
/// comfortably past this new cap; the assertion is that
/// `extract_unknown_proc_info` returns at all, not what it returns.
/// Spawns its own big-stack thread since the lexer/CST/segmenter
/// stages upstream of `walk_unknown_stmt`'s own new cap still walk the
/// full un-truncated source nesting before lowering's cap trims it —
/// same rationale as `structured::tests::deeply_nested_if_survives_structured_walk`.
#[test]
fn extract_unknown_proc_info_survives_deep_nesting() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut body = String::new();
    for _ in 0..DEPTH {
        body.push_str("if {1} {\n");
    }
    body.push_str("exec ls\n");
    for _ in 0..DEPTH {
        body.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let mut a = Analyser::new();
            let _ = a.extract_unknown_proc_info(&body, &[param("cmd"), param("args")]);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn original_unknown_case_advice_keeps_captured_ordinals_and_literal_parameter_names() {
    crate::install_surfaces();
    // naming.compiler.original-unknown-handler-source-context
    // docs/design/analysis/name-resolution-proofs/compiler-original-unknown-handler-source-context.md
    let source = "interp alias {} ::choisiré {} switch -exact; ::choisiré $cmd {é {return 1} default {return 0}}";
    let mut analyser = logical_unknown_analyser();
    let info = analyser.extract_unknown_proc_info(source, &[param("cmd")]);
    assert!(info.dispatch_targets.contains("é"));
    let [residual] = info.case_body_residuals.as_slice() else {
        panic!("the captured selector retains a case residual")
    };
    assert!(residual.selection_unknown);
    assert_eq!(residual.bodies[0].argument, 2);
    assert_eq!(residual.bodies[0].list_element, Some(1));
    assert_eq!(residual.patterns[0].argument, 2);
    assert_eq!(residual.patterns[0].list_element, Some(0));

    for source in [
        "switch -exact $cmdSuffix {foo {return 1}}",
        "switch -exact {$cmd} {foo {return 1}}",
        "switch -exact $cmd(index) {foo {return 1}}",
    ] {
        let info = analyser.extract_unknown_proc_info(source, &[param("cmd")]);
        assert!(info.dispatch_targets.is_empty(), "{source}");
        assert!(info.case_body_residuals.is_empty(), "{source}");
    }
    let info = analyser.extract_unknown_proc_info(
        "switch -exact ${$cmd} {literal {return 1}}",
        &[param("$cmd")],
    );
    assert!(info.dispatch_targets.contains("literal"));
}

#[test]
fn extract_unknown_proc_info_exact_switch_collects_dispatch_targets() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"switch -exact $cmd {
            foo { return 1 }
            bar { return 2 }
            default { return 0 }
        }";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(!info.empty_stub);
    assert!(info.dispatch_targets.contains("foo"));
    assert!(info.dispatch_targets.contains("bar"));
    assert!(!info.dispatch_targets.contains("default"));
    assert!(!info.has_pattern_dispatch);
}

#[test]
fn extract_unknown_proc_info_glob_switch_marks_pattern_dispatch() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"switch -glob $cmd {
            foo* { return 1 }
            *bar { return 2 }
        }";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(info.has_pattern_dispatch);
    assert_eq!(info.dispatch_targets.len(), 0);
}

#[test]
fn extract_unknown_proc_info_chains_original_via_known_target() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"rename unknown _original_unknown
_original_unknown $cmd $args";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(info.chains_original);
}

#[test]
fn unknown_handler_effects_require_the_live_implementation() {
    crate::install_surfaces();
    for (body, flag) in [
        ("proc exec args {}; exec $cmd", "exec"),
        ("proc auto_load args {}; auto_load $cmd", "load"),
        ("_original_unknown $cmd", "chain"),
        ("if {$condition} {rename exec {}}; exec $cmd", "exec"),
    ] {
        let mut analyser = logical_unknown_analyser();
        let info = analyser.extract_unknown_proc_info(body, &[param("cmd")]);
        let claimed = match flag {
            "exec" => info.has_exec,
            "load" => info.has_auto_load,
            _ => info.chains_original,
        };
        assert!(
            !claimed,
            "unproved implementation acquired builtin effects: {body}"
        );
    }
    let mut analyser = Analyser::new();
    let result = analyser.analyse(
        "proc exec args {}; proc unknown {cmd args} {exec $cmd}",
        "tcl8.6",
    );
    assert!(!result.unknown_proc_info.as_ref().unwrap().has_exec);
}

#[test]
fn unknown_handler_effects_follow_resolved_alias_arguments() {
    crate::install_surfaces();
    let mut analyser = logical_unknown_analyser();
    let info = analyser.extract_unknown_proc_info(
        "interp alias {} ensure {} package require; ensure Tcl",
        &[param("cmd")],
    );
    assert!(info.has_auto_load);
}

#[test]
fn original_unknown_operation_advice_keeps_actual_availability_and_captured_sources() {
    // naming.compiler.original-unknown-handler-source-context
    // docs/design/analysis/name-resolution-proofs/compiler-original-unknown-handler-source-context.md
    // Operation descriptions are conditional source advice, without an
    // executed load, Native handler, cell, frame or Normal certificate.
    use std::sync::Arc;
    crate::install_surfaces();
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut loader = registry.get("package").unwrap().clone();
    loader.name = "context_package";
    loader.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    let mut subcommands = loader.subcommands.to_vec();
    subcommands
        .iter_mut()
        .find(|subcommand| subcommand.name == "require")
        .unwrap()
        .surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    loader.subcommands = Box::leak(subcommands.into_boxed_slice());
    registry.insert(loader);
    let current = Arc::new(baseline.with_command_store(Arc::new(registry)));
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.commands())),
    );
    assert!(Arc::ptr_eq(current.commands(), older.commands()));
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = |context| {
        tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, context, config)
    };
    let source = "interp alias {} ::chargeré {} context_package require; ::chargeré Tcl";
    let mut analyser = Analyser::new().with_resolved_input(input(Arc::clone(&current)));
    assert!(
        analyser
            .extract_unknown_proc_info(source, &[param("cmd")])
            .has_auto_load
    );
    analyser.registry = Some(
        tcl_registry::model::ingress::static_context_for("f5-irules")
            .commands()
            .snapshot()
            .shared_registry(),
    );
    assert!(
        analyser
            .extract_unknown_proc_info(source, &[param("cmd")])
            .has_auto_load
    );
    let mut unavailable = Analyser::new().with_resolved_input(input(older));
    assert!(
        !unavailable
            .extract_unknown_proc_info(source, &[param("cmd")])
            .has_auto_load
    );
    let replaced = "proc context_package args {}; interp alias {} ensure {} context_package require; ensure Tcl";
    assert!(
        !analyser
            .extract_unknown_proc_info(replaced, &[param("cmd")])
            .has_auto_load
    );
}

#[test]
fn extract_unknown_proc_info_detects_exec_call() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"exec $cmd {*}$args";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(info.has_exec);
}

#[test]
fn extract_unknown_proc_info_detects_auto_load_call() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"auto_load $cmd";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(info.has_auto_load);
}

#[test]
fn extract_unknown_proc_info_case_insensitive_via_string_tolower() {
    crate::install_surfaces();
    let mut a = logical_unknown_analyser();
    let body = r"switch -exact [string tolower $cmd] {
            foo { return 1 }
        }";
    let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
    assert!(info.case_insensitive);
    assert!(info.dispatch_targets.contains("foo"));
}

#[test]
fn extract_unknown_proc_info_no_first_param_defaults_to_cmd() {
    crate::install_surfaces();
    // Empty params list — the helper should fall back to
    // ``"cmd"`` as the dispatch-subject variable name.
    let mut a = logical_unknown_analyser();
    let body = r"switch -exact $cmd { foo { return 1 } }";
    let info = a.extract_unknown_proc_info(body, &[]);
    assert!(info.dispatch_targets.contains("foo"));
}
