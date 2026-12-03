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

//! Moved from `rust/tcl-compiler/src/cfg_builder/upvar_info/tests.rs` (item 264a, package P08).

use super::*;
use tcl_compiler::ir::Script;
use tcl_registry::CommandRegistry;

/// The body source of a summarised procedure (the in-crate original lowered
/// it in isolation for the `#[cfg(test)]` `collect_upvar_targets`).
fn lower(src: &str) -> String {
    src.to_owned()
}

/// `body` as the body of `proc p {params} {...}` under tcl9.0, summarised by
/// the public module-wide `detect_upvar_procs_with_registry`.
fn collect_upvar_targets(body: &str, params: &[String]) -> UpvarInfo {
    let formals = params
        .iter()
        .map(|param| format!("{{{param}}}"))
        .collect::<Vec<_>>()
        .join(" ");
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("test native core");
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let module = tcl_compiler::lowering::lower_to_ir_with_dialect(
        &format!("proc p {{{formals}}} {{{body}}}"),
        registry.facts(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        Some(profile),
    );
    let id = crate::body_identity::fixture_id(&module.procedures, "::p");
    tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts())
        .remove(&id)
        .unwrap_or_default()
}

/// The caller-side defs the CFG gives the call `call` after `definition`.
fn caller_side_defs(definition: &str, call: &str) -> Vec<String> {
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("test native core");
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let module = tcl_compiler::lowering::lower_to_ir_with_dialect(
        &format!("{definition}\n{call}"),
        registry.facts(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        Some(profile),
    );
    let cfg = tcl_compiler::cfg_builder::build_cfg_with_registry(&module, false, registry.facts());
    let head = call.split_whitespace().next().unwrap();
    cfg.top_level
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .find_map(|statement| match statement {
            Statement::Call { command, defs, .. } if command == head => Some(defs.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no call to {head} in {cfg:?}"))
}

fn module_proc_info(src: &str, qname: &str) -> UpvarInfo {
    module_proc_info_in(src, qname, false)
}

/// Under the lenient `tcl` profile: a Logical source with no native naming.
fn logical_proc_info(src: &str, qname: &str) -> UpvarInfo {
    module_proc_info_in(src, qname, true)
}

fn module_proc_info_in(src: &str, qname: &str, logical: bool) -> UpvarInfo {
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl9.0");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let profile = if logical {
        tcl_dialect::DialectProfile::plain_tcl()
    } else {
        environment.unit_profile()
    };
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let module = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(registry.facts(), input.lexer_config())
            .with_resolved_analysis_input(input),
        src,
    );
    let id = crate::body_identity::fixture_id(&module.procedures, qname);
    tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts())
        .remove(&id)
        .unwrap_or_default()
}

#[test]
fn native_frame_aliases_distinguish_written_scalar_reads_from_literal_values() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl9.0");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let profile = environment.unit_profile();
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        native_entry: Some(std::sync::Arc::new(native)),
        ..Default::default()
    };
    for (source, parameter) in [
        ("proc helper {source} {upvar 1 $source local}", true),
        ("proc helper {source} {upvar 1 \"$source\" local}", true),
        ("proc helper {source} {upvar 1 {$source} local}", false),
        (
            "interp alias {} captured {} upvar 1 {$source}; proc helper {source} {captured local}",
            false,
        ),
    ] {
        let module = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            Some(&entry),
            std::sync::Arc::clone(&context),
        )
        .ir_module;
        let id = crate::body_identity::fixture_id(&module.procedures, "::helper");
        assert!(module.procedure_ids.owns(id));
        let summaries =
            tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts());
        let summary = &summaries[&id];
        assert_eq!(
            summary.param_targets.get("local").map(String::as_str),
            parameter.then_some("source"),
            "{source}"
        );
        if !parameter {
            assert!(summary.param_targets.is_empty(), "{source}");
            assert!(
                summary.has_unresolvable_caller_target || summary.caller_frame_opaque_writes,
                "{source}"
            );
        }
    }
}

#[test]
fn logical_frame_aliases_keep_real_formals_and_literal_dollar_names() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let formal = logical_proc_info("proc helper {source} {upvar 1 $source local}", "::helper");
    assert_eq!(
        formal.param_targets.get("local"),
        Some(&"source".to_owned())
    );
    assert!(!formal.has_unresolvable_caller_target);
    assert!(!formal.caller_frame_opaque_writes);
}

#[test]
fn empty_body_has_no_upvars() {
    crate::install_surfaces();
    let body = lower("");
    let info = collect_upvar_targets(&body, &[]);
    assert!(info.is_empty());
}

#[test]
fn standalone_alias_pairs_keep_original_reference_grammar_and_literal_data() {
    crate::install_surfaces();
    for (source, parameter) in [
        (
            "proc p {{{odd name}}} {upvar 1 ${odd name} local}",
            "odd name",
        ),
        ("proc p {source} {upvar 1 \"$source\" local}", "source"),
    ] {
        let info = module_proc_info(source, "::p");
        assert_eq!(
            info.param_targets.get("local").map(String::as_str),
            Some(parameter)
        );
    }
    let info = module_proc_info("proc p {source} {upvar 1 {$source} local}", "::p");
    assert!(info.param_targets.is_empty());
    assert!(info.has_unresolvable_caller_target);
}

#[test]
fn literal_target_recorded() {
    crate::install_surfaces();
    let body = lower("upvar 1 caller_x x");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
    assert_eq!(info.param_targets.len(), 0);
    assert_eq!(info.args_tail_upvar.len(), 0);
}

#[test]
fn multiple_literal_targets_recorded() {
    crate::install_surfaces();
    let body = lower("upvar 1 a la b lb c lc");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("la"), Some(&"a".to_string()));
    assert_eq!(info.literal_targets.get("lb"), Some(&"b".to_string()));
    assert_eq!(info.literal_targets.get("lc"), Some(&"c".to_string()));
}

#[test]
fn param_target_recorded_when_param_exists() {
    crate::install_surfaces();
    let info = module_proc_info("proc p {name} {upvar 1 $name x}", "::p");
    assert_eq!(info.param_targets.get("x"), Some(&"name".to_string()));
    assert_eq!(info.literal_targets.len(), 0);
}

#[test]
fn dollar_var_skipped_when_not_a_param() {
    crate::install_surfaces();
    let body = lower("upvar 1 $foo x");
    let info = collect_upvar_targets(&body, &["bar".to_string()]);
    // $foo is not a param (only `bar` is); not classifiable per-name —
    // and the summary must say so, not silently under-approximate: the
    // callee can write ANY caller variable through the alias.
    assert_eq!(info.param_targets.len(), 0);
    assert_eq!(info.literal_targets.len(), 0);
    assert!(info.has_unresolvable_caller_target);
}

#[test]
fn fully_dynamic_source_widens_summary() {
    crate::install_surfaces();
    // `upvar 1 [pick] x` / an array-element source — the caller-side
    // name is runtime state; the flag must be set so the call site
    // widens to an opaque caller-frame clobber.
    for src in [
        "proc f {} {upvar 1 [pick] x}",
        "proc f {i} {upvar 1 a($i) x}",
    ] {
        let info = module_proc_info(src, "::f");
        assert!(
            info.has_unresolvable_caller_target,
            "{src} must widen the summary"
        );
    }
    // Resolvable shapes must NOT set the flag.
    let info = module_proc_info("proc f {p} {upvar 1 caller_x x\nupvar 1 $p y}", "::f");
    assert!(!info.has_unresolvable_caller_target);
}

#[test]
fn args_tail_upvar_recorded() {
    crate::install_surfaces();
    let info = module_proc_info("proc p {args} {upvar 1 $args y}", "::p");
    // `args` triggers the trailing-vararg path regardless of
    // its position in the param list.
    assert_eq!(info.args_tail_upvar, vec!["y".to_string()]);
    assert_eq!(info.param_targets.len(), 0);
}

#[test]
fn level_omitted_defaults_to_one() {
    crate::install_surfaces();
    // No leading level word: `upvar src dst`.
    let body = lower("upvar caller_x x");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
}

#[test]
fn level_hash_zero_is_not_a_caller_frame_binding() {
    crate::install_surfaces();
    // TN — `upvar #0 g local_g` binds the **global** `g`, not the
    // caller's, however deep the call stack is (tclsh 9.0.4 / 8.6.14:
    // `proc deep {} {upvar #0 gvar g; set g DEEP}` called two frames
    // down sets `::gvar`).  Reporting it as a caller-frame def would
    // mark an unrelated *local* named `g` defined in every caller.
    // `global_write_info` owns the real, global effect.
    let body = lower("upvar #0 g local_g");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.len(), 0, "got {info:?}");
    assert!(!info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn level_zero_is_the_callees_own_frame_and_contributes_nothing() {
    crate::install_surfaces();
    // TN — `upvar 0 x y` aliases the *callee's own* local `x` (tclsh
    // 9.0.4 / 8.6.14: `upvar 0 target alias` inside a proc whose caller
    // has `target` reads `can't read "alias"`), so no caller effect.
    let body = lower("upvar 0 x y");
    let info = collect_upvar_targets(&body, &[]);
    assert!(info.is_empty(), "got {info:?}");
}

#[test]
fn level_beyond_the_caller_widens_rather_than_binding() {
    crate::install_surfaces();
    // `upvar 2 far f` writes the caller's *caller* and nothing between:
    // on tclsh 8.4.20, 8.6.18 and 9.0.4, `proc gp {} {upvar 2 far f; set
    // f FAR}` through one intermediate frame sets the grandparent's `far`
    // and leaves the intermediate frame's variables alone. So it is an
    // exact target two frames out. A level nothing static places may be
    // any frame, the direct caller included, so it widens that too.
    let body = lower("upvar 2 far f");
    let info = collect_upvar_targets(&body, &["lvl".to_string()]);
    assert_eq!(
        info.beyond_caller,
        BTreeSet::from([FrameTarget::Caller(std::num::NonZeroU32::new(2).unwrap())]),
        "got {info:?}"
    );
    assert!(!info.caller_frame_opaque_writes, "got {info:?}");
    assert_eq!(info.literal_targets.len(), 0, "got {info:?}");
    for src in ["upvar #3 far f", "upvar $lvl a b"] {
        let body = lower(src);
        let info = collect_upvar_targets(&body, &["lvl".to_string()]);
        assert_eq!(
            info.beyond_caller,
            BTreeSet::from([FrameTarget::Unknown]),
            "{src}: {info:?}"
        );
        assert!(
            info.caller_frame_opaque_writes,
            "{src} must widen; got {info:?}"
        );
        assert_eq!(info.literal_targets.len(), 0, "{src}: got {info:?}");
    }
}

#[test]
fn an_uplevel_past_the_caller_is_an_exact_target_there() {
    crate::install_surfaces();
    // On tclsh 8.4.20, 8.6.18 and 9.0.4, `proc deep {} {uplevel 3 {set x
    // 2}}` called through two wrappers sets `x` in the third frame out,
    // and only there.
    let unplaced = collect_upvar_targets(&lower("uplevel #2 {set x 2}"), &[]);
    assert_eq!(
        unplaced.beyond_caller,
        BTreeSet::from([FrameTarget::Unknown]),
        "got {unplaced:?}"
    );
    assert!(unplaced.caller_frame_opaque_writes, "got {unplaced:?}");
}

#[test]
fn level_word_presence_follows_argument_count_parity() {
    crate::install_surfaces();
    // `upvar $lvl a b` — three words, so `$lvl` is the level and
    // `(a, b)` is the pair. A text-sniffing level test saw no level here
    // and paired `($lvl, a)`, losing the binding (tclsh 9.0.4 / 8.6.14:
    // `proc t4 {lvl} {upvar $lvl a b; set b 4}` really does set the
    // caller's `a`).  The level is dynamic, so the summary widens.
    let body = lower("upvar $lvl a b");
    let info = collect_upvar_targets(&body, &["lvl".to_string()]);
    assert!(info.caller_frame_opaque_writes, "got {info:?}");

    // `upvar 1 b` — two words, so there is NO level word and `1` is the
    // caller-side *variable name* (tclsh 9.0.4 / 8.6.14: with `set 1
    // ONE` in the caller, the callee reads `ONE` through the alias).
    let body = lower("upvar 1 b");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("b"), Some(&"1".to_string()));

    // `upvar 1 a b c` — four words, so no level: two pairs, `(1, a)` and
    // `(b, c)` (tclsh 9.0.4 / 8.6.14 accept it without error).
    let body = lower("upvar 1 a b c");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("a"), Some(&"1".to_string()));
    assert_eq!(info.literal_targets.get("c"), Some(&"b".to_string()));
}

#[test]
fn original_protected_substitution_keeps_caller_alias_pairs() {
    crate::install_surfaces();
    // experiments/name-handling/results/upvar-protected-child-20261014/oracles/observations.json
    for command in [
        "catch {upvar 1 target local}",
        "catch {catch {upvar 1 target local}}",
    ] {
        let info = module_proc_info(
            &format!("proc p {{}} {{set result [{command}]; set local VALUE}}"),
            "::p",
        );
        assert_eq!(
            info.literal_targets.get("local"),
            Some(&"target".to_owned()),
            "{command}"
        );
    }
    let dynamic = module_proc_info("proc p {script} {set result [catch $script]}", "::p");
    assert!(dynamic.caller_frame_opaque_writes);
    assert!(dynamic.caller_frame_opaque_reads);
}

#[test]
fn original_caller_argument_values_preserve_literal_scalar_names() {
    crate::install_surfaces();
    // experiments/name-handling/results/upvar-selected-value-names-20261014/oracles/observations.json
    // The caller-side defs of a call site, explicit and through the
    // parameter's default, carry the selected value as a literal name.
    for name in ["", "$name", "a b", "{literal}"] {
        let explicit = caller_side_defs(
            "proc helper {source} {upvar 1 $source local}",
            &format!("helper {{{name}}}"),
        );
        assert_eq!(explicit, vec![name.to_owned()], "{name:?}");
        let omitted = caller_side_defs(
            &format!("proc helper {{{{source {{{name}}}}}}} {{upvar 1 $source local}}"),
            "helper",
        );
        assert_eq!(omitted, vec![name.to_owned()], "{name:?}");
    }
}

#[test]
fn uplevel_literal_body_records_caller_frame_writes() {
    crate::install_surfaces();
    // `uplevel 1 {set litVar hello}` — the lowering inlines the literal
    // body as `Statement::UpFrame`; its writes land in the caller. The
    // caller can shadow unqualified `set`, so the summary also widens.
    let info = logical_proc_info(
        "proc ::setter {} {uplevel 1 {set litVar hello}}; ::setter",
        "::setter",
    );
    assert!(
        info.uplevel_literal_writes.contains("litVar"),
        "got {info:?}"
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn uplevel_literal_body_resolves_late_alias_prefix_write() {
    crate::install_surfaces();
    // `setter` is lowered before `put` is installed, and the alias
    // prepends `x`: Tcl 9.0.4 evaluates the literal body as `set x 99`
    // in the caller's frame.  The module-wide binding projection must
    // recover that caller-frame write even though lower-time defs cannot.
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { put 99 } }\n\
             interp alias {} put {} set x",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn nested_relative_zero_preserves_the_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { uplevel 0 { set x 1 } } }; ::setter",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn late_alias_to_eval_preserves_an_enclosing_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} eval",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
}

#[test]
fn late_alias_to_relative_zero_uplevel_preserves_an_enclosing_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} uplevel 0",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
}

#[test]
fn late_alias_to_relative_one_uplevel_reaches_past_an_enclosing_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} uplevel 1",
        "::setter",
    );
    // Exactly two frames out, and only there: on tclsh 8.4.20, 8.6.18
    // and 9.0.4, with `proc caller {} {set x 0; setter; return $x}`
    // called from a frame holding `x`, `caller` returns 0 and the
    // calling frame's `x` becomes 1.
    assert_eq!(
        info.beyond_caller,
        BTreeSet::from([FrameTarget::Caller(std::num::NonZeroU32::new(2).unwrap())]),
        "got {info:?}"
    );
    assert!(!info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn current_frame_alias_pairs_compose_inside_the_selected_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::upvar 0 x local; ::set local 1 } }",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
}

#[test]
fn alias_prefixed_alias_pairs_keep_their_effective_operands() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::bind local; ::set local 1 } }\n\
             interp alias {} ::bind {} upvar 0 x",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
}

#[test]
fn dynamic_current_frame_alias_target_widens_the_selected_caller_frame() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::upvar 0 $name local; ::set local 1 } }",
        "::setter",
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn caller_alias_inside_the_selected_caller_frame_reaches_past_it() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { ::upvar 1 x local; ::set local 1 } }",
        "::setter",
    );
    // Exactly two frames out, and only there: on tclsh 8.4.20, 8.6.18
    // and 9.0.4, with `proc caller {} {set x 0; setter; return $x}`
    // called from a frame holding `x`, `caller` returns 0 and the
    // calling frame's `x` becomes 1.
    assert_eq!(
        info.beyond_caller,
        BTreeSet::from([FrameTarget::Caller(std::num::NonZeroU32::new(2).unwrap())]),
        "got {info:?}"
    );
    assert!(!info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn current_frame_body_retains_nested_caller_frame_effects() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 0 { uplevel 1 { set x 1 } } }",
        "::setter",
    );
    assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn nested_relative_one_reaches_past_the_caller() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc ::setter {} { uplevel 1 { uplevel 1 { set x 1 } } }; \
             proc ::caller {} {::setter}; ::caller",
        "::setter",
    );
    // Two frames out for a caller in `::`: on tclsh 8.4.20, 8.6.18 and
    // 9.0.4, with `proc caller {} {set x 0; setter; return $x}` called
    // from a frame holding `x`, `caller` returns 0 and the calling
    // frame's `x` becomes 1.
    assert_eq!(
        info.beyond_caller,
        BTreeSet::from([FrameTarget::Caller(std::num::NonZeroU32::new(2).unwrap())]),
        "got {info:?}"
    );
    // The inner `uplevel` is unqualified and resolves in the caller
    // frame's namespace, so the summary cannot say "only there" for a
    // caller it has not seen: the same releases, with the caller in
    // `namespace eval ns { proc uplevel args {} }`, run `::ns::uplevel`
    // and write `x` in neither frame.
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn relative_upframe_does_not_borrow_the_callee_namespace_alias() {
    crate::install_surfaces();
    let info = module_proc_info(
        "interp alias {} ::callee::put {} puts\n\
             interp alias {} ::caller::put {} set x\n\
             proc ::callee::setter {} { uplevel 1 { put 99 } }",
        "::callee::setter",
    );
    // The literal `put` resolves in the frame selected by `uplevel 1`,
    // not in ::callee. A caller-local alias may write arbitrary names.
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
    assert!(info.caller_frame_opaque_reads, "got {info:?}");
}

#[test]
fn uplevel_constructed_list_resolves_the_written_name() {
    crate::install_surfaces();
    // A substituted constructor operand is not a literal result element.
    // Even when it names a formal parameter, retaining its source spelling
    // would mistake `$varName` for the value supplied at runtime.
    let info = module_proc_info(
        "proc ::dynamic {varName} { uplevel 1 [list set $varName 1] }",
        "::dynamic",
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
    assert!(info.caller_frame_opaque_reads, "got {info:?}");
    assert_eq!(info.uplevel_param_writes.len(), 0, "got {info:?}");

    // Even literal result words retain an unqualified command head, which
    // resolves in the caller's namespace rather than ::literal's.
    let info = module_proc_info(
        "proc ::literal {} { uplevel 1 [list set fixed 1] }",
        "::literal",
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
    assert!(info.caller_frame_opaque_reads, "got {info:?}");
    assert_eq!(info.uplevel_literal_writes.len(), 0, "got {info:?}");

    // A target that is neither literal nor a parameter (a `foreach`
    // variable, say) is unknowable — widen.
    let info = module_proc_info(
        "proc ::loop {vs} { foreach v $vs { uplevel 1 [list set $v 1] } }",
        "::loop",
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
}

#[test]
fn absolute_constructed_set_is_exact_while_relative_set_is_opaque() {
    crate::install_surfaces();
    let exact = module_proc_info(
        "proc ::exact {} { uplevel 1 [list ::set fixed 1] }",
        "::exact",
    );
    assert_eq!(
        exact.uplevel_literal_writes,
        BTreeSet::from(["fixed".to_owned()]),
        "got {exact:?}"
    );
    assert!(!exact.caller_frame_opaque_writes, "got {exact:?}");
    assert!(!exact.caller_frame_opaque_reads, "got {exact:?}");

    let relative = module_proc_info(
        "proc ::relative {} { uplevel 1 [list set fixed 1] }",
        "::relative",
    );
    assert_eq!(relative.uplevel_literal_writes.len(), 0, "got {relative:?}");
    assert!(relative.caller_frame_opaque_writes, "got {relative:?}");
    assert!(relative.caller_frame_opaque_reads, "got {relative:?}");
}

#[test]
fn relative_constructed_bodies_do_not_borrow_callee_namespace() {
    crate::install_surfaces();
    let setter = module_proc_info(
        "interp alias {} ::caller::set {} set shadow\n\
             namespace eval ::callee {}\n\
             proc ::callee::setter {} { uplevel 1 [list set fixed 1] }",
        "::callee::setter",
    );
    assert!(setter.caller_frame_opaque_writes, "got {setter:?}");
    assert!(setter.caller_frame_opaque_reads, "got {setter:?}");
    assert_eq!(setter.uplevel_literal_writes.len(), 0, "got {setter:?}");

    let forwarded = module_proc_info(
        "proc ::worker {name} { upvar 1 $name local; set local 1 }\n\
             interp alias {} ::caller::worker {} set shadow\n\
             namespace eval ::callee {}\n\
             proc ::callee::forward {} { uplevel 1 [list worker target] }",
        "::callee::forward",
    );
    assert!(forwarded.caller_frame_opaque_writes, "got {forwarded:?}");
    assert!(forwarded.caller_frame_opaque_reads, "got {forwarded:?}");
    assert_eq!(
        forwarded.uplevel_forwarded_calls.len(),
        0,
        "got {forwarded:?}"
    );
}

#[test]
fn rebound_list_constructor_widens_caller_frame_effects() {
    crate::install_surfaces();
    let info = module_proc_info(
        "proc list args { return {set hidden 1} }\n\
             proc ::p {} { uplevel 1 [list set claimed 1] }",
        "::p",
    );
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
    assert!(info.caller_frame_opaque_reads, "got {info:?}");
    assert_eq!(info.uplevel_literal_writes.len(), 0, "got {info:?}");
}

#[test]
fn uplevel_dynamic_body_is_an_opaque_caller_frame_barrier() {
    crate::install_surfaces();
    let body = lower("uplevel 1 $script");
    let info = collect_upvar_targets(&body, &["script".to_string()]);
    assert!(info.caller_frame_opaque_writes, "got {info:?}");
    assert!(info.caller_frame_opaque_reads, "got {info:?}");
    let barrier = info.caller_frame_barrier();
    assert!(barrier.writes && barrier.reads && barrier.destroys);
}

#[test]
fn uplevel_of_a_side_effect_free_command_has_no_caller_effect() {
    crate::install_surfaces();
    // TN — an absolute `::puts` head is namespace-invariant and writes no
    // variable anywhere, so
    // the summary must stay clear rather than widening on the mere
    // presence of an `uplevel`.
    let info = module_proc_info("proc ::shout {} { uplevel 1 [list ::puts hi] }", "::shout");
    assert!(info.is_empty(), "got {info:?}");
}

#[test]
fn dynamic_destination_with_param_source_resolves_at_the_call_site() {
    crate::install_surfaces();
    // `upvar 1 $name $dst`: the caller-side name is the
    // value passed for `name`, exactly like `param_targets`.
    let info = module_proc_info("proc p {name local} {upvar 1 $name $local}", "::p");
    assert!(info.uplevel_param_writes.contains("name"), "got {info:?}");
    assert!(!info.has_unresolvable_caller_target, "got {info:?}");
    let defs = caller_side_defs(
        "proc p {name local} {upvar 1 $name $local}",
        "p target slot",
    );
    assert_eq!(defs, vec!["target"]);
}

#[test]
fn dynamic_destination_with_dynamic_source_widens() {
    crate::install_surfaces();
    // Both sides dynamic: the callee can clobber any
    // caller variable, so the summary must widen, not stay empty.
    for src in [
        "upvar 1 [pick] $local",
        "upvar 1 $notparam $local",
        "upvar 1 $args $local",
    ] {
        let body = lower(src);
        let info = collect_upvar_targets(&body, &["args".to_string()]);
        assert!(
            info.has_unresolvable_caller_target,
            "{src} must widen; got {info:?}"
        );
    }
}

#[test]
fn upvar_inside_if_body_collected() {
    crate::install_surfaces();
    let body = lower("if {1} { upvar 1 caller_x x }");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
}

#[test]
fn upvar_inside_while_body_collected() {
    crate::install_surfaces();
    let body = lower("while {1} { upvar 1 caller_y y; break }");
    let info = collect_upvar_targets(&body, &[]);
    assert_eq!(info.literal_targets.get("y"), Some(&"caller_y".to_string()),);
}
#[test]
fn caller_frame_metadata_keeps_actual_availability_and_missing_owner_hazards() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = current.commands();
    // A source MAY footprint does not require or create a Native entered frame.
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&current),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let mut module = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        "proc helper {} {uplevel 1 {::lassign {VALUE} target}}",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    )
    .ir_module;
    let body_id = crate::body_identity::fixture_id(&module.procedures, "::helper");
    let selected =
        tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts());
    assert!(selected[&body_id].uplevel_literal_writes.contains("target"));
    let original = module.source_metadata_input.as_ref().unwrap().clone();
    let older = tcl_registry::model::ingress::static_context_for("tcl8.4")
        .with_command_store(std::sync::Arc::clone(registry));
    for context in [
        std::sync::Arc::new(older),
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    ] {
        module.source_metadata_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            original.analyser_profile(),
            original.unit_profile(),
            context,
            original.lexer_config(),
        ));
        let unavailable =
            tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts());
        assert!(unavailable[&body_id].caller_frame_opaque_writes);
    }
    module.source_metadata_input = None;
    let missing =
        tcl_compiler::cfg_builder::detect_upvar_procs_with_registry(&module, registry.facts());
    assert!(missing[&body_id].caller_frame_opaque_writes);
    assert!(missing[&body_id].caller_frame_opaque_reads);
    assert!(!missing[&body_id].is_empty());
}

/// A local linked twice keeps the first link's write: the first caller
/// variable may already have been written through it. tclsh 8.4.20, 8.5.19,
/// 8.6.18, 9.0.4 and 9.1.0, `set x 0; set y 7` before each call:
///   p x y   (`upvar 1 $a v; set v 1; upvar 1 $b v; return $v`) -> 7, x=1, y=7
///   q       (`upvar 1 x v; set v 1; upvar 1 y v; return $v`)   -> 7, x=1, y=7
///   s x     (`upvar 1 $a v; set v 1; upvar 1 $a v; return $v`) -> 1, x=1
#[test]
fn a_relinked_local_keeps_the_first_links_write() {
    crate::install_surfaces();
    let parameter = module_proc_info(
        "proc p {a b} {upvar 1 $a v; set v 1; upvar 1 $b v; return $v}",
        "::p",
    );
    assert_eq!(parameter.param_targets.get("v"), Some(&"b".to_owned()));
    assert!(
        parameter.uplevel_param_writes.contains("a"),
        "the caller's $a is written: {parameter:?}"
    );

    let literal = module_proc_info(
        "proc q {} {upvar 1 x v; set v 1; upvar 1 y v; return $v}",
        "::q",
    );
    assert_eq!(literal.literal_targets.get("v"), Some(&"y".to_owned()));
    assert!(literal.uplevel_literal_writes.contains("x"), "{literal:?}");

    let same = module_proc_info(
        "proc s {a} {upvar 1 $a v; set v 1; upvar 1 $a v; return $v}",
        "::s",
    );
    assert_eq!(same.param_targets.get("v"), Some(&"a".to_owned()));
    assert!(same.uplevel_param_writes.is_empty(), "{same:?}");
}
