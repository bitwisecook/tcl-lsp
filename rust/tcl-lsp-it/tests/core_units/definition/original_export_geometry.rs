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
use tcl_ide_names::namespace_import::{ExportVerdict, NamespaceExportOracle};
use tcl_ide_names::source_graph::RunPoint;
use tcl_ide_workspace::workspace_index::WorkspaceIndex;

const URI: &str = "file:///library.tcl";

#[test]
fn counted_export_slots_are_distinct_at_a_single_document_import() {
    crate::install_surfaces();
    let source = r"namespace eval lib {proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p\uD800; namespace export -clear p\uD801}; namespace import ::lib::*";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
    let (_, import) = index
        .original_namespace_patterns()
        .find(|(_, pattern)| {
            pattern.span().start() as usize > source.rfind("namespace import").unwrap()
        })
        .unwrap();
    assert_eq!(analysis.original_procedure_declarations().count(), 2);
    for declaration in analysis.original_procedure_declarations() {
        let expected = match declaration.name().slot().simple.as_bytes() {
            b"p\xed\xa0\x80" => ExportVerdict::NotExported,
            b"p\xed\xa0\x81" => ExportVerdict::Exported,
            other => panic!("unexpected counted name {other:?}"),
        };
        assert_eq!(
            index.original_import_export_verdict(import, declaration.name(), URI),
            expected
        );
    }
}

#[test]
fn original_document_export_observability_keeps_opaque_namespace_and_policy() {
    crate::install_surfaces();
    let source = r"namespace eval n\uD800 {proc p {} {}; namespace export other}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let declaration = analysis
        .original_procedure_declarations()
        .next()
        .unwrap()
        .name();
    let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
    let exports = index.export_snapshot();
    let point = RunPoint {
        uri: URI,
        at: u32::try_from(source.len()).unwrap(),
        enclosing_body: None,
    };
    assert_eq!(
        exports.exported_at_original(declaration.slot(), declaration.policy(), point),
        ExportVerdict::NotExported
    );
    let foreign = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0)
        .authored_name_policy()
        .unwrap();
    assert_eq!(
        exports.exported_at_original(declaration.slot(), foreign, point),
        ExportVerdict::Unknown
    );
}

#[test]
fn document_export_adopter_keeps_conditional_clear_unknown() {
    crate::install_surfaces();
    for (source, expected) in [
        (
            "proc p {} {}; namespace export p; namespace export -clear",
            ExportVerdict::NotExported,
        ),
        (
            "proc p {} {}; namespace export p; if {$x} {namespace export -clear}",
            ExportVerdict::Exported,
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let declaration = analysis
            .original_procedure_declarations()
            .next()
            .unwrap()
            .name();
        let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
        let point = RunPoint {
            uri: URI,
            at: u32::try_from(source.len()).unwrap(),
            enclosing_body: None,
        };
        assert_eq!(
            index.export_snapshot().exported_at_original(
                declaration.slot(),
                declaration.policy(),
                point
            ),
            expected
        );
    }
}
