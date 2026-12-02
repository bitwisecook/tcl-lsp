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

//! iRule event structural facts: protocol category grouping.
//!
//! For each iRule event this records the protocol *categories* it belongs to
//! (`HTTP`, `SSL`, `TCP`, …). It is deliberately facts-only: event semantics
//! and prose live in [`crate::events`] and [`crate::event_descriptions`].
//!
//! Enabling-profile facts are **not** recorded here. Which profile *types* make
//! an event available is the hand-curated
//! [`crate::events::EventProps::implied_profiles`] — the single source of truth;
//! the inverse view ([`events_for_profile`]) reads that directly so this
//! schema-derived table cannot drift from it. Profile names match
//! [`crate::profiles::ProfileSpec::name`].

/// Event facts from the installed iRules surface.
#[must_use]
pub fn all_event_facts() -> &'static [EventFacts] {
    crate::irules_policy::irules_rows().map_or(&[], |rows| rows.event_facts)
}

/// Structural facts for one iRule event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventFacts {
    /// Event name (e.g. `"HTTP_REQUEST"`).
    pub event: &'static str,
    /// Protocol categories the event belongs to (e.g. `["HTTP", "SSL"]`).
    pub categories: &'static [&'static str],
}

/// The facts recorded for `event`, or `None` when the event is unknown.
#[must_use]
pub fn event_facts(event: &str) -> Option<&'static EventFacts> {
    all_event_facts().iter().find(|e| e.event == event)
}

/// Events enabled by profile type `profile` (case-insensitive), sorted.
///
/// Derived from the authoritative
/// [`crate::events::EventProps::implied_profiles`] rather than a generated
/// table, so it stays in lockstep with the event registry (no drift, full
/// event coverage).
#[must_use]
pub fn events_for_profile(profile: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = crate::events::event_props_table()
        .into_iter()
        .filter(|(_, props)| {
            props
                .implied_profiles
                .iter()
                .any(|p| p.eq_ignore_ascii_case(profile))
        })
        .map(|(name, _)| name)
        .collect();
    out.sort_unstable();
    out
}

/// Events in protocol `category` (case-insensitive), sorted.
#[must_use]
pub fn events_in_category(category: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = all_event_facts()
        .iter()
        .filter(|e| {
            e.categories
                .iter()
                .any(|c| c.eq_ignore_ascii_case(category))
        })
        .map(|e| e.event)
        .collect();
    out.sort_unstable();
    out
}
