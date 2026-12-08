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

use tcl_bigip::validator::{ConfigDiagnostic, DiagSeverity, validate_bigip_source};
use tcl_lexer::LineIndex;

const HTTP_TCP: &str = "/Common/tcp { } /Common/http { }";
const ATTACHMENTS: &str = "/Common/a /Common/b";
const EARLY: &str = "when HTTP_REQUEST priority 100 { HTTP::collect 4 }";
const LATE: &str = "when HTTP_REQUEST priority 900 { HTTP::collect 2 }";

fn config(version: &str, a: &str, b: &str, c: &str, profiles: &str, rules: &str) -> String {
    format!(
        "#TMSH-VERSION: {version}\n\
         ltm rule /Common/a {{ {a} }}\n\
         ltm rule /Common/b {{ {b} }}\n\
         ltm rule /Common/c {{ {c} }}\n\
         ltm virtual /Common/v {{\n\
             ip-protocol tcp\n\
             profiles {{ {profiles} }}\n\
             rules {{ {rules} }}\n\
         }}\n"
    )
}

fn findings(source: &str) -> Vec<ConfigDiagnostic> {
    validate_bigip_source(source, "Common")
        .into_iter()
        .filter(|item| item.code == "BIGIP6042")
        .collect()
}

fn measured(a: &str, b: &str) -> Vec<ConfigDiagnostic> {
    findings(&config("21.1.0.1", a, b, "", HTTP_TCP, ATTACHMENTS))
}

#[test]
fn proves_the_exact_priority_order_and_source_spans() {
    let source = config("21.1.0.1", EARLY, LATE, "", HTTP_TCP, "/Common/b /Common/a");
    let [item] = findings(&source)
        .try_into()
        .expect("one shrinking collector");
    assert_eq!(item.severity, DiagSeverity::Warning);
    assert!(item.message.contains("'/Common/a' (line 2)"));
    assert!(item.message.contains("uncaught error resets the request"));
    let span = item.range.to_span(&source, &LineIndex::new(&source));
    assert_eq!(&source[span.as_range()], "HTTP::collect");
    assert_eq!(
        span.start() as usize,
        source.rfind("HTTP::collect").unwrap()
    );

    let first = EARLY.replace("priority 100", "priority 500");
    let later = LATE.replace("priority 900", "priority 500");
    assert_eq!(measured(&first, &later).len(), 1);
    assert!(measured(&later, &first).is_empty());
    assert!(measured(&EARLY.replace('4', "2"), &LATE.replace('2', "4")).is_empty());

    let equal = "when HTTP_REQUEST priority 900 { catch {HTTP::collect 4} result }";
    let [same] = measured(EARLY, equal)
        .try_into()
        .expect("caught equal pending threshold");
    assert_eq!(same.severity, DiagSeverity::Hint);
    assert!(same.message.contains("HTTP::collect 4 raises ERR_ARG"));
    assert!(same.message.contains("four-byte collection stays pending"));

    let decrease = "when HTTP_REQUEST priority 900 { catch {HTTP::collect 3} result }";
    let [nearby] = measured(EARLY, decrease)
        .try_into()
        .expect("caught measured 4-to-3 decrease");
    assert_eq!(nearby.severity, DiagSeverity::Hint);
    assert!(nearby.message.contains("HTTP::collect 3 raises ERR_ARG"));
    let uncaught_decrease = decrease.replace("catch {", "").replace("} result", "");
    assert!(measured(EARLY, &uncaught_decrease).is_empty());
}

#[test]
fn catch_keeps_the_first_threshold_and_an_uncaught_error_stops_later_handlers() {
    let third = "when HTTP_REQUEST priority 950 { HTTP::collect 2 }";
    let attached = "/Common/a /Common/b /Common/c";
    let observe = |b| findings(&config("21.1.0.1", EARLY, b, third, HTTP_TCP, attached));
    let [uncaught] = observe(LATE)
        .try_into()
        .expect("request stops at the first rejection");
    assert_eq!(uncaught.severity, DiagSeverity::Warning);

    for caught in [
        "when HTTP_REQUEST priority 900 { catch {HTTP::collect 2} result }",
        "when HTTP_REQUEST priority 900 { set code [catch {HTTP::collect 2} result] }",
    ] {
        let [caught, later] = observe(caught)
            .try_into()
            .expect("collection survives catch");
        assert_eq!(caught.severity, DiagSeverity::Hint);
        assert!(
            caught
                .message
                .contains("four-byte collection stays pending")
        );
        assert_eq!(later.severity, DiagSeverity::Warning);
        assert!(later.message.contains("'/Common/a' (line 2)"));
    }
}

#[test]
fn correlates_request_paths_and_abstains_after_unproved_changes() {
    let guarded = r#"when HTTP_REQUEST priority 100 {
        if {[HTTP::path] ne "/marked"} { return }
        HTTP::collect 4
    }"#;
    let [maybe] = measured(guarded, LATE)
        .try_into()
        .expect("conditionally pending");
    assert_eq!(maybe.severity, DiagSeverity::Hint);
    assert!(maybe.message.contains("can raise"));
    let same = r#"when HTTP_REQUEST priority 900 {
        if {[HTTP::path] eq "/marked"} { HTTP::collect 2 }
    }"#;
    let [certain] = measured(guarded, same)
        .try_into()
        .expect("same request path");
    assert_eq!(certain.severity, DiagSeverity::Warning);
    let other = same.replace("/marked", "/ordinary");
    assert!(measured(guarded, &other).is_empty());

    for body in [
        "HTTP::collect $length; HTTP::collect 2",
        "HTTP::collect 4; HTTP::collect 2",
        "HTTP::release; HTTP::collect 2",
        "unknown_helper; HTTP::collect 2",
        "if {$unknown} { HTTP::collect 2 }",
        r#"catch "HTTP::collect 2""#,
        "HTTP::collect 3",
    ] {
        let rule = format!("when HTTP_REQUEST priority 900 {{ {body} }}");
        assert!(measured(EARLY, &rule).is_empty(), "{body}");
    }
    let other_side = LATE.replace("HTTP_REQUEST", "HTTP_RESPONSE");
    assert!(measured(EARLY, &other_side).is_empty());
}

#[test]
fn requires_the_measured_release_profiles_and_complete_attachments() {
    for (version, profiles, rules) in [
        ("21.1.0.0", HTTP_TCP, ATTACHMENTS),
        ("21.1", HTTP_TCP, ATTACHMENTS),
        ("21.1.0.1", "/Common/tcp { }", ATTACHMENTS),
        (
            "21.1.0.1",
            "/Common/tcp { } /Common/custom_http { }",
            ATTACHMENTS,
        ),
        (
            "21.1.0.1",
            "/Common/tcp { } /Common/http { context serverside }",
            ATTACHMENTS,
        ),
        (
            "21.1.0.1",
            "/Common/tcp { } /Common/http { } /Common/http2 { }",
            ATTACHMENTS,
        ),
        ("21.1.0.1", HTTP_TCP, "/Common/b"),
        ("21.1.0.1", HTTP_TCP, "/Common/a /Common/missing /Common/b"),
    ] {
        assert!(
            findings(&config(version, EARLY, LATE, "", profiles, rules)).is_empty(),
            "{version} {profiles} {rules}",
        );
    }
}
