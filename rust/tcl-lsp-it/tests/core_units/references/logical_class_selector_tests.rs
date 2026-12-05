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

use tcl_binding::registry_invocation::source_structure::source_constructor_call_at;
use tcl_diagnostics::analyser::Analyser;

fn has_call(source: &str, selector: &str) -> bool {
    let analysis = Analyser::new().analyse(source, "tcl");
    let last = source.rsplit_once("; ").map_or(source, |(_, last)| last);
    let offset = u32::try_from(source.len() - last.len()).unwrap();
    source_constructor_call_at(source, &analysis, offset).is_some_and(|call| {
        let arguments = call.arguments();
        call.written_argument(0).is_some()
            && arguments.first().and_then(|word| word.literal_bytes()) == Some(selector.as_bytes())
    })
}

#[test]
fn logical_class_selector_keeps_actual_alias_and_rename_source_lineage() {
    super::super::install_surfaces();
    for tail in [
        "C m",
        "rename C D; D m",
        "interp alias {} invoke {} C; invoke m",
    ] {
        let source = format!("oo::class create C {{self method m {{}} {{}}}}; {tail}");
        assert!(has_call(&source, "m"), "{tail}");
    }
}

#[test]
fn captured_selectors_and_replaced_class_commands_have_no_written_selector_grant() {
    super::super::install_surfaces();
    for tail in [
        "interp alias {} invoke {} C m; invoke",
        "proc C args {}; C m",
        "rename C {}; C m",
    ] {
        let source = format!("oo::class create C {{self method m {{}} {{}}}}; {tail}");
        assert!(!has_call(&source, "m"), "{tail}");
    }
}

#[test]
fn logical_selector_preserves_full_source_and_unicode_and_refuses_native_donation() {
    super::super::install_surfaces();
    let source = "oo::class create C {self method mβ::x {} {}}; C mβ::x";
    assert!(has_call(source, "mβ::x"));
}
