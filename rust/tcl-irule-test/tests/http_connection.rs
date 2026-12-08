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

use tcl_irule_test::LiveSession;

#[test]
fn http_header_value_uses_the_last_match_on_each_side() {
    let mut session = LiveSession::embedded().expect("start the simulator");
    session
        .eval("::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {HTTP TCP}; set ::observed {}")
        .expect("configure HTTP");
    session
        .load_irule(
            r"when HTTP_REQUEST {
    HTTP::header insert X-Probe first-request x-probe last-request
    lappend ::observed [list [HTTP::header value X-Probe] [HTTP::header X-PROBE] [HTTP::header values x-probe] [HTTP::header value X-Missing]]
}
when HTTP_RESPONSE {
    HTTP::header insert X-Probe first-response x-probe last-response
    lappend ::observed [list [HTTP::header value X-Probe] [HTTP::header X-PROBE] [HTTP::header values x-probe] [HTTP::header value X-Missing]]
}",
        )
        .expect("load the header controls");
    session
        .run_http_request("-uri /header-probe")
        .expect("run the request and response handlers");
    assert_eq!(
        session.eval("set ::observed").expect("read both sides"),
        "{last-request last-request {first-request last-request} {}} \
         {last-response last-response {first-response last-response} {}}",
    );
}

#[test]
fn s4_replays_connection_scope_attachment_reuse_and_one_saved_get() {
    let mut session = LiveSession::embedded().expect("start the simulator");
    assert_eq!(
        session
            .eval(include_str!("fixtures/http_connection.tcl"))
            .expect("run the measured S4 traces and stock control"),
        "S4 replay OK"
    );
}

#[test]
fn state4_reselection_is_visible_at_the_next_selection_event() {
    let mut session = LiveSession::embedded().expect("start the simulator");
    assert_eq!(
        session
            .eval(include_str!("fixtures/lb_reselection.tcl"))
            .expect("run the measured STATE-4 reselection traces"),
        "STATE-4 reselection OK"
    );
}
