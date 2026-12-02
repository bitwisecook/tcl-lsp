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

//! The examples in `tcl-registry`'s API docs, which read shipped rows and so
//! cannot run as that crate's doctests.

use tcl_registry::body_execution::BodyExecutionSelection;
use tcl_registry::{CommandRegistry, InvocationArguments};

#[test]
fn a_return_completes_abnormally() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let route =
        registry.invocation_completion_route("return", InvocationArguments::literals(&[]), None);
    assert!(route.is_some_and(|route| !route.normal_possible()));
}

#[test]
fn tcltest_test_selects_its_lifecycle_phases() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let contract = registry
        .get("tcltest::test")
        .unwrap()
        .body_execution
        .unwrap();
    let selected = contract.select(InvocationArguments::literals(&[
        "case",
        "description",
        "-body",
        "puts $x",
        "-setup",
        "set x 1",
    ]));
    let BodyExecutionSelection::CapturedLifecycle(phases) = selected else {
        panic!("a captured lifecycle: {selected:?}")
    };
    assert_eq!(phases.setup.unwrap().argument, 5);
    assert_eq!(phases.body.unwrap().argument, 3);
}
