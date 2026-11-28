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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_class_publications.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult;

use std::sync::Arc;

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::*;
use tcl_compiler::registry_invocation::source_structure::source_class_publications;

#[test]
fn original_class_publications_keep_current_slots_and_canonical_factories() {
    crate::install_surfaces();
    // naming.source.original-class-publications
    // docs/design/analysis/name-resolution-proofs/source-original-class-publications.md
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "oo::class create Old {}; oo::class create Removed {}; rename Old New; rename Removed {}";
        let mut analysis = Analyser::new().analyse(source, dialect);
        assert!(analysis.original_completed_command_world().is_none());
        analysis.all_classes.clear();
        let inventory = source_class_publications(source, &analysis).expect(dialect);
        let candidates = inventory.candidates(&analysis);
        assert_eq!(candidates.len(), 1, "{dialect}");
        let candidate = &candidates[0];
        let publication = candidate.publication().unwrap();
        assert_eq!(candidate.source_slot().simple.as_bytes(), b"New");
        assert_eq!(candidate.declaration().name_input().bytes(), b"Old");
        assert_eq!(
            publication.source_class(&analysis),
            Some(candidate.declaration())
        );
        assert_eq!(publication.lineage().len(), 1);
        assert_eq!(
            candidate.source_name().unwrap().publication(),
            candidate.declaration().name().publication()
        );
        assert_eq!(
            candidate.source_name().unwrap().slot(),
            publication.source_slot()
        );
        assert!(
            publication
                .obligations()
                .contains(&SourceCommandTransitionObligation::UnavailableActualLookup)
        );
        assert!(
            publication
                .obligations()
                .contains(&SourceCommandTransitionObligation::RegisteredFactoryApplicability)
        );
    }
}

#[test]
fn original_class_publications_keep_unknown_mutations_and_known_terminals_distinct() {
    crate::install_surfaces();
    // naming.source.original-class-publications
    // docs/design/analysis/name-resolution-proofs/source-original-class-publications.md
    let source = "oo::class create Old {}; unknown_effect; rename Old New";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let inventory = source_class_publications(source, &analysis).unwrap();
    let candidates = inventory.candidates(&analysis);
    assert_eq!(candidates.len(), 1);
    let publication = candidates[0].publication().unwrap();
    assert!(
        publication
            .obligations()
            .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
    );
    assert!(publication.uncertain_operations().iter().any(|words| {
        words[0].span().start() == u32::try_from(source.find("unknown_effect").unwrap()).unwrap()
    }));
    for source in [
        "oo::class create Old {}; rename Old {}",
        "oo::class create Old {}; proc Old {} {}",
        "oo::class create Old {}; interp alias {} Old {} external",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let inventory = source_class_publications(source, &analysis).unwrap();
        assert!(inventory.candidates(&analysis).is_empty(), "{source}");
    }
}

#[test]
fn original_class_publications_require_retained_input_and_actual_availability() {
    crate::install_surfaces();
    // naming.source.original-class-publications
    // docs/design/analysis/name-resolution-proofs/source-original-class-publications.md
    let source = "oo::class create C {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let inventory = source_class_publications(source, &analysis).unwrap();
    assert_eq!(inventory.candidates(&analysis).len(), 1);
    let indexed = analysis
        .original_class_declarations()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        inventory
            .candidates_from_retained_records(analysis.resolved_input.as_ref(), indexed.iter(),)
            .len(),
        1
    );
    assert!(
        inventory
            .candidates_from_retained_records(None, indexed.iter())
            .is_empty()
    );
    assert!(source_class_publications(&source.replace('C', "D"), &analysis).is_none());
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(source_class_publications(source, &missing).is_none());
    assert!(inventory.candidates(&missing).is_empty());
    let mut wrong_config = analysis.clone();
    wrong_config
        .body_lexer_config
        .as_mut()
        .unwrap()
        .strict_quoting = !analysis.body_lexer_config.unwrap().strict_quoting;
    assert!(source_class_publications(source, &wrong_config).is_none());
    assert!(inventory.candidates(&wrong_config).is_empty());
    let input = analysis.resolved_input.as_ref().unwrap();
    let generation = input.context_registry();
    let foreign =
        Arc::new(generation.with_command_store(generation.commands().snapshot().shared_registry()));
    let mut foreign_analysis = analysis.clone();
    foreign_analysis.resolved_input = Some(ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        foreign,
        input.lexer_config(),
    ));
    assert!(source_class_publications(source, &foreign_analysis).is_none());
    assert!(inventory.candidates(&foreign_analysis).is_empty());
    assert!(
        inventory
            .candidates_from_retained_records(
                foreign_analysis.resolved_input.as_ref(),
                indexed.iter(),
            )
            .is_empty()
    );
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(generation.commands())),
    );
    let supplied = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        older,
        input.lexer_config(),
    );
    let mut changed = analysis.clone();
    changed.resolved_input = Some(supplied.clone());
    assert!(source_class_publications(source, &changed).is_none());
    assert!(inventory.candidates(&changed).is_empty());
    let unavailable = Analyser::new()
        .with_resolved_input(supplied)
        .analyse(source, "tcl8.6");
    let unavailable_inventory = source_class_publications(source, &unavailable).unwrap();
    assert_eq!(unavailable_inventory.publications(), []);
    assert!(unavailable_inventory.candidates(&unavailable).is_empty());
    assert!(unavailable.original_class_declarations().next().is_none());
    assert!(source_class_publications("", &AnalysisResult::default()).is_none());
}
