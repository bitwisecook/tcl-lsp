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

//! Moved from `tcl-compiler/src/var_escape/cfg_propagation/walker.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p10-parent-use
use tcl_compiler::command_binding::ir::Statement;
// p10-parent-use
use tcl_compiler::cfg_builder::build_cfg_function_with_upvars_and_config;
use tcl_compiler::cfg_builder::prepare_cfg_context_with_registry;
use tcl_compiler::command_binding::cfg::Function as CfgFunction; // p10-parent-use
use tcl_compiler::command_binding::cfg::Terminator; // p10-parent-use
use tcl_compiler::expr_ast::ExprNode; // p10-parent-use
use tcl_compiler::lowering::lower_to_ir;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::ssa::build_ssa;
// p10-parent-use
use tcl_compiler::var_escape::cfg_propagation::state::CfgEscapeResult; // p10-parent-use
// p10-parent-use
use tcl_compiler::var_escape::cfg_propagation::walker::*;
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::var_escape::types::EscapeTag;
use tcl_registry::CommandRegistry;

fn analyse(src: &str) -> CfgEscapeResult {
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let m = lower_to_ir(src, registry.facts());
    let context = prepare_cfg_context_with_registry(&m, registry.facts());
    let cfg = build_cfg_function_with_upvars_and_config(
        "::top",
        &m.top_level,
        true,
        registry.facts(),
        m.plain_command_dispatch,
        context,
        tcl_lexer::LexerConfig::default(),
    );
    let ssa = build_ssa(&cfg, registry.facts());
    analyse_cfg_function(&cfg, &ssa, std::iter::empty::<String>())
}

#[test]
fn original_condition_substitutions_require_the_current_retained_operand() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        "if {[info exists target]} {set observed yes}",
        registry.facts(),
        false,
        context
            .commands()
            .profile()
            .expect("fixture context retains its selected Tcl profile"),
    );
    let function = &unit.top_level;
    assert!(!function.cfg.condition_binding_sites.is_empty());
    let actual = analyse_cfg_function_with_registry(
        &function.cfg,
        &function.ssa,
        ["target".to_owned()],
        registry.facts(),
    );
    assert!(!actual.dynamic_barrier());
    assert_eq!(actual.name_tags.get("target"), Some(&EscapeTag::Frame));
    let mut missing = function.cfg.clone();
    missing.condition_binding_sites.clear();
    assert!(
        analyse_cfg_function_with_registry(
            &missing,
            &function.ssa,
            ["target".to_owned()],
            registry.facts()
        )
        .dynamic_barrier()
    );
    let mut changed = function.cfg.clone();
    for block in changed.blocks.values_mut() {
        if let Some(Terminator::Branch { condition, .. }) = &mut block.terminator {
            *condition = ExprNode::Raw {
                text: "[info exists foreign]".to_owned(),
            };
        }
    }
    assert!(
        analyse_cfg_function_with_registry(
            &changed,
            &function.ssa,
            ["target".to_owned()],
            registry.facts()
        )
        .dynamic_barrier()
    );
}

#[test]
fn pure_set_does_not_escape() {
    crate::install_surfaces();
    let r = analyse("set x 1");
    assert!(!r.dynamic_barrier());
    assert!(r.name_tags.is_empty());
}

#[test]
fn upvar_escapes_local_alias() {
    crate::install_surfaces();
    let r = analyse("upvar 1 caller_x x");
    assert_eq!(r.name_tags.get("x"), Some(&EscapeTag::Frame));
    assert!(r.upvar_source_names.contains("caller_x"));
}

#[test]
fn global_escapes_named_var_in_an_actual_procedure_frame() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc p {} {global g}",
        registry.facts(),
        false,
    );
    let function = unit.function("::p").unwrap();
    let result = analyse_cfg_function_with_registry(
        &function.cfg,
        &function.ssa,
        std::iter::empty::<String>(),
        registry.facts(),
    );
    assert_eq!(result.name_tags.get("g"), Some(&EscapeTag::Frame));
    assert_eq!(
        analyse("global g").name_tags.get("g"),
        None,
        "global frame declaration is a no-op"
    );
}

#[test]
fn variable_escapes_named_vars() {
    crate::install_surfaces();
    let r = analyse("variable a 1 b 2");
    assert_eq!(r.name_tags.get("a"), Some(&EscapeTag::Frame));
    assert_eq!(r.name_tags.get("b"), Some(&EscapeTag::Frame));
}

#[test]
fn info_level_marks_pessimistic() {
    crate::install_surfaces();
    let r = analyse("info level");
    assert!(r.dynamic_barrier());
}

#[test]
fn info_exists_literal_escapes_target() {
    crate::install_surfaces();
    let r = analyse("info exists myvar");
    assert_eq!(r.name_tags.get("myvar"), Some(&EscapeTag::Frame));
}

#[test]
fn unknown_command_sets_call_fallback() {
    crate::install_surfaces();
    let r = analyse("some_user_proc arg");
    assert!(r.has_call_fallback());
}

#[test]
fn frameless_runtime_call_does_not_set_call_fallback() {
    crate::install_surfaces();
    let r = analyse("string length foo");
    assert!(!r.has_call_fallback());
}

#[test]
fn descends_into_if_body() {
    crate::install_surfaces();
    let r = analyse("if {1} { upvar 1 caller_x x }");
    assert_eq!(r.name_tags.get("x"), Some(&EscapeTag::Frame));
}

#[test]
fn ssa_tags_track_per_version() {
    crate::install_surfaces();
    // Two assigns + an upvar — the upvar runs after both
    // assigns, so it tags the latest version.
    let r = analyse("set y 1\nset y 2\nupvar 1 caller_y y");
    // ``y`` is in name_tags as Frame.
    assert_eq!(r.name_tags.get("y"), Some(&EscapeTag::Frame));
}

/// The CFG and SSA of `source`'s top level, as [`analyse`] builds them.
fn top_level_cfg(source: &str, registry: &CommandRegistry) -> CfgFunction {
    let m = lower_to_ir(source, registry.facts());
    let context = prepare_cfg_context_with_registry(&m, registry.facts());
    build_cfg_function_with_upvars_and_config(
        "::top",
        &m.top_level,
        true,
        registry.facts(),
        m.plain_command_dispatch,
        context,
        tcl_lexer::LexerConfig::default(),
    )
}

fn release_registry() -> CommandRegistry {
    CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
}

/// Rewritten (item 264a): the original drove the crate-private
/// `handle_stmt_assign_or_incr` on a statement relabelled by hand; this
/// relabels the lowered statement in the built CFG and runs the public
/// `analyse_cfg_function_with_registry` over it. A name the retained source
/// does not carry is refused: the function spills, and the earlier literal
/// assignment is not adopted as a guess.
#[test]
fn original_scalar_owner_refusal_cannot_use_standalone_alias_hints() {
    crate::install_surfaces();
    let registry = release_registry();
    let mut cfg = top_level_cfg(
        "set selector guessed_target\nset protected 1\nset original 1",
        &registry,
    );
    let mut relabelled = false;
    for block in cfg.blocks.values_mut() {
        for statement in &mut block.statements {
            if let Statement::AssignConst { name, .. } = statement
                && name == "original"
            {
                *name = "$selector".to_owned();
                relabelled = true;
            }
        }
    }
    assert!(relabelled, "actual original scalar producer");
    let ssa = build_ssa(&cfg, registry.facts());
    let result = analyse_cfg_function_with_registry(
        &cfg,
        &ssa,
        std::iter::empty::<String>(),
        registry.facts(),
    );
    assert!(result.dynamic_barrier());
    assert!(
        result.name_tags.contains_key("protected"),
        "{:?}",
        result.name_tags
    );
    assert!(
        !result.name_tags.contains_key("guessed_target"),
        "{:?}",
        result.name_tags
    );
}

/// Rewritten (item 264a): the original called the crate-private
/// `handle_eval` with a static body, because lowering relaxes a static
/// `eval` body into structured IR. A multi-word `eval` is concatenated at
/// run time, so lowering keeps it as a call and the analysis reaches the
/// same fallback: a substitution-bearing body is pessimistic.
#[test]
fn an_eval_body_mentioning_a_variable_is_pessimistic() {
    crate::install_surfaces();
    let result = analyse("eval {if {$x > 1}} {{ set y 2 }}");
    assert!(
        result
            .flags
            .contains(tcl_compiler::var_escape::types::EscapeFlags::DYNAMIC_BARRIER),
        "a substitution-bearing eval body is pessimistic, which covers every name",
    );
}

/// Rewritten (item 264a): the unseen-call marker sits in a hand-built CFG
/// analysed through the public `analyse_cfg_function_with_registry`, in
/// place of the crate-private `handle_stmt_call_or_barrier`.
#[test]
fn the_unseen_call_marker_has_no_escape_effect() {
    crate::install_surfaces();
    let registry = release_registry();
    let mut cfg = CfgFunction::new("::top", "entry");
    let entry = cfg.entry;
    let block = cfg.blocks.get_mut(&entry).unwrap();
    block
        .statements
        .push(Statement::unseen_call_marker(tcl_lexer::Span::new(0, 0)));
    block.terminator = Some(Terminator::Return {
        tokens: None,
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        braced: false,
    });
    let ssa = build_ssa(&cfg, registry.facts());
    let result = analyse_cfg_function_with_registry(&cfg, &ssa, ["x".to_owned()], registry.facts());
    assert!(!result.has_fallback());
    assert!(!result.dynamic_barrier());
    assert!(result.ssa_tags.is_empty(), "{:?}", result.ssa_tags);
}
