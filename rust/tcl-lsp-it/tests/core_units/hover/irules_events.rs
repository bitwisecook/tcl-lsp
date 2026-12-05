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

//! iRules event and profile guidance from shipped command metadata.

use tcl_diagnostics::analyser::Analyser;
use tcl_dialect::model::SpecSurface;
use tcl_ide_assist::hover::hover;
use tcl_registry::events::{EventRegistry, EventRequires, event_satisfies};
use tcl_registry::profiles::ProfileRegistry;

fn command_hover(command: &str, release: Option<&str>) -> String {
    super::super::install_surfaces();
    let analysis = Analyser::new()
        .with_bigip_version(release.map(str::to_owned))
        .analyse(command, "f5-irules");
    hover(command, 0, 1, &analysis, None)
        .expect("iRules command hover")
        .value
}

#[test]
fn valid_events_for_asm_profile_requirement() {
    let text = command_hover("ASM::is_authenticated", None);
    let events = text
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "**Valid events** (event requirements only; no BIG-IP release configured): ",
            )
        })
        .expect("the ASM card lists valid events");
    assert_eq!(
        events,
        "`ASM_REQUEST_BLOCKING`, `ASM_REQUEST_DONE`, `ASM_REQUEST_VIOLATION`, `ASM_RESPONSE_LOGIN`, `ASM_RESPONSE_VIOLATION`"
    );
}

#[test]
fn valid_events_uses_transitive_profile_expansion() {
    let text = command_hover("HTTP::host", None);
    let events = text
        .lines()
        .find(|line| line.starts_with("**Valid events**"))
        .expect("the HTTP card lists valid events");
    assert!(events.contains("`ADAPT_REQUEST_HEADERS`"), "{text}");
    let event = "HTTP_REQUEST";
    let registry = EventRegistry::build();
    let profiles = ProfileRegistry::build();
    let requires = EventRequires {
        client_side: false,
        server_side: false,
        transport: Some("tcp"),
        profiles: &["FASTHTTP", "HTTP"],
        also_in: &[],
        flow: false,
    };
    assert!(event_satisfies(
        registry.get_props(event).unwrap(),
        &requires,
        event,
        &profiles,
    ));
}

#[test]
fn valid_events_apply_the_configured_release_lifecycle() {
    super::super::install_surfaces();
    let events = EventRegistry::build();
    let profiles = ProfileRegistry::build();
    let command_requires = EventRequires {
        client_side: false,
        server_side: false,
        transport: Some("tcp"),
        profiles: &["FASTHTTP", "HTTP"],
        also_in: &[],
        flow: false,
    };
    let event = "XML_BEGIN_DOCUMENT";
    assert!(event_satisfies(
        events.get_props(event).unwrap(),
        &command_requires,
        event,
        &profiles,
    ));
    assert!(events.event_available_at(event, "9.4.0"));
    assert!(!events.event_available_at(event, "16.1.0"));

    for (release, heading) in [
        (
            None,
            "event requirements only; no BIG-IP release configured",
        ),
        (Some("9.4.0"), "BIG-IP 9.4.0"),
        (Some("16.1.0"), "BIG-IP 16.1.0"),
    ] {
        let text = command_hover("HTTP::host", release);
        let count = events
            .all_event_names()
            .into_iter()
            .filter(|name| {
                release.is_none_or(|version| events.event_available_at(name, version))
                    && events.get_props(name).is_some_and(|props| {
                        event_satisfies(props, &command_requires, name, &profiles)
                    })
            })
            .count();
        let valid_events = text
            .lines()
            .find(|line| line.starts_with(&format!("**Valid events** ({heading}): ")))
            .expect("release-specific valid events");
        assert!(
            valid_events.ends_with(&format!("({count} total)")),
            "{text}"
        );
    }
}

#[test]
fn expand_profile_stack_includes_parents() {
    super::super::install_surfaces();
    let stack = ProfileRegistry::build().expand_profile_stack(&["HTTP"]);
    assert!(stack.contains("HTTP"), "{stack:?}");
    assert!(stack.contains("TCP"), "{stack:?}");
}

#[test]
fn effective_event_requires_injects_namespace_profiles() {
    let text = command_hover("DIAMETER::retransmission_default action", None);
    assert!(
        text.contains("**Requires**: profile DIAMETER or DIAMETERSESSION or DIAMETER_ENDPOINT"),
        "{text}"
    );
    let text = command_hover("DIAMETER::command", None);
    assert!(
        text.contains("**Requires**: profile DIAMETER or MR"),
        "{text}"
    );
    assert!(!text.contains("DIAMETERSESSION"), "{text}");

    let source = "puts hello";
    let analysis = super::analyse(source);
    let text = hover(source, 0, 1, &analysis, None)
        .expect("Tcl puts hover")
        .value;
    assert!(!text.contains("**Requires**:"), "{text}");
}

#[test]
fn command_profile_metadata_keeps_foreign_surface_and_own_requirements() {
    let text = command_hover("ACCESS::log", None);
    assert!(text.contains("**Requires**: ACCESS profile"), "{text}");
    let profiles = ProfileRegistry::build();
    for surface in [None, Some(SpecSurface::TCL86)] {
        let spec = tcl_registry::CommandSpec {
            name: "ACCESS::log",
            surface,
            ..tcl_registry::CommandSpec::DEFAULT
        };
        assert!(profiles.namespace_for_command_spec(&spec).is_none());
    }

    let text = command_hover("HTTP::uri", None);
    assert!(
        text.contains("**Requires**: TCP, profile FASTHTTP or HTTP"),
        "{text}"
    );
}
