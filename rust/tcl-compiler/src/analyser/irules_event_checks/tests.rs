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

use super::*;

#[test]
fn find_loop_ne_zero_handles_both_orders() {
    assert_eq!(find_loop_ne_zero("$count != 0").as_deref(), Some("count"));
    assert_eq!(find_loop_ne_zero("0 ne ${n}").as_deref(), Some("n"));
    assert_eq!(find_loop_ne_zero("$x > 0"), None);
}

#[test]
fn var_referenced_in_matches_both_forms() {
    assert!(var_referenced_in("x", "log local0. $x"));
    assert!(var_referenced_in("x", "log local0. ${x}"));
    assert!(!var_referenced_in("x", "log local0. $xyz"));
    assert!(!var_referenced_in("x", "no dollar here"));
}

#[test]
fn profile_info_description_or_lists_sorted_unconfirmed() {
    let profiles = profile_registry();
    // No requirement → None.
    assert_eq!(profile_info_description(&[], &[], profiles), None);
    // Confirmed by file → None.
    assert_eq!(
        profile_info_description(&["HTTP"], &["HTTP"], profiles),
        None
    );
    // Unconfirmed → sorted OR-list.
    assert_eq!(
        profile_info_description(&["HTTP", "FASTHTTP"], &[], profiles).as_deref(),
        Some("assumes profile FASTHTTP or HTTP on the virtual server")
    );
}

#[test]
fn missing_requirements_description_reports_the_unmet_stack_requirements() {
    let profiles = profile_registry();
    let events = event_registry();
    let server_req = EventRequires {
        client_side: false,
        server_side: true,
        transport: None,
        profiles: &[],
        also_in: &[],
        flow: false,
    };
    let props = events.get_props("CLIENT_ACCEPTED").expect("known event");
    assert_eq!(
        missing_requirements_description(props, &server_req, profiles),
        "no server-side connection"
    );
}
