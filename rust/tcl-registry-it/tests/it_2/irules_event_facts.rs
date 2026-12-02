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

use tcl_registry::event_facts::{
    all_event_facts, event_facts, events_for_profile, events_in_category,
};

#[test]
fn table_is_broad_and_well_formed() {
    crate::install_surfaces();
    assert!(
        all_event_facts().len() > 100,
        "expected a broad event set, got {}",
        all_event_facts().len()
    );
    // Sorted by event name, unique.
    for w in all_event_facts().windows(2) {
        assert!(w[0].event < w[1].event, "events sorted & unique");
    }
}

#[test]
fn http_request_facts_resolve() {
    crate::install_surfaces();
    let f = event_facts("HTTP_REQUEST").expect("HTTP_REQUEST present");
    assert!(f.categories.contains(&"HTTP"));
    assert!(event_facts("__NO_SUCH_EVENT__").is_none());
}

#[test]
fn inverse_views_tie_to_the_profile_graph() {
    crate::install_surfaces();
    // The HTTP profile enables HTTP_REQUEST (case-insensitive lookup).
    let http_events = events_for_profile("http");
    assert!(http_events.contains(&"HTTP_REQUEST"));
    // events_for_profile is sourced from events.rs implied_profiles, so it
    // reflects the full registry — e.g. FASTHTTP enables HTTP_RESPONSE,
    // which the old generated table dropped.
    assert!(events_for_profile("FASTHTTP").contains(&"HTTP_RESPONSE"));
    // Category grouping works.
    let ssl_events = events_in_category("SSL");
    assert_ne!(ssl_events.len(), 0);
    // Unknown profile/category → empty.
    assert_eq!(events_for_profile("__nope__").len(), 0);
    assert_eq!(events_in_category("__nope__").len(), 0);
}
