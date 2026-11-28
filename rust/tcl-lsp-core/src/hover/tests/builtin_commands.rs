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

//! Built-in command cards: package requirements, valid events, subcommands and options from the registry.

use super::*;

#[test]
fn valid_events_for_asm_profile_requirement() {
    use tcl_registry::events::EventRequires;
    // A command requiring the ASM profile is valid only in ASM events.
    let requires = EventRequires {
        client_side: false,
        server_side: false,
        transport: None,
        profiles: &["ASM"],
        also_in: &[],
        flow: false,
    };
    let events = valid_events(&requires, EventRelease::Unconfigured);
    assert_eq!(
        events,
        vec![
            "ASM_REQUEST_BLOCKING",
            "ASM_REQUEST_DONE",
            "ASM_REQUEST_VIOLATION",
            "ASM_RESPONSE_LOGIN",
            "ASM_RESPONSE_VIOLATION",
        ],
        "ASM-profile events"
    );
}

#[test]
fn valid_events_uses_transitive_profile_expansion() {
    use tcl_registry::events::EventRequires;
    // `HTTP`-profile requirement matches HTTP events directly *and*
    // events whose implied profile transitively requires HTTP (e.g.
    // `ADAPT_REQUEST_HEADERS` via `REQUESTADAPT` → `HTTP`).  This
    // exercises `expand_profile_stack`.
    let requires = EventRequires {
        client_side: false,
        server_side: false,
        transport: Some("tcp"),
        profiles: &["FASTHTTP", "HTTP"],
        also_in: &[],
        flow: false,
    };
    let events = valid_events(&requires, EventRelease::Unconfigured);
    assert!(events.iter().any(|e| e == "HTTP_REQUEST"), "{events:?}");
    assert!(
        events.iter().any(|e| e == "ADAPT_REQUEST_HEADERS"),
        "transitive-profile event missing (expansion broken): {events:?}"
    );
}

#[test]
fn valid_events_apply_the_configured_release_lifecycle() {
    use tcl_registry::events::EventRequires;
    let requires = EventRequires {
        client_side: false,
        server_side: false,
        transport: None,
        profiles: &["XML"],
        also_in: &[],
        flow: false,
    };
    let unconfigured = valid_events(&requires, EventRelease::Unconfigured);
    assert!(unconfigured.iter().any(|e| e == "XML_BEGIN_DOCUMENT"));
    let old = valid_events(&requires, EventRelease::Configured("9.4.0"));
    assert!(old.iter().any(|e| e == "XML_BEGIN_DOCUMENT"), "{old:?}");
    let current = valid_events(&requires, EventRelease::Configured("16.1.0"));
    assert!(
        !current.iter().any(|e| e == "XML_BEGIN_DOCUMENT"),
        "retired at 10.0.0: {current:?}"
    );

    let mut text = String::new();
    append_valid_events(&mut text, &requires, EventRelease::Configured("9.4.0"));
    assert!(text.contains("**Valid events** (BIG-IP 9.4.0)"), "{text}");
    let mut text = String::new();
    append_valid_events(&mut text, &requires, EventRelease::Unconfigured);
    assert!(text.contains("no BIG-IP release configured"), "{text}");
}

#[test]
fn expand_profile_stack_includes_parents() {
    let reg = tcl_registry::profiles::ProfileRegistry::build();
    let stack = reg.expand_profile_stack(&["HTTP"]);
    assert!(stack.contains("HTTP"), "{stack:?}");
    assert!(stack.contains("TCP"), "HTTP should require TCP: {stack:?}");
}

#[test]
fn effective_event_requires_injects_namespace_profiles() {
    // Unit check: empty own-profiles + a known `NS::` prefix → the
    // namespace's profiles; a non-namespaced name is unchanged.
    let base = tcl_registry::events::EventRequires {
        client_side: false,
        server_side: false,
        transport: None,
        profiles: &[],
        also_in: &[],
        flow: false,
    };
    let descriptor = |name| tcl_registry::CommandSpec {
        name,
        surface: Some(tcl_dialect::model::SpecSurface::IRULES),
        ..tcl_registry::CommandSpec::DEFAULT
    };
    let eff = super::super::effective_event_requires(&descriptor("DIAMETER::foo"), &base);
    assert_eq!(
        eff.profiles,
        &["DIAMETER", "DIAMETERSESSION", "DIAMETER_ENDPOINT"]
    );
    // No `::` qualifier → unchanged (still empty).
    assert_eq!(
        super::super::effective_event_requires(&descriptor("puts"), &base).profiles,
        [] as [&str; 0]
    );
    // Already-populated profiles are left as-is.
    let with = tcl_registry::events::EventRequires {
        profiles: &["HTTP"],
        ..base
    };
    assert_eq!(
        super::super::effective_event_requires(&descriptor("HTTP::uri"), &with).profiles,
        &["HTTP"]
    );
}

// registry-driven hovers

#[test]
fn command_profile_metadata_keeps_foreign_surface_and_own_requirements() {
    // naming.analysis.constructed-key-consumer-projections
    // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
    let descriptor = |surface| tcl_registry::CommandSpec {
        name: "ACCESS::log",
        surface,
        ..tcl_registry::CommandSpec::DEFAULT
    };
    let mut text = String::new();
    super::super::append_command_event_metadata(
        &mut text,
        &descriptor(Some(tcl_dialect::model::SpecSurface::IRULES)),
        super::super::EventRelease::Unconfigured,
    );
    assert_eq!(text, "\n\n**Requires**: ACCESS profile");
    for surface in [None, Some(tcl_dialect::model::SpecSurface::TCL86)] {
        let mut text = String::new();
        super::super::append_command_event_metadata(
            &mut text,
            &descriptor(surface),
            super::super::EventRelease::Unconfigured,
        );
        assert_eq!(text, "");
    }
    let own = tcl_registry::CommandSpec {
        name: "DIAMETER::fixture",
        surface: Some(tcl_dialect::model::SpecSurface::IRULES),
        event_requires: Some(tcl_registry::events::EventRequires {
            client_side: false,
            server_side: false,
            transport: None,
            profiles: &["HTTP"],
            also_in: &[],
            flow: false,
        }),
        ..tcl_registry::CommandSpec::DEFAULT
    };
    let mut text = String::new();
    super::super::append_command_event_metadata(
        &mut text,
        &own,
        super::super::EventRelease::Unconfigured,
    );
    assert!(text.contains("**Requires**: profile HTTP"), "{text}");
    assert!(!text.contains("profile DIAMETER"), "{text}");
}
