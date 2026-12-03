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

//! Moved from `tcl-compiler/src/var_escape/slot_resolution.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p10-parent-use
// p10-parent-use
use tcl_compiler::command_binding::ir::Script;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::var_escape::slot_resolution::*;
use tcl_compiler::var_escape::types::ProcEscapeSummary; // p10-parent-use
use tcl_lexer::Span;

fn assign_const(name: &str, value: &str) -> Statement {
    Statement::AssignConst {
        span: Span::new(0, 0),
        name: name.to_string(),
        value: value.to_string(),
        name_braced: false,
        value_span: None,
    }
}

fn script_with(stmts: Vec<Statement>) -> Script {
    Script::from_statements(stmts)
}

#[test]
fn original_typed_slot_names_preserve_literal_data_under_actual_lookup_policy() {
    crate::install_surfaces();
    for (label, qualified_local) in [("tcl8.6", false), ("jim", true)] {
        let context = tcl_registry::model::ingress::static_context_for(label);
        let registry = context.commands();
        let profile = registry.profile().unwrap();
        let source = "namespace eval N {}; proc p {} {set {$literal} 1; set {[literal]} 2; set {} 3; set N::x 4}";
        let module = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
            source,
            registry.facts(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            Some(profile),
        );
        let procedure = module
            .procedures
            .values()
            .find(|procedure| procedure.name == "p" || procedure.name == "::p")
            .unwrap();
        let slots = assign_local_slots(&procedure.body, &ProcEscapeSummary::default(), &[]);
        assert_eq!(slots.get("$literal"), Some(&0), "{label}: {slots:?}");
        assert_eq!(slots.get("[literal]"), Some(&1), "{label}: {slots:?}");
        assert_eq!(slots.get(""), Some(&2), "{label}: {slots:?}");
        assert_eq!(
            slots.contains_key("N::x"),
            qualified_local,
            "{label}: {slots:?}"
        );
    }
}

#[test]
fn typed_slot_data_refuses_changed_or_unowned_original_names() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let module = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
        "proc p {} {set {$literal} 1}",
        registry.facts(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        Some(profile),
    );
    let procedure = module.procedures.values().next().unwrap();
    assert_eq!(
        assign_local_slots(&procedure.body, &ProcEscapeSummary::default(), &[]).get("$literal"),
        Some(&0)
    );
    let mut changed = procedure.body.clone();
    let statement = changed.statements.first_mut().unwrap();
    match statement {
        Statement::AssignConst { name, .. } => *name = "relabelled".to_owned(),
        _ => panic!("actual typed scalar assignment"),
    }
    assert!(assign_local_slots(&changed, &ProcEscapeSummary::default(), &[]).is_empty());
    let mut missing = procedure.body.clone();
    missing.command_binding_sites =
        tcl_compiler::command_binding::ir::CommandBindingSites::default();
    assert!(assign_local_slots(&missing, &ProcEscapeSummary::default(), &[]).is_empty());
    let mut unowned = assign_const("$literal", "1");
    if let Statement::AssignConst { name_braced, .. } = &mut unowned {
        *name_braced = true;
    }
    assert!(
        assign_local_slots(
            &script_with(vec![unowned]),
            &ProcEscapeSummary::default(),
            &[]
        )
        .is_empty()
    );
}

/// Rewritten (item 264a): a call to a frameless bytecode handler (`list`,
/// `::list`) leaves the other locals their slots. The private check that the
/// selected normal handler is frameless is dropped; the public slot map
/// carries the outcome.
#[test]
fn actual_bytecode_frameless_handler_roles_preserve_other_local_slots() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    for head in ["list", "::list"] {
        let source = format!("proc p {{}} {{set x 1; {head} value}}");
        let module = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
            &source,
            registry.facts(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            Some(profile),
        );
        let procedure = module.procedures.values().next().unwrap();
        assert_eq!(
            assign_local_slots(&procedure.body, &ProcEscapeSummary::default(), &[]).get("x"),
            Some(&0),
            "{head}"
        );
    }
}

/// Rewritten (item 264a): a call in the global frame takes the script out
/// of slot resolution, so a top-level script gets no slots even though its
/// `list` handler is frameless. Observed through the public
/// `assign_local_slots` in place of the private `call_disables_slots`.
#[test]
fn original_global_handler_does_not_supply_local_slot_frame() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let module = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
        "set x 1; list value",
        registry.facts(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        Some(profile),
    );
    let tokens = module
        .top_level
        .retained_source_tokens_for_statement(&module.top_level.statements[1])
        .unwrap();
    assert_eq!(
        tokens.source_binding().unwrap().variable_context.frame_kind,
        tcl_compiler::var_resolve::VariableFrameKind::Global
    );
    assert!(assign_local_slots(&module.top_level, &ProcEscapeSummary::default(), &[]).is_empty());
}

/// Rewritten (item 264a): an authored (non-native) call gives no slot
/// eligibility, so the script gets no slots; observed through the public
/// `assign_local_slots` in place of the private `call_disables_slots`.
#[test]
fn authored_source_name_roles_cannot_donate_normal_slot_eligibility() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let module = tcl_compiler::lowering::lower_to_ir("set x 1; puts value", registry.facts());
    assert!(module.source_entry().native_entry.is_none());
    assert!(matches!(
        &module.top_level.statements[1],
        tcl_compiler::command_binding::ir::Statement::Call { .. }
    ));
    assert!(assign_local_slots(&module.top_level, &ProcEscapeSummary::default(), &[]).is_empty());
}
