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

//! Moved from `tcl-compiler/src/registry_invocation/source_publication.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::source_command_publication_at;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn source_publications_keep_original_factory_alias_and_refuse_shadowed_labels() {
    crate::install_surfaces();
    // naming.source.original-command-name-publications
    // docs/design/analysis/name-resolution-proofs/original-command-name-publications.md
    let source = "rename button widget; widget .b -text hello";
    let analysis = Analyser::new().analyse(source, "tk");
    let offset = u32::try_from(source.find("widget .b").unwrap()).unwrap();
    let publication = source_command_publication_at(source, &analysis, offset).unwrap();
    assert_eq!(publication.name_bytes(), b".b");
    assert_eq!(
        publication.kind(),
        tcl_registry::AuthoredSourceCommandPublicationKind::Instance {
            class_name: "button"
        }
    );
    assert_eq!(
        publication.original_name_word().image(),
        &tcl_lexer::SourceImage::document(source)
    );
    assert!(source_command_publication_at(&format!("#{source}"), &analysis, offset).is_none());
    let shadowed = "proc button args {}; button .b -text hello";
    let analysis = Analyser::new().analyse(shadowed, "tk");
    assert!(
        source_command_publication_at(
            shadowed,
            &analysis,
            u32::try_from(shadowed.find("button .b").unwrap()).unwrap()
        )
        .is_none()
    );
}

#[test]
fn source_publications_refuse_unknown_options_expansion_and_missing_names() {
    crate::install_surfaces();
    // naming.source.original-command-name-publications
    // docs/design/analysis/name-resolution-proofs/original-command-name-publications.md
    for source in [
        "interp create $option child",
        "interp create {*}$options child",
        "interp create -safe",
        "coroutine {*}$names command",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        assert!(
            source_command_publication_at(source, &analysis, 0).is_none(),
            "{source}"
        );
    }
}
