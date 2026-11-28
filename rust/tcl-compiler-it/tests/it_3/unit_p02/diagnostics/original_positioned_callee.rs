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

//! Moved from `tcl-compiler/src/analyser/diagnostics/original_positioned_callee.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

//! Positioned body availability never comes from reporting-name populations.
//! Observed as the read-before-set report that a call to a command whose
//! body the unit does not hold withdraws for the names it is handed.

use super::original_logical_command_availability_tests::read_after_call_reported;

#[test]
fn positioned_body_availability_refuses_unproved_native_labels_and_future_definitions() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    // `unknown` is defined only after the call, so at the call it is not a
    // held body; the registry's `puts` is a held callee.
    assert!(!read_after_call_reported(
        "",
        "unknown local_name",
        "local_name"
    ));
    assert!(read_after_call_reported(
        "",
        "puts local_name",
        "local_name"
    ));
    let source = "unknown local_name; puts $local_name; proc unknown {a} {}\n";
    assert!(
        super::support::code_spans(source, "tcl8.6", tcl_core_types::DiagCode::W210).is_empty(),
        "a definition after the call does not make it a held body at the call"
    );
}

#[test]
fn reporting_procedure_compatibility_requires_positive_logical_inputs() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    assert!(read_after_call_reported(
        "proc available {a} {}; ",
        "available local_name",
        "local_name"
    ));
    assert!(!read_after_call_reported(
        "proc available {a} {}; ",
        "missing local_name",
        "local_name"
    ));
}

#[test]
fn reporting_procedure_compatibility_refuses_missing_input_and_uses_shared_qualification() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    // A procedure defined in a namespace is the callee of its qualified name
    // only: the unqualified spelling names no command at that point.
    let prefix = "namespace eval ns {proc available {a} {}}; ";
    let unresolved = |call: &str| {
        super::support::reports(
            &format!("{prefix}proc subject {{}} {{{call}}}"),
            "tcl8.6",
            tcl_core_types::DiagCode::W123,
        )
    };
    assert!(!unresolved("::ns::available local_name"));
    assert!(unresolved("available local_name"));
}
