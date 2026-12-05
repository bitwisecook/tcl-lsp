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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::class_hierarchy::*;

#[test]
fn bare_superclass_links_via_unique_tail_across_namespaces() {
    crate::install_surfaces();
    // C Tcl 8.6/9.0/9.1 requires the actual import; a unique tail is not
    // a lookup owner. Analyse the exported/imported original source.
    let source = r"namespace eval ::SpiceGenTcl {
    namespace export Device
    oo::class create Device {
        method genSPICEString {} {return OK}
    }
}
rename auto_import savedPrelude
namespace import ::SpiceGenTcl::Device
oo::class create ::Core {superclass Device}
";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let h = build_class_hierarchy(analysis.all_classes);
    assert_eq!(
        h.method_target("::Core", "genSPICEString"),
        Some("::SpiceGenTcl::Device")
    );
}
