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

use std::process::Command;

#[test]
fn hostname_regex_uses_proven_host_getters_and_transforms() {
    // BIG-IP rejects `regexp -about` without a subject, so what follows it on
    // the same path never runs.
    let source = r#"when HTTP_REQUEST {
    if {[ HTTP::host ] matches_regex {^api.example.com$}} { return }
    if {[URI::host $uri] matches_regex {^api.example.com$}} { return }
    if {[URI::path $uri] matches_regex {^api.example.com$}} { return }
    if {[HTTP::host example.com] matches_regex {^api.example.com$}} { return }
    if {[string reverse [HTTP::host]] matches_regex {^api.example.com$}} { return }
    if {[URI::host $uri] matches_regex {^api\.example\.com$}} { return }
    regexp {^api.example.com$} [HTTP::host]
    regexp {^api.example.com$} {[HTTP::host]}
    regexp {^api.example.com$} [string trim [HTTP::host]]
    regexp -nocase {^api.example.com$} [HTTP::host]
    if {$flag} { regexp -about {^api.example.com$} }
    if {[string tolower [HTTP::host]] matches_regex {^api.example.com$}} { return }
    regexp {^API.EXAMPLE.COM$} [string toupper [HTTP::host]]
    set host [HTTP::host]
    set folded [string tolower $host]
    if {$folded matches_regex {^api.example.com$}} { return }
    if {[string tolower {[HTTP::host]}] matches_regex {^api.example.com$}} { return }
    if {[string tolower [HTTP::host] 0 2] matches_regex {^api.example.com$}} { return }
    if {[HTTP::header value Host] matches_regex {^api.example.com$}} { return }
    regexp {^api.example.com$} [HTTP::header value {hOsT}]
    if {[HTTP::header values Host] matches_regex {^api.example.com$}} { return }
    if {[HTTP::header value X-Host] matches_regex {^api.example.com$}} { return }
    if {[HTTP::header value $field] matches_regex {^api.example.com$}} { return }
    set from_header [HTTP::header value "Host"]
    set trimmed [string trimleft $from_header]
    set folded_header [string trimright [string tolower $trimmed]]
    if {$folded_header matches_regex {^api.example.com$}} { return }
    regexp {^api.example.com$} [string trimright [HTTP::header value "Host"]]
    regexp {^api.example.com$} [string trimright [HTTP::host] {moc.}]
    regexp -nocase -- {^api.example.com$} $folded_header capture
    regexp {^api.example.com$} {$folded_header}
    regexp {^api\.example\.com$} $folded_header
    if {$flag} { set candidate [HTTP::host] } else { set candidate $request_path }
    regexp {^api.example.com$} $candidate
    set folded_header $request_path
    regexp {^api.example.com$} $folded_header
}"#;
    let locations = hostname_diagnostics(source);
    assert_eq!(locations.len(), 26, "{locations:?}");
    assert_eq!(
        locations
            .iter()
            .map(|region| region["startLine"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [
            2, 2, 3, 3, 8, 8, 10, 10, 11, 11, 13, 13, 14, 14, 17, 17, 20, 20, 21, 21, 28, 28, 29,
            29, 31, 31
        ]
    );
    assert_eq!(
        locations
            .iter()
            .filter(|region| region["startLine"] == 31)
            .map(|region| region["startColumn"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [28, 36]
    );
    for region in locations {
        assert_eq!(
            region["endColumn"].as_u64().unwrap(),
            region["startColumn"].as_u64().unwrap() + 1
        );
    }
}

#[test]
fn hostname_regexp_conditions_prove_read_only_subjects_and_exact_ranges() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    set note {😀}; if {[regexp {^api.example.com$} $host]} { return }
    if {![regexp -nocase -- {^API.EXAMPLE\.COM$} [string tolower [string trim $host]]]} { return }
    regexp {^api.example.com$} [string trim $host]
    if {$flag} { set joined [URI::host $uri] } else { set joined $host }
    if {[regexp {^api.example.com$} $joined]} { return }
    if {[regexp {^api.example.com$} $host capture]} { return }
    if {[regexp -inline {^api.example.com$} $host]} { return }
    if {[regexp -about {^api.example.com$} $host]} { return }
    if {[regexp -start $index {^api.example.com$} $host]} { return }
    if {[regexp {^api.example.com$} [string reverse $host]]} { return }
    if {[regexp {^api.example.com$} [string trim $host {.}]]} { return }
    if {[regexp {^api.example.com$} {$host}]} { return }
    if {[regexp {^api.example.com$} $hosts(known)]} { return }
    if {[regexp {^api.example.com$} $host; set x 1]} { return }
    if {$flag} { set mixed [HTTP::host] } else { set mixed $route }
    if {[regexp {^api.example.com$} $mixed]} { return }
    if {[set host $route] eq {} || [regexp {^api.example.com$} $host]} { return }
    if {[regexp {^api.example.com$} $host]} { return }
}";
    let locations = hostname_diagnostics(source);
    let actual: Vec<_> = locations
        .iter()
        .map(|region| {
            let start = region["startColumn"].as_u64().unwrap();
            assert_eq!(region["endColumn"], start + 1);
            (region["startLine"].as_u64().unwrap(), start)
        })
        .collect();
    let mut expected = Vec::new();
    for (line, fragments) in [
        (3, &["api.", "example."][..]),
        (4, &["API."][..]),
        (5, &["api.", "example."][..]),
        (7, &["api.", "example."][..]),
        (8, &["api.", "example."][..]),
    ] {
        let text = source.lines().nth(line - 1).unwrap();
        for fragment in fragments {
            let offset = text.find(fragment).unwrap() + fragment.len() - 1;
            let column = text[..offset].encode_utf16().count() + 1;
            expected.push((u64::try_from(line).unwrap(), u64::try_from(column).unwrap()));
        }
    }
    assert_eq!(actual, expected, "{locations:?}");
}

#[test]
fn hostname_regexp_compound_conditions_require_stable_operands() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    set note {😀}; if {$flag && [regexp {^api.example.com$} $host]} { return }
    if {[regexp {^api.example.com$} $host] || $flag} { return }
    if {$flag ? [regexp {^api.example.com$} $host] : 0} { return }
    if {0 && [regexp {^api.example.com$} $host]} { return }
    if {[regexp {^api.example.com$} $host] && [regexp {^api.example\.com$} $host]} { return }
}";
    let locations = hostname_diagnostics(source);
    let lines: Vec<_> = locations
        .iter()
        .map(|region| region["startLine"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [3, 3, 4, 4, 5, 5, 7, 7, 7], "{locations:?}");
    let text = source.lines().nth(2).unwrap();
    for (region, fragment) in locations.iter().zip(["api.", "example."]) {
        let dot = text.find(fragment).unwrap() + fragment.len() - 1;
        let column = u64::try_from(text[..dot].encode_utf16().count() + 1).unwrap();
        assert_eq!(region["startColumn"], column);
        assert_eq!(region["endColumn"], column + 1);
    }
}

#[test]
fn hostname_regexp_compound_conditions_abstain_for_observable_operands() {
    for (setting, condition) in [
        (
            "",
            "{[set host $route] eq {} || [regexp {^api.example.com$} $host]}",
        ),
        (
            "",
            "{$arr([set host $route]) && [regexp {^api.example.com$} $host]}",
        ),
        (
            "",
            r#"{"[set host $route]" eq {} && [regexp {^api.example.com$} $host]}"#,
        ),
        ("", "{abs($flag) && [regexp {^api.example.com$} $host]}"),
        ("", "{$flag && [regexp {^api.example.com$} $host $capture]}"),
        ("", r#""$flag && [regexp {^api.example.com$} $host]""#),
        (
            "trace variable flag r mutate_host",
            "{$flag && [regexp {^api.example.com$} $host]}",
        ),
    ] {
        let source = format!(
            "when HTTP_REQUEST {{\n    set host [HTTP::host]\n    {setting}\n    if {condition} {{ return }}\n}}"
        );
        let locations = hostname_diagnostics(&source);
        assert!(locations.is_empty(), "{source}\n{locations:?}");
    }
}

#[test]
fn hostname_regexp_conditions_abstain_when_commands_or_scalars_are_observable() {
    for (setup, frame, subject) in [
        ("proc regexp {args} { return 0 }", "", "$host"),
        ("proc string {args} { return 0 }", "", "[string trim $host]"),
        ("", "global host", "$host"),
        ("", "", "[string tolower [set host $route]]"),
    ] {
        let source = format!(
            "{setup}\nwhen HTTP_REQUEST {{\n {frame}\n set host [HTTP::host]\n if {{[regexp {{^api.example.com$}} {subject}]}} {{ return }}\n}}"
        );
        let findings = hostname_diagnostics(&source);
        assert!(findings.is_empty(), "{source}\n{findings:?}");
    }
}

#[test]
fn hostname_regexp_captures_preserve_untouched_subjects() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    set other $host
    set note {😀}; if {[regexp -nocase -- {^api.example.com$} $host whole sub]} { return }
    if {[regexp {^api.example.com$} $host matched other] && [regexp {^cdn.example.com$} $other]} { return }
}";
    let findings = hostname_diagnostics(source);
    let mut ranges = Vec::new();
    for line in [4, 5] {
        let text = source.lines().nth(line - 1).unwrap();
        let start = text.find("api.example.com").unwrap();
        ranges.extend([3, 11].map(|dot| {
            let column = text[..start + dot].encode_utf16().count() + 1;
            (u64::try_from(line).unwrap(), u64::try_from(column).unwrap())
        }));
    }
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            let start = region["startColumn"].as_u64().unwrap();
            assert_eq!(region["endColumn"], start + 1);
            (region["startLine"].as_u64().unwrap(), start)
        })
        .collect();
    assert_eq!(actual, ranges, "{findings:?}");
}

#[test]
fn hostname_regexp_capture_effect_requires_plain_local_unobserved_names() {
    for (setup, capture) in [
        ("", "pieces(0)"),
        ("", "::captured"),
        ("global captured", "captured"),
        ("trace variable captured w observer", "captured"),
    ] {
        let source = format!(
            "when HTTP_REQUEST {{ set host [HTTP::host]; {setup}; if {{[regexp {{^api.example.com$}} $host {capture}]}} {{return}} }}"
        );
        let findings = hostname_diagnostics(&source);
        assert!(findings.is_empty(), "{source} {findings:?}");
    }
}

#[test]
fn hostname_regexp_reads_the_subject_before_overwriting_it() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    set note {😀}; if {[regexp {^api.example.com$} $host host] && [regexp {^cdn.example.com$} $host]} { return }
    set host [HTTP::host]
    if {[set host 1] && [regexp {^api.example.com$} $host host]} { return }
    set host [HTTP::host]
    set note {😀}; if {[regexp {^api.example.com$} $host matched host] && [regexp {^cdn.example.com$} $host]} { return }
    set host [HTTP::host]
    if {[regexp {^api.example.com$} $host matched host] && [set matched 1]} { return }
}";
    let findings = hostname_diagnostics(source);
    let expected: Vec<_> = [3u64, 7, 9]
        .into_iter()
        .flat_map(|line_number| {
            let line = source
                .lines()
                .nth(usize::try_from(line_number - 1).unwrap())
                .unwrap();
            let start = line.find("api.example.com").unwrap();
            [3, 11].map(|dot| {
                (
                    line_number,
                    u64::try_from(line[..start + dot].encode_utf16().count() + 1).unwrap(),
                )
            })
        })
        .collect();
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            let start = region["startColumn"].as_u64().unwrap();
            assert_eq!(region["endColumn"], start + 1);
            (region["startLine"].as_u64().unwrap(), start)
        })
        .collect();
    assert_eq!(actual, expected, "{findings:?}");
}

#[test]
fn raw_http_authority_regex_marks_only_host_punctuation_before_an_anchored_port() {
    let source = r"when HTTP_REQUEST {
    set note {😀}; if {[HTTP::host] matches_regex {^[2001:db8::1]:8080$}} { return }
    regexp -nocase -- {^API.example\.test:443$} [HTTP::header value Host]
    regexp {^192.0\.2\.42:[0-9]{1,5}$} [HTTP::host]
    regexp {^api.example\.test\.:443$} [HTTP::host]
    regexp -lineanchor {\A[2001:db8::1]:20443\Z} [HTTP::host]
    set host [string tolower [HTTP::host]]
    if {$host matches_regex {^api.example\.test:8443$}} { return }
    if {$flag} { set joined [HTTP::host] } else { set joined [HTTP::header {hOsT}] }
    if {[regexp {^[2001:db8::1]:8080$} [string trim $joined]]} { return }
    if {$flag} { set mixed $host } else { set mixed [URI::host $uri] }
    if {[regexp {^api.example.test:8443$} $mixed]} { return }
    regexp {^[2001:db8::1]:8080$} [HTTP::header Host]
    regexp {^api.example.test:[[:alnum:]]+$} [HTTP::host]
    set note {😀}; if {[HTTP::host] matches_regex {^[2001:db8::1](?::[0-9]{1,5})?$}} { return }
    regexp {^api.example\.test(:443)?$} [HTTP::header Host]
    regexp {^192.0\.2\.42(?::[0-9]{1,5})?$} [HTTP::host]
    regexp -lineanchor {\A[2001:db8::1](?::443)?\Z} [HTTP::host]
    set authority [HTTP::header {Host}]
    if {[regexp {^api.example\.test(?::443)?$} $authority]} { return }
}";
    let locations = hostname_diagnostics(source);
    let actual: Vec<_> = locations
        .iter()
        .map(|region| {
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    let expected: Vec<_> = [
        (2, "[2001:db8::1]", 0, 13),
        (3, "API.", 3, 1),
        (4, "192.", 3, 1),
        (5, "api.", 3, 1),
        (6, "[2001:db8::1]", 0, 13),
        (8, "api.", 3, 1),
        (10, "[2001:db8::1]", 0, 13),
        (13, "[2001:db8::1]", 0, 13),
        (15, "[2001:db8::1]", 0, 13),
        (16, "api.", 3, 1),
        (17, "192.", 3, 1),
        (18, "[2001:db8::1]", 0, 13),
        (20, "api.", 3, 1),
    ]
    .into_iter()
    .map(|(line, fragment, offset, width)| {
        let text = source.lines().nth(line - 1).unwrap();
        let start = text.find(fragment).unwrap() + offset;
        let column = u64::try_from(text[..start].encode_utf16().count() + 1).unwrap();
        (u64::try_from(line).unwrap(), column, column + width)
    })
    .collect();
    assert_eq!(actual, expected, "{locations:?}");
}

#[test]
fn authority_regex_requires_an_http_request_authority_and_a_bounded_port() {
    let source = r"when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {^\[2001:db8::1\]:8080$}} { return }
    if {[URI::host $uri] matches_regex {^[2001:db8::1]:8080$}} { return }
    regexp {^api.example.test:443$} [HTTP::header values Host]
    regexp {^api.example.test:443$} [HTTP::header X-Host]
    regexp {^api.example.test:443$} [HTTP::header $field]
    regexp {^api.example.test:443$} [HTTP::header nam Host]
    regexp -lineanchor {^[2001:db8::1]:8080$} [HTTP::host]
    regexp {(?n)^api.example.test:443$} [HTTP::host]
    regexp {^api.example.test:[[:alnum:]]+$} [HTTP::host]
    regexp {^api.example.test:123456$} [HTTP::host]
    regexp {^api.example.test(?::443)?$} [URI::host $uri]
    regexp {^api.example.test(?:[:][0-9]{1,5})?$} [HTTP::host]
    regexp {^api.example.test(?::[0-9]{0,5})?$} [HTTP::host]
    regexp {^api.example.test(?::[[:alnum:]]{1,5})?$} [HTTP::host]
    regexp {^api.example.test(?::[0-9]+)?$} [HTTP::host]
    regexp {^api.example.test(?::[0-9]{1,6})?$} [HTTP::host]
    regexp {^api.example.test(?::443)?} [HTTP::host]
    regexp {^api.example.test(?::443)?suffix$} [HTTP::host]
    regexp {(?n)^api.example.test(?::443)?$} [HTTP::host]
    regexp {^api\.example\.test(?::443)?$} [HTTP::host]
    regexp {^\[2001:db8::1\](?::443)?$} [HTTP::host]
    regexp {^api\.example\.test$} [HTTP::host]
    regexp {^api\.example\.test:443$} [HTTP::host]
}
when HTTP_RESPONSE {
    regexp {^api.example.test:443$} [HTTP::host]
}";
    let findings = hostname_diagnostics(source);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn genuine_substitutions_and_dynamic_writes_still_limit_authority_alias_proof() {
    for effect in [
        "regexp {^[[:alnum:]]+$} input $capture",
        r#"regexp "[set $capture 1]" input"#,
        "catch {set $capture 1} ignored",
    ] {
        let source = format!(
            r"when HTTP_REQUEST {{
    set host [HTTP::host]
    if {{$host matches_regex {{^api.example\.test:8443$}}}} {{ return }}
    {effect}
}}"
        );
        let findings = hostname_diagnostics(&source);
        assert!(findings.is_empty(), "{effect}\n{findings:?}");
    }
}

#[test]
fn compound_hostname_regexp_reads_before_a_known_later_assignment() {
    let cases = [
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; set note {😀}; if {[regexp {^api.example.test$} $h] && [set h 1]} {return} }",
            true,
        ),
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; set note {😀}; if {[set h 1] && [regexp {^api.example.test$} $h]} {return} }",
            false,
        ),
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; set note {😀}; if {[regexp {^api.example.test$} $h] && [unknown]} {return} }",
            false,
        ),
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; set note {😀}; if {[regexp {^api.example.test$} $h] && [set h $other]} {return} }",
            false,
        ),
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; set note {😀}; if {$flag && [regexp {^api.example.test$} $h]} {return} }",
            true,
        ),
        (
            r"when HTTP_REQUEST { set h [HTTP::host]; trace variable h r callback; if {[regexp {^api.example.test$} $h] && [set h 1]} {return} }",
            false,
        ),
        (
            r#"when HTTP_REQUEST { set h [HTTP::host]; if "[regexp {^api.example.test$} $h] && [set h 1]" {return} }"#,
            false,
        ),
    ];
    for (source, expected) in cases {
        let findings = hostname_diagnostics(source);
        if !expected {
            assert!(findings.is_empty(), "{source} {findings:?}");
            continue;
        }
        let offset = source.find("api.example.test").unwrap();
        let expected_columns: Vec<_> = [3, 11]
            .into_iter()
            .map(|delta| {
                u64::try_from(source[..offset + delta].encode_utf16().count() + 1).unwrap()
            })
            .collect();
        let columns: Vec<_> = findings
            .iter()
            .map(|region| {
                assert_eq!(region["startLine"], 1);
                let start = region["startColumn"].as_u64().unwrap();
                assert_eq!(region["endColumn"], start + 1);
                start
            })
            .collect();
        assert_eq!(columns, expected_columns, "{source} {findings:?}");
    }
}

#[test]
fn compound_hostname_regexps_use_the_subject_at_each_read() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    set note {😀}; if {[set ready 1] && [regexp {^api.example.com$} $host]} { return }
    if {([regexp {^api.example.com$} $host] || [regexp {^cdn.example.com$} $host]) && [set host 1]} { return }
    set host [HTTP::host]
    if {[set host 1] && [regexp {^api.example.com$} $host]} { return }
    set host [HTTP::host]
    if {0 && [set host 1] || [regexp {^api.example.com$} $host]} { return }
}";
    let findings = hostname_diagnostics(source);
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            let start = region["startColumn"].as_u64().unwrap();
            assert_eq!(region["endColumn"], start + 1);
            (region["startLine"].as_u64().unwrap(), start)
        })
        .collect();
    let expected: Vec<_> = [
        (3, "api.example.com"),
        (4, "api.example.com"),
        (4, "cdn.example.com"),
        (8, "api.example.com"),
    ]
    .into_iter()
    .flat_map(|(line, pattern)| {
        let text = source.lines().nth(line - 1).unwrap();
        let start = text.find(pattern).unwrap();
        [3, 11].map(|dot| {
            let column = text[..start + dot].encode_utf16().count() + 1;
            (u64::try_from(line).unwrap(), u64::try_from(column).unwrap())
        })
    })
    .collect();
    assert_eq!(actual, expected, "{findings:?}");
}

#[test]
fn compound_hostname_regexps_abstain_on_observable_writes_and_unreachable_reads() {
    for (setup, condition) in [
        ("", "1 / 0 && [regexp {^api.example.com$} $host]"),
        ("", "($flag && 1 / 0) && [regexp {^api.example.com$} $host]"),
        (
            "global ready",
            "[set ready 1] && [regexp {^api.example.com$} $host]",
        ),
        (
            "trace variable ready w callback",
            "[set ready 1] && [regexp {^api.example.com$} $host]",
        ),
    ] {
        let source = format!(
            "when HTTP_REQUEST {{ set host [HTTP::host]; {setup}; if {{{condition}}} {{return}} }}"
        );
        let findings = hostname_diagnostics(&source);
        assert!(findings.is_empty(), "{source} {findings:?}");
    }
}

#[test]
fn authority_bracket_diagnostic_uses_decoded_literal_members() {
    let source = r"when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {^[2001\u003adb8::1]:8080$}} { return }
    regexp {^\[2001\u003adb8::1\]:8080$} [HTTP::host]
    regexp {^[2001[.:.]db8::1]:8080$} [HTTP::host]
}";
    let findings = hostname_diagnostics(source);
    let [region] = findings.as_slice() else {
        panic!("expected one W316 finding, got {findings:?}");
    };
    let bracket = r"[2001\u003adb8::1]";
    let line = source.lines().nth(1).unwrap();
    let column = u64::try_from(line.find(bracket).unwrap() + 1).unwrap();
    assert_eq!(region["startLine"], 2);
    assert_eq!(region["startColumn"], column);
    assert_eq!(
        region["endColumn"],
        column + u64::try_from(bracket.len()).unwrap()
    );
}

#[test]
fn authority_regex_highlights_only_the_trailing_hostname_wildcard() {
    let source = r"when HTTP_REQUEST {
    regexp {^api\.example\.test.:8080$} [HTTP::header Host]
    set authority [HTTP::host]
    if {$authority matches_regex {^api\.example\.test.(?::[0-9]{1,5})?$}} { return }
    regexp -lineanchor {\Aapi\.example\.test.:8080\Z} [HTTP::host]
}";
    let findings = hostname_diagnostics(source);
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    let expected: Vec<_> = [2, 4, 5]
        .into_iter()
        .map(|line| {
            let text = source.lines().nth(line - 1).unwrap();
            let column = u64::try_from(text.find("test.").unwrap() + "test".len() + 1).unwrap();
            (u64::try_from(line).unwrap(), column, column + 1)
        })
        .collect();
    assert_eq!(actual, expected, "{findings:?}");
}

#[test]
fn authority_trailing_hostname_wildcard_requires_a_whole_request_authority() {
    let source = r"when HTTP_REQUEST {
    regexp {^api\.example\.test\.:8080$} [HTTP::host]
    regexp {^api\.example\.test[.]:8080$} [HTTP::host]
    regexp {^api\.example\.test.?:8080$} [HTTP::host]
    regexp {^api\.example\.test.{2}:8080$} [HTTP::host]
    regexp {^api\.example\.test.$} [HTTP::host]
    regexp {^api\.example\.test.:8080} [HTTP::host]
    regexp -lineanchor {^api\.example\.test.:8080$} [HTTP::host]
    regexp {^api\.example\.test.:123456$} [HTTP::host]
    regexp {^api\.example\.test.:(?:[0-9]+)$} [HTTP::host]
    regexp {^api.example\.test.:8080$} [HTTP::host]
    regexp {^api\.example\.test.:8080$} [URI::host $uri]
    regexp {^api\.example\.test.(?::8080)?$} [HTTP::header X-Host]
}
when HTTP_RESPONSE {
    regexp {^api\.example\.test.:8080$} [HTTP::host]
}";
    let findings = hostname_diagnostics(source);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn authority_optional_trailing_wildcard_marks_only_the_written_dot() {
    let source = r"when HTTP_REQUEST {
    set note {😀}; if {[HTTP::host] matches_regex {^api\.example\.test.?$}} { return }
    set authority [HTTP::header Host]
    set note {😀}; if {[regexp {^api\.example\.test(?:.)?$} $authority]} { return }
    regexp {^api\.example\.test.$} [HTTP::host]
    regexp {^api\.example\.test.?:8080$} [HTTP::host]
    regexp {^api\.example\.test\.?$} [HTTP::host]
    regexp {^api\.example\.test[.]?$} [HTTP::host]
    regexp {^api\.example\.test.?$} [URI::host $uri]
    regexp -lineanchor {^api\.example\.test.?$} [HTTP::host]
}
when HTTP_RESPONSE {
    regexp {^api\.example\.test.?$} [HTTP::host]
}";
    let findings = hostname_diagnostics(source);
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    let expected: Vec<_> = [(2, ".?$"), (4, ".)?$")]
        .into_iter()
        .map(|(line, fragment)| {
            let text = source.lines().nth(line - 1).unwrap();
            let byte = text.find(fragment).unwrap();
            let column = u64::try_from(text[..byte].encode_utf16().count() + 1).unwrap();
            (u64::try_from(line).unwrap(), column, column + 1)
        })
        .collect();
    assert_eq!(actual, expected, "{findings:?}");
}

fn hostname_diagnostics(source: &str) -> Vec<serde_json::Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .env(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("tcl-host-regex-no-config"),
        )
        .args([
            "diag",
            "--format",
            "sarif",
            "--dialect",
            "f5-irules",
            "--source",
            source,
        ])
        .output()
        .unwrap();
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["ruleId"] == "W316")
        .flat_map(|row| row["locations"].as_array().unwrap().iter())
        .map(|loc| loc["physicalLocation"]["region"].clone())
        .collect()
}

#[test]
fn compound_hostname_ternary_reads_use_each_reaching_path() {
    let source = r"when HTTP_REQUEST {
    set host [HTTP::host]
    switch -- [HTTP::method] {
        FALSE { set note {😀}; if {$flag ? [set host 1] : [regexp {^api.example.com$} $host]} {return} }
        TRUE { if {$flag ? [regexp {^api.example.com$} $host] : [set host 1]} {return} }
        NESTED { if {$other && ($flag ? [set host 1] : [regexp {^api.example.com$} $host])} {return} }
        BEFORE { if {[set host 1] && ($flag ? 1 : [regexp {^api.example.com$} $host])} {return} }
        MERGE { if {($flag ? [set host 1] : 1) && [regexp {^api.example.com$} $host]} {return} }
        FAILED { if {($flag ? [set host 1] + (1 % 1.5) : 1) && [regexp {^api.example.com$} $host]} {return} }
        CAPTURE { if {$flag ? [regexp {^(api)[.]example[.]com$} $other host] : [regexp {^api.example.com$} $host]} {return} }
        BOTH { if {$flag ? [regexp {^api.example.com$} $host] : [regexp {^cdn.example.net$} $host]} {return} }
    }
}";
    let findings = hostname_diagnostics(source);
    let expected: Vec<_> = [
        (4, "api.example.com"),
        (5, "api.example.com"),
        (6, "api.example.com"),
        (9, "api.example.com"),
        (10, "api.example.com"),
        (11, "api.example.com"),
        (11, "cdn.example.net"),
    ]
    .into_iter()
    .flat_map(|(line, hostname)| {
        let text = source.lines().nth(line - 1).unwrap();
        let start = text.find(hostname).unwrap();
        hostname.match_indices('.').map(move |(index, _)| {
            let column = u64::try_from(text[..start + index].encode_utf16().count() + 1).unwrap();
            (u64::try_from(line).unwrap(), column, column + 1)
        })
    })
    .collect();
    let actual: Vec<_> = findings
        .iter()
        .map(|region| {
            (
                region["startLine"].as_u64().unwrap(),
                region["startColumn"].as_u64().unwrap(),
                region["endColumn"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(actual, expected, "{findings:?}");
}
