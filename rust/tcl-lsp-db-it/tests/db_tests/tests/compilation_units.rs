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

//! The shared compilation unit: its document policy key, the body-lowering memo it is assembled from and one build for every consumer.

use super::*;

#[test]
fn original_document_policy_key_admits_actual_input_and_root_bom_geometry() {
    crate::common::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // The actual memoised source build supplies no Native entry or execution.
    let source = "\u{feff}probe root\n\u{feff}probe later\n";
    for name in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
        "f5-iapps",
        "f5-tmsh",
    ] {
        let db = TclDatabase::default();
        let file = SourceFile::new(&db, source.to_owned(), name.to_owned(), None);
        let policy = cfg(&db);
        let input =
            document_analysis_input(&db, file, policy).expect("actual document source input");
        let unit = document_compilation_unit_for(&db, file, policy)
            .expect("complete document policy must join its actual input");
        assert_eq!(
            unit.ir_module.source,
            tcl_lexer::SourceImage::document(source),
            "{name}"
        );
        assert_eq!(
            unit.ir_module.source_metadata_input.as_ref(),
            Some(input.as_ref()),
            "{name}"
        );
        assert_eq!(unit.ir_module.lexer_config, input.lexer_config(), "{name}");
        assert_eq!(unit.ir_module.top_level.statements.len(), 2, "{name}");
        let first = unit.ir_module.top_level.statements[0]
            .tokens()
            .expect("original root command");
        let expected = if input.unit_profile().grammar.script_skips_leading_bom {
            "probe"
        } else {
            "\u{feff}probe"
        };
        assert_eq!(first.argv_texts[0], expected, "{name}");
        assert_eq!(&source[first.argv[0].as_range()], expected, "{name}");
        let later = unit.ir_module.top_level.statements[1]
            .tokens()
            .expect("original later command");
        assert_eq!(later.argv_texts[0], "\u{feff}probe", "{name}");
        assert_eq!(&source[later.argv[0].as_range()], "\u{feff}probe", "{name}");
    }
}

#[test]
fn document_compilation_unit_retains_the_selected_source_input() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let source = "\u{feff}probe root";
    let file = SourceFile::new(&db, source.to_owned(), "tcl9.1".to_owned(), None);
    let config = cfg(&db);
    let input = document_analysis_input(&db, file, config).expect("document input");
    let unit = document_compilation_unit_for(&db, file, config)
        .expect("the document query accepts its own source input");

    assert_eq!(
        unit.ir_module.source_metadata_input.as_ref(),
        Some(input.as_ref())
    );
    assert_eq!(unit.ir_module.lexer_config, input.lexer_config());
    assert_eq!(
        unit.ir_module.source,
        tcl_lexer::SourceImage::document(source)
    );
}
