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
use tcl_ide_names::namespace_import::{ExportVerdict, exported_original_at_import_site};
use tcl_ide_names::source_graph::{RunOrder, RunPoint};

#[test]
fn original_export_fold_preserves_counted_identity_and_clear_at_import_time() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-export-source-advice
    // docs/design/analysis/name-resolution-proofs/namespace-original-export-source-advice.md
    let source = r"proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p\uD800; namespace export -clear p\uD801";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let declarations = analysis
        .original_procedure_declarations()
        .collect::<Vec<_>>();
    assert_eq!(declarations.len(), 2);
    let events = analysis.original_namespace_exports().collect::<Vec<_>>();
    assert_eq!(events.len(), 3);
    let ask = |at, declaration: &tcl_binding::signature_scan::scope::SignatureSourceCommand| {
        exported_original_at_import_site(
            events.iter().map(|event| {
                (
                    *event,
                    RunPoint {
                        uri: "doc",
                        at: event.span().start(),
                        enclosing_body: None,
                    },
                )
            }),
            declaration.slot(),
            declaration.policy(),
            &RunOrder::default(),
            RunPoint {
                uri: "doc",
                at,
                enclosing_body: None,
            },
        )
    };
    let first = declarations
        .iter()
        .find(|record| record.name().slot().simple.as_bytes() == b"p\xed\xa0\x80")
        .unwrap()
        .name();
    let second = declarations
        .iter()
        .find(|record| record.name().slot().simple.as_bytes() == b"p\xed\xa0\x81")
        .unwrap()
        .name();
    let clear_at = events
        .iter()
        .find(|event| event.clears())
        .unwrap()
        .span()
        .start();
    assert_eq!(ask(clear_at - 1, first), ExportVerdict::Exported);
    assert_eq!(ask(clear_at - 1, second), ExportVerdict::NotExported);
    assert_eq!(
        ask(u32::try_from(source.len()).unwrap(), first),
        ExportVerdict::NotExported
    );
    assert_eq!(
        ask(u32::try_from(source.len()).unwrap(), second),
        ExportVerdict::Exported
    );
    let foreign =
        tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V9_0);
    assert_eq!(
        exported_original_at_import_site(
            events.iter().map(|event| (
                *event,
                RunPoint {
                    uri: "doc",
                    at: event.span().start(),
                    enclosing_body: None,
                }
            )),
            first.slot(),
            foreign,
            &RunOrder::default(),
            RunPoint {
                uri: "doc",
                at: u32::MAX,
                enclosing_body: None
            }
        ),
        ExportVerdict::Unknown
    );
}
