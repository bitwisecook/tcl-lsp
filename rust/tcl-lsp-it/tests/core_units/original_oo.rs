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
fn original_class_head_selection_keeps_earlier_call_horizons_and_known_terminals() {
    super::install_surfaces();
    // naming.source.original-class-publications
    // docs/design/analysis/name-resolution-proofs/source-original-class-publications.md
    // tclsh 8.6.18/9.1.0: a bare `C` raises (wrong # args), so each probe
    // calls a method; probes of a removed name are caught.
    let source = "oo::class create C {}; C create a; rename C M; catch {C create b}; M create c; interp alias {} A {} M create; A d; rename M {}; catch {M create e}; catch {A f}";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(analysis.original_completed_command_world().is_none());
    analysis.all_classes.clear();
    // The reference to the old slot in the rename operand still navigates
    // to its declaration. It is not a constructor invocation.
    let rename_operand = u32::try_from(source.find("C M").unwrap()).unwrap();
    let locations = tcl_lsp_core::definition::definition(source, 0, rename_operand, &analysis);
    assert_eq!(locations.len(), 1);
    assert_eq!(
        locations[0].start_character,
        u32::try_from(source.find("C {}").unwrap()).unwrap()
    );

    for (call, expected) in [
        ("C create a", true),
        ("C create b", false),
        ("M create c", true),
        ("A d", true),
        ("M create e", false),
        ("A f", false),
    ] {
        let offset = u32::try_from(source.find(call).unwrap()).unwrap();
        let receipt =
            tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
                source, &analysis, offset,
            );
        assert_eq!(receipt.is_some(), expected, "{call}");
    }
}

#[test]
fn original_class_completion_declines_a_captured_selector_position() {
    super::install_surfaces();
    // naming.source.original-class-publications
    // docs/design/analysis/name-resolution-proofs/source-original-class-publications.md
    for (source, expected) in [
        ("oo::class create C {}; interp alias {} A {} C; A ", true),
        (
            "oo::class create C {}; interp alias {} A {} C method; A ",
            false,
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("A ").unwrap()).unwrap();
        let call = tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
            source, &analysis, offset,
        )
        .unwrap();
        assert_eq!(call.argument_word(0).is_none(), expected);
    }
}
