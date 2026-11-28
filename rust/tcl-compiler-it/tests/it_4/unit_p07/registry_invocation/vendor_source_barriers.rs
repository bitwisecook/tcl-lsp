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

//! Moved from `tcl-compiler/src/registry_invocation/vendor_source_barriers.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

fn candidate(
    source: &str,
    marker: &str,
) -> Option<tcl_compiler::registry_invocation::OriginalConditionalVendorRegistryMetadata> {
    candidate_in(source, marker, "f5-irules")
}
fn candidate_in(
    source: &str,
    marker: &str,
    environment: &str,
) -> Option<tcl_compiler::registry_invocation::OriginalConditionalVendorRegistryMetadata> {
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, environment);
    tcl_compiler::registry_invocation::source_structure::selected_vendor_registry_words_at(
        source,
        &analysis,
        u32::try_from(source.rfind(marker).unwrap()).unwrap(),
    )
    .map(|(metadata, _)| metadata)
}
#[test]
fn nominal_named_hazards_withdraw_candidates_without_execution_tombstones() {
    crate::install_surfaces();
    for (prelude, hazard) in [
        ("rename pool moved", true),
        ("::rename ::pool moved", true),
        ("rename ::other::pool moved", false),
        ("rename $which moved", false),
        ("interp alias {} helper {} pool", false),
        ("proc rename args {}; rename pool moved", false),
    ] {
        let source = format!("{prelude}\nwhen HTTP_REQUEST {{pool selected}}");
        let metadata = candidate(&source, "pool selected").unwrap();
        let barriers = metadata.authored_barriers();
        assert!(barriers.has_unknown_transitions(), "{prelude}");
        assert_eq!(
            barriers.has_nominal_command_name_hazard(),
            hazard,
            "{prelude}"
        );
        assert!(barriers.matches_source(
            &tcl_lexer::SourceImage::document(&source),
            barriers.original_head().lexer_config()
        ));
    }
}

#[test]
fn original_hosted_source_barriers_keep_declarations_moves_and_unknowns_separate() {
    crate::install_surfaces();
    // naming.compiler.conditional-registry-source-metadata
    // docs/design/analysis/name-resolution-proofs/conditional-registry-source-metadata.md
    for (source, marker) in [
        (
            "proc call {args} {}\nwhen HTTP_REQUEST {call Lib::one}",
            "call Lib",
        ),
        (
            "proc pool args {}\nwhen HTTP_REQUEST {pool selected}",
            "pool selected",
        ),
        ("proc when args {}\nwhen HTTP_REQUEST {}", "when HTTP"),
        (
            "proc HTTP::respond args {return custom}\nwhen HTTP_REQUEST {HTTP::respond 200}",
            "HTTP::respond 200",
        ),
    ] {
        assert!(candidate(source, marker).is_none(), "{source}");
    }
    // The iApp context independently admits this transition descriptor.
    assert!(
        candidate_in(
            "rename source moved; source selected.tcl",
            "source selected",
            "f5-iapps",
        )
        .is_none()
    );
    assert!(
        candidate_in(
            "rename source {}; source selected.tcl",
            "source selected",
            "f5-iapps",
        )
        .is_none()
    );
    // TMM excludes rename: its spelling supplies no selected transition.
    let unavailable = candidate(
        "rename pool moved\nwhen HTTP_REQUEST {pool selected}",
        "pool selected",
    )
    .unwrap();
    assert!(unavailable.authored_barriers().has_unknown_transitions());
    let known = candidate("when HTTP_REQUEST {pool selected}", "pool selected").unwrap();
    assert!(!known.authored_barriers().has_unknown_transitions());
    let unknown = candidate(
        "rename $which moved\nwhen HTTP_REQUEST {pool selected}",
        "pool selected",
    )
    .unwrap();
    assert!(unknown.authored_barriers().has_unknown_transitions());
    // A declaration written inside a deferred procedure has not run as a root statement.
    assert!(
        candidate(
            "proc define {} {proc pool args {}}\nwhen HTTP_REQUEST {pool selected}",
            "pool selected"
        )
        .is_some()
    );
    // A possible arbitrary mutation withdraws definite source-written shadowing.
    let uncertain = candidate(
        "proc pool args {}\nunknown_mutator\nwhen HTTP_REQUEST {pool selected}",
        "pool selected",
    )
    .unwrap();
    assert!(uncertain.authored_barriers().has_unknown_transitions());
    let image = tcl_lexer::SourceImage::document("when HTTP_REQUEST {pool selected}");
    let config = known.authored_barriers().original_head().lexer_config();
    assert!(known.authored_barriers().matches_source(&image, config));
    assert!(!known.authored_barriers().matches_source(
        &tcl_lexer::SourceImage::document("when CLIENT_DATA {}"),
        config
    ));
    assert!(known.authored_barriers().matches_context(
        tcl_registry::model::ingress::static_context_for("f5-irules")
    ));
    assert!(
        !known
            .authored_barriers()
            .matches_context(tcl_registry::model::ingress::static_context_for("f5-iapps"))
    );
}
