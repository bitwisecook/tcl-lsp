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

//! Moved from `tcl-compiler/src/analyser/types/original_receiver_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::*;
use tcl_lexer::SourceImage;
#[cfg(any())] // P04-TODO
fn methods(
    scope: &tcl_compiler::analyser::types::Scope,
) -> Vec<
    &tcl_compiler::analyser::types::original_receiver_body::OriginalSourceReceiverBodyDeclaration,
> {
    scope
        .original_receiver_body_declaration
        .iter()
        .map(AsRef::as_ref)
        .chain(scope.children.iter().flat_map(methods))
        .collect()
}

#[cfg(any())] // P04-TODO
#[test]
fn original_source_receiver_body_retains_child_declaration_without_native_entry() {
    crate::install_surfaces();
    // naming.tcloo.original-source-receiver-body-declaration
    // docs/design/analysis/name-resolution-proofs/tcloo-original-source-receiver-body-declaration.md
    let source =
        "interp create -safe s; interp eval s {oo::class create C {method m {} {source a.tcl}}}";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let bodies = methods(&analysis.global_scope);
    assert_eq!(bodies.len(), 1);
    let body = bodies[0];
    let image = SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image.clone(),
        body.body_word().content_span().unwrap(),
        body.resolved_input().lexer_config(),
    )
    .unwrap();
    assert!(body.matches_source(&image, body.resolved_input()));
    assert!(body.owns_invocation(&plan.commands[0].words, body.resolved_input()));
    assert!(!body.owns_invocation(&plan.commands[0].words[..1], body.resolved_input()));
    assert_eq!(body.method().original_name_input().bytes(), b"m");
    assert_eq!(body.side(), tcl_compiler::analyser::MemberSide::Instance);
    assert!(!body.matches_source(
        &SourceImage::document(&(source.to_owned() + " ")),
        body.resolved_input()
    ));
    let root = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        body.resolved_input().lexer_config(),
    )
    .unwrap();
    assert!(!body.owns_invocation(&root.commands[0].words, body.resolved_input()));
}

#[cfg(any())] // P04-TODO
#[test]
fn original_source_receiver_body_refuses_computed_or_recooked_script_mapping() {
    crate::install_surfaces();
    // naming.tcloo.original-source-receiver-body-declaration
    // docs/design/analysis/name-resolution-proofs/tcloo-original-source-receiver-body-declaration.md
    for source in [
        "oo::class create C {method m {} $script}",
        "oo::class create C {method m {} \"source\\ta.tcl\"}",
    ] {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert!(methods(&analysis.global_scope).is_empty(), "{source}");
    }
}
