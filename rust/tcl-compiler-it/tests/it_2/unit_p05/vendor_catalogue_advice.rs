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

//! Moved from `tcl-compiler/src/command_binding/vendor_catalogue_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn original_vendor_slot_projection_retains_before_opaque_remote_source() {
    crate::install_surfaces();
    let source = "proc invoke {} {set h [ILX::init p e]; ILX::call $h m}";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "f5-irules");
    let calls = tcl_binding::registry_invocation::source_remote_first_operand_associations(
        source, &analysis,
    )
    .unwrap();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].matches_source_analysis(source, &analysis));
    let blocked = "proc invoke {} {set h [ILX::init p e]; unknown_command; ILX::call $h m}";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(blocked, "f5-irules");
    assert_eq!(
        tcl_binding::registry_invocation::source_remote_first_operand_associations(
            blocked, &analysis
        )
        .unwrap(),
        [] as [tcl_binding::registry_invocation::OriginalSourceRemoteFirstOperandAssociation; 0]
    );
}
