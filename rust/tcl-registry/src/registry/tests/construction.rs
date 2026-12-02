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

//! Building and loading: the default catalogue, dialect loading, profile projection, reference bodies and ambient packages.

use super::*;

fn body_backed(name: &'static str, backing: crate::RuntimeBacking) -> crate::CommandSpec {
    crate::CommandSpec {
        name,
        runtime_backing: backing,
        ..crate::CommandSpec::DEFAULT
    }
}

fn text_backing(text: &'static str) -> crate::RuntimeBacking {
    crate::RuntimeBacking::pack_text(text)
}

/// The reference bodies a registry offers are the specs a pack installed,
/// whose backing is a Tcl body this registry holds the text of, and which
/// are still the answer for their name: the text a `PackText` carries or a
/// `PackageSource` resolved to at load, never an embedder's own spec, a
/// backing of another kind, a `PackageSource` nobody read, or a spec a later
/// insertion shadowed.
#[test]
fn a_registry_offers_the_live_pack_installed_bodies_it_holds_text_for() {
    let installed = |registry: &mut CommandRegistry, spec: crate::CommandSpec| {
        let spec: &'static crate::CommandSpec = Box::leak(Box::new(spec));
        registry.insert_static(spec);
        registry.insert_pack_origin(spec, origin());
        spec
    };
    let mut registry = CommandRegistry::build_default();
    let in_text = installed(
        &mut registry,
        body_backed("vendor::text", text_backing("proc vendor::text {} {}")),
    );
    let from_file = installed(
        &mut registry,
        body_backed(
            "vendor::file",
            crate::RuntimeBacking::package_source("lib.tcl"),
        ),
    );
    registry.insert_reference_text(from_file, Arc::from("proc vendor::file {} {}"));
    // Not offered: nobody read the file; the host owns the command; the
    // embedder inserted it; and a later spec shadowed it.
    installed(
        &mut registry,
        body_backed(
            "vendor::unread",
            crate::RuntimeBacking::package_source("absent.tcl"),
        ),
    );
    installed(
        &mut registry,
        body_backed("vendor::native", crate::RuntimeBacking::HostNative),
    );
    registry.insert(body_backed(
        "embedder::text",
        text_backing("proc embedder::text {} {}"),
    ));
    installed(
        &mut registry,
        body_backed(
            "vendor::shadowed",
            text_backing("proc vendor::shadowed {} {}"),
        ),
    );
    registry.insert(body_backed(
        "vendor::shadowed",
        crate::RuntimeBacking::HostNative,
    ));

    let offered: Vec<(&str, &str)> = registry
        .reference_bodies()
        .map(|(spec, text)| (spec.name, text))
        .collect();
    assert_eq!(
        offered,
        vec![
            ("vendor::text", "proc vendor::text {} {}"),
            ("vendor::file", "proc vendor::file {} {}"),
        ]
    );
    assert_eq!(
        registry.reference_body(in_text),
        Some("proc vendor::text {} {}")
    );
    assert_eq!(
        registry.reference_body(from_file),
        Some("proc vendor::file {} {}")
    );
    // A projection for a profile carries the text with the spec.
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert_eq!(
        registry
            .project_for_profile(profile)
            .reference_bodies()
            .count(),
        2
    );
}

// Ambient packages.

/// Two packs naming the same package are two claims that the runtime
/// provides at least that version. The strongest claim is the one that
/// holds, so the floor is the greatest — never the last declared, which
/// would make the answer depend on pack load order.
#[test]
fn the_highest_declared_ambient_version_is_the_floor() {
    let mut registry = CommandRegistry::build_default();
    assert_eq!(
        registry.ambient_package_floor("Tk"),
        None,
        "a compiled-in registry declares none"
    );

    registry.insert_ambient_package("Tk", "8.6");
    registry.insert_ambient_package("Tk", "8.5");
    registry.insert_ambient_package("Itcl", "4.0");
    assert_eq!(registry.ambient_package_floor("Tk"), Some("8.6"));
    assert_eq!(registry.ambient_package_floor("Itcl"), Some("4.0"));
    assert_eq!(registry.ambient_package_floor("Expect"), None);

    // Order-independent: declaring the higher one last changes nothing.
    let mut reversed = CommandRegistry::build_default();
    reversed.insert_ambient_package("Tk", "8.5");
    reversed.insert_ambient_package("Tk", "8.6");
    assert_eq!(reversed.ambient_package_floor("Tk"), Some("8.6"));
}

#[test]
fn default_includes_stdlib_and_tcllib() {
    let reg = CommandRegistry::build_default();
    // stdlib and tcllib are loaded by default
    assert!(reg.len() > 200);
}
