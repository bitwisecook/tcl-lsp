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

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::{CommandRegistry, CommandSpec};

#[test]
fn byte_subcommand_resolution_retains_dialect_and_operand_boundaries() {
    crate::install_surfaces();
    // Native proof: naming.selector.selected-byte-descriptor-lookup
    // docs/design/analysis/name-resolution-proofs/selected-byte-descriptor-lookup.md
    let registry = CommandRegistry::build_default();
    let spec = registry.get("string").expect("registered string");
    let old = Some(SurfaceQuery::core(Family::Tcl, "8.6"));
    let current = Some(SurfaceQuery::core(Family::Tcl, "9.1"));
    assert_eq!(
        spec.resolve_subcommand_bytes_for_dialect(b"in", old)
            .map(|s| s.name),
        Some("index")
    );
    assert!(
        spec.resolve_subcommand_bytes_for_dialect(b"insert", old)
            .is_none()
    );
    assert!(
        spec.resolve_subcommand_bytes_for_dialect(b"in", current)
            .is_none()
    );
    assert_eq!(
        spec.resolve_subcommand_bytes_for_dialect(b"insert", current)
            .map(|s| s.name),
        Some("insert")
    );
    for word in [
        b"index\0tail".as_slice(),
        b"index\xff",
        b"\xc0\x80",
        b"\xed\xa0\x80",
    ] {
        assert!(
            spec.resolve_subcommand_bytes_for_dialect(word, current)
                .is_none()
        );
    }
    assert_eq!(
        spec.resolve_subcommand_for_dialect("index", current)
            .map(|s| s.name),
        spec.resolve_subcommand_bytes_for_dialect(b"index", current)
            .map(|s| s.name)
    );
}

#[test]
fn optional_trailing_arg_names_narrows_with_the_dialect() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // The C Tcl row, selected by release: Jim has a row of its own.
    let names = |release| {
        let query = Some(SurfaceQuery::core(Family::Tcl, release));
        registry
            .get_for_surface("catch", query)
            .expect("catch is a registry command")
            .optional_trailing_arg_names(query, None)
    };
    // Tcl 8.5 onward documents `catch script ?resultVarName? ?optionsVarName?`.
    assert_eq!(names("9.0"), vec!["resultVarName", "optionsVarName"]);
    // Tcl 8.4's `catch script ?varName?` has no options dictionary, so a
    // consumer running under that dialect never offers a word the release
    // has no argument slot for.
    assert_eq!(names("8.4"), vec!["varName"]);
}

#[test]
fn qualified_dictionary_filter_retains_original_value_prefix_policy() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let filter = registry.get("::tcl::dict::filter").unwrap();
    assert!(filter.arg_values_accept_prefix);
    assert_eq!(filter.closed_value_args, &[1]);
    assert!(
        filter
            .arg_values_at(1)
            .iter()
            .any(|value| value.value == "script")
    );
    const { assert!(!CommandSpec::DEFAULT.arg_values_accept_prefix) };
}
