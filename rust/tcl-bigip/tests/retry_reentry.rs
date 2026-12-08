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

use tcl_bigip::validator::{DiagSeverity, validate_bigip_source};
use tcl_lexer::LineIndex;

const HTTP_TCP: &str = "/Common/http { } /Common/tcp { }";
const SAVE: &str = "set saved [HTTP::request]";
const RETRY: &str = "HTTP::retry $saved";

fn config(version: &str, request: &str, response: &str, profiles: &str, rules: &str) -> String {
    format!(
        "#TMSH-VERSION: {version}\n\
         ltm rule /Common/retry {{\n\
             when HTTP_REQUEST {{ {request} }}\n\
             when HTTP_RESPONSE {{ {response} }}\n\
         }}\n\
         ltm rule /Common/extra {{ when HTTP_RESPONSE {{ return }} }}\n\
         ltm virtual /Common/v {{\n\
             ip-protocol tcp\n\
             profiles {{ {profiles} }}\n\
             rules {{ {rules} }}\n\
         }}\n"
    )
}

#[test]
fn reports_the_unlimited_saved_request_at_the_retry_head() {
    let text = config("21.1.0.1", SAVE, RETRY, HTTP_TCP, "/Common/retry");
    let findings: Vec<_> = validate_bigip_source(&text, "Common")
        .into_iter()
        .filter(|diagnostic| diagnostic.code == "BIGIP6044")
        .collect();
    let [finding] = findings.as_slice() else {
        panic!("expected one retry finding, got {findings:?}");
    };
    let lines = LineIndex::new(&text);
    let span = finding.range.to_span(&text, &lines);
    assert_eq!(&text[span.as_range()], "HTTP::retry");
    assert_eq!(finding.severity, DiagSeverity::Hint);
    assert!(finding.message.contains("can re-enter"));
    assert!(finding.message.contains("/Common/v"));
}

#[test]
fn retry_reentry_requires_the_measured_profile_proven_capture_and_unguarded_handler() {
    for (release, request, response, profiles, rules) in [
        ("21.1.0.0", SAVE, RETRY, HTTP_TCP, "/Common/retry"),
        (
            "21.1.0.1",
            SAVE,
            RETRY,
            HTTP_TCP,
            "/Common/retry /Common/extra",
        ),
        ("21.1.0.1", SAVE, RETRY, "/Common/tcp { }", "/Common/retry"),
        (
            "21.1.0.1",
            SAVE,
            RETRY,
            "/Common/tcp { } /Common/http { } /Common/oneconnect { }",
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            "set saved $unknown",
            RETRY,
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "HTTP::retry -reset $saved",
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "HTTP::retry $saved.extra",
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "HTTP::retry $other",
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "if {$retries < 1} { incr retries; HTTP::retry $saved }",
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "if {$retries > 0} { return }; HTTP::retry $saved",
            HTTP_TCP,
            "/Common/retry",
        ),
        (
            "21.1.0.1",
            SAVE,
            "catch {HTTP::retry $saved}",
            HTTP_TCP,
            "/Common/retry",
        ),
    ] {
        let text = config(release, request, response, profiles, rules);
        assert!(
            validate_bigip_source(&text, "Common")
                .iter()
                .all(|diagnostic| diagnostic.code != "BIGIP6044"),
            "{text}"
        );
    }
}

#[test]
fn request_side_retry_counter_reset_reports_the_reset_span() {
    let text = config(
        "21.1.0.1",
        "set retries 0; set saved [HTTP::request]",
        "if {$retries == 0} { incr retries; HTTP::retry $saved }",
        HTTP_TCP,
        "/Common/retry",
    );
    let findings: Vec<_> = validate_bigip_source(&text, "Common")
        .into_iter()
        .filter(|diagnostic| diagnostic.code == "BIGIP6044")
        .collect();
    let [finding] = findings.as_slice() else {
        panic!("expected one retry-reset hint, got {findings:?}");
    };
    assert!(finding.message.contains("if this saved request is a GET"));
    let lines = LineIndex::new(&text);
    let span = finding.range.to_span(&text, &lines);
    assert_eq!(&text[span.as_range()], "retries");
}

#[test]
fn retry_reset_requires_distinct_counter_and_saved_request_names() {
    let text = config(
        "21.1.0.1",
        "set saved 0; set saved [HTTP::request]",
        "if {$saved == 0} { incr saved; HTTP::retry $saved }",
        HTTP_TCP,
        "/Common/retry",
    );
    assert!(
        validate_bigip_source(&text, "Common")
            .iter()
            .all(|diagnostic| diagnostic.code != "BIGIP6044")
    );
}

#[test]
fn braced_retry_operand_is_not_a_saved_request_variable_read() {
    let text = config(
        "21.1.0.1",
        "set retries 0; set saved [HTTP::request]",
        "if {$retries == 0} { incr retries; HTTP::retry {$saved} }",
        HTTP_TCP,
        "/Common/retry",
    );
    assert!(
        validate_bigip_source(&text, "Common")
            .iter()
            .all(|diagnostic| diagnostic.code != "BIGIP6044")
    );
}

#[test]
fn retry_reset_requires_the_exact_parsed_zero_guard_shape() {
    let text = config(
        "21.1.0.1",
        "set retries 0; set saved [HTTP::request]",
        "if {0 == $retries} { incr retries; HTTP::retry $saved }",
        HTTP_TCP,
        "/Common/retry",
    );
    assert!(
        validate_bigip_source(&text, "Common")
            .iter()
            .all(|diagnostic| diagnostic.code != "BIGIP6044")
    );
}

#[test]
fn connection_scoped_retry_counter_init_is_not_reported() {
    let text = "#TMSH-VERSION: 21.1.0.1\n\
                ltm rule /Common/retry {\n\
                  when CLIENT_ACCEPTED { set retries 0 }\n\
                  when HTTP_REQUEST { set saved [HTTP::request] }\n\
                  when HTTP_RESPONSE { if {$retries == 0} { incr retries; HTTP::retry $saved } }\n\
                }\n\
                ltm virtual /Common/v { ip-protocol tcp profiles { /Common/http { } /Common/tcp { } } rules { /Common/retry } }\n";
    assert!(
        validate_bigip_source(text, "Common")
            .iter()
            .all(|diagnostic| diagnostic.code != "BIGIP6044")
    );
}

#[test]
fn retry_counter_reset_is_not_projected_to_an_older_target() {
    let text = config(
        "20.1.0.1",
        "set retries 0; set saved [HTTP::request]",
        "if {$retries == 0} { incr retries; HTTP::retry $saved }",
        HTTP_TCP,
        "/Common/retry",
    );
    assert!(
        validate_bigip_source(&text, "Common")
            .iter()
            .all(|diagnostic| diagnostic.code != "BIGIP6044")
    );
}
