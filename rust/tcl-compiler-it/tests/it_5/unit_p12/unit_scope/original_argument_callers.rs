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

//! Callers in original argument words and terminators: argument counts, child roles and owner refusals.

use super::*;
use tcl_compiler::variable_bindings::FunctionSourceTokens;

#[test]
fn original_argument_caller_phase_keeps_real_return_and_direct_argument_counts() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // The actual catch region captures this Return as an argv phase.
    let (_, unit) = native_argument_caller_unit(
        "proc add {b c} {catch {return [expr {$b + $c}]}}; add 2 4; add 3 5",
    );
    let function = unit
        .cfg_module
        .procedures
        .get(&fixture_id(&unit.cfg_module.procedures, "::add"))
        .expect("authored fixture body");
    assert!(
        function.blocks.iter().any(|(&block, data)| {
            data.statements.iter().enumerate().any(|(index, _)| {
                function
                    .source_tokens_at(block, index)
                    .is_some_and(|tokens| {
                        tokens.synthetic
                            == Some(tcl_compiler::command_binding::ir::SyntheticMarker::EvaluatedArguments)
                            && tokens
                                .argv_texts
                                .first()
                                .is_some_and(|head| head == "return")
                    })
            })
        }),
        "actual return producer retains its argv boundary"
    );
    let evidence = unit.caller_scope.call_sites.get("::add").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.arg_counts, BTreeSet::from([2]));
    assert_eq!(
        evidence.slots[&0].values,
        BTreeSet::from(["2".into(), "3".into()])
    );
    assert_eq!(
        evidence.slots[&1].values,
        BTreeSet::from(["4".into(), "5".into()])
    );
}

#[test]
fn original_argument_caller_child_keeps_its_own_expression_roles() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let (_, unit) = native_argument_caller_unit(
        "proc helper {x} {return $x}; proc run {} {return [expr {[helper SECOND]}]}; helper FIRST; run",
    );
    let evidence = unit.caller_scope.call_sites.get("::helper").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.arg_counts, BTreeSet::from([1]));
    assert_eq!(
        evidence.slots[&0].values,
        BTreeSet::from(["FIRST".into(), "SECOND".into()])
    );
    assert_eq!(evidence.uniform_literal_at(0), None);
    // The enclosing braced argument never inherits the child's Expr role.
    let (_, literal) = native_argument_caller_unit(
        "proc helper {x} {return $x}; proc run {} {return {[helper LITERAL]}}; helper FIRST; run",
    );
    let evidence = literal.caller_scope.call_sites.get("::helper").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.slots[&0].values, BTreeSet::from(["FIRST".into()]));
}

#[test]
fn original_native_procedure_argv_roles_do_not_invent_registry_body_callers() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual held Vm entry and source call inventory, not a successful native call.
    let (_, unit) = native_argument_caller_unit(
        "proc selected {value} {}; selected {[inert CHILD]}; selected {[inert CHILD]}",
    );
    let evidence = unit.caller_scope.call_sites.get("::selected").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.arg_counts, BTreeSet::from([1]));
    assert_eq!(evidence.uniform_literal_at(0), Some("[inert CHILD]"));
    let (_, unavailable) =
        native_argument_caller_unit("proc selected {value} {}; unknown; selected FIXED");
    assert!(
        unavailable
            .caller_scope
            .call_sites
            .get("::selected")
            .unwrap()
            .opaque_caller
    );
}

#[test]
fn original_native_procedure_argv_roles_keep_authentic_alias_prefix_counts() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let (_, unit) = native_argument_caller_unit(
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; forwarded FIXED; selected PREFIX FIXED",
    );
    let evidence = unit.caller_scope.call_sites.get("::selected").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.arg_counts, BTreeSet::from([2]));
    assert_eq!(evidence.uniform_literal_at(0), Some("PREFIX"));
    assert_eq!(evidence.uniform_literal_at(1), Some("FIXED"));
}

#[test]
fn original_direct_return_keeps_terminator_argv_without_captured_phase_marker() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // A procedure exit retains its original argv as a terminator. Captured
    // completions use the distinct EvaluatedArguments statement purpose.
    let (_, unit) =
        native_argument_caller_unit("proc add {b c} {return [expr {$b + $c}]}; add 2 4; add 3 5");
    let function = unit
        .cfg_module
        .procedures
        .get(&fixture_id(&unit.cfg_module.procedures, "::add"))
        .expect("authored fixture body");
    let returns = function
        .blocks
        .iter()
        .filter_map(|(&block, data)| {
            matches!(
                data.terminator,
                Some(tcl_compiler::command_binding::cfg::Terminator::Return { .. })
            )
            .then(|| function.source_tokens_at(block, usize::MAX))
            .flatten()
            .filter(|tokens| {
                tokens
                    .argv_texts
                    .first()
                    .is_some_and(|head| head == "return")
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(returns.len(), 1);
    assert!(returns[0].synthetic.is_none());
    assert_eq!(returns[0].argv_texts, ["return", "[expr {$b + $c}]"]);
    assert!(
        function
            .blocks
            .values()
            .all(|data| data.statements.iter().all(|statement| {
                statement.tokens().is_none_or(|tokens| {
                    tokens.synthetic
                        != Some(
                            tcl_compiler::command_binding::ir::SyntheticMarker::EvaluatedArguments,
                        )
                        || tokens
                            .argv_texts
                            .first()
                            .is_none_or(|head| head != "return")
                })
            }))
    );
    let evidence = unit.caller_scope.call_sites.get("::add").unwrap();
    assert!(!evidence.opaque_caller, "{evidence:?}");
    assert_eq!(evidence.arg_counts, BTreeSet::from([2]));
    assert_eq!(
        evidence.slots[&0].values,
        BTreeSet::from(["2".into(), "3".into()])
    );
    assert_eq!(
        evidence.slots[&1].values,
        BTreeSet::from(["4".into(), "5".into()])
    );
}
