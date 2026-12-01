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

//! A draft keeps what the registry derived for a command.

use serde_json::{Value, json};
use tcl_spec_studio::draft::{UNRENDERABLE_KEY, from_command_spec};

/// An implementation the registry derived from a command's reference body is
/// not a field the draft loses: the body and the author's `-evaluate` that
/// asked for it are on the `runtime_backing` row, which the draft carries, and
/// the next load derives it again. The test above is the control: one a pack
/// wrote stays lost.
#[test]
fn a_derived_implementation_is_not_lost_in_a_draft() {
    use tcl_registry::value_transfer::SemanticsDeclaration;
    crate::install_surfaces();

    let source = "speclib vendor 2.0 {\n    command vendor::double {\n        arity 1\n        \
                      runtime_backing tcl-body {-pack-text {proc vendor::double {x} {expr {$x * 2}}} -evaluate}\n    }\n}\n";
    let set = tcl_spectcl::pack::load_in_memory(vec![(
        tcl_spectcl::PackFile {
            tier: tcl_spectcl::Tier::Workspace,
            path: std::path::PathBuf::from("vendor.tclspec"),
            origin: tcl_spectcl::discovery::Origin::Setting,
            dependency_tier: None,
        },
        source.to_owned(),
    )]);
    let spec = set.packs[0].commands[0].spec;
    assert!(
        matches!(spec.semantics, SemanticsDeclaration::Declared(_)),
        "the load derives an implementation: {:?}",
        spec.semantics
    );
    let draft = from_command_spec(spec);
    assert_eq!(draft["semantics"], Value::Null);
    assert_eq!(draft[UNRENDERABLE_KEY], json!([]), "{draft:?}");
    let backing = draft["runtime_backing"].to_string();
    assert!(
        backing.contains("proc vendor::double") && backing.contains("-evaluate"),
        "the body and the assertion are on the row the draft carries: {backing}"
    );
}
