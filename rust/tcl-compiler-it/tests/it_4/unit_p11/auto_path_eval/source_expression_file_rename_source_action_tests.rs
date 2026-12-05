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

//! Moved from `tcl-compiler/src/auto_path_eval/source_expression.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_diagnostics::auto_path_eval::*;

fn analyse(source: &str) -> AnalysisResult {
    tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn file_role_rewrite_retains_original_containers_and_exact_new_values() {
    crate::install_surfaces();
    for source in [
        "source lib/old.tcl\n",
        "source {lib/old.tcl}\n",
        "source \"lib/old.tcl\"\n",
    ] {
        let analysis = analyse(source);
        let target = analysis
            .source_targets
            .first()
            .expect("actual source target");
        let original = capture_source_target_path_expression(&analysis, target).unwrap();
        assert_eq!(original.file_reference_value(), Some("lib/old.tcl"));
        assert!(original.matches_analysis(&analysis));
        let safe = original.file_rename_proposal("lib/new.tcl").unwrap();
        assert_eq!(&source[safe.span().as_range()], "lib/old.tcl");
        for value in [
            "lib/new.tcl",
            "lib/space $var[unknown];brace}.tcl",
            "lib/λ\\literal.tcl",
        ] {
            let proposal = original.file_rename_proposal(value).unwrap();
            let mut changed = source.to_owned();
            changed.replace_range(proposal.span().as_range(), proposal.replacement());
            let changed_analysis = analyse(&changed);
            let changed_target = changed_analysis
                .source_targets
                .first()
                .expect("rewritten FILE operand");
            let changed_original =
                capture_source_target_path_expression(&changed_analysis, changed_target).unwrap();
            assert_eq!(changed_original.file_reference_value(), Some(value));
            assert!(!original.matches_analysis(&changed_analysis));
        }
        let generic = capture_source_path_expression_at_analysis(&analysis, target.range).unwrap();
        assert_eq!(generic.file_reference_value(), None);
        assert!(generic.file_rename_proposal("lib/new.tcl").is_none());
    }
}

#[test]
fn file_action_role_refuses_shadowed_dynamic_and_foreign_sources() {
    crate::install_surfaces();
    for source in [
        "source $path\n",
        "proc source args {}\nsource lib/old.tcl\n",
    ] {
        let analysis = analyse(source);
        assert!(analysis.source_targets.iter().all(|target| {
            capture_source_target_path_expression(&analysis, target)
                .is_none_or(|original| original.file_reference_value().is_none())
        }));
    }
    let analysis = analyse("source lib/old.tcl\n");
    let original =
        capture_source_target_path_expression(&analysis, &analysis.source_targets[0]).unwrap();
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(!original.matches_analysis(&missing));
    let foreign = analyse("source lib/old.tcl\n");
    assert!(!original.matches_analysis(&foreign));
}
