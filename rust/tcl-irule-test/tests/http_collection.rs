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

fn session() -> LiveSession {
    let mut session = LiveSession::embedded().expect("start the simulator");
    session
        .eval("::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {HTTP TCP}; set ::observed {}")
        .expect("configure the measured request context");
    session
}

#[test]
fn s2_request_and_response_release_preserve_their_own_payloads() {
    for explicit in [false, true] {
        let mut session = session();
        let release = if explicit {
            "HTTP::release; lappend ::observed released"
        } else {
            ""
        };
        let rule = format!(
            r"when HTTP_REQUEST {{
    HTTP::collect 4
    lappend ::observed {{request collect_requested 4}}
}}
when HTTP_REQUEST_DATA {{
    lappend ::observed [list request data [HTTP::payload length] [HTTP::payload]]
    {release}
}}
when HTTP_RESPONSE {{
    HTTP::collect 4
    lappend ::observed {{response collect_requested 4}}
}}
when HTTP_RESPONSE_DATA {{
    lappend ::observed [list response data [HTTP::payload length] [HTTP::payload]]
    {release}
}}"
        );
        session.load_irule(&rule).expect("load the S2 handler pair");
        let ran = session
            .run_http_request(
                "-method POST -uri /__tcl_lsp_collect -request_payload abcd -response_payload wxyz",
            )
            .expect("run a request through both data events");
        assert!(!ran.contains("ERR_ARG"), "{ran}");
        let trace = session.eval("set ::observed").expect("read both phases");
        let expected = if explicit {
            "{request collect_requested 4} {request data 4 abcd} released {response collect_requested 4} {response data 4 wxyz} released"
        } else {
            "{request collect_requested 4} {request data 4 abcd} {response collect_requested 4} {response data 4 wxyz}"
        };
        assert_eq!(trace, expected);
        let forwarding_state = session
            .eval(
                "list $::state::http::collect_request $::state::http::collect_response \
                 $::state::http::request::payload $::state::http::response::payload",
            )
            .expect("read the released request and response buffers");
        assert_eq!(forwarding_state, "0 0 abcd wxyz");
    }
}

#[test]
fn s2_completed_short_bodies_reach_data_handlers_with_available_bytes() {
    let mut session = session();
    session
        .load_irule(
            r"when HTTP_REQUEST {
    HTTP::collect 4
}
when HTTP_REQUEST_DATA {
    lappend ::observed [list request [HTTP::payload length] [HTTP::payload]]
}
when HTTP_RESPONSE {
    HTTP::collect 4
}
when HTTP_RESPONSE_DATA {
    lappend ::observed [list response [HTTP::payload length] [HTTP::payload]]
}",
        )
        .expect("load short-body handlers");
    session
        .run_http_request(
            "-method POST -uri /__tcl_lsp_collect -request_payload ab -response_payload xy",
        )
        .expect("run complete short request and response bodies");
    assert_eq!(
        session
            .eval("set ::observed")
            .expect("read short-body trace"),
        "{request 2 ab} {response 2 xy}"
    );
}

#[test]
fn s2_early_release_in_collecting_handlers_suppresses_short_body_callbacks() {
    let mut session = session();
    session
        .load_irule(
            r"when HTTP_REQUEST {
    HTTP::collect 4
    HTTP::release
    lappend ::observed request_released
}
when HTTP_REQUEST_DATA { lappend ::observed request_data }
when HTTP_RESPONSE {
    HTTP::collect 4
    HTTP::release
    lappend ::observed response_released
}
when HTTP_RESPONSE_DATA { lappend ::observed response_data }",
        )
        .expect("load early-release controls");
    session
        .run_http_request(
            "-method POST -uri /__tcl_lsp_collect -request_payload ab -response_payload xy",
        )
        .expect("run short bodies after early release");
    assert_eq!(
        session.eval("set ::observed").expect("read release trace"),
        "request_released response_released"
    );
}

#[test]
fn s2_only_measured_increasing_rearms_dispatch_one_cumulative_callback() {
    let mut session = session();
    for (late, explicit_release) in [
        (2, false),
        (2, true),
        (3, false),
        (3, true),
        (4, false),
        (4, true),
    ] {
        session
            .eval("::itest::clear_irule; set ::observed {}; unset -nocomplain ::rearmed_request ::rearmed_response")
            .expect("reset the rule trace between probes");
        let release = if explicit_release {
            "HTTP::release"
        } else {
            ""
        };
        for (event, side) in [("HTTP_REQUEST", "request"), ("HTTP_RESPONSE", "response")] {
            let rule = format!(
                r"when {event} {{ HTTP::collect 2 }}
when {event}_DATA {{
    lappend ::observed [list {side} data [HTTP::payload length] [HTTP::payload]]
    if {{![info exists ::rearmed_{side}]}} {{
        set ::rearmed_{side} 1
        {release}
        set code [catch {{HTTP::collect {late}}} result]
        lappend ::observed [list {side} rearm {late} $code $result]
    }}
}}"
            );
            session.load_irule(&rule).expect("load bounded re-arm case");
        }
        session
            .run_http_request(
                "-method POST -uri /__tcl_lsp_collect -request_payload abcd -response_payload wxyz",
            )
            .expect("run measured re-arm case");
        let expected = |side, first, whole| {
            if late == 2 {
                format!("{{{side} data 2 {first}}} {{{side} rearm 2 1 ERR_ARG}}")
            } else {
                format!(
                    "{{{side} data 2 {first}}} {{{side} rearm {late} 0 {{}}}} {{{side} data 4 {whole}}}"
                )
            }
        };
        assert_eq!(
            session.eval("set ::observed").expect("read re-arm trace"),
            format!(
                "{} {}",
                expected("request", "ab", "abcd"),
                expected("response", "wx", "wxyz")
            ),
            "late threshold {late}, explicit release {explicit_release}"
        );
        assert_eq!(
            session
                .eval("list $::state::http::collect_request $::state::http::request::payload $::state::http::collect_response $::state::http::response::payload")
                .expect("read final collection state"),
            "0 abcd 0 wxyz"
        );
    }
}

#[test]
fn collected_payload_replacement_preserves_the_uncollected_suffix() {
    let mut session = session();
    session
        .load_irule(
            "when HTTP_REQUEST { HTTP::collect 2 }\n\
             when HTTP_REQUEST_DATA { HTTP::payload replace 0 2 XY }",
        )
        .unwrap();
    assert_eq!(
        session
            .eval(
                "set trace [::orch::run_http_request -method POST -request_payload abcd]; \
                 set entry [lindex $trace [expr {[lsearch -exact $trace HTTP_REQUEST_DATA] + 1}]]; \
                 list [lindex $entry 1] $::state::http::request::payload",
            )
            .unwrap(),
        "1 XYcd"
    );
}

fn load_collectors(session: &mut LiveSession, early: u16, late: Option<(u16, bool)>) {
    let early_rule = format!(
        r"when HTTP_REQUEST priority 100 {{
    set result [HTTP::collect {early}]
    lappend ::observed [list collect 100 {early} 0 $result]
}}
when HTTP_REQUEST_DATA priority 100 {{
    lappend ::observed [list data 100 [HTTP::payload length] [HTTP::payload]]
}}
when HTTP_RESPONSE {{
    lappend ::observed response
}}"
    );
    session
        .load_irule(&early_rule)
        .expect("load first collector");
    if let Some((late, caught)) = late {
        let command = if caught {
            format!("set code [catch {{HTTP::collect {late}}} result]")
        } else {
            format!("set result [HTTP::collect {late}]; set code 0")
        };
        let late_rule = format!(
            r"when HTTP_REQUEST priority 900 {{
    {command}
    lappend ::observed [list collect 900 {late} $code $result]
}}
when HTTP_REQUEST_DATA priority 900 {{
    lappend ::observed [list data 900 [HTTP::payload length] [HTTP::payload]]
}}"
        );
        session
            .load_irule(&late_rule)
            .expect("load later collector");
    }
}

#[test]
fn s3_only_successful_collectors_replace_the_pending_threshold() {
    for (early, late, expected) in [
        (2, None, "{collect 100 2 0 {}} {data 100 2 ab} response"),
        (
            2,
            Some((4, false)),
            "{collect 100 2 0 {}} {collect 900 4 0 {}} {data 100 4 abcd} {data 900 4 abcd} response",
        ),
        (
            4,
            Some((2, true)),
            "{collect 100 4 0 {}} {collect 900 2 1 ERR_ARG} {data 100 4 abcd} {data 900 4 abcd} response",
        ),
        (
            4,
            Some((4, true)),
            "{collect 100 4 0 {}} {collect 900 4 1 ERR_ARG} {data 100 4 abcd} {data 900 4 abcd} response",
        ),
        (
            4,
            Some((3, true)),
            "{collect 100 4 0 {}} {collect 900 3 1 ERR_ARG} {data 100 4 abcd} {data 900 4 abcd} response",
        ),
    ] {
        let mut session = session();
        load_collectors(&mut session, early, late);
        let ran = session
            .run_http_request("-method POST -uri /__tcl_lsp_collect -request_payload abcd")
            .expect("run the competing collector case");
        let trace = session.eval("set ::observed").expect("read event records");
        assert_eq!(trace, expected, "{ran}");
        let request = session
            .eval("list $::state::http::collect_request $::state::http::request::payload")
            .expect("read the released request buffer");
        assert_eq!(request, "0 abcd");
    }
}

#[test]
fn s2_equal_and_decreasing_response_collectors_keep_the_first_threshold() {
    for late in [2, 3, 4] {
        let mut session = session();
        session
            .load_irule(
                r"when HTTP_RESPONSE priority 100 {
    HTTP::collect 4
    lappend ::observed {collect 100 4}
}
when HTTP_RESPONSE_DATA priority 100 {
    lappend ::observed [list data 100 [HTTP::payload length] [HTTP::payload]]
}",
            )
            .expect("load the first response collector");
        let rule = format!(
            r"when HTTP_RESPONSE priority 900 {{
    set code [catch {{HTTP::collect {late}}} result]
    lappend ::observed [list collect 900 {late} $code $result]
}}
when HTTP_RESPONSE_DATA priority 900 {{
    lappend ::observed [list data 900 [HTTP::payload length] [HTTP::payload]]
}}"
        );
        session
            .load_irule(&rule)
            .expect("load the later response collector");
        let ran = session
            .run_http_request("-method GET -uri /__tcl_lsp_collect -response_payload wxyz")
            .expect("run the response collection case");
        let trace = session.eval("set ::observed").expect("read response trace");
        assert_eq!(
            trace,
            format!(
                "{{collect 100 4}} {{collect 900 {late} 1 ERR_ARG}} {{data 100 4 wxyz}} {{data 900 4 wxyz}}"
            ),
            "{ran}"
        );
        let response = session
            .eval("list $::state::http::collect_response $::state::http::response::payload")
            .expect("read the released response buffer");
        assert_eq!(response, "0 wxyz");
    }
}

#[test]
fn s3_uncaught_decrease_stops_data_and_response_dispatch() {
    let mut session = session();
    load_collectors(&mut session, 4, Some((2, false)));
    let ran = session
        .run_http_request("-method POST -uri /__tcl_lsp_collect -request_payload abcd")
        .expect("run the uncaught collector conflict");
    assert!(ran.contains("ERR_ARG"), "{ran}");
    let trace = session.eval("set ::observed").expect("read event records");
    assert_eq!(trace, "{collect 100 4 0 {}}");
    let state = session
        .eval("set ::state::connection::state")
        .expect("read the connection state");
    assert_eq!(state, "closing");
}
