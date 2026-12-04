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

//! Moved from `tcl-compiler/src/analysis_control.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analysis_control::*;

#[test]
fn noninterrupting_owned_analysis_preserves_results_and_source_currency() {
    crate::install_surfaces();
    let source = "proc p {x} {return $x}\np 1\n";
    let expected = Analyser::new().analyse(source, "tcl");
    let got = Analyser::new()
        .try_analyse_owned(source, "tcl", None, AnalysisControl::new(|_| false))
        .unwrap();
    assert_eq!(got.diagnostics, expected.diagnostics);
    assert_eq!(
        got.all_procs
            .keys()
            .collect::<std::collections::BTreeSet<_>>(),
        expected
            .all_procs
            .keys()
            .collect::<std::collections::BTreeSet<_>>()
    );
    assert_eq!(
        got.global_scope.children.len(),
        expected.global_scope.children.len()
    );
    assert!(tcl_compiler::command_binding::body_report::current_analysis(source, &got).is_some());
}
#[test]
fn interruption_is_typed_and_a_fresh_retry_cannot_read_a_partial_source_memo() {
    crate::install_surfaces();
    for (stop, source) in [
        (
            AnalysisCheckpoint::Realm,
            "# realm\nproc p {x} {return $x}\np 1\n",
        ),
        (
            AnalysisCheckpoint::Command,
            "# command\nproc p {x} {return $x}\np 1\n",
        ),
        (
            AnalysisCheckpoint::Body,
            "# body\nproc p {x} {return $x}\np 1\n",
        ),
        (
            AnalysisCheckpoint::Fixpoint,
            "# fixpoint\nproc p {x} {if {$x} {return yes}; return no}\np 1\n",
        ),
    ] {
        let result = Analyser::new().try_analyse_owned(
            source,
            "tcl",
            None,
            AnalysisControl::new(move |at| at == stop),
        );
        assert_eq!(result.unwrap_err().checkpoint, stop);
        let retry = Analyser::new()
            .try_analyse_owned(source, "tcl", None, AnalysisControl::new(|_| false))
            .unwrap();
        assert!(
            tcl_compiler::command_binding::body_report::current_analysis(source, &retry).is_some()
        );
        assert_ne!(retry.global_scope.children, []);
    }
}

#[test]
fn ignoring_a_nested_only_interruption_cannot_complete_the_outer_job() {
    crate::install_surfaces();
    let outer = run(AnalysisControl::new(|_| false), || {
        let stopped = Analyser::new().try_analyse_owned(
            "proc inner_stop {} {}",
            "tcl8.6",
            None,
            AnalysisControl::new(|at| at == AnalysisCheckpoint::Command),
        );
        assert_eq!(stopped.unwrap_err().checkpoint, AnalysisCheckpoint::Command);
        // Deliberately ignore the nested failure and attempt more work.
        assert!(
            Analyser::new()
                .analyse("proc ignored_error {} {}", "tcl8.6")
                .all_procs
                .is_empty()
        );
        "attempted outer success"
    });
    assert_eq!(outer.unwrap_err().checkpoint, AnalysisCheckpoint::Command);
    // The interruption ended with its scope: default analysis completes.
    assert!(
        !Analyser::new()
            .analyse("proc after_outer {} {}", "tcl8.6")
            .all_procs
            .is_empty()
    );
}

#[test]
fn nested_owned_and_default_analysis_inherit_a_sticky_outer_interruption() {
    crate::install_surfaces();
    let outer = run(
        AnalysisControl::new(|at| at == AnalysisCheckpoint::Command),
        || {
            assert!(checkpoint(AnalysisCheckpoint::Command));
            let default = Analyser::new().analyse("proc default_hidden {} {}", "tcl8.6");
            assert!(default.all_procs.is_empty());
            let controlled = Analyser::new().try_analyse_owned(
                "proc controlled_hidden {} {}",
                "tcl8.6",
                None,
                AnalysisControl::new(|_| false),
            );
            assert_eq!(
                controlled.unwrap_err().checkpoint,
                AnalysisCheckpoint::Command
            );
            // Still interrupted: further default analysis stays hidden.
            assert!(
                Analyser::new()
                    .analyse("proc still_hidden {} {}", "tcl8.6")
                    .all_procs
                    .is_empty()
            );
        },
    );
    assert_eq!(outer.unwrap_err().checkpoint, AnalysisCheckpoint::Command);
    // The interruption ended with its scope: default analysis completes.
    assert!(
        !Analyser::new()
            .analyse("proc after_outer {} {}", "tcl8.6")
            .all_procs
            .is_empty()
    );
    let complete = Analyser::new()
        .try_analyse_owned(
            "proc after_scope {} {}",
            "tcl8.6",
            None,
            AnalysisControl::new(|_| false),
        )
        .unwrap();
    assert!(complete.all_procs.contains_key("::after_scope"));
}
