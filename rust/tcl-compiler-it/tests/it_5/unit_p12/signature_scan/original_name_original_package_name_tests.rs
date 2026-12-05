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

//! Moved from `tcl-compiler/src/signature_scan/original_name.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn analyser_and_background_packages_retain_original_opaque_operands() {
    crate::install_surfaces();
    let source = r"package provide p\uD800 1
package ifneeded p\uD801 1 {return}
package require p\uD800";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let registry = tcl_registry::CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let scan = tcl_binding::signature_scan::extract_signatures(source, registry.facts());
    assert_eq!(analysis.package_provides.len(), 1);
    assert_eq!(analysis.package_ifneededs.len(), 1);
    assert_eq!(scan.package_provides.len(), 1);
    assert_eq!(scan.package_ifneededs.len(), 1);
    for (provides, ifneededs, requires) in [
        (
            &analysis.package_provides,
            &analysis.package_ifneededs,
            &analysis.package_requires,
        ),
        (
            &scan.package_provides,
            &scan.package_ifneededs,
            &scan.package_requires,
        ),
    ] {
        let provided = provides[0].original_name.as_ref().unwrap();
        let registered = ifneededs[0].original_name.as_ref().unwrap();
        let required = requires[0].original_name.as_ref().unwrap();
        assert_eq!(provided.key().bytes(), b"p\xed\xa0\x80");
        assert_eq!(registered.key().bytes(), b"p\xed\xa0\x81");
        assert_eq!(provided.key(), required.key());
        assert_ne!(provided.key(), registered.key());
        assert!(
            provided
                .input()
                .original_word_key()
                .unwrap()
                .display()
                .is_none()
        );
    }
}
