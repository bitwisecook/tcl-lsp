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

//! The stock command identities a native compilation entry retains: renames, ensembles, bootstrap maps, observers and procedure cache keys.

use super::*;

#[test]
fn procedure_cache_keys_preserve_constructed_literal_colon_namespaces() {
    let global_provenance = ProcedureProvenance {
        name: "::p".to_owned(),
        namespace_context: Some(tcl_runtime_api::CompiledNamespaceContext::ConstructedPath(
            NamespacePath::root(),
        )),
        parameters: String::new(),
        body: "return SAME".to_owned(),
    };
    let colon_provenance = ProcedureProvenance {
        // Root `::` + literal-colon namespace `:` + separator `::` + p.
        name: ":::::p".to_owned(),
        namespace_context: Some(tcl_runtime_api::CompiledNamespaceContext::ConstructedPath(
            NamespacePath::from_segments([":"]),
        )),
        parameters: String::new(),
        body: "return SAME".to_owned(),
    };
    let global = ProcedureCacheKey::from_module_entry("::p", &global_provenance)
        .expect("global compiler key is valid");
    let colon = ProcedureCacheKey::from_module_entry(":::::p", &colon_provenance)
        .expect("literal-colon compiler key is valid");

    assert_eq!(global.name, "p");
    assert_eq!(colon.name, ":::p");
    assert_ne!(global, colon);
    assert_eq!(
        colon,
        ProcedureCacheKey::from_runtime_key(
            ":::p",
            "",
            "return SAME",
            &NamespacePath::from_segments([":"])
        )
    );

    let malformed = ProcedureProvenance {
        name: "::other".to_owned(),
        ..global_provenance
    };
    assert!(ProcedureCacheKey::from_module_entry("::p", &malformed).is_none());
}

#[test]
fn procedure_cache_keys_distinguish_raw_formal_lists_independently() {
    let body = "return SAME";
    assert_ne!(
        ProcedureCacheKey::from_runtime_key("p", "x", body, &NamespacePath::root()),
        ProcedureCacheKey::from_runtime_key("p", "{x default}", body, &NamespacePath::root()),
    );
}
