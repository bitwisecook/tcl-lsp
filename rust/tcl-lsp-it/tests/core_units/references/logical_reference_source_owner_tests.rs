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
use tcl_ide_nav::references::references;

#[test]
fn logical_name_references_keep_source_headers() {
    super::super::install_surfaces();
    let source = "proc p {} {}; p; interp alias {} shortcut {} p; shortcut";
    let analysis = Analyser::new().analyse(source, "tcl");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(source, profile, 0, 5, &analysis, true);
    for needle in ["p;", "shortcut"] {
        let offset = if needle == "p;" {
            source.find(needle)
        } else {
            source.rfind(needle)
        };
        let offset = u32::try_from(offset.unwrap()).unwrap();
        assert!(
            refs.iter()
                .any(|r| r.start_character <= offset && offset < r.end_character),
            "{needle}: {refs:?}"
        );
    }
}

#[test]
fn logical_class_references_keep_actual_constructor_and_relation_operands() {
    super::super::install_surfaces();
    let source = "oo::class create C {}; oo::class create D {superclass C}; C new";
    let analysis = Analyser::new().analyse(source, "tcl");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let declaration = u32::try_from(source.find("C {}").unwrap()).unwrap();
    let refs = references(source, profile, 0, declaration, &analysis, true);
    for offset in [source.find("C};").unwrap(), source.rfind("C new").unwrap()] {
        let offset = u32::try_from(offset).unwrap();
        assert!(refs.iter().any(|r| r.start_character == offset), "{refs:?}");
    }
}
