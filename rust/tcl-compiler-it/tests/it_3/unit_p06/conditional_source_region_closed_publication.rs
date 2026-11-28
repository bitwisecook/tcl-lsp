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

//! Moved from `tcl-compiler/src/command_binding/conditional_source/region/closed_publication.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::command_binding::*;

fn with_cut(
    source: &str,
    child_source: &str,
    check: impl FnOnce(&AnalysisResult, &AnalysisResult, &OriginalSingleSourceCutSurvey<'_>),
) {
    let prefix = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("source child").unwrap()).unwrap();
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            source, &prefix, offset,
        )
        .unwrap();
    let point = load.source_point_entry(&prefix).unwrap();
    let child = Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", &point)
        .unwrap();
    let regions = load
        .conditional_continuation(&prefix, &child)
        .unwrap()
        .source_regions(&prefix, &child)
        .unwrap();
    let suffix = Analyser::new()
        .analyse_source_region(&regions.regions()[0], &prefix, &child)
        .unwrap();
    let outcome = regions.normal_outcome().unwrap();
    let survey = outcome
        .single_source_cut_survey(&prefix, &[&child, &suffix])
        .unwrap();
    check(&prefix, &child, &survey);
}

#[test]
fn closed_cut_publication_joins_real_child_and_deferred_parent_reference() {
    crate::install_surfaces();
    let source = "source child.tcl; proc run {} {helper}";
    let child_source = "proc helper {} {return VALUE}";
    with_cut(source, child_source, |prefix, child, survey| {
        assert!(child.original_completed_command_world().is_none());
        let declaration = child.original_procedure_declarations().next().unwrap();
        let publication = survey
            .closed_child_procedure_publication(declaration)
            .expect("actual child return and whole-root Normal publication");
        assert!(publication.is_for_analysis(child));
        assert!(!publication.is_for_analysis(prefix));
        assert!(!publication.is_for_analysis(&child.clone()));
        assert_eq!(publication.source_image().try_text().unwrap(), child_source);
        assert_eq!(
            publication.publication().declaration_site(),
            declaration.declaration_site()
        );
        assert_eq!(
            publication
                .command_slot_occupied(declaration.name().slot(), declaration.name().policy(),),
            Some(true)
        );
        assert!(child.original_completed_command_world().is_none());
    });
}

#[test]
fn closed_cut_publication_refuses_foreign_equal_source_declarations() {
    crate::install_surfaces();
    let child_source = "proc helper {} {return VALUE}";
    with_cut(
        "source child.tcl; proc run {} {helper}",
        child_source,
        |_, child, survey| {
            let declaration = child.original_procedure_declarations().next().unwrap();
            assert!(
                survey
                    .closed_child_procedure_publication(declaration)
                    .is_some()
            );
            let ordinary = Analyser::new().analyse(child_source, "tcl8.6");
            let foreign = ordinary.original_procedure_declarations().next().unwrap();
            assert!(survey.closed_child_procedure_publication(foreign).is_none());
            let cloned = child.clone();
            let foreign = cloned.original_procedure_declarations().next().unwrap();
            assert!(survey.closed_child_procedure_publication(foreign).is_none());
        },
    );
}

#[test]
fn closed_cut_publication_refuses_child_allocation_replaced_in_suffix() {
    crate::install_surfaces();
    with_cut(
        "source child.tcl; proc helper {} {return REPLACED}",
        "proc helper {} {return VALUE}",
        |_, child, survey| {
            let declaration = child.original_procedure_declarations().next().unwrap();
            assert!(
                survey
                    .closed_child_procedure_publication(declaration)
                    .is_none()
            );
            assert!(child.original_completed_command_world().is_none());
        },
    );
}

#[test]
fn direct_source_procedure_calls_do_not_gain_a_closed_cut() {
    crate::install_surfaces();
    let source = "source child.tcl; helper";
    let child_source = "proc helper {} {return VALUE}; helper";
    let prefix = Analyser::new().analyse(source, "tcl8.6");
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            source, &prefix, 0,
        )
        .unwrap();
    let point = load.source_point_entry(&prefix).unwrap();
    let child = Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", &point)
        .unwrap();
    assert!(child.original_completed_command_world().is_none());
    assert!(load.conditional_continuation(&prefix, &child).is_none());
}
