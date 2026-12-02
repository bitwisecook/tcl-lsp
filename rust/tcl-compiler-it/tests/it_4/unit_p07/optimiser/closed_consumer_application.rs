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

//! Moved from `tcl-compiler/src/optimiser/closed_consumer/application.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
use tcl_runtime_api::closed_native_consumer::ClosedSourceRefusal; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::closed_consumer::*;

fn profile() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
        .and_then(|environment| environment.catalogue_profile())
        .expect("tcl9.1 catalogue profile")
}

#[test]
fn selection_names_the_request_without_running_it() {
    crate::install_surfaces();
    let profile = profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let source = "set s abc\nputs [string length $s]\n";
    let selected = select_application_folds(source, registry.facts(), profile)
        .expect("top-level source selects");
    let [fold] = selected.as_slice() else {
        panic!("one selected fold: {selected:?}");
    };
    assert_eq!(&source[fold.span()], "[string length $s]");
    assert_eq!(fold.request().facts().canonical_command, "string");
    assert_eq!(fold.request().arguments(), Some(vec!["abc"]));
    assert!(fold.admits_answer("3"));
}

#[test]
fn selection_refuses_procedures_and_oversized_source() {
    crate::install_surfaces();
    let profile = profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    assert_eq!(
        select_application_folds(
            "proc p {} {string length abc}\np\n",
            registry.facts(),
            profile
        )
        .unwrap_err(),
        ClosedSourceRefusal::Source
    );
    let long = format!("set s {}\n", "x".repeat(MAX_APPLICATION_SOURCE_BYTES));
    assert_eq!(
        select_application_folds(&long, registry.facts(), profile).unwrap_err(),
        ClosedSourceRefusal::Budget
    );
}
