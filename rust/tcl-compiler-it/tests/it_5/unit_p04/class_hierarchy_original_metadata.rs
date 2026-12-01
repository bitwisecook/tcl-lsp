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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/original_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::MemberSide;
mod tests {

    use std::collections::HashMap;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::ClassDef;
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;
    use tcl_compiler::analyser::types::OriginalSourceClassRelationKind;
    use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn original_metadata_order_joins_opaque_parents_after_ui_maps_are_cleared() {
        crate::install_surfaces();
        let mut analysis = Analyser::new().analyse(
            "oo::class create B\\uD800 {}\noo::class create B\\uD801 {}\noo::class create C {superclass B\\uD800}\n",
            "tcl8.6").clone();
        analysis.all_classes.clear();
        analysis.superseded_classes.clear();
        let root = analysis
            .original_class_declarations()
            .find(|record| record.name_input().bytes() == b"C")
            .unwrap();
        let order = original_instance_metadata_order(&analysis, root).unwrap();
        assert_eq!(
            order
                .iter()
                .map(|record| record.name_input().bytes())
                .collect::<Vec<_>>(),
            vec![b"C".as_slice(), b"B\xed\xa0\x80".as_slice()]
        );
    }

    #[test]
    fn original_metadata_order_refuses_missing_computed_and_cyclic_providers() {
        crate::install_surfaces();
        for source in [
            "oo::class create C {superclass Missing}",
            "oo::class create C {superclass $unknown}",
            "oo::class create B {superclass C}\noo::class create C {superclass B}",
            "oo::class create C {superclass ::oo::object}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
            let root = analysis
                .original_class_declarations()
                .find(|record| record.name_input().bytes() == b"C")
                .unwrap();
            assert!(
                original_instance_metadata_order(&analysis, root).is_none(),
                "{source}"
            );
        }
    }
}

mod record_owner_tests {

    use tcl_compiler::analyser::MemberSide;

    use tcl_compiler::analyser::Analyser;
}

mod registry_provider_tests {

    use tcl_compiler::analyser::MemberSide;

    use tcl_compiler::analyser::{Analyser, MetaclassProvenance};
}
