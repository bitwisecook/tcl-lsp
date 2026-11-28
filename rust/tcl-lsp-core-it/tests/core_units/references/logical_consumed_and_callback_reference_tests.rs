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

use tcl_compiler::analyser::Analyser;

#[test]
fn consumed_alias_and_callback_receipts_keep_registration_horizon_and_known_barriers() {
    super::super::install_surfaces();
    // tclsh 8.6.18/9.1.0: `info body shortcut` raises ("shortcut" isn't a
    // procedure), so the markers are caught and the script runs on.
    let source = "proc p {} {}; interp alias {} shortcut {} p; catch {info body shortcut}; after 0 shortcut; rename shortcut {}; catch {info body shortcut}; after 0 shortcut";
    let analysis = Analyser::new().analyse(source, "tcl");
    let references =
        tcl_compiler::registry_invocation::source_structure::source_logical_name_references(
            source, &analysis,
        )
        .unwrap();
    let before = u32::try_from(source.find("info body shortcut").unwrap()).unwrap();
    let after = u32::try_from(source.rfind("info body shortcut").unwrap()).unwrap();
    assert!(
        references
            .iter()
            .any(|reference| reference.operand().span().start() > before
                && reference.operand().span().start() < after
                && reference.declaration(&analysis).is_some())
    );
    assert!(
        !references
            .iter()
            .any(|reference| reference.operand().span().start() > after
                && reference.declaration(&analysis).is_some())
    );
    let callbacks =
        tcl_compiler::registry_invocation::source_structure::source_logical_callback_candidates(
            source, &analysis,
        )
        .unwrap();
    let before_callback = callbacks
        .iter()
        .find(|callback| callback.registration().site().offset < after)
        .unwrap();
    assert!(before_callback.procedure_declaration(&analysis).is_some());
    let after_callback = callbacks
        .iter()
        .find(|callback| callback.registration().site().offset > after)
        .unwrap();
    assert!(after_callback.procedure_declaration(&analysis).is_none());
}
#[test]
fn logical_probe_patterns_and_foreign_inputs_do_not_manufacture_selected_references() {
    super::super::install_surfaces();
    let source = "proc p {} {}; info commands p; info commands p*; info body p";
    let analysis = Analyser::new().analyse(source, "tcl");
    let references =
        tcl_compiler::registry_invocation::source_structure::source_logical_name_references(
            source, &analysis,
        )
        .unwrap();
    assert!(references.iter().any(|reference| reference.role()
        == tcl_registry::ArgRole::CommandNameProbe
        && reference.declaration(&analysis).is_some()));
    assert!(
        !references
            .iter()
            .any(|reference| &source[reference.operand().span().as_range()] == "p*")
    );
    let foreign = Analyser::new().analyse(&format!("{source} "), "tcl");
    assert!(
        references
            .iter()
            .all(|reference| reference.declaration(&foreign).is_none())
    );
    let different_configuration = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        references
            .iter()
            .all(|reference| reference.declaration(&different_configuration).is_none())
    );
}

#[test]
fn source_consumed_names_and_callbacks_join_actual_headers_without_becoming_edits() {
    super::super::install_surfaces();
    let source = "proc p {} {}; info body p; after 0 p; p";
    let analysis = Analyser::new().analyse(source, "tcl");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = tcl_lsp_core::references::references(source, profile, 0, 5, &analysis, true);
    for offset in [
        source.find("body p").unwrap() + 5,
        source.find("0 p").unwrap() + 2,
        source.rfind('p').unwrap(),
    ] {
        let offset = u32::try_from(offset).unwrap();
        assert!(refs.iter().any(|r| r.start_character == offset), "{refs:?}");
    }
}

#[test]
fn logical_class_consumed_operands_and_callbacks_retain_actual_alias_history() {
    super::super::install_surfaces();
    let source = "oo::class create C {}; interp alias {} shortcut {} C; after 0 shortcut; C new";
    let analysis = Analyser::new().analyse(source, "tcl");
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = tcl_lsp_core::references::references(source, profile, 0, 17, &analysis, true);
    for offset in [
        source.rfind("shortcut").unwrap(),
        source.rfind("C new").unwrap(),
    ] {
        let offset = u32::try_from(offset).unwrap();
        assert!(refs.iter().any(|r| r.start_character == offset), "{refs:?}");
    }
}
