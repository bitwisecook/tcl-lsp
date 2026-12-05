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

//! Moved from `tcl-compiler/src/lambda_literal.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::lambda_literal::*;
#[test]
fn decoded_lambda_roles_use_the_retained_materialised_body_origin() {
    crate::install_surfaces();
    let source = r"apply {{} if\ 1\ \{puts\ hi\}}";
    let mut analyser = tcl_diagnostics::analyser::Analyser::new();
    let input = analyser.prepare_analysis_input("tcl8.6").unwrap();
    let analysis = analyser
        .with_resolved_input(input.clone())
        .analyse(source, "tcl8.6");
    let realm = analysis.retained_command_realm().unwrap();
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .remove(0);
    let words = tcl_binding::registry_invocation::source_structure::source_registry_words(
        source, &analysis, &command,
    )
    .unwrap();
    let parent = words.original_argument_word(0).unwrap();
    let phase =
        OriginalDecodedLambdaFormattingBody::capture(&words, &input, realm, parent).unwrap();
    assert_eq!(phase.text(), Some("if 1 {puts hi}"));
    assert_eq!(phase.source_base(), 0);
    assert_ne!(
        phase.realm().original_source_image(),
        realm.original_source_image()
    );
    let child = tcl_source::segment::segment_commands_with_offset_and_config(
        phase.text().unwrap(),
        0,
        input.lexer_config(),
    )
    .remove(0);
    let selected = phase.words(&child, &input).unwrap();
    assert!(
        selected
            .roles()
            .unwrap()
            .iter()
            .any(|(_, role)| *role == tcl_registry::ArgRole::Body)
    );
    let foreign = tcl_source::segment::segment_commands_with_offset_and_config(
        "if 1 {puts changed}",
        0,
        input.lexer_config(),
    )
    .remove(0);
    assert!(phase.words(&foreign, &input).is_none());
    let mut other_analyser = tcl_diagnostics::analyser::Analyser::new();
    let other = other_analyser.prepare_analysis_input("tcl9.0").unwrap();
    assert!(phase.words(&child, &other).is_none());
}
