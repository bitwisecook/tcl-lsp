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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_procedure_publications.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult;

use tcl_binding::command_binding::*;
use tcl_binding::registry_invocation::source_structure::source_procedure_publications;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn original_procedure_publications_keep_current_slots_and_canonical_headers() {
    crate::install_surfaces();
    // naming.source.original-procedure-publications
    // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
    // The delete trace keeps the completed command world withheld, which
    // is the state this inventory answers in.
    let source = "proc old {value} {}; proc deleted {} {}; rename old moved; trace add command deleted delete list; rename deleted {}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        assert!(
            analysis.original_completed_command_world().is_none(),
            "{dialect}"
        );
        analysis.all_procs.clear();
        analysis.superseded_procs.clear();
        let inventory = source_procedure_publications(source, &analysis).expect(dialect);
        assert_eq!(inventory.publications().len(), 1, "{dialect}");
        let publication = &inventory.publications()[0];
        assert_eq!(publication.source_slot().simple.as_bytes(), b"moved");
        assert_eq!(publication.declaration_name_input().bytes(), b"old");
        assert_eq!(
            publication
                .source_procedure(&analysis)
                .unwrap()
                .name_input()
                .bytes(),
            b"old"
        );
        assert_eq!(publication.lineage().len(), 1);
        assert_eq!(
            publication.lineage()[0].original_words()[0].span().start(),
            u32::try_from(source.find("rename old").unwrap()).unwrap()
        );
        assert!(
            publication
                .obligations()
                .contains(&SourceCommandTransitionObligation::UnavailableActualLookup)
        );
        assert!(
            publication
                .obligations()
                .contains(&SourceCommandTransitionObligation::WrittenTransitionApplicability)
        );
        let candidates = inventory.candidates(analysis.original_procedure_declarations());
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].source_slot(), publication.source_slot());
        assert_eq!(
            candidates[0].source_name().slot(),
            publication.source_slot()
        );
    }
}

#[test]
fn original_procedure_publications_keep_unknown_mutations_and_known_terminals_distinct() {
    crate::install_surfaces();
    // naming.source.original-procedure-publications
    // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
    for (source, expected) in [
        (
            "proc old {} {}; unknown_effect; rename old moved",
            b"moved".as_slice(),
        ),
        (
            "proc old {first} {}; proc old {replacement} {}",
            b"old".as_slice(),
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let inventory = source_procedure_publications(source, &analysis).unwrap();
        let candidates = inventory.candidates(analysis.original_procedure_declarations());
        assert_eq!(candidates.len(), 1, "{source}");
        let publication = candidates[0].publication().unwrap();
        assert_eq!(publication.source_slot().simple.as_bytes(), expected);
        if source.contains("unknown_effect") {
            assert!(
                publication
                    .obligations()
                    .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
            );
            assert_eq!(publication.uncertain_operations().len(), 1);
            assert_eq!(
                publication.uncertain_operations()[0][0].span().start(),
                u32::try_from(source.find("unknown_effect").unwrap()).unwrap()
            );
        } else {
            assert_eq!(
                candidates[0].declaration().metadata().params[0].name,
                "replacement"
            );
        }
    }
    for source in [
        "proc old {} {}; rename old {}",
        "proc old {} {}; interp alias {} old {} external",
        "proc old {} {}; oo::class create old {}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let inventory = source_procedure_publications(source, &analysis).unwrap();
        assert!(
            inventory
                .candidates(analysis.original_procedure_declarations())
                .is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_procedure_publications_require_full_source_input_and_keep_body_cards_separate() {
    crate::install_surfaces();
    // naming.source.original-procedure-publications
    // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
    let source = "proc owner {} {proc inner {} {}}; rename owner held";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let inventory = source_procedure_publications(source, &analysis).unwrap();
    let candidates = inventory.candidates(analysis.original_procedure_declarations());
    let held = candidates
        .iter()
        .find(|row| row.source_slot().simple.as_bytes() == b"held")
        .unwrap();
    assert!(held.publication().is_some());
    let inner = candidates
        .iter()
        .find(|row| row.declaration().name_input().bytes() == b"inner")
        .unwrap();
    assert!(inner.publication().is_none());
    assert!(source_procedure_publications(&source.replace("held", "other"), &analysis).is_none());
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(source_procedure_publications(source, &missing).is_none());
    let mut changed = analysis.clone();
    let mut config = changed.body_lexer_config.unwrap();
    config.strict_quoting = !config.strict_quoting;
    changed.body_lexer_config = Some(config);
    assert!(source_procedure_publications(source, &changed).is_none());
    assert!(source_procedure_publications("", &AnalysisResult::default()).is_none());
}
