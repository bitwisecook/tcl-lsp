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

//! Moved from `tcl-compiler/src/uri_split.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::uri_split::*;
use tcl_registry::CommandRegistry;

#[test]
fn uri_family_catalogue_keeps_exact_descriptor_prefixes_and_availability() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let available = registry.get_exact("HTTP::uri").unwrap().clone();
    let names = [
        "GROUP::uri",
        "GROUP::path",
        "::ROOTED::uri",
        "::ROOTED::query",
        "ODD:::uri",
        "ODD:::path",
        "::::uri",
        "::::query",
        "Counted\0::uri",
        "Counted\0::path",
        "uri",
        "path",
        "single:uri",
        "single:path",
        "EMPTY::",
        "EMPTY::path",
        "MISSING::uri",
        "UNAVAILABLE::uri",
        "UNAVAILABLE::path",
    ];
    for name in names {
        let mut spec = available.clone();
        spec.name = name;
        if name == "UNAVAILABLE::uri" {
            spec.surface = Some(tcl_dialect::model::SpecSurface::JIM);
        }
        registry.insert_static(Box::leak(Box::new(spec)));
    }
    let context = tcl_compiler::environment_ingress::irules_context();
    assert!(
        context
            .context()
            .spec_available(registry.get_exact("GROUP::uri").unwrap())
    );
    assert!(
        !context
            .context()
            .spec_available(registry.get_exact("UNAVAILABLE::uri").unwrap())
    );
    let families = uri_families(registry.facts());
    for (name, path, query) in [
        ("GROUP::uri", Some("GROUP::path"), None),
        ("::ROOTED::uri", None, Some("::ROOTED::query")),
        ("ODD:::uri", Some("ODD:::path"), None),
        ("::::uri", None, Some("::::query")),
        ("Counted\0::uri", Some("Counted\0::path"), None),
    ] {
        let family = families
            .get(name)
            .expect("exact registered metadata family");
        assert_eq!(family.0.as_deref(), path);
        assert_eq!(family.1.as_deref(), query);
    }
    for name in [
        "uri",
        "single:uri",
        "EMPTY::",
        "MISSING::uri",
        "UNAVAILABLE::uri",
    ] {
        assert!(!families.contains_key(name), "{name:?}");
    }
    assert!(!families.contains_key("ODD::uri"));
    assert!(!families.contains_key("::uri"));
}
