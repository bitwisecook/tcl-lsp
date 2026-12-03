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

//! Moved from `tcl-compiler/src/optimiser/chain_fold.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use std::collections::HashSet; // p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode; // p07-parent-use
use tcl_lexer::LexerConfig; // p07-parent-use
use tcl_registry::CommandRegistry; // p07-parent-use // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::command_binding::ModuleInvocationSource;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::chain_fold::*;
use tcl_compiler::registry_invocation::InvocationMetadataContext;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    run_unit(&cu, &registry)
}

fn run_unit(cu: &CompilationUnit, registry: &CommandRegistry) -> Vec<Optimisation> {
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&cu.ir_module);
    ctx.command_mutations.clone_from(&cu.command_mutations);
    run(&mut ctx, cu);
    ctx.optimisations
}

/// Apply every grouped O104/O130 rewrite to `source` (reverse offset
/// order so earlier edits don't shift later spans) and return the
/// rewritten text.
fn apply(source: &str) -> String {
    let mut opts: Vec<Optimisation> = run_pass(source)
        .into_iter()
        .filter(|o| o.code == DiagCode::O104 || o.code == DiagCode::O130)
        .collect();
    opts.sort_by_key(|o| std::cmp::Reverse(o.span.start()));
    let mut out = source.to_owned();
    for o in opts {
        out.replace_range(
            o.span.start() as usize..o.span.end() as usize,
            &o.replacement,
        );
    }
    out
}

/// The original 1000-level source must return without changing its depth.
/// The larger test stack accommodates full lexical/source traversal.
#[test]
fn deeply_nested_if_survives_fold_script() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("set s \"\"\nappend s foo\nappend s bar\n");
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

fn logical_unit_at(
    source: &str,
    registry: &CommandRegistry,
    availability: &str,
) -> CompilationUnit {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for(availability)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let unit = CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: LexerConfig::from_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        context,
    );
    assert!(
        unit.top_level
            .source_metadata_input()
            .unwrap()
            .has_logical_source_name_context()
    );
    unit
}

#[test]
fn chain_uses_authentic_alias_captures_and_moved_append() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    for (source, code, expected) in [
        (
            "interp alias {} extend {} append s PRE; set s {}; extend A; extend B",
            DiagCode::O104,
            "::set s PREAPREB",
        ),
        (
            "rename append moved; set s {}; moved s A; moved s B",
            DiagCode::O104,
            "::set s AB",
        ),
        (
            "interp alias {} extend {} lappend l {PRE VALUE}; set l {}; extend A; extend B",
            DiagCode::O130,
            "::set l {{PRE VALUE} A {PRE VALUE} B}",
        ),
    ] {
        let opts = run_pass(source);
        assert!(
            opts.iter()
                .any(|opt| opt.code == code && opt.replacement == expected && !opt.hint_only),
            "{source}: {opts:?}"
        );
    }
    for source in [
        "proc append args {return CUSTOM}; set s {}; append s A; append s B",
        "interp alias {} extend {} append s; rename append {}; proc append args {return CUSTOM}; set s {}; extend A; extend B",
        "rename set moved_set; moved_set s {}; append s A; append s B",
        "namespace eval N {proc append args {return CUSTOM}; set s {}; append s A; append s B}",
    ] {
        assert!(
            run_pass(source)
                .iter()
                .all(|opt| opt.code != DiagCode::O104),
            "{source}"
        );
    }
}

#[test]
fn chain_preserves_literal_scalar_names_and_closed_array_refusal() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    for (name, expected) in [
        ("$scalar(open", "{$scalar(open}"),
        ("café", "{café}"),
        ("a b", "{a b}"),
        (r"a\b", r#""a\\b""#),
    ] {
        let source = format!("set {{{name}}} {{}}; append {{{name}}} A; append {{{name}}} B");
        let opts = run_pass(&source);
        assert!(
            opts.iter().any(|opt| opt.code == DiagCode::O104
                && opt.replacement == format!("::set {expected} AB")),
            "{source}: {opts:?}"
        );
    }
    for source in [
        "set {a(k)} {}; append {a(k)} A; append {a(k)} B",
        "set {$s} {}; append s A; append s B",
        "set {scalar(open} {}; append scalar A; append scalar B",
        // A known value of the receiver's variable is not an erasure
        // receipt for its original read while forming that receiver.
        "set receiver s; set $receiver {}; append $receiver A; append $receiver B",
    ] {
        assert!(
            run_pass(source)
                .iter()
                .all(|opt| opt.code != DiagCode::O104),
            "{source}"
        );
    }
}

#[test]
fn chain_requires_supplied_function_and_module_metadata() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    let registry = registry();
    let source = "set s {}; append s A; append s B";
    let original = logical_unit_at(source, &registry, "tcl9.0");
    assert!(
        run_unit(&original, &registry)
            .iter()
            .any(|opt| opt.code == DiagCode::O104)
    );
    let mut missing_function = original.clone();
    missing_function.top_level.source_metadata_input = None;
    assert_eq!(run_unit(&missing_function, &registry).len(), 0);
    let mut stale_grammar = original.clone();
    stale_grammar.top_level.source_config.expand_syntax =
        !stale_grammar.top_level.source_config.expand_syntax;
    assert_eq!(run_unit(&stale_grammar, &registry).len(), 0);
    let mut missing_module = original.clone();
    missing_module.ir_module.source_metadata_input = None;
    assert_eq!(run_unit(&missing_module, &registry).len(), 0);
    let mut foreign = original.clone();
    let input = original.top_level.source_metadata_input().unwrap();
    foreign.top_level.source_metadata_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry(),
        input.lexer_config(),
    ));
    assert_eq!(run_unit(&foreign, &registry).len(), 0);
    // Both inputs individually belong to this command store. A different
    // availability owner must still not be borrowed across the function/module join.
    let mut different_owner = original.clone();
    different_owner.top_level.source_metadata_input =
        Some(tcl_model::input::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            std::sync::Arc::new(
                tcl_registry::model::ingress::static_context_for("tcl8.4")
                    .with_command_store(registry.snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
    assert!(
        different_owner
            .top_level
            .invocation_metadata_context(registry.facts())
            .is_some()
    );
    assert_eq!(run_unit(&different_owner, &registry).len(), 0);
    let mut detached = PassContext::new(&original.source, InterproceduralAnalysis::default());
    run(&mut detached, &original);
    assert_eq!(detached.optimisations.len(), 0);
}

#[test]
fn chain_requires_original_statement_tape_after_structured_lowering() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    // The source sidecar survives typed lowering without becoming a Native receipt.
    let registry = registry();
    let source = "set s {}; append s A; append s B";
    let original = logical_unit_at(source, &registry, "tcl9.0");
    let script = &original.ir_module.top_level;
    assert!(script.statements[0].tokens().is_none());
    assert!(
        script
            .retained_source_tokens_for_statement(&script.statements[0])
            .is_some()
    );
    assert!(
        run_unit(&original, &registry)
            .iter()
            .any(|opt| opt.code == DiagCode::O104)
    );
    let mut missing = original;
    missing.ir_module.top_level.command_binding_sites =
        tcl_compiler::command_binding::ir::CommandBindingSites::default();
    assert_eq!(run_unit(&missing, &registry).len(), 0);
}

#[test]
fn chain_uses_retained_availability_over_catalogue_generation() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    let mut registry = registry();
    let append = registry.get("append").unwrap().clone();
    registry.insert(tcl_registry::CommandSpec {
        surface: registry.get("dict").unwrap().surface,
        ..append
    });
    let source = "set s {}; append s A; append s B";
    let available = logical_unit_at(source, &registry, "tcl9.0");
    let unavailable = logical_unit_at(source, &registry, "tcl8.4");
    assert!(
        run_unit(&available, &registry)
            .iter()
            .any(|opt| opt.code == DiagCode::O104)
    );
    assert_eq!(run_unit(&unavailable, &registry).len(), 0);
}

#[test]
fn traced_interleaved_write_ends_chain() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    let source = "proc observe args {puts $::s}; trace add variable ::t write observe; set s {}; set t A; append s B";
    assert!(
        run_pass(source)
            .iter()
            .all(|opt| opt.code != DiagCode::O104)
    );
}

#[test]
fn string_chain_folds_to_single_set() {
    crate::install_surfaces();
    let opts = run_pass("set s \"\"\nappend s foo\nappend s bar");
    let fold = opts
        .iter()
        .find(|o| o.code == DiagCode::O104 && o.replacement.starts_with("::set"))
        .expect("expected an O104 fold");
    assert_eq!(fold.replacement, "::set s foobar");
    // One fold + two deletions, all in one group.
    let o104: Vec<_> = opts.iter().filter(|o| o.code == DiagCode::O104).collect();
    assert_eq!(o104.len(), 3);
    let groups: HashSet<_> = o104.iter().filter_map(|o| o.group).collect();
    assert_eq!(groups.len(), 1);
}

#[test]
fn string_chain_rewrite_applies_cleanly() {
    crate::install_surfaces();
    assert_eq!(
        apply("set s \"\"\nappend s foo\nappend s bar"),
        "::set s foobar"
    );
    assert_eq!(
        apply("set s start\nappend s _mid\nappend s _end"),
        "::set s start_mid_end",
    );
}

#[test]
fn chain_continues_past_interleaved_literal_set() {
    crate::install_surfaces();
    // `set t 1` writes a *different* variable with a static literal, so
    // the build chain folds across it (precise-flow); the interleaved
    // statement stays in place.
    assert_eq!(
        apply("set s \"\"\nset t 1\nappend s foo\nappend s bar"),
        "set t 1\n::set s foobar",
    );
}

#[test]
fn chain_breaks_on_interleaved_dynamic_statement() {
    crate::install_surfaces();
    // A `puts $s` reads the accumulator — `classify_write` returns
    // None for it, so the chain must NOT fold across it (only the
    // trailing two appends, which is a fresh sub-chain of length < 2).
    let opts = run_pass("set s \"\"\nputs $s\nappend s foo\nappend s bar");
    let fold = opts
        .iter()
        .find(|o| o.code == DiagCode::O104 && o.replacement.starts_with("::set s"));
    // The `set s ""; puts $s` prefix breaks; the two trailing appends
    // have no anchoring `set`, so no fold fires.
    assert!(
        fold.is_none(),
        "must not fold across a reader, got {opts:?}"
    );
}

#[test]
fn list_chain_folds_with_lappend() {
    crate::install_surfaces();
    assert_eq!(
        apply("set l {}\nlappend l a\nlappend l b c"),
        "::set l {a b c}"
    );
}

#[test]
fn list_chain_quotes_spacey_elements() {
    crate::install_surfaces();
    // An element containing a space must be re-quoted as a list word.
    assert_eq!(
        apply("set l {}\nlappend l {a b}\nlappend l c"),
        "::set l {{a b} c}"
    );
}

/// A `$var` piece the lattice proves constant folds through the value
/// at that statement: the non-consecutive O104 chain, and its
/// exact-value twin (#2052).
#[test]
fn var_piece_proven_by_the_lattice_folds_the_chain() {
    crate::install_surfaces();
    let out = apply("set s hello\nset p again\nappend s $p\nputs $s\n");
    assert_eq!(out, "set p again\nset s helloagain\nputs $s\n");
    let out = apply("set s hello\nset p { again}\nappend s $p\nputs $s\n");
    assert!(
        out.contains("hello again") && !out.contains("append"),
        "the leading space is kept: {out:?}"
    );
    let out = apply("set l {}\nset e {b c}\nlappend l a $e\nputs $l\n");
    assert_eq!(out, "set e {b c}\nset l {a {b c}}\nputs $l\n");
}

/// An unproven `$var` piece still ends the run.
#[test]
fn unproven_var_piece_ends_the_run() {
    crate::install_surfaces();
    let src = "set s hello\nappend s $p\nappend s x\nputs $s\n";
    let opts = run_pass(src);
    assert!(
        !opts.iter().any(|o| o.code == DiagCode::O104),
        "an unproven `$p` cannot be folded: {opts:?}"
    );
}

/// The write chain is classified by the resolved cell update, so the
/// qualified spelling of the same command extends it too.
/// [`run_pass`] under the module's own command-trust fact, as the
/// optimiser entry points install it.
fn run_pass_under_the_module_trust(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut ctx = crate::unit_p07::optimiser::pass_context::build_pass_context(
        &cu,
        &registry,
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    run(&mut ctx, &cu);
    ctx.optimisations
}

/// A typed assignment keeps no head of its own, so the chain asks every
/// registry spelling of the assignment operation: with `proc set` in
/// scope, `set s foo` never assigns (tclsh 8.4.20 – 9.1b0: the chain's
/// `puts $s` prints `bar`, where the fold would store `foobar`). A
/// shadowed call head declines the same way, and the controls fold.
#[test]
fn a_shadowed_head_anchors_or_extends_no_chain() {
    crate::install_surfaces();
    let chain = "set s foo\nappend s bar\nputs $s\n";
    let folds = |src: &str| {
        run_pass_under_the_module_trust(src)
            .iter()
            .any(|o| o.code == DiagCode::O104 || o.code == DiagCode::O130)
    };
    assert!(folds(chain), "the unshadowed chain folds");
    assert!(
        !folds(&format!("proc set {{args}} {{return ZZZ}}\n{chain}")),
        "a shadowed `set` anchors no chain"
    );
    assert!(
        !folds(&format!("proc append {{args}} {{return ZZZ}}\n{chain}")),
        "a shadowed `append` extends no chain"
    );
}

#[test]
fn qualified_spelling_of_the_cell_update_extends_the_chain() {
    crate::install_surfaces();
    let out = apply("set s foo\n::append s bar\nputs $s\n");
    assert_eq!(out, "set s foobar\nputs $s\n");
}

#[test]
fn single_write_does_not_fold() {
    crate::install_surfaces();
    let opts = run_pass("set s \"\"\nappend s foo");
    // set + one append = 2 writes → folds (the chain needs >= 2 writes).
    assert!(opts.iter().any(|o| o.code == DiagCode::O104));
    // But a lone set is not a chain.
    let opts = run_pass("::set s foo");
    assert!(opts.iter().all(|o| o.code != DiagCode::O104));
}

#[test]
fn dynamic_value_ends_the_run() {
    crate::install_surfaces();
    // `append s $x` is dynamic — the chain stops before it, and the
    // `set; append foo` prefix (2 writes) still folds.
    let opts = run_pass("set s \"\"\nappend s foo\nappend s $x");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O104 && o.replacement == "::set s foo")
    );
}

#[test]
fn intervening_read_ends_the_run_but_folds_prefix() {
    crate::install_surfaces();
    // `puts $s` reads the accumulator, ending the run after `append s
    // foo`. The consecutive prefix still folds to `set s foo` (the same
    // value `puts` observes); the trailing `append s bar` is not folded
    // into it. Matches `finish_chain`-on-read behaviour.
    let opts = run_pass("set s \"\"\nappend s foo\nputs $s\nappend s bar");
    let folds: Vec<&str> = opts
        .iter()
        .filter(|o| o.code == DiagCode::O104 && o.replacement.starts_with("::set"))
        .map(|o| o.replacement.as_str())
        .collect();
    assert_eq!(folds, ["::set s foo"], "got {opts:?}");
}

#[test]
fn escaping_global_var_not_folded() {
    crate::install_surfaces();
    // `s` is global — every write is visible to other scopes.
    let opts = run_pass("proc ::f {} { global s\nset s \"\"\nappend s foo\nappend s bar }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O104),
        "global var must not fold, got {opts:?}",
    );
}

#[test]
fn cross_event_var_not_folded() {
    crate::install_surfaces();
    let src = "set s \"\"\nappend s foo\nappend s bar";
    let registry = registry();
    let cu = CompilationUnit::build_for_profile(
        src,
        registry.facts(),
        false,
        tcl_dialect::DialectProfile::plain_tcl(),
    );
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&cu.ir_module);
    ctx.command_mutations.clone_from(&cu.command_mutations);
    ctx.cross_event_vars.insert("s".to_owned());
    run(&mut ctx, &cu);
    assert!(ctx.optimisations.iter().all(|o| o.code != DiagCode::O104));
}

#[test]
fn folds_inside_proc_body() {
    crate::install_surfaces();
    assert_eq!(
        apply("proc ::f {} {\n    set s \"\"\n    append s a\n    append s b\n}"),
        "proc ::f {} {\n    ::set s ab\n}",
    );
}

/// A computed variable name between the writes can hit the
/// accumulator under a spelling `classify_write` cannot see (`f acc`
/// returns `zzz b` in tclsh; the fold's `a b` would be a miscompile), so
/// the whole proc abstains from O104 / O130.
#[test]
fn dynamic_name_write_blocks_chain_fold() {
    crate::install_surfaces();
    let src =
        "proc ::f {name} { set acc {}; lappend acc a; set $name zzz; lappend acc b; return $acc }";
    let opts = run_pass(src);
    assert!(
        opts.iter()
            .all(|o| o.code != DiagCode::O130 && o.code != DiagCode::O104),
        "dynamic-name proc must not chain-fold, got {opts:?}",
    );
}

/// A write trace observes every intermediate store. The
/// module fact records the trace target `::acc` canonically as `acc`, so
/// the unqualified chain over `acc` must be protected too.
#[test]
fn traced_variable_blocks_chain_fold() {
    crate::install_surfaces();
    let src = "proc onw {a b c} { puts trace }\ntrace add variable ::acc write ::onw\nset acc {}\nlappend acc a\nlappend acc b";
    let opts = run_pass(src);
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O130),
        "traced accumulator must not chain-fold, got {opts:?}",
    );
}

/// A dynamic trace target (`trace add variable $n …`)
/// makes every name potentially traced, so no chain folds at all.
#[test]
fn dynamic_trace_target_blocks_chain_fold() {
    crate::install_surfaces();
    let src = "proc onw {a b c} { puts trace }\ntrace add variable $n write ::onw\nset acc {}\nlappend acc a\nlappend acc b";
    let opts = run_pass(src);
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O130),
        "dynamic trace target must block every chain fold, got {opts:?}",
    );
}
#[test]
fn actual_jim_chain_advice_cannot_become_a_logical_rewrite() {
    crate::install_surfaces();
    // naming.optimisation.original-source-purpose
    // docs/design/analysis/name-resolution-proofs/optimisation-original-source-purpose.md
    let source = "set s {}; append s FIRST; append s SECOND";
    // Actual software Vm entry; no external Jim/provider execution.
    let environment = tcl_registry::model::ingress::resolve_environment("jimtcl");
    let profile = environment.unit_profile();
    let context = environment.default_context_registry();
    let registry = context.commands();
    let (_owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    assert!(captured.command_name_policy().is_none());
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let native = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_file_grammar(environment.grammar()),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let metadata = tcl_compiler::registry_invocation::InvocationMetadataContext::for_module(
        registry.facts(),
        &native.ir_module,
    )
    .unwrap();
    assert!(metadata.permits_logical_source_names());
    assert_eq!(
        native
            .ir_module
            .original_invocation_source_purpose(registry.facts(), metadata),
        Some(tcl_compiler::command_binding::OriginalInvocationSourcePurpose::Execution)
    );
    assert!(
        run_unit(&native, registry)
            .iter()
            .all(|advice| advice.hint_only)
    );
    // Same assistance input, independently retained Logical source driver.
    let input = metadata.source_analysis_input().unwrap();
    let logical_entry =
        tcl_compiler::command_binding::SourceAnalysisEntry::for_logical_source(input).unwrap();
    let logical = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&logical_entry),
        std::sync::Arc::clone(&context),
    );
    let advice = run_unit(&logical, registry);
    assert_ne!(advice.len(), 0);
    assert!(advice.iter().all(|advice| !advice.hint_only));
}
#[test]
fn retained_authored_simulation_chain_layout_stays_hint_only() {
    crate::install_surfaces();
    // naming.optimisation.original-source-purpose
    // docs/design/analysis/name-resolution-proofs/optimisation-original-source-purpose.md
    // Actual authored source entry/policy; no supplied Native interpreter.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let registry = context.commands();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let config = tcl_lexer::LexerConfig::for_dialect("tcl9.0");
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let policy = tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
        tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V9_0),
    );
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        metadata_context:
            tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::for_source_input(
                Some(&input),
            ),
        execution_name_policy: Some(policy),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_context_registry(
        "set s {}; append s FIRST; append s SECOND",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let metadata =
        InvocationMetadataContext::for_module(registry.facts(), &unit.ir_module).unwrap();
    assert!(unit.ir_module.source_entry().native_entry.is_none());
    assert_eq!(
        unit.ir_module
            .original_invocation_source_purpose(registry.facts(), metadata),
        Some(tcl_compiler::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation)
    );
    let advice = run_unit(&unit, registry);
    assert_ne!(advice.len(), 0);
    assert!(advice.iter().all(|advice| advice.hint_only));
}

#[test]
fn native_chain_layout_never_grants_erasure() {
    crate::install_surfaces();
    // naming.optimiser.original-chain-write-metadata
    // docs/design/analysis/name-resolution-proofs/optimiser-original-chain-write-metadata.md
    // Original API receipts only; this is not a native execution comparison.
    let source = "set s {}; append s A; append s B";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(dialect);
        let registry = context.commands();
        let profile = registry.profile().unwrap();
        let capture = crate::unit_support::native_entry::captured_native_entry(profile);
        let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
            native_entry: Some(std::sync::Arc::new(capture.as_entry().clone())),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        };
        let config = LexerConfig::from_grammar(profile.grammar);
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry(),
            config,
        );
        let unit = CompilationUnit::build_with_analysis_input(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            Some(&entry),
            &input,
        );
        assert!(
            !unit
                .top_level
                .source_metadata_input()
                .unwrap()
                .has_logical_source_name_context()
        );

        let opts = run_unit(&unit, registry);
        assert!(opts.iter().all(|opt| opt.hint_only), "{dialect}: {opts:?}");
        assert_eq!(
            tcl_compiler::optimiser::apply_optimisations(source, &opts),
            source
        );
    }
}
