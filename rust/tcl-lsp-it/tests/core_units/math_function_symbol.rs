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

use std::ops::ControlFlow;

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_names::math_function_symbol::{occurrences, procedure_references_in, select_at_offset};
use tcl_registry::mathfunc::NativeMathFunctionDispatch;

#[test]
fn original_math_selection_keeps_fixed_and_command_metadata_purposes_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-math-function-selection
    // docs/design/analysis/name-resolution-proofs/core-original-math-function-selection.md
    let source = "expr {abs(-2)}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        let offset = u32::try_from(source.find("abs").unwrap()).unwrap();
        let ControlFlow::Break(Some(selected)) = select_at_offset(source, &analysis, offset) else {
            panic!("{dialect}: missing genuine function");
        };
        assert_eq!(selected.occurrence().bytes(), b"abs");
        assert!(selected.builtin_spec().is_some(), "{dialect}");
        assert!(selected.procedure_metadata().is_none());
        assert!(selected.proc_reference().is_none());
        if matches!(dialect, "tcl8.4" | "jim") {
            assert_eq!(
                selected.occurrence().dispatch(),
                NativeMathFunctionDispatch::FixedTable
            );
            assert!(selected.occurrence().command_reference().is_none());
        } else {
            assert_eq!(
                selected.occurrence().dispatch(),
                NativeMathFunctionDispatch::CommandTable
            );
        }
    }
}

#[test]
fn original_math_selection_joins_actual_override_allocation_after_reporting_clear() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-math-function-selection
    // docs/design/analysis/name-resolution-proofs/core-original-math-function-selection.md
    let source = "proc ::tcl::mathfunc::abs {argument} {return OVERRIDE}\nexpr {abs(-2)}\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    analysis.command_invocations.clear();
    let offset = u32::try_from(source.rfind("abs(").unwrap()).unwrap();
    let ControlFlow::Break(Some(selected)) = select_at_offset(source, &analysis, offset) else {
        panic!("missing genuine override");
    };
    assert!(selected.proc_reference().is_some());
    assert!(selected.builtin_spec().is_none());
    assert_eq!(
        selected.procedure_metadata().unwrap().metadata().params[0].name,
        "argument"
    );
    assert!(occurrences(&format!("# changed\n{source}"), &analysis).is_none());
    assert!(matches!(
        select_at_offset(&format!("# changed\n{source}"), &analysis, offset),
        ControlFlow::Break(None)
    ));
}

#[test]
fn original_math_references_cannot_supply_a_command_word_rename() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-math-rename-coverage
    // docs/design/analysis/name-resolution-proofs/core-original-math-rename-coverage.md
    let source = "proc ::tcl::mathfunc::local {argument} {return $argument}\nexpr {local(1)}\n::tcl::mathfunc::local 2\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    let declaration = analysis.original_procedure_declarations().next().unwrap();
    let references =
        procedure_references_in(source, &analysis, source, &analysis, declaration, true).unwrap();
    assert_eq!(references.len(), 1);
    assert_eq!(source.get(references[0].span().as_range()), Some("local"));
    assert!(references[0].command_reference().is_some());
    let function_call = analysis
        .command_invocations
        .iter()
        .find(|call| call.is_mathfunc_call)
        .unwrap();
    assert!(function_call.original_name_input.is_none());
    let offset = u32::try_from(source.find("local").unwrap()).unwrap();
    let refusal = tcl_ide_edit::rename::rename_in_program(
        source,
        tcl_catalogue::profile_for_dialect("tcl8.6"),
        0,
        offset,
        "changed",
        crate::rename_host::rename_analysis(&analysis),
        tcl_ide_names::call_resolution::CallResolution {
            registry: analysis.resolved_registry(),
            program: None,
        },
    )
    .unwrap_err();
    assert!(
        refusal.reason.contains("expression identifier"),
        "{}",
        refusal.reason
    );
    assert!(
        procedure_references_in(
            &format!("# displaced\n{source}"),
            &analysis,
            source,
            &analysis,
            declaration,
            true
        )
        .is_none()
    );
}

#[test]
fn original_math_unknown_target_does_not_borrow_an_unrelated_same_named_procedure() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-math-function-selection
    // docs/design/analysis/name-resolution-proofs/core-original-math-function-selection.md
    let source = "proc ghost {argument} {return WRONG}\nexpr {ghost(1)}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.rfind("ghost(").unwrap()).unwrap();
    assert!(analysis.all_procs.contains_key("::ghost"));
    let ControlFlow::Break(Some(selected)) = select_at_offset(source, &analysis, offset) else {
        panic!("missing original unresolved function");
    };
    assert!(selected.proc_reference().is_none());
    assert!(selected.procedure_metadata().is_none());
    assert!(selected.builtin_spec().is_none());
}

#[test]
fn original_math_rename_coverage_keeps_unknown_command_functions_terminal() {
    crate::install_surfaces();
    let owner = "proc ::tcl::mathfunc::local {argument} {return $argument}\n";
    let analysis = Analyser::new().analyse(owner, "tcl8.6");
    let row = analysis.original_procedure_declarations().next().unwrap();
    let consumer = "expr {local(1)}\n";
    let reader = Analyser::new().analyse(consumer, "tcl8.6");
    let calls = occurrences(consumer, &reader).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].dispatch(),
        tcl_registry::mathfunc::NativeMathFunctionDispatch::CommandTable
    );
    assert!(calls[0].command_reference().is_none());
    assert!(procedure_references_in(consumer, &reader, owner, &analysis, row, true).is_none());
    for dialect in ["tcl8.4", "jimtcl"] {
        let owner_analysis = Analyser::new().analyse(owner, dialect);
        let consumer_analysis = Analyser::new().analyse(consumer, dialect);
        let row = owner_analysis
            .original_procedure_declarations()
            .next()
            .unwrap();
        let calls = occurrences(consumer, &consumer_analysis).unwrap();
        assert_eq!(
            calls[0].dispatch(),
            tcl_registry::mathfunc::NativeMathFunctionDispatch::FixedTable
        );
        assert_eq!(
            procedure_references_in(
                consumer,
                &consumer_analysis,
                owner,
                &owner_analysis,
                row,
                true
            )
            .unwrap(),
            [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
        );
    }
}
