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

//! Moved from `tcl-compiler/src/analyser/scope/original_positioned_reference_tests.rs` (item 499): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

#[test]
// Implementation contract: naming.variable.trace-source-receiver-purpose
// docs/design/analysis/name-resolution-proofs/trace-source-receiver-purpose.md
fn original_trace_references_use_selected_subject_and_preserve_source_currency() {
    use tcl_binding::signature_scan::variable_symbol::OriginalVariableSymbolReceiver;
    use tcl_registry::resolved_invocation::VariableReceiverOperandForm::TraceSubject;
    crate::install_surfaces();
    let source = "set ::v\\uD800 1\ntrace info variable ::v\\uD800(k)\n";
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = Analyser::new().analyse(source, profile);
        let offset = u32::try_from(source.rfind("::v").unwrap() + 3).unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let reference = analysis
            .original_variable_symbol_in_source(&image, config, offset)
            .unwrap_or_else(|| panic!("{profile}: original trace subject"));
        assert_eq!(
            reference.receiver(),
            OriginalVariableSymbolReceiver::Operand(TraceSubject)
        );
        assert!(!reference.is_declaration());
        let declaration = analysis
            .original_variable_symbols
            .iter()
            .find(|row| row.is_declaration())
            .unwrap();
        assert_eq!(reference.symbol(), declaration.symbol());
        assert_eq!(
            reference.original_name_input().bytes(),
            b"::v\xed\xa0\x80(k)"
        );
        assert!(
            !analysis
                .original_variable_write_advice
                .iter()
                .any(|row| row.span() == reference.span())
        );
        assert!(
            analysis
                .original_variable_symbol_in_source(
                    &tcl_lexer::SourceImage::document(&source.replace(" 1", " 2")),
                    config,
                    offset
                )
                .is_none()
        );
    }
}
#[test]
// Implementation contract: naming.variable.trace-source-receiver-purpose
// docs/design/analysis/name-resolution-proofs/trace-source-receiver-purpose.md
fn original_trace_reference_aliases_and_unknown_scope_remain_independent() {
    use tcl_binding::signature_scan::variable_symbol::{
        OriginalVariableSymbolReceiver, SignatureSourceVariableSlot,
    };
    use tcl_registry::resolved_invocation::VariableReceiverOperandForm::TraceSubject;
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "set ::shared 1\nproc p {} {global shared; trace info variable shared}\np\n";
        let analysis = Analyser::new().analyse(source, profile);
        let trace = analysis
            .original_variable_symbols
            .iter()
            .find(|row| row.receiver() == OriginalVariableSymbolReceiver::Operand(TraceSubject))
            .unwrap_or_else(|| panic!("{profile}: exact linked trace subject"));
        assert!(!trace.is_declaration());
        assert!(
            matches!(trace.symbol().slot(), SignatureSourceVariableSlot::C { namespace, simple } if namespace.is_root() && simple.as_bytes() == b"shared")
        );
        let unknown = "set auto_index(unknown_command) {source lib.tcl}; unknown_command; namespace eval N {trace info variable bare}; trace info variable ::qualified";
        let analysis = Analyser::new().analyse(unknown, profile);
        assert!(
            !analysis
                .original_variable_symbols
                .iter()
                .any(|row| row.original_name_input().bytes() == b"bare")
        );
        let absolute = analysis
            .original_variable_symbols
            .iter()
            .find(|row| row.original_name_input().bytes() == b"::qualified")
            .unwrap();
        assert!(!analysis.original_variable_rename_is_complete(absolute.symbol()));
    }
    for source in ["trace info command ::v", "trace info execution ::v"] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            !analysis
                .original_variable_symbols
                .iter()
                .any(|row| row.receiver() == OriginalVariableSymbolReceiver::Operand(TraceSubject))
        );
    }
}
