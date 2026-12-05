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

//! Moved from `tcl-compiler/src/analyser/scope/tests/original_variable_occurrences.rs` (item 499): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

#[test]
// Implementation contract: naming.variable.byte-cell-correspondence
// docs/design/analysis/name-resolution-proofs/variable.byte-cell-correspondence.md
fn qualified_variable_inputs_keep_document_units_and_producer_kind() {
    use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let source = "namespace eval N {}; set {::N::v\0tail} 1; puts ${::N::v\0tail}";
        let result = Analyser::new().analyse(source, dialect);
        let reference = result
            .qualified_var_refs
            .iter()
            .find(|reference| {
                matches!(
                    reference.original_name_input,
                    Some(SignatureSourceNameInput::OriginalVariableRoot(_))
                )
            })
            .expect("original substitution root is retained");
        let Some(SignatureSourceNameInput::OriginalVariableRoot(root)) =
            &reference.original_name_input
        else {
            unreachable!()
        };
        let expected = if dialect == "jimtcl" {
            b"::N::v\0tail".as_slice()
        } else {
            b"::N::v\xc0\x80tail".as_slice()
        };
        assert_eq!(
            root.bytes(),
            expected,
            "{dialect}: original Document channel"
        );
        assert_eq!(
            root.source_image().channel(),
            tcl_lexer::SourceChannel::Document
        );
        assert!(root.original_word().is_none());
        assert!(reference.original_namespace.is_some());
        assert!(
            result.qualified_var_refs.iter().any(|reference| {
                reference.original_name_input.as_ref().is_some_and(|input| {
                    !matches!(input, SignatureSourceNameInput::OriginalVariableRoot(_))
                        && input.bytes() == expected
                })
            }),
            "{dialect}: name operand keeps its independently retained value producer"
        );
    }
}
