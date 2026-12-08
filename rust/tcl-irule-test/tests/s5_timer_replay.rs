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

const RULE: &str = r#"when HTTP_REQUEST {
    set req_marker [HTTP::header value X-Marker]
    set ::normal_uri [HTTP::uri]
    set timer_id [after [HTTP::header value X-Delay] {
        lappend ::timer_order callback
        set ::callback_values [list $req_marker [catch {HTTP::uri} ::callback_error] $::callback_error [clientside {return 1}] [event info] $::itest::current_event]
    }]
    if {[HTTP::header value X-Cancel] eq "yes"} {
        after cancel $timer_id
        set ::cancel_info [after info]
    }
}
when HTTP_RESPONSE {
    lappend ::timer_order response
}"#;

const NEXT_REQUEST_RULE: &str = r#"when HTTP_REQUEST {
    set cur_marker [HTTP::header value X-Marker]
    if {[HTTP::header value X-Timer] eq "on"} {
        set captured $cur_marker
        set timer_id [after 1000 [string map [list @CAP@ $captured] {
            incr ::callback_count
            set header_code [catch {HTTP::header value X-Marker} header_result]
            set uri_code [catch {HTTP::uri} uri_result]
            set ::next_request_values [list @CAP@ $cur_marker $header_code $header_result $uri_code $uri_result]
        }]]
    }
}
when CLIENT_CLOSED {
    set ::close_after_info [after info]
}"#;

fn start_session() -> LiveSession {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    session
        .eval("::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {HTTP TCP}")
        .expect("configure measured S5 scope");
    session.load_irule(RULE).expect("load S5 handlers");
    session
}

fn request(session: &mut LiveSession, uri: &str, marker: &str, delay: u32, cancel: bool) {
    session
        .eval(&format!(
            "::state::reset_connection_state; ::state::http::request::set_target {{{uri}}}; \
             ::state::http::request::header set X-Marker {{{marker}}}; \
             ::state::http::request::header set X-Delay {delay}; \
             ::state::http::request::header set X-Cancel {{{}}}; set ::timer_order {{}}",
            if cancel { "yes" } else { "no" }
        ))
        .expect("prepare one explicit request context");
    session
        .fire_event("HTTP_REQUEST")
        .expect("fire request event");
}

#[test]
fn s5_timers_replay_in_connection_frame_with_measured_event_context() {
    let mut session = start_session();

    request(&mut session, "/active", "after-active", 50, false);
    assert_eq!(session.eval("::orch::step_time 50").unwrap(), "1");
    session.fire_event("HTTP_RESPONSE").unwrap();
    assert_eq!(
        session.eval("set ::callback_values").unwrap(),
        "after-active 1 {No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)} 1 {} HTTP_REQUEST"
    );
    assert_eq!(session.eval("set ::normal_uri").unwrap(), "/active");
    assert_eq!(
        session.eval("set ::timer_order").unwrap(),
        "callback response"
    );
    assert_eq!(
        session.eval("::itest::get_fired_events").unwrap(),
        "HTTP_REQUEST HTTP_RESPONSE"
    );

    session.eval("::itest::clear_irule").unwrap();
    session.load_irule(RULE).unwrap();
    request(&mut session, "/finished", "after-finished", 250, false);
    session.fire_event("HTTP_RESPONSE").unwrap();
    assert_eq!(session.eval("::orch::step_time 250").unwrap(), "1");
    assert_eq!(
        session.eval("set ::callback_values").unwrap(),
        "after-finished 1 {No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)} 1 {} HTTP_REQUEST"
    );
    assert_eq!(
        session.eval("set ::timer_order").unwrap(),
        "response callback"
    );

    session.eval("::itest::clear_irule").unwrap();
    session.load_irule(RULE).unwrap();
    request(&mut session, "/cancel", "after-cancel", 250, true);
    assert_eq!(session.eval("set ::cancel_info").unwrap(), "");
    session.fire_event("HTTP_RESPONSE").unwrap();
    assert_eq!(session.eval("::orch::step_time 250").unwrap(), "0");
    assert_eq!(session.eval("set ::timer_order").unwrap(), "response");

    // A new connection clears its timer queue and connection variables.
    session.eval("::itest::clear_irule").unwrap();
    session.load_irule(RULE).unwrap();
    request(&mut session, "/fresh", "fresh-marker", 50, false);
    assert_eq!(session.eval("::orch::step_time 50").unwrap(), "1");
    assert_eq!(
        session.eval("set ::callback_values").unwrap(),
        "fresh-marker 1 {No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)} 1 {} HTTP_REQUEST"
    );
}

#[test]
fn s5_callback_after_next_request_sees_current_marker_without_cached_http_message() {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    session
        .eval("::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {HTTP TCP}")
        .expect("configure measured S5 scope");
    session.eval("set ::callback_count 0").unwrap();
    session
        .load_irule(NEXT_REQUEST_RULE)
        .expect("load measured next-request timer control");

    session
        .run_http_request("-uri /a -headers {X-Marker A X-Timer on}")
        .expect("run request A and schedule its callback");
    session
        .run_http_request("-uri /b -headers {X-Marker B}")
        .expect("run request B on the same connection");
    assert_eq!(session.eval("::orch::step_time 1000").unwrap(), "1");
    assert_eq!(
        session.eval("set ::next_request_values").unwrap(),
        "A B 1 {No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)} 1 {No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)}"
    );

    // Closing with a timer pending exposes it to CLIENT_CLOSED, then drops it
    // with the connection. The measured close control does not run the timer.
    session
        .run_http_request("-uri /close -headers {X-Marker close X-Timer on}")
        .expect("schedule a timer for the close control");
    session.eval("::orch::close_connection").unwrap();
    assert!(
        !session.eval("set ::close_after_info").unwrap().is_empty(),
        "CLIENT_CLOSED should still see the pending timer"
    );
    assert_eq!(
        session
            .eval("llength $::state::event_ctl::after_queue")
            .unwrap(),
        "0"
    );
    assert_eq!(session.eval("::orch::step_time 1000").unwrap(), "0");
    assert_eq!(session.eval("set ::callback_count").unwrap(), "1");
}
