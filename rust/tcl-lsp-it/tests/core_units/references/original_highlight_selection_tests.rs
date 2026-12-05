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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::references::{HighlightKind, document_highlights, references};

#[test]
fn original_highlights_preserve_opaque_declarations_and_whole_source_currency() {
    super::super::install_surfaces();
    // Implementation contract: naming.editor.original-reference-highlight-selection
    // docs/design/analysis/name-resolution-proofs/original-reference-highlight-selection.md
    let source = r"proc p\uD800 {} {}
proc p\uD801 {} {}
p\uD800";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let highlights = document_highlights(source, profile, 0, 7, &analysis);
    assert_eq!(highlights.len(), 2, "declaration and actual selected call");
    assert!(
        highlights
            .iter()
            .all(|(_, kind)| *kind == HighlightKind::Text)
    );
    assert_eq!(highlights[0].0.start_line, 0);
    assert_eq!(highlights[1].0.start_line, 2);
    assert_eq!(references(source, profile, 0, 7, &analysis, true).len(), 2);
    let stale = source.replace(r"p\uD800", r"q\uD800");
    assert_eq!(
        document_highlights(&stale, profile, 0, 7, &analysis),
        [] as [(tcl_ide_model::positions::LspRange, HighlightKind); 0]
    );
    assert_eq!(
        references(&stale, profile, 0, 7, &analysis, true),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn original_method_reference_helpers_do_not_select_from_reporting_names() {
    super::super::install_surfaces();
    // Implementation contract: naming.editor.original-reference-highlight-selection
    // docs/design/analysis/name-resolution-proofs/original-reference-highlight-selection.md
    let source = "oo::class create C {method m {} {}}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(analysis.all_classes.contains_key("::C"));
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let offset = u32::try_from(source.find("m {}").unwrap()).unwrap();
    let highlights = document_highlights(source, profile, 0, offset, &analysis);
    assert_eq!(highlights.len(), 1);
}
