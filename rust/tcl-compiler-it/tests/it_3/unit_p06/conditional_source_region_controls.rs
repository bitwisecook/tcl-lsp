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
use tcl_compiler::registry_invocation::source_structure::original_project_source_load_at;

fn source_load(
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    text: &str,
) -> tcl_compiler::registry_invocation::source_structure::OriginalProjectSourceLoad {
    original_project_source_load_at(
        source,
        analysis,
        u32::try_from(source.find(text).unwrap()).unwrap(),
    )
    .unwrap()
}

#[test]
fn completed_conditional_world_keeps_exact_prefix_owner_and_opaque_refusal() {
    crate::install_surfaces();
    let source = "source child.tcl; proc run {} {return [helper 21]}";
    let parent = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let load = source_load(source, &parent, "source child");
    let point = load.source_point_entry(&parent).unwrap();
    let child = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry("proc helper {value} {return $value}", "tcl8.6", &point)
        .unwrap();
    let regions = load
        .conditional_continuation(&parent, &child)
        .unwrap()
        .source_regions(&parent, &child)
        .unwrap();
    let outcome = regions.normal_outcome().unwrap();
    assert!(parent.original_completed_command_world().is_none());
    let world = outcome.original_completed_command_world(&parent).unwrap();
    assert_eq!(
        world.source_image(),
        &tcl_lexer::SourceImage::document(source)
    );
    assert!(world.declarations().count() >= 2);
    let foreign = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(outcome.original_completed_command_world(&foreign).is_none());
    let mut detached = parent.clone();
    detached.resolved_input = None;
    assert!(
        outcome
            .original_completed_command_world(&detached)
            .is_none()
    );
    for suffix in [
        "puts opaque",
        "source missing.tcl",
        "proc recurse {} {recurse}; recurse",
    ] {
        let source = format!("source child.tcl; {suffix}");
        let parent = tcl_compiler::analyser::Analyser::new().analyse(&source, "tcl8.6");
        let load = source_load(&source, &parent, "source child");
        let point = load.source_point_entry(&parent).unwrap();
        let child = tcl_compiler::analyser::Analyser::new()
            .analyse_with_source_point_entry("", "tcl8.6", &point)
            .unwrap();
        let regions = load
            .conditional_continuation(&parent, &child)
            .unwrap()
            .source_regions(&parent, &child)
            .unwrap();
        assert!(regions.normal_outcome().is_none(), "{suffix}");
    }
}

#[test]
fn deep_return_uses_the_completed_chain_without_renewing_the_opaque_child_prefix() {
    crate::install_surfaces();
    let source = "source child.tcl; set resumed YES";
    let child_source = "source leaf.tcl";
    let parent = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let load = source_load(source, &parent, "source child");
    let point = load.source_point_entry(&parent).unwrap();
    let child = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", &point)
        .unwrap();
    assert!(load.conditional_continuation(&parent, &child).is_none());
    let inner_load = source_load(child_source, &child, "source leaf");
    let leaf_point = inner_load.source_point_entry(&child).unwrap();
    let leaf = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", &leaf_point)
        .unwrap();
    let inner = inner_load
        .conditional_continuation(&child, &leaf)
        .unwrap()
        .source_regions(&child, &leaf)
        .unwrap();
    let outcome = inner.normal_outcome().unwrap();
    assert!(outcome.matches_prefix_analysis(&child));
    let resumed = load
        .conditional_continuation_with_outcome(&parent, &child, &outcome)
        .unwrap();
    let complete = resumed.source_regions(&parent, &child).unwrap();
    assert!(complete.complete());
    assert!(
        complete
            .normal_outcome()
            .unwrap()
            .matches_prefix_analysis(&parent)
    );
    // Ordinary child root result stays unavailable, even after a complete chain.
    assert!(load.conditional_continuation(&parent, &child).is_none());
    let foreign_child = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", &point)
        .unwrap();
    assert!(!outcome.matches_prefix_analysis(&foreign_child));
    assert!(
        load.conditional_continuation_with_outcome(&parent, &foreign_child, &outcome)
            .is_none()
    );
}
