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

use std::ops::ControlFlow;

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_names::vendor_declaration::{
    declarations, select_at_offset, source_label, source_word,
};

#[test]
fn original_vendor_cards_preserve_owned_unknown_units_without_reporting_maps() {
    crate::install_surfaces();
    // Implementation contract: naming.vendor.original-source-declaration-consumers
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
    let source = "proc helper {argument} {return $argument}\nproc {p\\uD800} {} {}\n";
    let mut analysis = Analyser::new().analyse(source, "f5-iapps");
    assert!(analysis.has_original_vendor_source_names());
    assert!(!analysis.allows_lexical_declaration_advice());
    assert_eq!(analysis.original_procedure_declarations().count(), 0);
    analysis.all_procs.clear();
    analysis.global_scope.procs.clear();
    let rows = declarations(source, &analysis).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        source_label(rows[0].input(), rows[0].purpose()).as_deref(),
        Some("helper")
    );
    assert_eq!(
        source_word(
            rows[0].input(),
            rows[0].purpose(),
            analysis.body_lexer_config.unwrap()
        )
        .as_deref(),
        Some("helper")
    );
    assert_eq!(
        source_label(rows[1].input(), rows[1].purpose()).as_deref(),
        Some("p\\uD800")
    );
    assert!(rows[1].input().literal_units(rows[1].purpose()).is_none());
    assert!(
        source_word(
            rows[1].input(),
            rows[1].purpose(),
            analysis.body_lexer_config.unwrap()
        )
        .is_none()
    );
    let offset = u32::try_from(source.find("p\\uD800").unwrap()).unwrap();
    assert!(matches!(
        select_at_offset(source, &analysis, offset),
        ControlFlow::Break(Some(_))
    ));
    assert!(declarations(&format!("# displaced\n{source}"), &analysis).is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    assert!(matches!(
        select_at_offset(source, &native, offset),
        ControlFlow::Continue(())
    ));
}
#[test]
fn original_vendor_event_cards_use_selected_metadata_and_current_whole_source() {
    crate::install_surfaces();
    // Implementation contract: naming.vendor.original-source-declaration-consumers
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
    let source = "when HTTP_REQUEST {set local 1}\n";
    let mut analysis = Analyser::new().analyse(source, "f5-irules");
    assert_eq!(analysis.original_vendor_symbol_declarations().count(), 1);
    analysis.all_defined_symbols.clear();
    analysis.global_scope.defined_symbols.clear();
    let rows = declarations(source, &analysis).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        source_label(rows[0].input(), rows[0].purpose()).as_deref(),
        Some("HTTP_REQUEST")
    );
    assert_eq!(
        rows[0].symbol_metadata().unwrap().kind,
        tcl_registry::DefinedSymbolKind::Event
    );
    assert!(declarations("when HTTP_RESPONSE {}\n", &analysis).is_none());
    let invalid = Analyser::new().analyse("when HTTP_REQUEST set", "f5-irules");
    assert!(
        invalid
            .original_vendor_symbol_declarations()
            .next()
            .is_none()
    );
}
