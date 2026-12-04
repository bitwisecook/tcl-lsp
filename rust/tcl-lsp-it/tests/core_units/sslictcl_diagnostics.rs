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

use tcl_catalogue::profile_for_dialect;
use tcl_ide_diagnostics::diagnostic_report::{DocumentSource, FindingSource, SourcePass};
use tcl_ide_sslictcl::SslicTcl;

#[test]
fn the_sslictcl_environment_is_the_one_that_applies() {
    crate::install_surfaces();
    let text = "sslictcl 1\nunknown-declaration {a b}\n";
    let findings_for = |dialect| {
        SslicTcl.findings(&DocumentSource {
            text,
            analysis_text: text,
            decode: None,
            dialect: profile_for_dialect(dialect),
            pass: SourcePass::IntegrityOnly,
        })
    };
    for dialect in ["sslictcl", "sslic-tcl"] {
        assert!(!findings_for(dialect).is_empty(), "{dialect}");
    }
    for dialect in ["tcl9.0", "tcl8.6", "spectcl", "f5-irules", "f5-bigip"] {
        assert!(findings_for(dialect).is_empty(), "{dialect}");
    }
}
