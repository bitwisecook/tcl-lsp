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

//! Moved from `tcl-compiler/src/optimiser/end_offset.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::end_offset::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let reg = registry();
    let cu = CompilationUnit::build_for(source, reg.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(reg.facts());
    run(&mut ctx, &cu);
    ctx.optimisations
}

/// The replacement and the exact source slice the rewrite targets.
fn o128_rewrite(source: &str) -> Option<(String, String)> {
    let reg = registry();
    let cu = CompilationUnit::build_for(source, reg.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(reg.facts());
    run(&mut ctx, &cu);
    let opt = ctx
        .optimisations
        .into_iter()
        .find(|o| o.code == DiagCode::O128)?;
    let slice = source
        .get(opt.span.start() as usize..opt.span.end() as usize)?
        .to_owned();
    Some((slice, opt.replacement))
}

/// `collect_statement_spans` recurses once per nested
/// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch` body, so it needs a
/// depth cap of its own. Transitively bounded to `MAX_LOWER_NEST_DEPTH`
/// (256) by the lowering pass, so this is defence-in-depth / consistency
/// with every other full-tree walker in this crate, not a
/// currently-reproducible crash. 1000 levels of source nesting is
/// comfortably past that cap; the assertion is that `run_pass`
/// returns at all, not what it returns. Spawns its own big-stack
/// thread since the lexer/CST/segmenter stages upstream of the
/// lowering cap still walk the full un-truncated source nesting before
/// that cap trims it — same rationale as
/// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
#[test]
fn deeply_nested_if_survives_collect_statement_spans() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("lindex $L [expr {[llength $L] - 1}]\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = run_pass(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn original_end_offset_hints_use_typed_targets_and_written_operand_origins() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    for source in [
        "lindex $L [expr {[llength $L] - 1}]",
        "rename lindex pick; rename llength size; rename expr calculate; pick $L [calculate {[size $L] - 1}]",
        "interp alias {} pick {} lindex; interp alias {} size {} llength; pick $L [expr {[size $L] - 1}]",
        "interp alias {} chars {} string length; interp alias {} character {} string index; character $s [expr {[chars $s] - 2}]",
    ] {
        let candidates = run_pass(source);
        assert_eq!(
            candidates
                .iter()
                .filter(|candidate| candidate.code == DiagCode::O128)
                .count(),
            1,
            "{source}: {candidates:?}"
        );
    }
    for source in [
        "proc lindex args {return CUSTOM}; lindex $L [expr {[llength $L] - 1}]",
        "proc llength args {return CUSTOM}; lindex $L [expr {[llength $L] - 1}]",
        "proc expr args {return CUSTOM}; lindex $L [expr {[llength $L] - 1}]",
        "rename llength {}; lindex $L [expr {[llength $L] - 1}]",
        "interp alias {} picked {} lindex CAPTURED; picked [expr {[llength $L] - 1}]",
        "lindex $L [expr {[llength $L] - 010}]",
    ] {
        assert!(
            run_pass(source)
                .iter()
                .all(|candidate| candidate.code != DiagCode::O128),
            "{source}"
        );
    }
}

#[test]
fn end_offset_applicability_requires_actual_module_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual original registrations are retained independently of metadata
    // availability. The owner stays alive through every refusal control.
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut catalogue = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut descriptor = catalogue.get("lindex").unwrap().clone();
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    catalogue.insert(descriptor);
    let current = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(catalogue)));
    let registry = current.commands();
    let (_owner, native) = crate::unit_support::native_entry::captured_native_entry_with_owner(
        registry.profile().unwrap(),
    );
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        invocation_dialect: registry
            .profile()
            .map(tcl_native_model::InvocationDialect::of_profile),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        native_entry: Some(std::sync::Arc::new(native)),
        ..tcl_compiler::command_binding::SourceAnalysisEntry::default()
    };
    let mut unit = CompilationUnit::build_with_context_registry(
        "set L {a b c}; lindex $L [expr {[llength $L] - 2}]",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
            dialect: registry.profile(),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&current),
    );
    let mut context = PassContext::new(&unit.source, InterproceduralAnalysis::default());
    context.registry = Some(registry.facts());
    context.dialect = registry.profile();
    run(&mut context, &unit);
    assert!(
        context
            .optimisations
            .iter()
            .any(|candidate| candidate.code == DiagCode::O128 && !candidate.hint_only)
    );
    let original = unit.ir_module.top_level.clone();
    let input = unit.ir_module.source_metadata_input.clone().unwrap();
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(std::sync::Arc::clone(registry)),
    );
    assert!(std::sync::Arc::ptr_eq(older.commands(), registry));
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    for withheld in [Some(older), Some(foreign), None] {
        unit.ir_module.source_metadata_input = withheld.map(|availability| {
            tcl_model::input::ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                availability,
                input.lexer_config(),
            )
        });
        let mut context = PassContext::new(&unit.source, InterproceduralAnalysis::default());
        context.registry = Some(registry.facts());
        context.dialect = registry.profile();
        run(&mut context, &unit);
        assert!(
            context
                .optimisations
                .iter()
                .filter(|candidate| candidate.code == DiagCode::O128)
                .all(|candidate| candidate.hint_only)
        );
        assert_eq!(unit.ir_module.top_level, original);
    }
}

#[test]
fn end_offset_candidates_do_not_erase_read_trace_schedules() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let source = "set L {a b}; proc observe args {}; trace add variable L read observe; lindex $L [expr {[llength $L] - 1}]";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(registry.facts());
    run(&mut ctx, &cu);
    let candidates: Vec<_> = ctx
        .optimisations
        .iter()
        .filter(|candidate| candidate.code == DiagCode::O128)
        .collect();
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].hint_only);
}

#[test]
fn closed_known_list_schedule_can_erase_only_the_redundant_read() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let source = "set L {a b c}; lindex $L [expr {[llength $L] - 2}]";
        let cu = CompilationUnit::build_for(source, registry.facts(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.registry = Some(registry.facts());
        ctx.dialect = registry.profile();
        run(&mut ctx, &cu);
        let candidate = ctx
            .optimisations
            .iter()
            .find(|candidate| candidate.code == DiagCode::O128)
            .unwrap();
        assert!(
            !candidate.hint_only,
            "{profile}: {candidate:?}; preparations={:?}; reads={:?}",
            cu.ir_module
                .top_level
                .facts
                .expression_preparations
                .iter()
                .map(|proof| {
                    (
                        proof.invocation.offset,
                        proof.source.base(),
                        proof.source.text.as_ref(),
                        proof.witness.tree(),
                    )
                })
                .collect::<Vec<_>>(),
            cu.ir_module
                .top_level
                .statements
                .last()
                .unwrap()
                .tokens()
                .unwrap()
                .facts
                .variable_accesses
                .iter()
                .map(|read| {
                    (
                        &read.original_spelling,
                        read.source.span,
                        read.context_residual(),
                        read.context_alternatives().len(),
                    )
                })
                .collect::<Vec<_>>(),
        );
        assert_eq!(candidate.replacement, "end-1");
    }
}

#[test]
fn closed_schedule_retains_list_conversion_for_a_shared_numeric_input() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let owner = tcl_registry::model::ingress::static_context_for(profile);
        let registry = owner.commands();
        let source = "set L [expr {2 + 2}]; set alias $L; lindex $L [expr {[llength $L] - 1}]; concat $alias [list]";
        let cu = CompilationUnit::build_for(source, registry.facts(), false);
        let mut context = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        context.registry = Some(registry.facts());
        context.dialect = registry.profile();
        run(&mut context, &cu);
        let candidate = context
            .optimisations
            .iter()
            .find(|candidate| candidate.code == DiagCode::O128)
            .unwrap();
        assert!(!candidate.hint_only, "{profile}: {candidate:?}");
        assert_eq!(candidate.replacement, "end");
    }
}

#[test]
fn repeated_read_rewrite_declines_unknown_invalid_and_replaced_schedules() {
    crate::install_surfaces();
    for source in [
        "lindex $L [expr {[llength $L] - 1}]",
        r"set L \{; lindex $L [expr {[llength $L] - 1}]",
        "set L {a b}; proc llength args {return 2}; lindex $L [expr {[llength $L] - 1}]",
        "set L {a b}; proc expr args {return 1}; lindex $L [expr {[llength $L] - 1}]",
        "set L {a b}; lindex $L [expr {[llength $L] - 3}]",
    ] {
        assert!(
            run_pass(source)
                .iter()
                .filter(|candidate| candidate.code == DiagCode::O128)
                .all(|candidate| candidate.hint_only),
            "{source}"
        );
    }
}

#[test]
fn lindex_last_element_rewrites_to_end() {
    crate::install_surfaces();
    let (slice, repl) = o128_rewrite("lindex $L [expr {[llength $L] - 1}]").unwrap();
    assert_eq!(slice, "[expr {[llength $L] - 1}]");
    assert_eq!(repl, "end");
}

#[test]
fn lindex_offset_two_rewrites_to_end_minus_one() {
    crate::install_surfaces();
    let (_slice, repl) = o128_rewrite("lindex $L [expr {[llength $L] - 2}]").unwrap();
    assert_eq!(repl, "end-1");
}

#[test]
fn string_range_last_char_rewrites_to_end() {
    crate::install_surfaces();
    let (slice, repl) = o128_rewrite("string range $s 0 [expr {[string length $s] - 1}]").unwrap();
    assert_eq!(slice, "[expr {[string length $s] - 1}]");
    assert_eq!(repl, "end");
}

#[test]
fn lrange_rewrites_both_index_positions() {
    crate::install_surfaces();
    let opts = run_pass("lrange $L [expr {[llength $L] - 3}] [expr {[llength $L] - 1}]");
    let repls: Vec<&str> = opts
        .iter()
        .filter(|o| o.code == DiagCode::O128)
        .map(|o| o.replacement.as_str())
        .collect();
    assert!(repls.contains(&"end-2"), "got {repls:?}");
    assert!(repls.contains(&"end"), "got {repls:?}");
}

#[test]
fn mismatched_container_does_not_rewrite() {
    crate::install_surfaces();
    // The length is of `$A` but the indexed list is `$L` — rewriting
    // to `end` would change semantics.
    let opts = run_pass("lindex $L [expr {[llength $A] - 1}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O128),
        "mismatched container must not rewrite, got {opts:?}",
    );
}

#[test]
fn bare_llength_index_is_not_end_offset() {
    crate::install_surfaces();
    // `[llength $L]` (no subtraction) is one past the last index.
    let opts = run_pass("lindex $L [expr {[llength $L]}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O128),
        "got {opts:?}"
    );
}

#[test]
fn linsert_is_excluded() {
    crate::install_surfaces();
    let opts = run_pass("linsert $L [expr {[llength $L] - 1}] x");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O128),
        "got {opts:?}"
    );
}

#[test]
fn rewrites_inside_proc_body() {
    crate::install_surfaces();
    let (_slice, repl) =
        o128_rewrite("proc ::f {L} { return [lindex $L [expr {[llength $L] - 1}]] }").unwrap();
    assert_eq!(repl, "end");
}
