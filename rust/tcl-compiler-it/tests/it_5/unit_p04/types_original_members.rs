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

//! Moved from `tcl-compiler/src/analyser/types/original_members.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::MemberSide;
use tcl_compiler::analyser::types::*;
mod input_purpose_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::MethodDef;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence;
    use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
    use tcl_core_types::NameBytes;
    use tcl_names::command::CommandAllocationSite;
    use tcl_syntax::naming::NamePolicyProtocol;
}

mod primary_source_declaration_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn classmethod_source_name_selects_primary_without_removing_secondary_product() {
        crate::install_surfaces();
        let analysis =
            Analyser::new().analyse("oo::class create C {classmethod make {} {}}", "tcl9.0");
        let class = analysis.original_class_declarations().next().unwrap();
        let products = class
            .metadata()
            .original_members
            .declarations()
            .filter(|method| method.metadata().name == "make")
            .collect::<Vec<_>>();
        assert_eq!(products.len(), 2);
        let primary = products
            .iter()
            .copied()
            .filter(|method| method.is_primary_source_declaration())
            .collect::<Vec<_>>();
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].side(), MemberSide::ClassObject);
        let secondary = products
            .iter()
            .copied()
            .find(|method| method.side() == MemberSide::Instance)
            .unwrap();
        assert!(!secondary.is_primary_source_declaration());
        assert_eq!(
            primary[0].declaration().original_word(),
            secondary.declaration().original_word()
        );
    }
}

mod logical_unicode_visibility_source_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;
}
