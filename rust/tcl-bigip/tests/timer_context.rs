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

use tcl_bigip::validator::{ConfigDiagnostic, validate_bigip_source};
use tcl_lexer::LineIndex;

const HTTP_TCP: &str = "/Common/http { } /Common/tcp { }";

fn config(version: &str, rule: &str, profiles: &str, attachments: &str) -> String {
    format!(
        "#TMSH-VERSION: {version}\n\
         ltm rule /Common/timer {{ {rule} }}\n\
         ltm virtual /Common/v {{\n\
             ip-protocol tcp\n\
             profiles {{ {profiles} }}\n\
             rules {{ {attachments} }}\n\
         }}\n"
    )
}

fn findings(source: &str) -> Vec<ConfigDiagnostic> {
    validate_bigip_source(source, "Common")
        .into_iter()
        .filter(|diagnostic| diagnostic.code == "BIGIP6041")
        .collect()
}

#[test]
fn reports_the_deferred_getter_only_on_the_measured_virtual() {
    let rule = "when HTTP_REQUEST {
        set request_path [HTTP::uri]
        set timer [after 50 {
            log local0. [list $request_path [HTTP::uri]]
        }]
    }";
    let text = config("21.1.0.1", rule, HTTP_TCP, "/Common/timer");
    let [finding] = findings(&text).try_into().expect("one deferred URI read");
    let line_index = LineIndex::new(&text);
    let span = finding.range.to_span(&text, &line_index);
    assert_eq!(&text[span.as_range()], "HTTP::uri");
    assert_eq!(span.start() as usize, text.rfind("HTTP::uri").unwrap());
    assert!(finding.message.contains("/Common/v"));
    assert!(finding.message.contains("if the timer fires"));
    for (version, profiles, attachments) in [
        ("21.1.0.0", HTTP_TCP, "/Common/timer"),
        ("21.1", HTTP_TCP, "/Common/timer"),
        ("21.1.0.1", "/Common/tcp { }", "/Common/timer"),
        ("21.1.0.1", HTTP_TCP, ""),
        (
            "21.1.0.1",
            "/Common/http { } /Common/tcp { } /Common/http2 { }",
            "/Common/timer",
        ),
    ] {
        assert!(
            findings(&config(version, rule, profiles, attachments)).is_empty(),
            "{version} {profiles} {attachments}"
        );
    }
    let custom_profile = config(
        "21.1.0.1",
        rule,
        "/Common/custom { } /Common/tcp { }",
        "/Common/timer",
    );
    let custom_profile = format!(
        "{custom_profile}ltm profile http /Common/custom {{ defaults-from /Common/http }}\n"
    );
    assert!(findings(&custom_profile).is_empty());
}

#[test]
fn reports_the_explicit_header_getter_range_in_a_request_timer() {
    let rule = r#"when HTTP_REQUEST {
        set original [HTTP::header value "X-Mark"]
        after 50 {
            log local0. [HTTP::header value "X-Mark"]
        }
    }"#;
    let text = config("21.1.0.1", rule, HTTP_TCP, "/Common/timer");
    let [finding] = findings(&text)
        .try_into()
        .expect("one deferred header read");
    let line_index = LineIndex::new(&text);
    let span = finding.range.to_span(&text, &line_index);
    let getter = r#"HTTP::header value "X-Mark""#;
    assert_eq!(&text[span.as_range()], getter);
    assert_eq!(span.start() as usize, text.rfind(getter).unwrap());
    assert!(finding.message.contains("deferred HTTP::header value read"));
    assert!(findings(&config("21.1.0.2", rule, HTTP_TCP, "/Common/timer")).is_empty());

    let dynamic = r"when HTTP_REQUEST {
        set name X-Mark
        after 50 {log local0. [HTTP::header value $name]}
    }";
    assert_eq!(
        findings(&config("21.1.0.1", dynamic, HTTP_TCP, "/Common/timer")).len(),
        1
    );

    for event in ["CLIENT_ACCEPTED", "HTTP_RESPONSE"] {
        let rule = rule.replace("HTTP_REQUEST", event);
        assert!(findings(&config("21.1.0.1", &rule, HTTP_TCP, "/Common/timer")).is_empty());
    }
}

#[test]
fn abstains_on_caught_cancelled_and_unproven_callback_reads() {
    for statements in [
        "after 50 { catch {HTTP::uri} value }",
        "set id [after 50 {HTTP::uri}]; after cancel $id",
        "after 50 [list log local0. [HTTP::uri]]",
        r#"after 50 "log local0. [HTTP::uri]""#,
        "after 50 { log local0. {literal [HTTP::uri]} }",
        "after 50 -periodic {HTTP::uri}",
        "after $delay {HTTP::uri}",
        "after 50 {HTTP::uri -normalized}",
        "after 50 {HTTP::header X-Test}",
        "after 50 {HTTP::header values X-Test}",
        "after 50 {HTTP::header exists X-Test}",
        "after 50 {HTTP::header value}",
        "after 50 {HTTP::header value X-Test X-Extra}",
        "after 50 {HTTP::header value {*}$names}",
        "after 50 {HTTP::header $subcommand X-Test}",
        "after 50 { catch {HTTP::header value X-Test} value }",
        "set id [after 50 {HTTP::header value X-Test}]; after cancel $id",
        "if {0} {after 50 {HTTP::uri}}",
        "return; after 50 {HTTP::uri}",
    ] {
        let rule = format!("when HTTP_REQUEST {{ {statements} }}");
        assert!(
            findings(&config("21.1.0.1", &rule, HTTP_TCP, "/Common/timer")).is_empty(),
            "{statements}"
        );
    }
    let other_event = "when HTTP_RESPONSE { after 50 {HTTP::uri} }";
    assert!(findings(&config("21.1.0.1", other_event, HTTP_TCP, "/Common/timer")).is_empty());

    let rule = "when HTTP_REQUEST { after 50 { catch [HTTP::uri] } }";
    assert_eq!(
        findings(&config("21.1.0.1", rule, HTTP_TCP, "/Common/timer")).len(),
        1
    );
}
