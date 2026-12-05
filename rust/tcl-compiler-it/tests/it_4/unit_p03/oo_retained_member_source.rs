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

//! Moved from `tcl-compiler/src/analyser/oo/tests/retained_member_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

#[test]
fn original_vendor_class_declarations_keep_selected_source_role_and_unavailable_units() {
    crate::install_surfaces();
    // Implementation contract: naming.vendor.original-source-context-input
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-context-input.md
    let source = r"snit::type {Plain} {}
snit::type {C\uD800} {}";
    for profile in ["f5-irules", "f5-iapps", "f5-tmsh"] {
        let result = Analyser::new().analyse(source, profile);
        let classes = result
            .original_vendor_class_declarations()
            .collect::<Vec<_>>();
        assert_eq!(classes.len(), 2, "{profile}");
        for class in &classes {
            assert_eq!(
                class.purpose(),
                tcl_syntax::naming::VendorSourceNamePurpose::SourceName
            );
            assert_eq!(
                class.name_input().source_image(),
                &tcl_lexer::SourceImage::document(source)
            );
            assert!(
                class.metadata().source_name.is_none(),
                "hosted source cards have no C/Jim slot"
            );
            assert_eq!(
                result.original_vendor_source_name_in_source(
                    class.name_input().source_image(),
                    class.name_input().lexer_config(),
                    class.metadata().name_span,
                ),
                Some(class.original_occurrence())
            );
        }
        assert_eq!(
            classes[0].name_input().literal_units(classes[0].purpose()),
            Some(b"Plain".as_slice())
        );
        assert!(
            classes[1]
                .name_input()
                .literal_units(classes[1].purpose())
                .is_none()
        );
        assert_eq!(result.original_class_declarations().count(), 0);
    }
    let result = Analyser::new().analyse("snit::type Plain {}", "tcl8.6");
    assert_eq!(result.original_vendor_class_declarations().count(), 0);
}
