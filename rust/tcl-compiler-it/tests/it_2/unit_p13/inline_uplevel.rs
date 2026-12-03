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

//! Moved from `tcl-compiler/src/inline_uplevel.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::{Module, Script, Statement};
use tcl_compiler::inline_uplevel::*;
use tcl_compiler::lowering::Lowerer;
use tcl_compiler::lowering::lower_to_ir_with;
use tcl_registry::CommandRegistry;

fn reg() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").expect("C Tcl 8.6 profile"),
    )
}

fn lower_to_ir(source: &str, registry: &CommandRegistry) -> Module {
    let profile = registry.profile().expect("selected test interpreter");
    let mut lowerer = Lowerer::with_config(
        registry.facts(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    lowerer.set_source_analysis_options(tcl_compiler::command_binding::SourceAnalysisOptions {
        unknown_entry: false,
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
    });
    lower_to_ir_with(lowerer, source)
}

fn fixture_id(module: &Module, display: &str) -> tcl_compiler::command_binding::ir::ProcedureId {
    let mut matching = module
        .procedures
        .iter()
        .filter(|(_, body)| body.qualified_name == display);
    let id = *matching.next().expect("authored fixture body").0;
    assert!(matching.next().is_none(), "ambiguous authored fixture body");
    id
}

/// Inline `body` through `proc dispatcher {body} { uplevel 1 $body }` and
/// report how many callsites collapsed to a spliced `Block`.
fn dispatched_blocks(body: &str) -> usize {
    let src = format!("proc dispatcher {{body}} {{ uplevel 1 $body }}\ndispatcher {{{body}}}");
    let mut m = lower_to_ir(&src, &reg());
    inline_uplevel_passthrough(&mut m, reg().facts());
    count_blocks(&m.top_level)
}

fn count_blocks(script: &Script) -> usize {
    let mut n = 0;
    for stmt in &script.statements {
        if let Statement::Block { .. } = stmt {
            n += 1;
        }
    }
    n
}

#[test]
fn absolute_level_one_is_not_static_passthrough() {
    crate::install_surfaces();
    // `uplevel #1` counts *down* from the global frame, so it is not the
    // caller's-frame idiom `uplevel 1` denotes. Both carry the magnitude
    // 1; only the `absolute` flag separates them.
    let m = lower_to_ir("proc reset {} { uplevel #1 {set counter 0} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
    let relative = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
    assert!(
        !detect_static_passthrough(&relative, reg().facts()).is_empty(),
        "the relative form is still recognised",
    );
}

#[test]
fn body_with_only_assignment_has_no_frame_reach() {
    crate::install_surfaces();
    let m = lower_to_ir("set x 1", &reg());
    assert!(!body_has_frame_reach(&m.top_level, reg().facts()));
}

#[test]
fn frame_shift_zero_is_not_static_passthrough() {
    crate::install_surfaces();
    // ``uplevel #0`` shifts to absolute global frame — can't be
    // expressed as a same-frame inline.
    let m = lower_to_ir("proc reset {} { uplevel #0 {set counter 0} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn implicit_selector_candidate_revalidates_the_concrete_body() {
    crate::install_surfaces();
    let mut accepted = lower_to_ir(
        "proc dispatcher {body} {uplevel $body}\ndispatcher {set x 1}",
        &reg(),
    );
    inline_uplevel_passthrough(&mut accepted, reg().facts());
    assert!(
        accepted
            .top_level
            .statements
            .iter()
            .any(|statement| matches!(statement, Statement::Block { .. }))
    );
    let mut rejected = lower_to_ir(
        "proc dispatcher {body} {uplevel $body}\ndispatcher {1}",
        &reg(),
    );
    inline_uplevel_passthrough(&mut rejected, reg().facts());
    assert!(
        !rejected
            .top_level
            .statements
            .iter()
            .any(|statement| matches!(statement, Statement::Block { .. }))
    );
}

#[test]
fn nested_uplevel_blocks_static_passthrough() {
    crate::install_surfaces();
    let m = lower_to_ir(
        "proc reset {} { uplevel 1 {uplevel 1 {set counter 0}} }",
        &reg(),
    );
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn nested_upvar_call_blocks_static_passthrough() {
    crate::install_surfaces();
    let m = lower_to_ir("proc bind {} { uplevel 1 {upvar foo bar} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn param_body_callsite_calling_argparse_not_inlined() {
    crate::install_surfaces();
    // `argparse` injects locals into the frame of *its own* caller
    // (`FrameArgLayout::OpaqueCallerVars`), so splicing the body one frame
    // down redirects every injected name.
    assert_eq!(dispatched_blocks("argparse {a b}"), 0);
}

#[test]
fn param_body_callsite_calling_info_level_not_inlined() {
    crate::install_surfaces();
    // `info level` reads the current frame's depth and words
    // (`Traits::CURRENT_FRAME_INTROSPECTION`, carried on the *subcommand*
    // — a parent-only trait test misses it).
    assert_eq!(dispatched_blocks("info level"), 0);
}

#[test]
fn param_body_callsite_calling_qualified_uplevel_not_inlined() {
    crate::install_surfaces();
    // The globally-qualified spelling is the same command; the old
    // two-name surface test only knew the bare `uplevel`. A `$`-body
    // keeps the call on the generic dispatch path, so the guard sees a
    // `Call` whose surface word is `::uplevel` rather than a lowered
    // `Statement::UpFrame`.
    assert_eq!(dispatched_blocks("::uplevel 1 $script"), 0);
    assert_eq!(dispatched_blocks("::upvar 1 outer inner"), 0);
}

#[test]
fn param_body_callsite_calling_tailcall_not_inlined() {
    crate::install_surfaces();
    // `tailcall` (`Traits::REPLACES_FRAME`) replaces the frame it runs in;
    // spliced into the caller it would replace the *caller's* frame.
    assert_eq!(dispatched_blocks("tailcall other"), 0);
}

#[test]
fn param_body_callsite_with_benign_body_still_inlined() {
    crate::install_surfaces();
    // Control: a body that reaches no other frame still inlines, so the
    // widened gate has not disabled the optimisation wholesale.
    assert_eq!(dispatched_blocks("set counter 0"), 1);
}

#[test]
fn param_body_level_word_is_read_as_a_frame_not_a_literal() {
    crate::install_surfaces();
    // The level word goes through the registry's frame-effect
    // resolution, so every spelling of "the immediate caller" is
    // recognised and nothing else is.
    for (src, expected) in [
        ("proc dispatcher {body} { uplevel 0x1 $body }", true),
        ("proc dispatcher {body} { uplevel +1 $body }", true),
        ("proc dispatcher {body} { uplevel 0 $body }", false),
        ("proc dispatcher {body} { uplevel #1 $body }", false),
        ("proc dispatcher {body} { uplevel #0 $body }", false),
        ("proc dispatcher {body} { uplevel $lvl $body }", false),
    ] {
        let m = lower_to_ir(src, &reg());
        let found = matches!(
            detect_passthrough_candidates(&m, reg().facts()).get(&fixture_id(&m, "::dispatcher")),
            Some(PassthroughShape::ParamBody { .. })
        );
        assert_eq!(found, expected, "{src}");
    }
}

#[test]
fn param_body_passthrough_detected() {
    crate::install_surfaces();
    let m = lower_to_ir("proc dispatcher {body} { uplevel 1 $body }", &reg());
    let candidates = detect_passthrough_candidates(&m, reg().facts());
    let shape = candidates
        .get(&fixture_id(&m, "::dispatcher"))
        .expect("expected candidate");
    match shape {
        PassthroughShape::ParamBody { param_name, .. } => assert_eq!(param_name, "body"),
        PassthroughShape::Static { .. } => panic!("expected ParamBody, got Static"),
    }
}

#[test]
fn param_body_passthrough_implicit_level_one() {
    crate::install_surfaces();
    // ``uplevel $body`` (no explicit level) defaults to 1 so
    // it matches the same shape.
    let m = lower_to_ir("proc dispatcher {body} { uplevel $body }", &reg());
    let candidates = detect_passthrough_candidates(&m, reg().facts());
    assert!(matches!(
        candidates.get(&fixture_id(&m, "::dispatcher")),
        Some(PassthroughShape::ParamBody { .. })
    ));
}

#[test]
fn param_body_passthrough_plain_callsite_still_inlined() {
    crate::install_surfaces();
    // Control: a non-escaping literal body is inlined as before, so the
    // completion-escape gate hasn't disabled the optimisation wholesale.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher { set counter 0 }",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 1);
}

#[test]
fn param_body_passthrough_return_callsite_not_inlined() {
    crate::install_surfaces();
    // The dispatcher shape is still a candidate, but a callsite whose
    // literal body escapes with `return` must not be spliced.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher { return 5 }",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn param_body_passthrough_two_params_rejected() {
    crate::install_surfaces();
    let m = lower_to_ir("proc dispatcher {body extra} { uplevel 1 $body }", &reg());
    assert!(detect_passthrough_candidates(&m, reg().facts()).is_empty());
}

#[test]
fn param_body_passthrough_uses_original_whole_scalar_reference() {
    crate::install_surfaces();
    for name in ["$literal", "[literal]", "with space", " with space "] {
        let source = format!("proc dispatcher {{{{{name}}}}} {{uplevel 1 ${{{name}}}}}");
        let fixture =
            crate::unit_support::provider_fixtures::original_native_module(&source, "tcl8.6");
        let (context, module) = &*fixture;
        let candidates = detect_passthrough_candidates(module, context.commands().facts());
        assert!(
            matches!(
                candidates.get(&fixture_id(module, "::dispatcher")),
                Some(PassthroughShape::ParamBody { param_name, .. }) if param_name == name
            ),
            "{source}"
        );
    }
}

#[test]
fn param_body_passthrough_wrong_param_rejected() {
    crate::install_surfaces();
    // ``$other`` isn't the proc's parameter — mismatch.
    let m = lower_to_ir("proc dispatcher {body} { uplevel 1 $other }", &reg());
    assert!(detect_passthrough_candidates(&m, reg().facts()).is_empty());
}

#[test]
fn proc_with_params_is_not_static_passthrough() {
    crate::install_surfaces();
    let m = lower_to_ir("proc reset {x} { uplevel 1 {set counter 0} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn qualified_uplevel_dispatcher_is_still_a_candidate() {
    crate::install_surfaces();
    // The dispatcher's own head resolves through the registry too, so
    // `proc D {b} { ::uplevel 1 $b }` is the same passthrough shape.
    let m = lower_to_ir("proc dispatcher {body} { ::uplevel 1 $body }", &reg());
    assert!(matches!(
        detect_passthrough_candidates(&m, reg().facts()).get(&fixture_id(&m, "::dispatcher")),
        Some(PassthroughShape::ParamBody { .. })
    ));
}

#[test]
fn rewriter_inlines_param_body_brace_literal() {
    crate::install_surfaces();
    // ``proc dispatcher {body} { uplevel 1 $body }``
    // followed by ``dispatcher {set counter 0}`` rewrites the
    // callsite to a Block containing the parsed literal body.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {set counter 0}",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    // Find the rewritten block — top-level has [proc-call,
    // dispatcher-call→Block, …].
    let block = m
        .top_level
        .statements
        .iter()
        .find(|s| matches!(s, Statement::Block { .. }))
        .expect("expected a Block from the ParamBody rewrite");
    if let Statement::Block { body, .. } = block {
        assert!(!body.statements.is_empty(), "block body should be lowered");
    }
}

#[test]
fn rewriter_inlines_zero_param_passthrough_callsite() {
    crate::install_surfaces();
    let mut m = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
    inline_uplevel_passthrough(&mut m, reg().facts());
    // The callsite ``reset`` should now be a Statement::Block
    // splicing in the body.
    assert_eq!(count_blocks(&m.top_level), 1);
}

#[test]
fn rewriter_is_idempotent() {
    crate::install_surfaces();
    // Running the pass twice yields the same module — once
    // inlined, the callsite no longer matches the pattern.
    let mut m1 = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
    inline_uplevel_passthrough(&mut m1, reg().facts());
    let after_first = m1.clone();
    inline_uplevel_passthrough(&mut m1, reg().facts());
    assert_eq!(
        after_first.top_level.statements.len(),
        m1.top_level.statements.len()
    );
}

#[test]
fn rewriter_recurses_into_if_body() {
    crate::install_surfaces();
    let mut m = lower_to_ir(
        "proc reset {} { uplevel 1 {set counter 0} }\nif {1} { reset }",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    // ``proc`` itself emits a ``Call`` at top level (registers
    // the proc but also keeps a ``proc`` invocation statement);
    // the ``if`` follows. Find the ``If`` statement and confirm
    // the inner block contains the inlined ``Block``.
    let if_stmt = m
        .top_level
        .statements
        .iter()
        .find(|s| matches!(s, Statement::If { .. }))
        .expect("expected an If statement");
    match if_stmt {
        Statement::If { clauses, .. } => {
            assert_eq!(count_blocks(&clauses[0].body), 1);
        }
        other => panic!("expected If, got {other:?}"),
    }
}

#[test]
fn rewriter_requires_the_retained_authored_implementation_allocation() {
    use std::sync::Arc;
    use tcl_names::command::AllocationIncarnation;
    use tcl_names::origin::SourceOriginId;
    crate::install_surfaces();

    let registry = reg();
    let original = lower_to_ir(
        "proc reset {} { uplevel 1 {set counter 0} }\nreset",
        &registry,
    );
    for different_source in [false, true] {
        let mut module = original.clone();
        let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) =
            module.top_level.statements.last_mut().unwrap()
        else {
            panic!("expected procedure call");
        };
        let target = &mut tokens
            .as_mut()
            .unwrap()
            .facts
            .source_binding
            .as_mut()
            .unwrap()
            .targets[0];
        let allocation = target.implementation_allocation.as_mut().unwrap();
        if different_source {
            allocation.site.source = Arc::new(SourceOriginId::authored(&Arc::from(
                "a different source instance",
            )));
        } else {
            allocation.incarnation = AllocationIncarnation::RepeatedFresh;
        }
        inline_uplevel_passthrough(&mut module, registry.facts());
        assert_eq!(count_blocks(&module.top_level), 0);
    }
}

#[test]
fn rewriter_skips_callsites_with_args() {
    crate::install_surfaces();
    // Static-shape candidates are zero-param; a call passing
    // an argument should not be rewritten (would change
    // semantics).
    let mut m = lower_to_ir(
        "proc reset {} { uplevel 1 {set counter 0} }\nreset extra",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_skips_param_body_when_inner_has_frame_reach() {
    crate::install_surfaces();
    // The inlined body contains an ``uplevel 1`` — semantics
    // would change after inlining, refuse.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {uplevel 1 {set x 1}}",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_skips_param_body_with_command_subst_arg() {
    crate::install_surfaces();
    // ``dispatcher [build_body]`` — Cmd token, not a brace
    // literal. Stay on the dispatch path.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher [build_body]",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_skips_param_body_with_dynamic_arg() {
    crate::install_surfaces();
    // ``dispatcher $dyn`` — the arg is a $var, not a brace
    // literal. Stay on the dispatch path.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher $dyn",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_skips_param_body_with_expand_word() {
    crate::install_surfaces();
    // ``dispatcher {*}$args`` — expansion defeats the
    // single-arg analysis.
    let mut m = lower_to_ir(
        "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {*}$args",
        &reg(),
    );
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_skips_unknown_callees() {
    crate::install_surfaces();
    // Calling a non-passthrough proc shouldn't be touched.
    let mut m = lower_to_ir("proc helper {} { puts hi }\nhelper", &reg());
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn rewriter_uses_the_original_positioned_owner_and_stops_before_writes_on_refusal() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    // Model rewrite and exact original-owner refusal only; this fixture
    // does not execute an external uplevel or observe a physical frame.
    let registry = reg();
    for source in [
        "proc reset {} {uplevel 1 {set counter 0}}; reset",
        "proc dispatcher {body} {uplevel 1 $body}; dispatcher {set counter 0}",
    ] {
        let original = lower_to_ir(source, &registry);
        assert!(!detect_passthrough_candidates(&original, registry.facts()).is_empty());
        assert!(original.facts.retained_source_bindings.is_some());
        let mut accepted = original.clone();
        inline_uplevel_passthrough(&mut accepted, registry.facts());
        assert_eq!(count_blocks(&accepted.top_level), 1);
        let mut missing = original.clone();
        missing.facts.retained_source_bindings = None;
        let mut changed_source = original.clone();
        changed_source.source = tcl_lexer::SourceImage::document("set counter WRONG");
        let mut changed_grammar = original.clone();
        changed_grammar.lexer_config.strict_quoting = !changed_grammar.lexer_config.strict_quoting;
        let mut missing_snapshot = original.clone();
        missing_snapshot.registry_snapshot = None;
        for mut refused in [missing, changed_source, changed_grammar, missing_snapshot] {
            let before = refused.clone();
            inline_uplevel_passthrough(&mut refused, registry.facts());
            assert_eq!(
                refused, before,
                "refusal must leave the complete Module unchanged"
            );
        }
    }
}

#[test]
fn rewriter_with_no_candidates_is_noop() {
    crate::install_surfaces();
    let mut m = lower_to_ir("set x 1\nputs $x", &reg());
    let before = m.clone();
    inline_uplevel_passthrough(&mut m, reg().facts());
    assert_eq!(
        before.top_level.statements.len(),
        m.top_level.statements.len()
    );
    assert_eq!(count_blocks(&m.top_level), 0);
}

#[test]
fn static_passthrough_return_inside_loop_still_rejected() {
    crate::install_surfaces();
    // A loop absorbs break/continue but NOT return, so a return nested in
    // a loop still escapes to the proc boundary.
    let m = lower_to_ir(
        "proc run {} { uplevel 1 {foreach x {1 2} { return $x }} }",
        &reg(),
    );
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn static_passthrough_with_bare_break_rejected() {
    crate::install_surfaces();
    let m = lower_to_ir("proc run {} { uplevel 1 {break} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn static_passthrough_with_bare_continue_rejected() {
    crate::install_surfaces();
    let m = lower_to_ir("proc run {} { uplevel 1 {continue} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn static_passthrough_with_catch_absorbed_return_allowed() {
    crate::install_surfaces();
    // `catch` intercepts every non-OK completion code, so a `return`
    // inside it cannot escape the body.
    let m = lower_to_ir("proc run {} { uplevel 1 {catch {return 5}} }\nrun", &reg());
    assert_eq!(detect_static_passthrough(&m, reg().facts()).len(), 1);
}

#[test]
fn static_passthrough_with_loop_absorbed_break_allowed() {
    crate::install_surfaces();
    // A `break` fully contained in a loop within the body is absorbed by
    // that loop and never escapes, so the inline stays safe.
    let m = lower_to_ir(
        "proc run {} { uplevel 1 {foreach x {1 2} { break }} }\nrun",
        &reg(),
    );
    assert_eq!(detect_static_passthrough(&m, reg().facts()).len(), 1);
}

#[test]
fn static_passthrough_with_return_rejected() {
    crate::install_surfaces();
    // Splicing a `return` into the caller would return from the CALLER's
    // proc, since the erased passthrough boundary no longer absorbs it.
    let m = lower_to_ir("proc run {} { uplevel 1 {return 5} }", &reg());
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}

#[test]
fn zero_param_static_passthrough_detected() {
    crate::install_surfaces();
    let m = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
    let candidates = detect_static_passthrough(&m, reg().facts());
    assert_eq!(candidates.len(), 1);
    assert!(candidates.contains_key(&fixture_id(&m, "::reset")));
}

#[test]
fn zero_param_with_extra_statement_is_not_passthrough() {
    crate::install_surfaces();
    let m = lower_to_ir(
        "proc reset {} { uplevel 1 {set counter 0}\n puts done }",
        &reg(),
    );
    assert!(detect_static_passthrough(&m, reg().facts()).is_empty());
}
