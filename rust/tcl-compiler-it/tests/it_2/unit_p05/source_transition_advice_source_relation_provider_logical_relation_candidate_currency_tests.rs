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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_relation_provider.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::LogicalSourceClassRelationCandidates;
use tcl_binding::command_binding::LogicalSourceClassRelationTarget;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_diagnostics::analyser::types::AnalysisResult;

fn retained() -> (AnalysisResult, LogicalSourceClassRelationCandidates) {
    let source = "oo::class create Base {method work {} {}}; oo::class create Child {superclass Base; method run {} {}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let child = &analysis.all_classes["::Child"];
    let statements = analysis
        .logical_source_class_relation_candidates(child)
        .unwrap();
    let candidate = statements[0].operands()[0].clone();
    assert!(
        matches!(candidate.target(&analysis, child), Some(LogicalSourceClassRelationTarget::Source(base)) if std::ptr::eq(base, &raw const analysis.all_classes["::Base"]))
    );
    (analysis, candidate)
}

#[test]
fn logical_relation_candidate_rejects_changed_completed_receiver_metadata() {
    crate::install_surfaces();
    let (analysis, candidate) = retained();
    let mut changed = analysis.clone();
    changed
        .all_classes
        .get_mut("::Child")
        .unwrap()
        .superclasses
        .push("untrusted report".into());
    assert!(
        candidate
            .target(&changed, &changed.all_classes["::Child"])
            .is_none()
    );
    let mut changed = analysis.clone();
    changed
        .all_classes
        .get_mut("::Child")
        .unwrap()
        .methods
        .get_mut("run")
        .unwrap()
        .visibility
        .push_str("-changed");
    assert!(
        candidate
            .target(&changed, &changed.all_classes["::Child"])
            .is_none()
    );
    assert!(
        candidate
            .target(&analysis, &analysis.all_classes["::Child"])
            .is_some()
    );
}

#[test]
fn logical_relation_candidate_rejects_changed_completed_source_provider_metadata() {
    crate::install_surfaces();
    let (analysis, candidate) = retained();
    let mut changed = analysis.clone();
    changed
        .all_classes
        .get_mut("::Base")
        .unwrap()
        .methods
        .get_mut("work")
        .unwrap()
        .visibility
        .push_str("-changed");
    assert!(
        candidate
            .target(&changed, &changed.all_classes["::Child"])
            .is_none()
    );
    assert!(matches!(
        candidate.target(&analysis, &analysis.all_classes["::Child"]),
        Some(LogicalSourceClassRelationTarget::Source(_))
    ));
}
