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

//! Push diagnostics, end-to-end against the packaged server. The server
//! advertises no pull provider, so these assert on the `publishDiagnostics` the
//! server pushes after analysis, keyed by version.

use crate::common::{Lsp, scaled_timeout, unique_uri};

use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;

/// The set of `code` strings carried by `diags`.
fn codes(diags: &[Value]) -> BTreeSet<String> {
    diags
        .iter()
        .map(|d| match d.get("code") {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "None".to_owned(),
        })
        .collect()
}

/// Whether any diagnostic carries `code`.
fn has_code(diags: &[Value], code: &str) -> bool {
    codes(diags).contains(code)
}

/// The set of start lines for diagnostics carrying `code`.
fn on_line(diags: &[Value], code: &str) -> BTreeSet<i64> {
    diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some(code) && d.get("range").is_some())
        .filter_map(|d| {
            d.get("range")
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(Value::as_i64)
        })
        .collect()
}

/// A diagnostic's `code`, normalised to a `String` (stringifying non-strings).
fn code_str(d: &Value) -> Option<String> {
    match d.get("code") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
        None => None,
    }
}

/// A diagnostic's `message` text (empty if absent).
fn message(d: &Value) -> &str {
    d.get("message").and_then(Value::as_str).unwrap_or("")
}

/// Diagnostics from `diags` carrying `code`.
fn with_code(diags: &[Value], code: &str) -> Vec<Value> {
    diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some(code))
        .cloned()
        .collect()
}

#[test]
fn unbraced_expr_is_w100() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(&lsp.open_ready(&uri, "if $a {puts x}\n"), "W100"));
}

/// A call to the procedure a `subst -nocommands` factory call materialises is
/// no unknown command once that call has run (#2143); tclsh 8.4 to 9.1 print
/// `8080`. A call before it, and a command nothing defines, keep W123.
#[test]
fn a_factory_materialised_proc_is_a_known_command_after_its_factory_call() {
    let factory = "proc Configure {name default d} {\n  proc $name {x} [subst -nocommands {return $default}]\n}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        &format!("{factory}Configure port 8080 {{the port}}\nputs [port ignored]\n"),
    );
    assert!(!has_code(&diags, "W123"), "{diags:?}");
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        &format!("{factory}puts [port 1]\nConfigure port 8080 {{the port}}\nputs [nosuch 1]\n"),
    );
    assert_eq!(on_line(&diags, "W123"), BTreeSet::from([3, 5]), "{diags:?}");
}

#[test]
fn tk_diagnostics_do_not_offer_tailcall() {
    // The memoised diagnostics path receives Tk as a set-only dialect. It must
    // retain the typed profile rather than use the unknown-dialect optimiser
    // default, which would incorrectly offer Tcl 8.6's O121 tailcall rewrite.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tk");
    let diagnostics = lsp.open_ready_lang(&uri, "proc recurse {} { recurse }\n", "tk");
    assert!(!has_code(&diagnostics, "O121"), "{diagnostics:?}");
}

#[test]
fn catch_without_result_is_w302() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(&lsp.open_ready(&uri, "catch {error e}\n"), "W302"));
}

#[test]
fn arity_error_is_e002_with_error_severity() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set\n");
    let e002: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E002"))
        .collect();
    assert!(!e002.is_empty());
    assert_eq!(e002[0].get("severity").and_then(Value::as_i64), Some(1)); // Error
}

#[test]
fn invalid_literal_formal_parameter_list_is_e006() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc invalid {{name default extra}} {}\n");
    let e006 = with_code(&diags, "E006");
    assert_eq!(e006.len(), 1, "got {diags:?}");
    assert_eq!(e006[0].get("severity").and_then(Value::as_i64), Some(1));
    assert!(message(&e006[0]).contains("too many fields"));
}

// -- E004 malformed `if` — end-to-end. Each message/range is
// cross-checked against tclsh 8.6 and Tcl 9.0.4's `Tcl_IfObjCmd` source
// in the unit-level truth table (`tcl-registry`'s
// `commands::tcl::if_::tests`, `tcl-compiler`'s `analyser::state::tests`
// `tp_*` / `fp_*` / `tn_*` cases); this layer only asserts the
// diagnostic survives the full LSP round trip (server → JSON-RPC →
// `publishDiagnostics`) with the right code, message, and — critically
// — a *tight* range, not the whole statement.

/// A diagnostic's `range` as `((start_line, start_char), (end_line, end_char))`.
fn diag_range(d: &Value) -> ((i64, i64), (i64, i64)) {
    let get = |path: &[&str]| -> i64 {
        let mut v = d.get("range").expect("diagnostic has a range");
        for p in path {
            v = v.get(p).unwrap_or(&Value::Null);
        }
        v.as_i64().unwrap_or(-1)
    };
    (
        (get(&["start", "line"]), get(&["start", "character"])),
        (get(&["end", "line"]), get(&["end", "character"])),
    )
}

#[test]
fn w140_marks_interpreter_paths_inside_command_substitutions_2911() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "interp eval missingA {set x 1}\n\
                  set v [interp eval missingB {set x 1}]\n\
                  puts [interp eval missingC {set x 1}]\n";
    let diagnostics = lsp.open_ready(&uri, source);
    let mut ranges: Vec<_> = with_code(&diagnostics, "W140")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    assert_eq!(
        ranges,
        [((0, 12), (0, 20)), ((1, 19), (1, 27)), ((2, 18), (2, 26))]
    );

    let uri = unique_uri("tcl");
    let valid = "puts [interp create child; interp eval child {set x 1}]\n";
    assert!(!has_code(&lsp.open_ready(&uri, valid), "W140"));
}

#[test]
fn w140_preserves_child_interpreters_after_protected_substitutions_2911() {
    let mut lsp = Lsp::tcl();
    for (source, expected) in [
        (
            "set arr(child) ok; puts [list $arr([interp create child])]; \
             puts [interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "interp create child; set code [catch {interp delete missing child}]; \
             puts [interp eval child {set x 1}]",
            &[],
        ),
        (
            "interp create child; set code [catch {interp delete child missing}]; \
             puts [interp eval child {set x 1}]",
            &[((0, 87), (0, 92))],
        ),
    ] {
        let diagnostics = lsp.open_ready(&unique_uri("tcl"), source);
        let ranges: Vec<_> = with_code(&diagnostics, "W140")
            .iter()
            .map(diag_range)
            .collect();
        assert_eq!(ranges, expected, "{source}");
    }
}

#[test]
fn w140_follows_called_deletions_and_scripts_in_variables_2911() {
    let mut lsp = Lsp::tcl();
    let removed = "interp create child\nproc Remove {} {interp delete child}\n";
    for (source, expected) in [
        (
            format!("{removed}Remove\ninterp eval child {{set x 1}}\n"),
            &[((3, 12), (3, 17))][..],
        ),
        (
            format!(
                "{removed}Remove\nif {{[interp exists child]}} {{interp eval child {{set x 1}}}}\n"
            ),
            &[],
        ),
        (
            "set arms [list a {interp create child}]\nswitch -- a $arms\n\
             interp eval child {set x 1}\n"
                .to_owned(),
            &[],
        ),
        (
            "set arms [list a {interp create child}]\nswitch -- b $arms\n\
             interp eval child {set x 1}\n"
                .to_owned(),
            &[((2, 12), (2, 17))],
        ),
    ] {
        let diagnostics = lsp.open_ready(&unique_uri("tcl"), &source);
        let ranges: Vec<_> = with_code(&diagnostics, "W140")
            .iter()
            .map(diag_range)
            .collect();
        assert_eq!(ranges, expected, "{source}");
    }
}

#[test]
fn e208_marks_the_invalid_regex_fragment_in_utf16() {
    let src = r#"regexp {é😀hello(abc} input
regexp "before\[after" input
regexp {prefix[[:bogus:]]} input
regexp {prefixa{256}} input
regexp {prefix[z-a]} input
switch -regexp -- input {
    "prefix\x5b" {puts found}
}
regexp {prefix\
    before(} input
"#;
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, src);
    let invalid = with_code(&diags, "E208");
    let mut actual: Vec<_> = invalid.iter().map(diag_range).collect();
    actual.sort_unstable();
    let expected: Vec<_> = ["(", r"\[", "bogus", "256", "z-a", r"\x5b", "("]
        .into_iter()
        .zip([0_i64, 1, 2, 3, 4, 6, 9])
        .map(|(fragment, line)| {
            let text = src.lines().nth(usize::try_from(line).unwrap()).unwrap();
            let at = text.find(fragment).unwrap();
            let start = i64::try_from(text[..at].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(fragment.encode_utf16().count()).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(actual, expected, "{diags:?}");
}

#[test]
fn w316_marks_only_wildcard_separators_and_the_ipv6_class() {
    let source = r"when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {^api.example\.com$}} { return }
    set v4 [regexp {^192.0\.2.1$} value]
    set v6 [regexp {^[2001:db8::1]$} value]
    set good4 [regexp {^192\.0\.2\.1$} value]
    set good6 [regexp {^\[2001:db8::1\]$} value]
    set plain [regexp {^api.example.com$} value]
}";
    let mut lsp = Lsp::irules();
    let uri = unique_uri("irule");
    let diagnostics = lsp.open_ready(&uri, source);
    let mut ranges: Vec<_> = with_code(&diagnostics, "W316")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [
        (1_i64, "api.", 3, 1),
        (2, "192.", 3, 1),
        (2, "2.1", 1, 1),
        (3, "[2001:db8::1]", 0, 13),
    ]
    .into_iter()
    .map(|(line, needle, offset, width)| {
        let text = source.lines().nth(usize::try_from(line).unwrap()).unwrap();
        let start = i64::try_from(text.find(needle).unwrap()).unwrap() + offset;
        ((line, start), (line, start + width))
    })
    .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");
}

#[test]
fn w316_grouped_ipv4_octets_keep_utf16_ranges_in_embedded_bigip_rules() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/route {
    when HTTP_REQUEST {
        set note {😀}; if {[IP::client_addr] matches_regex {^(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?).(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?).(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)$}} {}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "W316")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    assert_eq!(
        ranges,
        vec![((3, 99), (3, 100)), ((3, 178), (3, 179))],
        "{diagnostics:?}"
    );

    let fixed = source.replace(r"?).(", r"?)\.(");
    lsp.replace_document(&uri, 2, &fixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "W316"), "{revised:?}");
}

/// The model validators publish through their own path, so each revision needs
/// the settling marker the analyser path logs.
#[test]
fn f5_model_diagnostics_log_the_deep_marker_3006() {
    let timeout = std::time::Duration::from_secs(20);
    for (extension, language, source, code) in [
        (
            "conf",
            "tcl-bigip",
            "ltm rule /Common/r {\n  when HTTP_REQUEST {\n    pool /Common/no_such_pool\n  }\n}\n",
            "BIGIP6002",
        ),
        (
            "apl",
            "tcl-apl",
            "#include \"missing.apl\"\nsection basic {\n  string addr\n}\n",
            "IAPP7003",
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri(extension);
        lsp.open_document_lang(&uri, source, language, 1);
        let opened = lsp.await_deep_diagnostics(&uri, timeout, 0);
        assert!(has_code(&opened, code), "{language}: {opened:?}");

        let since = lsp.notification_cursor();
        lsp.replace_document(&uri, 2, "");
        let cleared = lsp.await_deep_diagnostics(&uri, timeout, since);
        assert!(!has_code(&cleared, code), "{language}: {cleared:?}");
    }
}

#[test]
fn w316_repeated_grouped_ipv4_octet_keeps_utf16_range_in_embedded_bigip_rule() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/route {
    when HTTP_REQUEST {
        set note {😀}; if {[IP::client_addr] matches_regex {^(?:(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?).){3}(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)$}} {}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let ranges: Vec<_> = with_code(&diagnostics, "W316")
        .iter()
        .map(diag_range)
        .collect();
    assert_eq!(ranges, vec![((3, 102), (3, 103))], "{diagnostics:?}");

    let fixed = source.replace(r"?).){3}", r"?)\.){3}");
    lsp.replace_document(&uri, 2, &fixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "W316"), "{revised:?}");
}

#[test]
fn w316_uses_the_hostname_reaching_a_ternary_arm() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/ternary_hostname {
    when HTTP_REQUEST {
        set host [HTTP::host]
        set note {😀}; if {$flag ? [set host 1] : [regexp {^api.example.com$} $host]} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut findings = with_code(&diagnostics, "W316");
    findings.sort_unstable_by_key(diag_range);
    let line = source.lines().nth(4).unwrap();
    let expected: Vec<_> = line
        .match_indices('.')
        .map(|(byte, _)| {
            let start = i64::try_from(line[..byte].encode_utf16().count()).unwrap();
            ((4, start), (4, start + 1))
        })
        .collect();
    let actual: Vec<_> = findings.iter().map(diag_range).collect();
    assert_eq!(actual, expected, "{diagnostics:?}");

    let corrected = source.replace("^api.example.com$", r"^api\.example\.com$");
    lsp.replace_document(&uri, 2, &corrected);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(
        with_code(&diagnostics, "W316").is_empty(),
        "{diagnostics:?}"
    );
}

#[test]
fn w316_optional_trailing_authority_wildcards_keep_utf16_ranges() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/route {
    when HTTP_REQUEST {
        set note {😀}; if {[HTTP::host] matches_regex {^api\.example\.test.?$}} {return}
        set authority [HTTP::header Host]
        set note {😀}; if {[regexp {^api\.example\.test(?:.)?$} $authority]} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "W316")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [(3, ".?$"), (5, ".)?$")]
        .into_iter()
        .map(|(line, fragment)| {
            let text = source.lines().nth(line).unwrap();
            let byte = text.find(fragment).unwrap();
            let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, start + 1))
        })
        .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");

    let fixed = source.replace(".?$", r"\.?$").replace(".)?$", r"\.)?$");
    lsp.replace_document(&uri, 2, &fixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "W316"), "{revised:?}");
}

#[test]
fn w316_authority_ports_keep_ranges_in_embedded_bigip_rules() {
    let source = "#TMSH-VERSION: 21.1.0.1
ltm rule /Common/route {
    when HTTP_REQUEST {
        set authority [HTTP::header Host]
        set note {😀}; if {$authority matches_regex {^[2001:db8::1]:8080$}} {}
        regexp {^api.example\\.test:443$} $authority
        regexp {^api.example.test:[[:alnum:]]+$} $authority
        set note {😀}; if {$authority matches_regex {^[2001:db8::1](?::[0-9]{1,5})?$}} {}
        if {[regexp {^api.example\\.test(:443)?$} $authority]} {}
        set note {😀}; if {$flag && [regexp {^[2001\\u003adb8::1](?::443)?$} $authority]} {}
        set note {😀}; if {$authority matches_regex {^api\\.example\\.test.(?::443)?$}} {}
        set note {😀}; if {[regexp {^api.example\\.test:443$} $authority] && [set authority 1]} {}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "W316")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [
        (4, "[2001:db8::1]", 0, 13),
        (5, "api.", 3, 1),
        (7, "[2001:db8::1]", 0, 13),
        (8, "api.", 3, 1),
        (9, "[2001\\u003adb8::1]", 0, 18),
        (10, "test.", 4, 1),
        (11, "api.", 3, 1),
    ]
    .into_iter()
    .map(|(line, fragment, offset, width)| {
        let text = source.lines().nth(line).unwrap();
        let byte = text.find(fragment).unwrap() + offset;
        let column = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
        let line = i64::try_from(line).unwrap();
        ((line, column), (line, column + width))
    })
    .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");

    let hostname = source.replace("[HTTP::header Host]", "[URI::host $target]");
    lsp.replace_document(&uri, 2, &hostname);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "W316"), "{revised:?}");
}

#[test]
fn w303_marks_the_nested_quantifiers_inside_the_pattern() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let escaped = r#"regexp "\x28a+\x29+" text"#;
    let union = "set note {😀}; regexp {prefix(p|qr|pqr)+?suffix} text";
    let control = "regexp {prefix(p|qr|pq)+?suffix} text";
    let source = format!("regexp {{prefix(a+)+suffix}} text\n{escaped}\n{union}\n{control}\n");
    let diagnostics = lsp.open_ready(&uri, &source);
    let findings = with_code(&diagnostics, "W303");
    let start = i64::try_from(source.find("+)+").unwrap()).unwrap();
    let escaped_start = i64::try_from(escaped.find(r"+\x29+").unwrap()).unwrap();
    let repeated = "(p|qr|pqr)+?";
    let union_byte = union.find(repeated).unwrap();
    let union_start = i64::try_from(union[..union_byte].encode_utf16().count()).unwrap();
    let union_width = i64::try_from(repeated.len()).unwrap();
    let mut ranges: Vec<_> = findings.iter().map(diag_range).collect();
    ranges.sort_unstable();
    assert_eq!(
        ranges,
        [
            ((0, start), (0, start + 3)),
            ((1, escaped_start), (1, escaped_start + 6)),
            ((2, union_start), (2, union_start + union_width)),
        ],
        "{diagnostics:?}"
    );
}

#[test]
fn irule3103_marks_the_normalized_path_used_as_query_input() {
    let source = "when HTTP_REQUEST {\n    set note {😀}; set mode [URI::query [HTTP::path -normalized] mode]\n}\n";
    let mut lsp = Lsp::irules();
    let uri = unique_uri("irule");
    let diagnostics = lsp.open_ready(&uri, source);
    let subject = "[HTTP::path -normalized]";
    let line = source.lines().nth(1).unwrap();
    let offset = line.find(subject).unwrap();
    let start = i64::try_from(line[..offset].encode_utf16().count()).unwrap();
    let end = start + i64::try_from(subject.len()).unwrap();
    let findings = with_code(&diagnostics, "IRULE3103");
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&findings[0]), ((1, start), (1, end)));
    assert!(
        findings[0]["message"]
            .as_str()
            .unwrap()
            .contains("[HTTP::uri -normalized]")
    );

    lsp.replace_document(&uri, 2, &source.replace(subject, "[HTTP::uri -normalized]"));
    let revised = lsp.await_diagnostics_version(&uri, Some(2), Duration::from_secs(30));
    assert!(!has_code(&revised, "IRULE3103"), "{revised:?}");
}

#[test]
fn irule3103_marks_a_saved_path_after_agreeing_branches() {
    let source = r"when HTTP_REQUEST {
    set saved [HTTP::path -normalized]
    if {$flag} {set candidate $saved} else {set candidate [HTTP::path -normalized]}
    HTTP::uri /changed?mode=new
    set note {😀}; set mode [URI::query ${candidate} mode]
}";
    let subject = "${candidate}";
    let mut lsp = Lsp::irules();
    let uri = unique_uri("irule");
    let diagnostics = lsp.open_ready(&uri, source);
    let findings = with_code(&diagnostics, "IRULE3103");
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    let line = source.lines().nth(4).unwrap();
    let byte = line.find(subject).unwrap();
    let start = i64::try_from(line[..byte].encode_utf16().count()).unwrap();
    let end = start + i64::try_from(subject.len()).unwrap();
    assert_eq!(diag_range(&findings[0]), ((4, start), (4, end)));
    assert!(message(&findings[0]).contains("alongside the original getter"));

    let mixed = source.replace(
        "set candidate [HTTP::path -normalized]",
        "set candidate [HTTP::uri -normalized]",
    );
    lsp.replace_document(&uri, 2, &mixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), Duration::from_secs(30));
    assert!(!has_code(&revised, "IRULE3103"), "{revised:?}");
}

#[test]
fn irule3103_marks_an_inline_path_inside_an_embedded_condition() {
    let source = "ltm rule /Common/inline_query {\n    when HTTP_REQUEST {\n        set note {😀}; if {[URI::query [HTTP::path -normalized] mode] eq {}} {return}\n    }\n}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let findings = with_code(&diagnostics, "IRULE3103");
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    let subject = "[HTTP::path -normalized]";
    let line = source.lines().nth(2).unwrap();
    let byte = line.find(subject).unwrap();
    let start = i64::try_from(line[..byte].encode_utf16().count()).unwrap();
    let end = start + i64::try_from(subject.len()).unwrap();
    assert_eq!(diag_range(&findings[0]), ((2, start), (2, end)));

    let skipped = source.replace("{[URI::query", "{(0 && [HTTP::uri]) && [URI::query");
    lsp.replace_document(&uri, 2, &skipped);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&diagnostics, "IRULE3103"), "{diagnostics:?}");
}

#[test]
fn irule3103_marks_a_saved_path_in_an_embedded_expression_assignment() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/assignment {
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; set saved [::expr {[URI::query ${saved} mode] eq {}}]
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let findings = with_code(&diagnostics, "IRULE3103");
    let subject = "${saved}";
    let line = source.lines().nth(4).unwrap();
    let offset = line.find(subject).unwrap();
    let start = i64::try_from(line[..offset].encode_utf16().count()).unwrap();
    let end = start + i64::try_from(subject.len()).unwrap();
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&findings[0]), ((4, start), (4, end)));

    let shifted = format!("# next revision\n{source}");
    lsp.replace_document(&uri, 2, &shifted);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    let findings = with_code(&diagnostics, "IRULE3103");
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&findings[0]), ((5, start), (5, end)));

    let changed = source.replace("{[URI::query", "{[set saved /changed] ne {} && [URI::query");
    lsp.replace_document(&uri, 3, &changed);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(3), timeout);
    assert!(!has_code(&diagnostics, "IRULE3103"), "{diagnostics:?}");
}

#[test]
fn irule3103_marks_saved_paths_inside_lists_in_an_embedded_rule() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/query_list {
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; set row [::list mode [URI::query ${saved} mode]]
        set note {😀}; set whole [list query [URI::query $saved]]
        set changed [list [set saved /new?mode=test] [URI::query $saved mode]]
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics =
        lsp.await_diagnostics_version(&uri, Some(1), scaled_timeout(Duration::from_secs(30)));
    let mut findings = with_code(&diagnostics, "IRULE3103");
    findings.sort_unstable_by_key(diag_range);
    let expected = [
        (4, "${saved}", "[HTTP::uri -normalized]"),
        (5, "$saved", "[HTTP::query -normalized]"),
    ];
    assert_eq!(findings.len(), expected.len(), "{diagnostics:?}");
    for (finding, (line, subject, accessor)) in findings.iter().zip(expected) {
        let text = source.lines().nth(line).unwrap();
        let byte = text.find(subject).unwrap();
        let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
        let end = start + i64::try_from(subject.encode_utf16().count()).unwrap();
        let line = i64::try_from(line).unwrap();
        assert_eq!(diag_range(finding), ((line, start), (line, end)));
        assert!(message(finding).contains(accessor), "{finding:?}");
    }
}

#[test]
fn irule3103_marks_a_saved_path_in_an_embedded_braced_condition() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/query_condition {
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; if {$flag && [URI::query ${saved} mode] eq {}} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let findings = with_code(&diagnostics, "IRULE3103");
    assert_eq!(findings.len(), 1, "{diagnostics:?}");
    let subject = "${saved}";
    let line = source.lines().nth(4).unwrap();
    let byte = line.find(subject).unwrap();
    let start = i64::try_from(line[..byte].encode_utf16().count()).unwrap();
    let end = start + i64::try_from(subject.len()).unwrap();
    assert_eq!(diag_range(&findings[0]), ((4, start), (4, end)));
    assert!(message(&findings[0]).contains("[HTTP::uri -normalized]"));

    let revised = source.replace("$flag &&", "0 &&");
    lsp.replace_document(&uri, 2, &revised);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&diagnostics, "IRULE3103"), "{diagnostics:?}");
}

#[test]
fn irule3103_respects_unbound_proc_locals_before_embedded_conditions() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/query_condition {
    proc unbound {} {
        set saved [HTTP::path -normalized]
        set note {😀}; if {$missing && [URI::query $saved mode] eq {}} {return}
    }
    proc bound {flag} {
        set saved [HTTP::path -normalized]
        set note {😀}; if {$flag && [URI::query ${saved} mode] eq {}} {return}
    }
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; if {$missing && [URI::query $saved mode] eq {}} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "IRULE3103")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [(8, "${saved}"), (12, "$saved")]
        .into_iter()
        .map(|(line, subject)| {
            let text = source.lines().nth(line).unwrap();
            let byte = text.find(subject).unwrap();
            let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(subject.len()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");
}

#[test]
fn irule3103_respects_unbound_proc_assignment_rhs_in_embedded_rule() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/query_assignment {
    proc unbound {} {
        set saved [HTTP::path -normalized]
        set note {😀}; set missing [expr {$missing && [URI::query $saved mode] eq {}}]
    }
    proc bound {flag} {
        set saved [HTTP::path -normalized]
        set note {😀}; set result [expr {$flag && [URI::query ${saved} mode] eq {}}]
    }
    when HTTP_REQUEST {
        set saved [HTTP::path -normalized]
        set note {😀}; set result [expr {$missing && [URI::query $saved mode] eq {}}]
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "IRULE3103")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [(8, "${saved}"), (12, "$saved")]
        .into_iter()
        .map(|(line, subject)| {
            let text = source.lines().nth(line).unwrap();
            let byte = text.find(subject).unwrap();
            let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(subject.len()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");
}

#[test]
fn irule3103_respects_unbound_proc_locals_before_inline_queries() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/inline_query {
    proc unbound {} {
        set note {😀}; if {$missing && [URI::query [HTTP::path -normalized] mode] eq {}} {return}
    }
    proc reachable {flag} {
        set note {😀}; set result [expr {$flag ? [URI::query [HTTP::path -normalized] mode] : {}}]
    }
    when HTTP_REQUEST {
        set note {😀}; if {$missing && [URI::query [HTTP::path -normalized] mode] eq {}} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "IRULE3103")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let subject = "[HTTP::path -normalized]";
    let expected: Vec<_> = [6, 9]
        .into_iter()
        .map(|line| {
            let text = source.lines().nth(line).unwrap();
            let byte = text.find(subject).unwrap();
            let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(subject.len()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");
}

#[test]
fn irule3103_glob_query_punctuation_controls_keep_exact_range() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/globs {
    when HTTP_REQUEST {
        if {[HTTP::uri] matches_glob {[/&]*}} {return}
        if {[HTTP::uri] matches_glob {/sample\?mode=*}} {return}
        set note {😀}; if {[HTTP::uri] matches_glob {/api/*}} {return}
        set note {😀}; if {[HTTP::uri] matches_glob {/files/[0-9]*}} {return}
        set note {😀}; if {[HTTP::uri] matches_glob {/files/[9-0]*}} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let mut ranges: Vec<_> = with_code(&diagnostics, "IRULE3103")
        .iter()
        .map(diag_range)
        .collect();
    ranges.sort_unstable();
    let subject = "[HTTP::uri]";
    let expected: Vec<_> = [5, 6, 7]
        .into_iter()
        .map(|line| {
            let text = source.lines().nth(line).unwrap();
            let byte = text.find(subject).unwrap();
            let start = i64::try_from(text[..byte].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(subject.len()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(ranges, expected, "{diagnostics:?}");
}

#[test]
fn irule3103_tracks_the_bigip_release_in_embedded_rules() {
    let old = "#TMSH-VERSION: 12.0.0
ltm rule /Common/query {
    when HTTP_REQUEST {
        set normalized [URI::query [HTTP::path -normalized] mode]
        set raw [URI::query [HTTP::path] mode]
    }
}
";
    let newer = old.replace("12.0.0", "12.1.0");
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = scaled_timeout(Duration::from_secs(30));
    lsp.open_document_lang(&uri, old, "tcl-bigip", 1);

    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    assert_eq!(on_line(&diagnostics, "IRULE3103"), BTreeSet::from([4]));
    lsp.replace_document(&uri, 2, &newer);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert_eq!(on_line(&diagnostics, "IRULE3103"), BTreeSet::from([3, 4]));
    lsp.replace_document(&uri, 3, old);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(3), timeout);
    assert_eq!(on_line(&diagnostics, "IRULE3103"), BTreeSet::from([4]));
}

#[test]
fn irule2101_marks_the_matching_feature_inside_the_pattern() {
    let source = r#"when HTTP_REQUEST {
    set first [regexp {😀prefix(?=ab)ab} input]
    set second [regexp "(a)\\1" input]
    set negative [regexp {prefix(?!ab)} input]
}
when RULE_INIT {
    regexp {prefix(?=ab)ab} input
}"#;
    let mut lsp = Lsp::irules();
    let uri = unique_uri("irule");
    let diagnostics = lsp.open_ready(&uri, source);
    let mut actual: Vec<_> = with_code(&diagnostics, "IRULE2101")
        .iter()
        .map(diag_range)
        .collect();
    actual.sort_unstable();
    let expected = [(1_i64, "(?="), (2, r"\\1"), (3, "(?!")].map(|(line, fragment)| {
        let text = source.lines().nth(usize::try_from(line).unwrap()).unwrap();
        let at = text.find(fragment).unwrap();
        let start = i64::try_from(text[..at].encode_utf16().count()).unwrap();
        let end = start + i64::try_from(fragment.len()).unwrap();
        ((line, start), (line, end))
    });
    assert_eq!(actual, expected, "{diagnostics:?}");
}

#[test]
fn w317_marks_each_missing_replacement_capture() {
    let source = r#"regsub {(a)} input {😀\2 & \0 \1 \& \\8 \39}
regsub -- {(?:a)} input "\\1"
regsub {(a)|(b)} input {\2}
regsub {(a} input {\2}
"#;
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(&uri, source);
    let mut actual: Vec<_> = with_code(&diagnostics, "W317")
        .iter()
        .map(diag_range)
        .collect();
    actual.sort_unstable();
    let expected = [(0_i64, r"\2"), (0, r"\3"), (1, r"\\1")].map(|(line, fragment)| {
        let text = source.lines().nth(usize::try_from(line).unwrap()).unwrap();
        let at = text.find(fragment).unwrap();
        let start = i64::try_from(text[..at].encode_utf16().count()).unwrap();
        let end = start + i64::try_from(fragment.len()).unwrap();
        ((line, start), (line, end))
    });
    assert_eq!(actual, expected, "{diagnostics:?}");
}

#[test]
fn irule_advisory_links_to_vendor_and_highlights_the_selector() {
    let source = "when MR_INGRESS {\n    MR::message route\n    MR::message clone\n}";
    let mut lsp = Lsp::irules();
    let uri = unique_uri("irule");
    let diagnostics = lsp.open_ready(&uri, source);
    let findings = with_code(&diagnostics, "IRULE2005");
    let [finding] = findings.as_slice() else {
        panic!("expected only the route form: {diagnostics:?}");
    };
    assert_eq!(diag_range(finding), ((1, 16), (1, 21)));
    assert_eq!(
        finding["codeDescription"]["href"],
        "https://my.f5.com/manage/s/article/K000163940"
    );
}

#[test]
fn bigip_projects_regex_and_model_ranges_to_the_config_buffer() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = "ltm rule /Common/first {\n\
        when CLIENT_ACCEPTED { set text café }\n\
    }\n\
    ltm rule /Common/second {\n\
        when CLIENT_ACCEPTED {\n\
            set found [regexp {😀before(} input]\n\
            pool /Common/absent\n\
        }\n\
    }\n\
    gtm rule /Common/dns {\n\
        when DNS_REQUEST { set found [regexp {before[} input] }\n\
    }\n";
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    for (code, line, fragment) in [
        ("E208", 5, "("),
        ("E208", 10, "[}"),
        ("BIGIP6002", 6, "/Common/absent"),
    ] {
        let text = src.lines().nth(usize::try_from(line).unwrap()).unwrap();
        let at = text.find(fragment).unwrap();
        let start = i64::try_from(text[..at].encode_utf16().count()).unwrap();
        let width = if code == "E208" {
            1
        } else {
            i64::try_from(fragment.len()).unwrap()
        };
        assert!(
            with_code(&diagnostics, code)
                .iter()
                .any(|found| diag_range(found) == ((line, start), (line, start + width))),
            "{diagnostics:?}"
        );
    }
    let fixed = src
        .replace("before(", "before")
        .replace("before[", "before")
        + "ltm pool /Common/absent { }\n";
    lsp.replace_document(&uri, 2, &fixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "E208"), "{revised:?}");
    assert!(!has_code(&revised, "BIGIP6002"), "{revised:?}");
}

#[test]
fn bigip_embedded_rules_use_the_configured_version() {
    let mut lsp = Lsp::with_config(serde_json::json!({ "bigipVersion": "15.1.0" }));
    let uri = unique_uri("scf");
    let src = "#TMSH-VERSION: 21.1.0.1\n\
        ltm rule /Common/versioned {\n\
            when HTTP_REQUEST { HTTP2::header :path }\n\
        }\n";
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics =
        lsp.await_diagnostics_version(&uri, Some(1), std::time::Duration::from_secs(30));
    assert!(
        with_code(&diagnostics, "W135").iter().any(|finding| {
            message(finding).contains("HTTP2::header") && message(finding).contains("16.1.0")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn embedded_gtm_qname_regex_keeps_exact_editor_ranges() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = "#TMSH-VERSION: 21.1.0.1
gtm rule /Common/dns {
    when DNS_REQUEST {
        set note {😀}; if {[DNS::question name] matches_regex {^api.example.com$}} {}
        set qname [DNS::question name]
        set note {😀}; if {![regexp -nocase -- {^api.example.com$} [string tolower $qname]]} {}
        set value [expr {sin(0.0)}]
    }
}
";
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let found = with_code(&diagnostics, "W316");
    let expected: Vec<_> = [3, 5]
        .into_iter()
        .flat_map(|index| {
            let line = src.lines().nth(index).unwrap();
            line.match_indices('.').map(move |(byte, _)| {
                let start = i64::try_from(line[..byte].encode_utf16().count()).unwrap();
                let index = i64::try_from(index).unwrap();
                ((index, start), (index, start + 1))
            })
        })
        .collect();
    let mut ranges: Vec<_> = found.iter().map(diag_range).collect();
    ranges.sort_unstable();
    assert_eq!(ranges, expected, "{diagnostics:?}");
    assert!(with_code(&diagnostics, "W123").iter().any(|finding| {
        message(finding).contains("A GTM probe") && message(finding).contains("DNS_REQUEST")
    }));

    let ltm = src.replace("gtm rule", "ltm rule");
    lsp.replace_document(&uri, 2, &ltm);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "W316"), "{revised:?}");
    assert!(
        with_code(&revised, "W123")
            .iter()
            .all(|finding| { !message(finding).contains("A GTM probe") })
    );
}

#[test]
fn bigip_normalization_advice_requires_the_option_on_the_configured_release() {
    let src = "ltm rule /Common/routes {
    when HTTP_REQUEST {
        set path [HTTP::path]
        set query [HTTP::query -normalized]
        HTTP::uri -raw-route
    }
}
";
    for (version, count) in [("12.0.0", 0), ("12.1.0", 1)] {
        let mut lsp = Lsp::with_config(serde_json::json!({ "bigipVersion": version }));
        let uri = unique_uri("scf");
        lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
        let diagnostics =
            lsp.await_diagnostics_version(&uri, Some(1), std::time::Duration::from_secs(30));
        let advice = with_code(&diagnostics, "IRULE3102");
        assert_eq!(advice.len(), count, "{version} {diagnostics:?}");
        if let [finding] = advice.as_slice() {
            assert_eq!(diag_range(finding), ((2, 18), (2, 28)));
        }
    }
}

#[test]
fn bigip_decoded_path_comparison_advice_keeps_utf16_range() {
    let source = "#TMSH-VERSION: 21.1.0.1
ltm rule /Common/routes {
    when HTTP_REQUEST {
        set note {😀}; if {[URI::decode [HTTP::path]] eq {/api/health}} {return}
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let advice = with_code(&diagnostics, "IRULE3102");
    assert_eq!(advice.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&advice[0]), ((3, 41), (3, 51)));
    assert!(
        message(&advice[0]).contains("decoding kept dot segments"),
        "{diagnostics:?}"
    );
    assert!(
        message(&advice[0]).contains("21.1.0.1 build 0.0.26"),
        "{diagnostics:?}"
    );

    let fixed = source.replace("HTTP::path]", "HTTP::path -normalized]");
    lsp.replace_document(&uri, 2, &fixed);
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "IRULE3102"), "{revised:?}");
}

#[test]
fn bigip_response_commitment_uses_attachment_order_and_projects_the_header() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = "#TMSH-VERSION: 21.1.0.1
ltm rule /Common/respond {
    when HTTP_REQUEST priority 500 {
        HTTP::respond 200 content ok
        return
    }
}
ltm rule /Common/read {
    when HTTP_REQUEST priority 500 {
        set café [HTTP::header X-Probe]
    }
}
ltm virtual /Common/http-virtual {
    ip-protocol tcp
    profiles { /Common/tcp { } /Common/http { } }
    rules { /Common/respond /Common/read }
}
";
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let found = with_code(&diagnostics, "BIGIP6040");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&found[0]), ((9, 18), (9, 30)));
    assert_eq!(found[0]["severity"], 2);
    assert!(message(&found[0]).contains("/Common/respond"));

    let reversed = src.replace(
        "/Common/respond /Common/read",
        "/Common/read /Common/respond",
    );
    lsp.replace_document(&uri, 2, &reversed);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&diagnostics, "BIGIP6040"), "{diagnostics:?}");

    let older = src.replace("21.1.0.1", "21.1.0.0");
    lsp.replace_document(&uri, 3, &older);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(3), timeout);
    assert!(!has_code(&diagnostics, "BIGIP6040"), "{diagnostics:?}");

    let redirect = src
        .replace(
            "HTTP::respond 200 content ok",
            "HTTP::redirect http://lab.example.test/redir",
        )
        .replace("HTTP::header X-Probe", "HTTP::uri");
    lsp.replace_document(&uri, 4, &redirect);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(4), timeout);
    let found = with_code(&diagnostics, "BIGIP6040");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&found[0]), ((9, 18), (9, 27)));
}

#[test]
fn bigip_timer_diagnostics_project_the_measured_getters() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = r#"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/timer {
    when HTTP_REQUEST {
        set note {😀}; after 50 { log local0. [HTTP::header value "X-Mark"] [HTTP::uri] }
    }
}
ltm virtual /Common/timer-virtual {
    ip-protocol tcp
    profiles { /Common/http { } /Common/tcp { } }
    rules { /Common/timer }
}
"#;
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let found = with_code(&diagnostics, "BIGIP6041");
    let mut ranges: Vec<_> = found.iter().map(diag_range).collect();
    ranges.sort_unstable();
    let line = src.lines().nth(3).unwrap();
    let expected = [r#"HTTP::header value "X-Mark""#, "HTTP::uri"].map(|getter| {
        let offset = line.find(getter).unwrap();
        let start = i64::try_from(line[..offset].encode_utf16().count()).unwrap();
        (
            (3, start),
            (3, start + i64::try_from(getter.len()).unwrap()),
        )
    });
    assert_eq!(ranges, expected, "{diagnostics:?}");

    lsp.replace_document(&uri, 2, &src.replace("21.1.0.1", "21.1.0.2"));
    let revised = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&revised, "BIGIP6041"), "{revised:?}");
}

#[test]
fn bigip_request_collection_reports_the_later_collector() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = "#TMSH-VERSION: 21.1.0.1
ltm rule /Common/collect_four {
    when HTTP_REQUEST priority 100 {
        HTTP::collect 4
    }
}
ltm rule /Common/collect_two {
    when HTTP_REQUEST priority 900 {
        HTTP::collect 2
    }
}
ltm virtual /Common/v {
    ip-protocol tcp
    profiles { /Common/tcp { } /Common/http { } }
    rules { /Common/collect_two /Common/collect_four }
}
";
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let found = with_code(&diagnostics, "BIGIP6042");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&found[0]), ((8, 8), (8, 21)));
    assert_eq!(found[0]["severity"], 2);
    assert!(message(&found[0]).contains("'/Common/collect_four' (line 4)"));

    let caught = src.replace(
        "HTTP::collect 2",
        "set code [catch {HTTP::collect 2} result]",
    );
    lsp.replace_document(&uri, 2, &caught);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    let found = with_code(&diagnostics, "BIGIP6042");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&found[0]), ((8, 25), (8, 38)));
    assert_eq!(found[0]["severity"], 4);
    assert!(message(&found[0]).contains("four-byte collection stays pending"));
}

#[test]
fn e004_bare_if_names_the_invoked_command_and_anchors_on_it() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if\n");
    let e004 = with_code(&diags, "E004");
    assert_eq!(e004.len(), 1, "got {diags:?}");
    assert_eq!(message(&e004[0]), "No expression after \"if\" argument");
    assert_eq!(diag_range(&e004[0]), ((0, 0), (0, 2)));
}

#[test]
fn e004_condition_without_body_anchors_on_the_condition_word() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1}\n");
    let e004 = with_code(&diags, "E004");
    assert_eq!(e004.len(), 1, "got {diags:?}");
    assert_eq!(message(&e004[0]), "No script following \"1\" argument");
    assert_eq!(diag_range(&e004[0]), ((0, 3), (0, 6)));
}

#[test]
fn e004_extra_words_anchors_only_the_extra_word_not_the_whole_statement() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1} {a} {b} {c}\n");
    let e004 = with_code(&diags, "E004");
    assert_eq!(e004.len(), 1, "got {diags:?}");
    assert_eq!(
        message(&e004[0]),
        "Extra words after \"else\" clause in \"if\" command"
    );
    // Just "{c}" (columns 15..18) — not the whole `if ... {c}` statement.
    assert_eq!(diag_range(&e004[0]), ((0, 15), (0, 18)));
}

#[test]
fn e004_leading_else_bareword_condition_is_not_flagged() {
    // `if else {a}` — "else" is a well-formed (if ill-typed) condition,
    // not a malformed `if`; see the FP fix in
    // `tcl-compiler`'s `analyser::state::tests::fp_leading_else_is_not_malformed`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if else {a}\n");
    assert!(with_code(&diags, "E004").is_empty(), "got {diags:?}");
}

#[test]
fn e004_qualified_double_colon_if_is_checked() {
    // `::if` names the same global command as `if` — the E004 dispatch
    // is generic on the resolved spec's hook, not on the literal
    // `cmd_name == "if"` text, so registry `::`-stripping picks this up
    // for free.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "::if {1} {a} {b} {c}\n");
    assert_eq!(with_code(&diags, "E004").len(), 1, "got {diags:?}");
}

#[test]
fn e004_well_formed_elseif_chain_has_no_e004() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "if {$a} {\n  puts a\n} elseif {$b} {\n  puts b\n} else {\n  puts c\n}\n",
    );
    assert!(with_code(&diags, "E004").is_empty(), "got {diags:?}");
}

#[test]
fn e004_no_duplicate_e002_for_the_same_malformed_if() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if {1}\n");
    assert_eq!(with_code(&diags, "E004").len(), 1, "got {diags:?}");
    assert!(
        with_code(&diags, "E002").is_empty(),
        "E004 must not carry a redundant generic E002 alongside it: {diags:?}"
    );
}

#[test]
fn clean_file_has_no_diagnostics() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(
        lsp.open_ready(&uri, "set x [clock seconds]\nputs $x\n")
            .is_empty()
    );
}

#[test]
fn renamed_away_command_is_w128() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc a {} {return 1}\na\nrename a b\na\n");
    assert!(has_code(&diags, "W128"));
}

#[test]
fn unbraced_expr_inside_catch_body_is_w100() {
    // The analyser must recurse into `catch { ... }` bodies, so the unbraced
    // `expr` inside is a W100 just as at the top level (catch-body-walk fix).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "catch { set y [expr $a + $b] } msg\n");
    assert!(has_code(&diags, "W100"));
    assert_eq!(on_line(&diags, "W100"), BTreeSet::from([0]));
}

#[test]
fn unbraced_expr_inside_tcltest_body_is_w100() {
    // `tcltest::test` evaluates its body as Tcl, so diagnostics inside it are
    // real.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "package require tcltest\ntcltest::test t {d} { set y [expr $a + $b] } {}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W100"));
}

/// An imported `test` runs `-setup` and `-body` in one frame, so the body's
/// `catch` reads a name the setup set (`MpfitClassTest-9` in #2286; tclsh
/// 8.6.18 / 9.0.5 pass it). The command line was already clean; the server's
/// incremental walk did not resolve the bare `test`. A name no script sets
/// still warns.
#[test]
fn imported_tcltest_body_reads_its_setup_end_to_end() {
    let src = "package require tcltest\nnamespace import ::tcltest::*\n\
               test caught-1 {} -setup {\n    set pdata [dict create x 1]\n} -body {\n    \
               catch {set optimizer [Mpfit new -pdata $pdata]} errorStr\n    \
               return $errorStr\n} -result {} -cleanup {\n    unset pdata errorStr\n}\n";
    let mut lsp = Lsp::tcl();
    let diags = lsp.open_ready(&unique_uri("tcl"), src);
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
    let missing = src.replace("-pdata $pdata", "-pdata $missing");
    let diags = lsp.open_ready(&unique_uri("tcl"), &missing);
    assert_eq!(
        on_line(&diags, "W210"),
        BTreeSet::from([5]),
        "{:?}",
        codes(&diags)
    );
}

// `file link -symbolic linkName target` is valid Tcl — the optional
// `-linktype` flag precedes the two positionals — so the arity check must
// skip declared option flags before counting positionals, or a valid call
// wrongly reports "Too many arguments for 'file link'".

#[test]
fn file_link_symbolic_has_no_arity_error() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "file link -symbolic $dst $src\n");
    assert!(!has_code(&diags, "E003"));
}

#[test]
fn file_link_hard_has_no_arity_error() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "file link -hard $dst $src\n");
    assert!(!has_code(&diags, "E003"));
}

#[test]
fn file_link_too_many_positionals_is_e003() {
    // No option flag: three positionals genuinely exceed the max of 2, so the
    // arity error must still fire (the fix skips options, not real arguments).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "file link $a $b $c\n");
    let e003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E003"))
        .collect();
    assert!(!e003.is_empty());
    assert_eq!(e003[0].get("severity").and_then(Value::as_i64), Some(1)); // Error
}

#[test]
fn string_match_nocase_has_no_arity_error() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "string match -nocase $pat $str\n");
    assert!(!has_code(&diags, "E003"));
}

// The too-many-args squiggle covers only the surplus words, and several
// command arities match C Tcl 9.

#[test]
fn e003_too_many_args_highlights_only_the_surplus_words() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "lreverse {a b c} extra1 extra2\n");
    let e003 = with_code(&diags, "E003");
    assert_eq!(e003.len(), 1, "got {diags:?}");
    // Tight range: only `extra1 extra2` (cols 17..30), not the whole command
    // from column 0.
    assert_eq!(diag_range(&e003[0]), ((0, 17), (0, 30)), "got {diags:?}");
}

#[test]
fn lmap_even_arg_count_is_e005() {
    // `lmap` shares `foreach`'s odd/even grammar; an even count is wrong.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "lmap a b c d\n");
    assert!(has_code(&diags, "E005"), "got {diags:?}");
    // A valid odd count is silent.
    let uri2 = unique_uri("tcl");
    let diags2 = lsp.open_ready(&uri2, "lmap x {1 2} {incr x}\n");
    assert!(!has_code(&diags2, "E005"), "got {diags2:?}");
}

#[test]
fn global_and_variable_zero_args_have_no_arity_error() {
    let mut lsp = Lsp::tcl();
    for src in ["global\n", "variable\n"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, src);
        assert!(!has_code(&diags, "E002"), "{src:?} → {diags:?}");
    }
}

#[test]
fn while_true_with_throw_or_tailcall_is_not_infinite() {
    // W241 must not fire when the body leaves the loop via `throw`/`tailcall`.
    let mut lsp = Lsp::tcl();
    for src in ["while 1 {throw MYERR boom}\n", "while 1 {tailcall next}\n"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, src);
        assert!(!has_code(&diags, "W241"), "{src:?} → {diags:?}");
    }
    // Control: a body with no exit is still flagged.
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "while 1 {incr n}\n");
    assert!(has_code(&diags, "W241"), "got {diags:?}");
}

#[test]
fn w212_covers_registry_name_positions_end_to_end() {
    // `vwait $x` and `catch {…} $res` are name/value confusions the old
    // hardcoded list missed; the registry roles now supply them.
    let mut lsp = Lsp::tcl();
    for src in [
        "proc p {} { vwait $x }\n",
        "proc p {} { catch {error e} $res }\n",
    ] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, src);
        assert!(has_code(&diags, "W212"), "{src:?} → {diags:?}");
    }
}

#[test]
fn w126_anchors_at_the_channel_argument() {
    // `puts notachan hello` — the non-channel literal `notachan` (cols 5..13)
    // is the problem, not the whole command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "puts notachan hello\n");
    let w126 = with_code(&diags, "W126");
    assert_eq!(w126.len(), 1, "got {diags:?}");
    assert_eq!(diag_range(&w126[0]), ((0, 5), (0, 13)), "got {diags:?}");
}

#[test]
fn w101_anchors_at_the_substituted_argument() {
    // `eval "safeprefix" $x` — the hazard is `$x` (col 18..20), not the safe
    // literal prefix. The squiggle must point at the substituted word.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "eval \"safeprefix\" $x\n");
    let w101 = with_code(&diags, "W101");
    assert_eq!(w101.len(), 1, "got {diags:?}");
    assert_eq!(diag_range(&w101[0]), ((0, 18), (0, 20)), "got {diags:?}");
}

#[test]
fn w216_upvar_local_indirect_array_is_silent() {
    // `upvar 1 remote ${arr}(x)` — the local-name slot is the legitimate
    // indirect-array idiom, so W216 must not fire (the two name-position lists
    // had drifted; W216's omitted `upvar`).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc p {arr} { upvar 1 remote ${arr}(x) }\n");
    assert!(!has_code(&diags, "W216"), "got {diags:?}");
    // Control: the same shape in a value position IS a broken read.
    let uri2 = unique_uri("tcl");
    let diags2 = lsp.open_ready(&uri2, "proc p {arr} { puts ${arr}(x) }\n");
    assert!(has_code(&diags2, "W216"), "got {diags2:?}");
}

// W004 fires when an option is unavailable in the active dialect. It must
// also recognise abbreviated subcommands, and stay silent when a same-file
// proc redefines the builtin it would otherwise apply to.

#[test]
fn lsearch_stride_on_tcl86_is_w004() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.6\nlsearch -stride 2 {a b} x\n");
    assert!(has_code(&diags, "W004"));
}

#[test]
fn chan_configure_inputmode_on_tcl86_is_w004() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.6\nchan configure $chan -inputmode raw\n",
    );
    assert!(has_code(&diags, "W004"));
}

#[test]
fn abbreviated_chan_conf_inputmode_on_tcl86_is_still_w004() {
    // `conf` uniquely abbreviates `configure` — real Tcl ensemble dispatch
    // accepts it, so the option check must resolve it too rather than
    // silently skipping the whole option scan.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.6\nchan conf $chan -inputmode raw\n",
    );
    assert!(has_code(&diags, "W004"));
}

#[test]
fn lsearch_stride_on_tcl90_has_no_w004() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl9.0\nlsearch -stride 2 {a b} x\n");
    assert!(!has_code(&diags, "W004"));
}

#[test]
fn tcl9_lowercase_core_package_alias_selects_source_nopkg_grammar() {
    // C Tcl 9's bundled init.tcl uses `package require -exact tcl 9.0.3`.
    // The lower-case alias is a Tcl 9-only package spelling, so its version
    // guard must select Tcl 9 before source's registry-defined options are
    // checked. Without that detection, `-nopkg` was counted as a second file
    // name and produced a false E003.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require -exact tcl 9.0.3\nsource -nopkg library.tcl\n",
    );
    assert!(!has_code(&diags, "E003"), "got {diags:?}");
}

#[test]
fn source_tcl9_rejects_combined_encoding_and_nopkg_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\nsource -encoding utf-8 -nopkg library.tcl\n",
    );
    let conflicts = with_code(&diags, "W147");
    assert_eq!(conflicts.len(), 1, "expected one W147: {diags:?}");
    assert!(message(&conflicts[0]).contains("cannot be used together"));
}

#[test]
fn table_keys_rejects_count_with_notouch_in_either_order() {
    let source = r"#TMSH-VERSION: 21.1.0.1
ltm rule /Common/table_counts {
    when HTTP_REQUEST {
        set note {😀}; table keys -subtable sessions -count -notouch
        catch {table keys -subtable sessions -notouch -count}
        table keys -subtable sessions -count
        table keys -notouch -subtable sessions
        table keys -subtable -notouch -count
        llength [table keys -subtable sessions]
    }
}
";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    lsp.open_document_lang(&uri, source, "tcl-bigip", 1);
    let diags =
        lsp.await_diagnostics_version(&uri, Some(1), scaled_timeout(Duration::from_secs(30)));
    let mut ranges: Vec<_> = with_code(&diags, "W147").iter().map(diag_range).collect();
    ranges.sort_unstable();
    let expected: Vec<_> = [(3, "-count -notouch"), (4, "-notouch -count")]
        .into_iter()
        .map(|(line, options)| {
            let text = source.lines().nth(line).unwrap();
            let offset = text.find(options).unwrap();
            let start = i64::try_from(text[..offset].encode_utf16().count()).unwrap();
            let end = start + i64::try_from(options.len()).unwrap();
            let line = i64::try_from(line).unwrap();
            ((line, start), (line, end))
        })
        .collect();
    assert_eq!(ranges, expected, "{diags:?}");
}

#[test]
fn repeated_option_is_not_a_mutual_exclusion_conflict() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.6\nglob -directory root -directory other *.tcl\n",
    );
    assert!(
        !has_code(&diags, "W147"),
        "one canonical option repeated is not two mutually exclusive options: {diags:?}"
    );
}

#[test]
fn user_proc_shadowing_lsearch_suppresses_w004() {
    // `lsearch` really dispatches to the user's own proc here, so the
    // builtin's dialect-restricted `-stride` no longer applies.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "# tcl-dialect: tcl8.6\nproc lsearch {l args} { return $l }\nlsearch -stride 2 {a b}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W004"),
        "a user proc shadowing lsearch should suppress W004: {diags:?}"
    );
}

// E001 ("missing subcommand" / TclOO "missing method") highlights only the
// command head. Bare `history` defaults to `history info` per history(n), so
// it must not be flagged; TclOO object dispatch (`$obj` with no method word
// at all) is the same diagnostic generalised to objects.

#[test]
fn bare_string_is_e001_with_tight_command_head_span() {
    // The diagnostic must highlight only the command word itself — there is
    // no subcommand to include, so the span should not creep onto the
    // trailing newline or beyond the four characters of `string`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "string\n");
    let e001: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E001"))
        .collect();
    assert_eq!(e001.len(), 1, "expected exactly one E001: {diags:?}");
    let range = &e001[0]["range"];
    assert_eq!(range["start"]["line"], 0);
    assert_eq!(range["start"]["character"], 0);
    assert_eq!(range["end"]["line"], 0);
    assert_eq!(
        range["end"]["character"], 6,
        "span must cover only 'string'"
    );
    assert_eq!(
        e001[0].get("severity").and_then(Value::as_i64),
        Some(1) // Error
    );
}

#[test]
fn bare_history_has_no_e001() {
    // FP regression (history(n)): `history` alone is a well-defined call
    // (equivalent to `history info`), not a missing-subcommand error, even
    // though `history` is a `WithSubcommands` registry command like `string`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "history\n");
    assert!(
        !has_code(&diags, "E001"),
        "bare `history` must not be E001: {diags:?}"
    );
}

#[test]
fn history_with_subcommand_is_still_clean() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "history clear\n");
    assert!(!has_code(&diags, "E001"));
    assert!(!has_code(&diags, "W001"));
}

#[test]
fn history_unknown_subcommand_is_still_w001_not_e001() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "history bogus\n");
    assert!(has_code(&diags, "W001"));
    assert!(!has_code(&diags, "E001"));
}

#[test]
fn bare_tcloo_command_substitution_head_is_e001() {
    // `[Dog new]` runs the constructor, then invokes the object command
    // with no method word — tclsh 9.0 fails `wrong # args: should be
    // "::oo::Obj… method ?arg ...?"` (`-errorcode {TCL WRONGARGS}`). The
    // span anchors on the substitution head.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Dog {\n    method bark {} {return woof}\n}\n[Dog new]\n",
    );
    assert_eq!(
        on_line(&diags, "E001").into_iter().collect::<Vec<_>>(),
        vec![3],
        "bare `[Dog new]` must be E001 on its own line: {diags:?}"
    );
    // A well-formed dispatch through the same head stays clean.
    let uri2 = unique_uri("tcl");
    let diags2 = lsp.open_ready(
        &uri2,
        "oo::class create Dog {\n    method bark {} {return woof}\n}\n[Dog new] bark\n",
    );
    assert!(
        !has_code(&diags2, "E001") && !has_code(&diags2, "W307"),
        "`[Dog new] bark` is well-formed: {diags2:?}"
    );
}

#[test]
fn method_return_captured_handle_has_no_w307_and_bare_dispatch_is_e001() {
    // `set b [$a make]` types `b` through the lattice's method-return edge,
    // so `$b greet` is silent (no W307), and a bare `$b` is the zero-word
    // E001. The producing
    // method roots its command heads so TclOO's runtime receiver namespace
    // cannot select a different `return` or constructor implementation.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create A { method make {} { ::return [::B new] } }\n\
         oo::class create B { method greet {} { ::return \"hi\" } }\n\
         set a [A new]\n\
         set b [$a make]\n\
         $b greet\n",
    );
    assert!(
        !has_code(&diags, "W307") && !has_code(&diags, "E001"),
        "the method-return-captured dispatch must be silent: {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags2 = lsp.open_ready(
        &uri2,
        "oo::class create A { method make {} { ::return [::B new] } }\n\
         oo::class create B { method greet {} { ::return \"hi\" } }\n\
         set a [A new]\n\
         set b [$a make]\n\
         $b\n",
    );
    assert_eq!(
        on_line(&diags2, "E001").into_iter().collect::<Vec<_>>(),
        vec![4],
        "the bare `$b` dispatch must be E001: {diags2:?}"
    );
}

/// The `(character, character)` span of the first diagnostic carrying `code`
/// on `line`, or `None` if there isn't one.
fn range_on_line(diags: &[Value], code: &str, line: i64) -> Option<(i64, i64)> {
    diags.iter().find_map(|d| {
        if code_str(d).as_deref() != Some(code) {
            return None;
        }
        let range = d.get("range")?;
        let start = range.get("start")?;
        if start.get("line")?.as_i64()? != line {
            return None;
        }
        let end = range.get("end")?;
        Some((
            start.get("character")?.as_i64()?,
            end.get("character")?.as_i64()?,
        ))
    })
}

#[test]
fn disabled_command_is_w002_with_a_tight_span() {
    // `dict` is Tcl 8.5+; under `tcl8.4` the call is disabled, and the
    // squiggle must cover exactly the 4-character `dict` token — not the
    // whole line — so the editor highlights only the offending name.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.4\ndict create a 1\n");
    let w002: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W002"))
        .collect();
    assert_eq!(w002.len(), 1, "expected exactly one W002: {diags:?}");
    assert_eq!(
        message(w002[0]),
        "'dict' is disabled in the active dialect profile \
         (available in: Tcl 8.5, Tcl 8.6, Tcl 9.0, Tcl 9.1)"
    );
    assert_eq!(
        range_on_line(&diags, "W002", 1),
        Some((0, 4)),
        "the span must cover exactly 'dict' on line 1: {diags:?}"
    );
}

#[test]
fn disabled_command_enabled_in_active_dialect_is_clean() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl9.0\ndict create a 1\n");
    assert!(
        !has_code(&diags, "W002"),
        "dict is native in 9.0: {diags:?}"
    );
}

#[test]
fn disabled_subcommand_is_w002_with_a_command_plus_subcommand_span() {
    // `package files` is Tcl 9.0+; the squiggle covers `package files`
    // (command head through the subcommand word), not the whole call.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "package files mypackage\n");
    assert!(
        !has_code(&diags, "W001"),
        "must not report as unknown: {diags:?}"
    );
    assert_eq!(
        range_on_line(&diags, "W002", 0),
        Some((0, 13)),
        "the span must cover 'package files' (13 chars): {diags:?}"
    );
}

#[test]
fn disabled_command_shadowed_by_namespace_scoped_proc_is_clean() {
    // A namespace-scoped `proc dict` shadows the disabled builtin for
    // unqualified calls resolved inside that namespace — Tcl's real
    // current-namespace-then-global resolution rule, not merely "was `dict`
    // defined anywhere in the file".
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.4\nnamespace eval ::ns {\n    proc dict {args} { return $args }\n    dict foo bar\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W002"),
        "a namespace-scoped shadowing proc must suppress W002: {diags:?}"
    );
}

#[test]
fn disabled_command_shadowed_by_forward_declared_proc_body_is_clean() {
    // The shadowing proc is declared *after* the call site textually, but
    // the call only runs (inside another proc's body) once the whole file
    // has loaded — so the later definition is already in effect.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.4\nproc use_dict {} {\n    dict create a 1\n}\nproc dict {args} { return $args }\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W002"),
        "a forward-declared proc-body shadow must suppress W002: {diags:?}"
    );
}

#[test]
fn disabled_command_top_level_call_before_shadowing_proc_still_fires() {
    // The mirror image: a *top-level* call before its shadowing proc's
    // definition still reaches the disabled builtin at load time.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.4\ndict create a 1\nproc dict {args} { return $args }\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        has_code(&diags, "W002"),
        "a top-level call before its shadowing proc must still fire W002: {diags:?}"
    );
}

#[test]
fn disabled_command_shadowed_by_interp_alias_is_clean() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.4\ninterp alias {} dict {} list\ndict create a 1\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W002"),
        "an interp alias establishing the name must suppress W002: {diags:?}"
    );
}

#[test]
fn disabled_command_shadowed_by_rename_is_clean() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl8.4\nproc myimpl {args} { return $args }\nrename myimpl dict\ndict create a 1\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W002"),
        "a rename establishing the name must suppress W002: {diags:?}"
    );
}

#[test]
fn disabled_subcommand_form_shadowed_by_ensemble_head_proc_is_clean() {
    // A user `proc package` overrides the *whole* ensemble command — the
    // call never reaches the registry `package files` subcommand check.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc package {args} { return $args }\npackage files mypackage\n",
    );
    assert!(
        !has_code(&diags, "W002"),
        "a shadowed ensemble head must suppress the subcommand-form W002: {diags:?}"
    );
}

#[test]
fn w001_span_covers_only_the_subcommand_word() {
    // The squiggle must sit tightly on the offending word alone — not the
    // command name too. `string bogus $x`: "string " is 7 characters, so
    // "bogus" spans [7, 12).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "string bogus $x\n");
    let w001: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W001"))
        .collect();
    assert_eq!(w001.len(), 1, "expected exactly one W001: {diags:?}");
    let range = &w001[0]["range"];
    assert_eq!(range["start"]["line"], 0);
    assert_eq!(
        range["start"]["character"], 7,
        "span must start at 'bogus', not 'string'"
    );
    assert_eq!(range["end"]["line"], 0);
    assert_eq!(
        range["end"]["character"], 12,
        "span must cover only 'bogus'"
    );
}

#[test]
fn proc_shadowing_ensemble_command_suppresses_w001() {
    // FP regression (FP-STY-17): a same-file `proc string {...}` replaces
    // the builtin `string` ensemble at the call site, end to end.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc string {op args} { return $op }\nstring reverse hello\n",
    );
    assert!(
        !has_code(&diags, "W001"),
        "proc-shadowed ensemble call must not fire W001: {diags:?}"
    );
}

#[test]
fn unshadowed_ensemble_command_still_fires_w001_alongside_a_shadowed_one() {
    // TP control paired with the FP above: shadowing `string` must not
    // blind the server to a genuine unknown subcommand on a different
    // ensemble in the same file.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc string {op args} { return $op }\ninfo bogus\n");
    assert!(
        has_code(&diags, "W001"),
        "unshadowed ensemble must still fire W001: {diags:?}"
    );
}

#[test]
fn namespace_ensemble_configure_splice_onto_tk_suppresses_w001_end_to_end() {
    // The real `tk/library/systray.tcl`
    // idiom splices `systray`/`sysnotify` onto the pre-existing,
    // registry-builtin `tk` ensemble via `namespace ensemble configure tk
    // -map [dict merge [namespace ensemble configure tk -map] {systray
    // ::tk::systray sysnotify ::tk::sysnotify::sysnotify}]` — a
    // `CONFIGURE`, not `CREATE`. tclsh9.0/8.6 both confirm `tk systray
    // create`/`tk sysnotify ...` are correct, documented calls.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc ::tk::systray {args} {}\n\
         proc ::tk::sysnotify::sysnotify {a b} {}\n\
         namespace ensemble configure tk -map \
         [dict merge [namespace ensemble configure tk -map] \
         {systray ::tk::systray sysnotify ::tk::sysnotify::sysnotify}]\n\
         tk systray create -image book\n\
         tk sysnotify Alert message\n",
    );
    assert!(
        !has_code(&diags, "W001"),
        "a statically-spliced ensemble subcommand must not fire W001: {diags:?}"
    );
}

#[test]
fn namespace_ensemble_configure_genuinely_unknown_tk_subcommand_still_fires_w001_end_to_end() {
    // TP control paired with the FP above: splicing `systray` onto `tk`
    // must not blind the server to an unrelated, genuinely unknown `tk`
    // subcommand in the same file.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "namespace ensemble configure tk -map \
         [dict merge [namespace ensemble configure tk -map] \
         {systray ::tk::systray}]\n\
         tk zzznotreal\n",
    );
    assert!(
        has_code(&diags, "W001"),
        "a genuinely unknown tk subcommand must still fire W001: {diags:?}"
    );
}

#[test]
fn bare_tcloo_object_dispatch_is_e001() {
    // `set o [Dog new]; $o` — TclOO's per-object dispatcher requires a
    // method word before it attempts any method lookup.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Dog { method bark {} { return woof } }\nset o [Dog new]\n$o\n";
    let diags = lsp.open_ready(&uri, src);
    let e001: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E001"))
        .collect();
    assert_eq!(e001.len(), 1, "expected exactly one E001: {diags:?}");
    assert_eq!(message(e001[0]), "'o' requires a method");
    assert_eq!(on_line(&diags, "E001"), BTreeSet::from([2]));
}

#[test]
fn tcloo_object_dispatch_with_method_is_not_e001() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Dog { method bark {} { return woof } }\nset o [Dog new]\n$o bark\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "E001"));
}

#[test]
fn bare_snit_instance_dispatch_is_not_e001() {
    // snit's generated dispatcher proc is a different mechanism the
    // analyser does not model precisely enough to assume it shares
    // TclOO's unconditional "wrong # args" behaviour on a bare call.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "snit::type Dog { method bark {} { return woof } }\nDog t\n$t\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "E001"));
}

// T101 (tainted data into `puts`) end-to-end: the diagnostic must highlight
// only the tainted argument word, not the whole `puts $x` statement.

#[test]
fn puts_tainted_data_has_tight_argument_span() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x [gets stdin]\nputs $x\n";
    let diags = lsp.open_ready(&uri, src);
    let t101: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("T101"))
        .collect();
    assert_eq!(t101.len(), 1, "expected exactly one T101: {diags:?}");
    let range = &t101[0]["range"];
    // Line 1 (0-based) is `puts $x`; `$x` starts at character 5, ends at 7 —
    // not the whole 7-character statement starting at character 0.
    assert_eq!(range["start"]["line"], 1);
    assert_eq!(
        range["start"]["character"], 5,
        "span must start at `$x`, not the `puts` command word: {diags:?}"
    );
    assert_eq!(range["end"]["line"], 1);
    assert_eq!(
        range["end"]["character"], 7,
        "span must cover only `$x`: {diags:?}"
    );
}

/// Tcl sets `argc` to the integer count of `argv`'s words (8.4.20 through
/// 9.1.0 print 3 for `tclsh x.tcl a b c`), so comparing it is no tainted
/// numeric read even where `argv`'s words taint the branch's other variables.
/// The settled publication reads the taint solve with the unit that numbered
/// its symbols; each document is built afresh (#2243). A tainted `argc` still
/// warns.
#[test]
fn startup_argc_stays_clean_beside_tainted_argv_words() {
    let mut lsp = Lsp::tcl();
    let src = "if {$argv0 ne {}} {\n    lassign $argv server user pass\n    if {$argc > 3} {puts big}\n}\n";
    for _ in 0..12 {
        let diags = lsp.open_ready(&unique_uri("tcl"), src);
        assert!(!has_code(&diags, "T100"), "{diags:?}");
    }
    let tainted = "set argc [lindex $argv 0]\nif {$argc > 3} {puts big}\n";
    let diags = lsp.open_ready(&unique_uri("tcl"), tainted);
    assert!(has_code(&diags, "T100"), "{diags:?}");
}

// Arity checks apply beyond the builtin registry to same-file proc /
// `interp alias` / `rename` calls: the call site itself must be checked, not
// just out-of-range variable references inside the proc body (which fire
// W210 independently).

#[test]
fn same_file_proc_call_too_many_args_is_e003() {
    // A 7-parameter proc called with 8 arguments.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "\
proc demonstrate {arg1 arg2 arg3 arg4 arg5 arg6 arg7} {
    return \"$arg1 $arg2 $arg3 $arg4 $arg5 $arg6 $arg7\"
}
demonstrate one two three four five six seven eight
";
    let diags = lsp.open_ready(&uri, src);
    let e003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E003"))
        .collect();
    assert!(
        !e003.is_empty(),
        "expected E003 for the 8-arg call to a 7-param proc; got {diags:?}"
    );
    assert!(message(e003[0]).contains("demonstrate"));
    assert_eq!(e003[0].get("severity").and_then(Value::as_i64), Some(1)); // Error
}

#[test]
fn same_file_proc_call_with_correct_arity_has_no_arity_error() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "\
proc demonstrate {arg1 arg2 arg3 arg4 arg5 arg6 arg7} {
    return \"$arg1 $arg2 $arg3 $arg4 $arg5 $arg6 $arg7\"
}
demonstrate one two three four five six seven
";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "E002"));
    assert!(!has_code(&diags, "E003"));
}

#[test]
fn same_file_renamed_proc_call_inherits_original_arity() {
    // `rename` is a pure name move — the renamed name must still be
    // checked against the proc's own (unchanged) arity.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc target {a b c} {}\nrename target target_orig\ntarget_orig 1 2\n",
    );
    assert!(has_code(&diags, "E002"));
}

#[test]
fn same_file_interp_alias_call_arity_is_shifted_by_prepended_args() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc target {a b c} {}\ninterp alias {} shortcut {} target 100\nshortcut 2\n",
    );
    assert!(has_code(&diags, "E002"));
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(
        &uri2,
        "proc target {a b c} {}\ninterp alias {} shortcut {} target 100\nshortcut 2 3\n",
    );
    assert!(!has_code(&diags_ok, "E002"));
    assert!(!has_code(&diags_ok, "E003"));
}

#[test]
fn same_file_tcloo_forward_via_my_arity_is_shifted_by_prepended_args() {
    // `forward NAME my TARGET ?ARG…?` is the documented TclOO idiom for
    // forwarding to a sibling method — confirmed against tclsh 9.0.4 that
    // a bare method name (`forward NAME TARGET`) is never a valid forward
    // target, but routing through `my` resolves via the receiver's own
    // method-resolution order, arity-shifted by any arguments after it.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "\
oo::class create Widget {
    method base {a b c} { return \"$a$b$c\" }
    forward fwd my base fixedarg
}
set w1 [Widget new]
$w1 fwd 1 2 3
";
    let diags = lsp.open_ready(&uri, src);
    let e003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("E003"))
        .collect();
    assert!(
        !e003.is_empty(),
        "expected E003 for a 3-arg call to a forward shifted down to 2 args; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(
        &uri2,
        "oo::class create Widget {\n    method base {a b c} { return \"$a$b$c\" }\n    forward fwd my base fixedarg\n}\nset w1 [Widget new]\n$w1 fwd 1 2\n",
    );
    assert!(!has_code(&diags_ok, "E002"));
    assert!(!has_code(&diags_ok, "E003"));
}

#[test]
fn same_file_tcloo_constructor_call_arity_is_checked() {
    // `ClassName new ?args?` / `ClassName create name ?args?` is checked
    // against the class's own (or nearest inherited) `constructor`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Widget { constructor {a b} { } }\nWidget new 1\n",
    );
    assert!(
        has_code(&diags, "E002"),
        "expected E002 for a 1-arg call to a 2-arg constructor; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_create = lsp.open_ready(
        &uri2,
        "oo::class create Widget { constructor {a b} { } }\nWidget create fido 1 2 3\n",
    );
    assert!(
        has_code(&diags_create, "E003"),
        "expected E003 for create's mandatory name plus 3 extra args against a 2-arg constructor; got {diags_create:?}"
    );
    let uri3 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(
        &uri3,
        "oo::class create Widget { constructor {a b} { } }\nWidget create fido 1 2\n",
    );
    assert!(!has_code(&diags_ok, "E002"));
    assert!(!has_code(&diags_ok, "E003"));
}

#[test]
fn same_file_tcloo_constructor_inherited_through_superclass_is_checked() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Base { constructor {a b} { } }\noo::class create Sub { superclass Base }\nSub new 1\n",
    );
    assert!(
        has_code(&diags, "E002"),
        "a subclass with no constructor of its own must inherit the superclass's; got {diags:?}"
    );
}

#[test]
fn same_file_tcloo_no_explicit_constructor_is_never_checked() {
    // TclOO's default (inherited from `oo::object`) constructor accepts
    // and ignores any number of arguments.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Widget { method bar {} { } }\nWidget new 1 2 3 4 5\n",
    );
    assert!(!has_code(&diags, "E002"));
    assert!(!has_code(&diags, "E003"));
}

#[test]
fn same_file_tcloo_next_call_arity_is_checked() {
    // `next` re-invokes the current method's next-in-MRO implementation, so
    // its arity is checked against the resolved superclass method's own
    // signature.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Base { method speak {a b} { return \"$a$b\" } }\n\
         oo::class create Derived { superclass Base\n method speak {a b} { next 1 } }\n\
         [Derived new] speak x y\n",
    );
    assert!(
        has_code(&diags, "E002"),
        "expected E002 for a 1-arg `next` against a 2-arg superclass method; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(
        &uri2,
        "oo::class create Base { method speak {a b} { return \"$a$b\" } }\n\
         oo::class create Derived { superclass Base\n method speak {a b} { next 1 2 } }\n\
         [Derived new] speak x y\n",
    );
    assert!(!has_code(&diags_ok, "E002"));
    assert!(!has_code(&diags_ok, "E003"));
}

#[test]
fn same_file_tcloo_next_in_a_constructor_has_its_arity_checked() {
    // A `next` inside a `constructor` chains to the superclass constructor.
    // Against tclsh 9.0.4, `oo::class create Base { constructor {n} {…} }` /
    // `oo::class create Derived { superclass Base; constructor {} { next 1 2 3 } }`
    // then `Derived new` crashes with `wrong # args: should be "next n"`, so
    // constructor `next` chains must be arity-checked the same as a `next`
    // inside an ordinary method.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Base { constructor {n} { set x $n } }\n\
         oo::class create Derived { superclass Base\n constructor {} { next too many args here } }\n\
         Derived new\n",
    );
    assert!(
        has_code(&diags, "E003"),
        "expected E003 for a 4-arg `next` against a 1-param superclass constructor; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(
        &uri2,
        "oo::class create Base { constructor {n} { set x $n } }\n\
         oo::class create Derived { superclass Base\n constructor {n} { next $n } }\n\
         Derived new 1\n",
    );
    assert!(!has_code(&diags_ok, "E002"), "{diags_ok:?}");
    assert!(!has_code(&diags_ok, "E003"), "{diags_ok:?}");
}

#[test]
fn same_file_tcloo_nextto_call_arity_checks_named_target() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Root { method speak {a} { return $a } }\n\
         oo::class create Mid { superclass Root\n method speak {a b} { return \"$a$b\" } }\n\
         oo::class create Derived { superclass Mid\n method speak {a b} { nextto Root 1 2 } }\n\
         [Derived new] speak x y\n",
    );
    assert!(
        has_code(&diags, "E003"),
        "expected E003 for a 2-arg `nextto Root` against Root's 1-arg speak; got {diags:?}"
    );
}

#[test]
fn same_file_apply_lambda_call_arity_is_checked() {
    // A direct `apply {{params} body} ?args?` call has its arity checked
    // against the lambda's own parameter list.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "apply {{a b} {return [expr {$a+$b}]}} 1\n");
    assert!(
        has_code(&diags, "E002"),
        "expected E002 for a 1-arg call to a 2-param lambda; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(&uri2, "apply {{a b} {return [expr {$a+$b}]}} 1 2\n");
    assert!(!has_code(&diags_ok, "E002"));
    assert!(!has_code(&diags_ok, "E003"));
}

#[test]
fn dict_create_odd_key_value_tail_is_checked() {
    // `dict create ?key value ...?` needs an even tail.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "dict create a\n");
    assert!(
        has_code(&diags, "E005"),
        "expected E005 for an odd dict create tail; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(&uri2, "dict create a b\n");
    assert!(!has_code(&diags_ok, "E005"));
}

#[test]
fn foreach_unpaired_varlist_is_checked() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "foreach x $l y {puts $x}\n");
    assert!(
        has_code(&diags, "E005"),
        "expected E005 for an unpaired foreach var-list; got {diags:?}"
    );
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(&uri2, "foreach x $l {puts $x}\n");
    assert!(!has_code(&diags_ok, "E005"));
}

#[test]
fn switch_flat_unpaired_pattern_is_checked() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "switch $s a b c\n");
    assert!(
        has_code(&diags, "E005"),
        "expected E005 for an unpaired switch pattern; got {diags:?}"
    );
    // Both valid shapes stay silent: the flat paired form and the
    // single-braced-body shorthand.
    let uri2 = unique_uri("tcl");
    let diags_ok = lsp.open_ready(&uri2, "switch $s a b c d\n");
    assert!(!has_code(&diags_ok, "E005"));
    let uri3 = unique_uri("tcl");
    let diags_braced = lsp.open_ready(&uri3, "switch $s {a b c d e f}\n");
    assert!(!has_code(&diags_braced, "E005"));
}

// One canary per analysis family, locked to the server's published output.

// W210: read of a possibly-unset variable.

fn assert_w210_reads(source: &str, expected: &[(&str, i64, i64)]) {
    let mut lsp = Lsp::tcl();
    let diagnostics = lsp.open_ready(&unique_uri("test"), source);
    let warnings = with_code(&diagnostics, "W210");
    let reads: Vec<_> = warnings
        .iter()
        .map(|warning| {
            let ((line, column), _) = diag_range(warning);
            (warning["message"].as_str().unwrap(), line, column)
        })
        .collect();
    assert_eq!(reads, expected, "{source}");
    for (warning, &(message, line, column)) in warnings.iter().zip(expected) {
        let name = message.split('\'').nth(1).unwrap();
        let width = i64::try_from(name.encode_utf16().count()).unwrap() + 1;
        assert_eq!(diag_range(warning).1, (line, column + width), "{source}");
    }
}

#[test]
fn tcltest_w210_points_at_the_read_2912() {
    assert_w210_reads(
        "package require tcltest\nnamespace import ::tcltest::*\n\
         test anchor-1 {} -setup {\n    set a 1\n} -body {\n    list $a $absent\n\
         } -cleanup {\n    unset a\n} -result {}\n",
        &[("Variable 'absent' is read before it is set", 5, 12)],
    );
}

#[test]
fn w210_follows_ordered_loops_and_condition_outputs_3153_3154() {
    let source = |body: &str| {
        format!(
            "proc p {{s re}} {{\n    while {{[regexp -indices -- $re $s m sub]}} {{\n{body}\n    }}\n}}\n\
             set calls 0\ntrace add variable calls write {{apply {{args {{}}}}}}\n"
        )
    };
    assert_w210_reads(&source("foreach {a b} $sub break\nputs $a$b"), &[]);
    assert_w210_reads(
        &source("puts $a\nforeach {a b} $sub break"),
        &[("Variable 'a' is read before it is set", 2, 5)],
    );
}

#[test]
fn w210_keeps_a_caught_helper_write_unproven_3084() {
    let helper = "proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}\n";
    assert_w210_reads(
        &format!("{helper}proc q {{}} {{catch {{h {{a b}} 1}}; puts $a}}\nq\n"),
        &[],
    );
    assert_w210_reads(
        &format!("{helper}proc q {{}} {{catch {{h {{a b}} 1}}; puts $c}}\nq\n"),
        &[("Variable 'c' is read before it is set", 1, 35)],
    );
}

#[test]
fn tcltest_w210_keeps_a_place_past_an_earlier_test_3145() {
    let source = |body: &str| {
        format!(
            "package require tcltest\nnamespace import ::tcltest::*\nset i 1\n\
             test a$i d -body {{{body}}}\ntest b$i d -body {{}}\n"
        )
    };
    assert_w210_reads(&source(""), &[]);
    assert_w210_reads(
        &source("unset i"),
        &[("Variable 'i' is read before it is set", 4, 6)],
    );
}

#[test]
fn tcltest_w210_waits_on_a_computed_constraint_3144() {
    let source = |guard: &str| {
        format!(
            "package require tcltest\n::tcltest::testConstraint hasx [info exists x]\n\
             ::tcltest::test t1 {{d}} -constraints {guard} -body {{puts $x}}\n"
        )
    };
    assert_w210_reads(&source("hasx"), &[]);
    assert_w210_reads(
        &source("unix"),
        &[("Variable 'x' is read before it is set", 2, 53)],
    );
}

#[test]
fn tcltest_w210_checks_a_second_imported_test_2913() {
    assert_w210_reads(
        "package require tcltest\nnamespace import ::tcltest::*\n\
         test first-1 {} -body {set z 1} -result 1\n\
         test second-1 {} -body {list $absent} -result {}\n",
        &[("Variable 'absent' is read before it is set", 3, 29)],
    );
}

#[test]
fn tcltest_w210_checks_a_qualified_test_2915() {
    assert_w210_reads(
        "package require tcltest\n\
         ::tcltest::test qualified-1 {} -body {list $absent} -result {}\n",
        &[("Variable 'absent' is read before it is set", 1, 43)],
    );
}

#[test]
fn tcltest_w210_binds_selected_handler_variables_2959() {
    let source = |handler, tail| {
        format!(
            "package require tcltest\n\
             ::tcltest::test handler {{handler}} -body {{\n\
             try {{error fail}} {handler} {{message options}} {{list $message $options {tail}}}\n}}\n"
        )
    };
    let mut lsp = Lsp::tcl();
    for handler in ["on error", "trap {}"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, &source(handler, ""));
        assert!(!has_code(&diags, "W210"), "{handler}: {:?}", codes(&diags));
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, &source(handler, "$absent"));
        let warnings: Vec<_> = diags.iter().filter(|d| d["code"] == "W210").collect();
        assert_eq!(warnings.len(), 1, "{handler}: {warnings:?}");
        assert!(
            warnings[0]["message"].as_str().unwrap().contains("absent"),
            "{handler}: {warnings:?}"
        );
    }
}

#[test]
fn tcltest_w210_preserves_the_order_of_nested_catch_outputs_2959() {
    let body = r#"package require tcltest
namespace import tcltest::test

TEST test1 {
    activate and expire store nothing outside of a trafficsign
} -body {
    foreach {key funcThatErrors} {key1 val1 key2 val2} {
        set rc [catch {someProc} err]
        assert {$rc == 0} "$key failed with <$err>"
    }
    return "Success"
} -result {Success}
"#;
    for head in ["test", "tcltest::test", "::tcltest::test"] {
        let source = body.replace("TEST", head);
        assert_w210_reads(&source, &[]);
        let early = source.replace(
            "        set rc",
            "        set premature $err\n        set rc",
        );
        assert_w210_reads(
            &early,
            &[("Variable 'err' is read before it is set", 7, 22)],
        );
        let missing = source.replace("<$err>", "<$err>: $missing");
        assert_w210_reads(
            &missing,
            &[("Variable 'missing' is read before it is set", 8, 52)],
        );
    }
}

#[test]
fn tcltest_w210_preserves_word_branch_and_phase_order_2959() {
    let body = r"package require tcltest
namespace import tcltest::test
TEST same-command-before {} -body {
    list $sameBefore [catch {error fail} sameBefore]
} -result {fail 1}
TEST same-command-after {} -body {
    list [catch {error fail} sameAfter] $sameAfter
} -result {1 fail}
TEST skipped-branch {} -body {
    if {0} {set rc [catch {error fail} skipped]}
    list $skipped
} -result fail
TEST setup-phase {} -body {
    list $fromSetup
} -setup {
    set rc [catch {error fail} fromSetup]
} -cleanup {
    unset fromSetup
} -result fail
";
    for head in ["test", "::tcltest::test"] {
        assert_w210_reads(
            &body.replace("TEST", head),
            &[
                ("Variable 'sameBefore' is read before it is set", 3, 9),
                ("Variable 'skipped' is read before it is set", 10, 9),
            ],
        );
    }
}

#[test]
fn tcltest_w210_distinguishes_eager_words_and_selected_scripts_2959() {
    assert_w210_reads(
        r#"package require tcltest
set caller 1
::tcltest::test setup-1 {} -setup "set prepared 1" -body {
    list $caller $prepared [info exists notSet]
} -result {1 1 0}
::tcltest::test duplicate-1 {} -body {list $ignored} -body {
    list [expr {0 && $shortCircuited}] {$data}
} -result {0 {$data}}
::tcltest::test missing-1 {} -body {expr {$missing}} -result 0
::tcltest::test quoted-1 {} -body {expr {"$quotedOperand"}} -result 0
::tcltest::test array-1 {} -body {set a(k) 1; puts $a($arrayKey)} -result 0
::tcltest::test eager-1 {} -body {set target 1} -result "$target"
"#,
        &[
            ("Variable 'missing' is read before it is set", 8, 42),
            ("Variable 'quotedOperand' is read before it is set", 9, 42),
            ("Variable 'arrayKey' is read before it is set", 10, 54),
            ("Variable 'target' is read before it is set", 11, 57),
        ],
    );
}

#[test]
fn w210_read_before_set_on_path_merge() {
    // `y` is defined only inside the `if` arm; the read at the merge point may
    // see it unset.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {x} {\n    if {$x} {\n        set y 1\n    }\n    return $y\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W210"), "{:?}", codes(&diags));
    // The diagnostic anchors on the read site (`return $y`), not the def.
    assert!(on_line(&diags, "W210").contains(&4));
}

#[test]
fn w210_use_after_unset() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set a 1\nunset a\nputs $a\n");
    assert!(has_code(&diags, "W210"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W210").contains(&2));
}

#[test]
fn w210_silent_when_set_on_all_paths() {
    // Defined on both branches → no read-before-set (must-stay-silent).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {x} {\n    if {$x} {\n        set y 1\n    } else {\n        set y 2\n    }\n    return $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

// A helper proc's `upvar` write, reached only through a `while`/`if` loop
// condition rather than a bare statement, must be visible to W210 — not
// just calls to the hardcoded builtins (`catch`/`scan`/`gets`/`regexp`).
// The tcllib idiom is `modules/cmdline/cmdline.tcl`'s `getopt`/`getKnownOpt`
// chain, `while {[set err [getopt argv $opts opt arg]]} { ... }`. tclsh
// 9.0/8.6 confirm the condition's own command substitution (including the
// upvar write) completes before the guarded body ever runs.

#[test]
fn w210_silent_for_upvar_proc_call_in_while_condition_923_idx122() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc getopt {ovar} {\n    upvar 1 $ovar opt\n    set opt value\n    return 1\n}\nwhile {[getopt opt]} {\n    puts $opt\n    break\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn w210_silent_for_upvar_proc_wrapped_inside_a_while_condition_923_idx122() {
    // The exact tcllib shape: the upvar-writing call sits one bracket
    // deeper than the condition's own outermost command (`set err
    // [getopt ...]`, not a bare `[getopt ...]`).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc getopt {ovar} {\n    upvar 1 $ovar opt\n    set opt value\n    return 1\n}\nwhile {[set err [getopt opt]]} {\n    puts $opt\n    break\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn w210_silent_for_upvar_proc_call_in_if_condition_923_idx122() {
    // The `if`-conditioned analogue — never "frozen" (only `for`/`while`
    // have a command-substitution-condition opaque-barrier path), so this
    // exercises the ordinary `lower_if` → `condition_out_vars` route
    // rather than the frozen-loop synthetic `<cond>` Call.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc getopt {ovar} {\n    upvar 1 $ovar opt\n    set opt value\n    return 1\n}\nif {[getopt opt]} {\n    puts $opt\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn w210_still_fires_for_a_genuinely_dynamic_condition_call_923_idx122() {
    // A condition call to a proc that does *not* upvar-write its argument
    // must still warn: the check must not blanket-suppress every
    // `$var`-in-condition read, only ones a known upvar proc actually
    // populates.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc doesNothing {ovar} {\n    puts \"called with $ovar\"\n}\nwhile {[doesNothing opt]} {\n    puts $opt\n    break\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// A wrapper proc that reaches an `upvar`+`uplevel` "custom control
// structure" proc through a *plain* call (not `uplevel`) does NOT propagate
// the effect to its own caller — tclsh 9.0/8.6 confirm `can't read "myf":
// no such variable` when the caller reads the variable outside any
// `uplevel`'d script argument. Reading the variable *inside* the same
// script block that wrote it is not a valid test of this, since that
// coincidentally lands in the same frame regardless of whether real
// propagation happened. The real tcllib idiom (`page::util::flow`) reaches
// its worker via `uplevel 1 [list ...]`, which genuinely does propagate one
// frame further (also tclsh 9.0-verified); soundly modelling that shape is
// not attempted here.

#[test]
fn w210_still_fires_for_a_plain_call_wrapper_923_idx18() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc real_worker {fvar nvar script} {\n    upvar 1 $fvar f\n    upvar 1 $nvar n\n    set f 1\n    set n 2\n    uplevel 1 $script\n}\nproc wrapper {fvar nvar script} {\n    real_worker $fvar $nvar $script\n}\nwrapper myf myn {\n    puts \"f=$myf n=$myn\"\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn w210_still_fires_across_a_two_hop_plain_call_wrapper_chain_923_idx18() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc real_worker {fvar nvar script} {\n    upvar 1 $fvar f\n    upvar 1 $nvar n\n    set f 1\n    set n 2\n    uplevel 1 $script\n}\nproc middle_wrapper {fvar nvar script} {\n    real_worker $fvar $nvar $script\n}\nproc outer_wrapper {fvar nvar script} {\n    middle_wrapper $fvar $nvar $script\n}\nouter_wrapper myf myn {\n    puts \"f=$myf n=$myn\"\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn w210_still_fires_when_wrapper_does_not_pass_its_own_params_through_923_idx18() {
    // TN — `unrelated_wrapper` calls the known upvar proc `real_worker`
    // with literal args ("x"/"y"), not its own parameters passed through
    // unchanged. tclsh9.0/8.6-verified this genuinely errors ("can't read
    // \"myf\": no such variable"), so it must still warn.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc real_worker {fvar nvar script} {\n    upvar 1 $fvar f\n    upvar 1 $nvar n\n    set f 1\n    set n 2\n    uplevel 1 $script\n}\nproc unrelated_wrapper {a b c} {\n    real_worker x y $c\n}\nunrelated_wrapper myf myn {\n    puts \"f=$myf n=$myn\"\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// W307: a variable used in command position.

#[test]
fn w307_known_literal_non_command_fires() {
    // `cmd` resolves to the literal `foo` which is not a command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc p {} {\n    set cmd foo\n    $cmd bar\n}\n");
    assert!(has_code(&diags, "W307"), "{:?}", codes(&diags));
}

#[test]
fn w307_silent_for_opaque_dispatch_target() {
    // `$self` is an opaque parameter (a method-dispatch idiom); with no known
    // non-command literal value, W307 must not fire.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc p {self} {\n    $self configure -x 1\n}\n");
    assert!(!has_code(&diags, "W307"), "{:?}", codes(&diags));
}

// W220: dead store.

#[test]
fn w220_dead_store_fires() {
    // `x` is set, then overwritten before any read → the first store is dead.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc p {} {\n    set x 1\n    set x 2\n    return $x\n}\n",
    );
    assert!(has_code(&diags, "W220"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W220").contains(&1));
}

#[cfg(unix)]
#[test]
fn w220_requires_current_disk_evidence_for_an_absolute_source() {
    const CONTROL: &str = "proc peek {} {upvar 1 s v; puts $v}\n";
    const REBOUND: &str = "rename ::set ::original_set\n\
        proc ::set {name args} {\n\
            if {[llength $args] == 1} {puts [lindex $args 0]}\n\
            uplevel 1 [linsert $args 0 ::original_set $name]\n\
        }\n\
        proc peek {} {upvar 1 s v; puts $v}\n";

    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-c221-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos(),
    ));
    std::fs::create_dir_all(&root).expect("create workspace");
    let root = root.canonicalize().expect("canonical workspace");
    let library = root.join("lib.tcl");
    let main = root.join("main.tcl");
    std::fs::write(&library, CONTROL).expect("write ordinary library");
    let text = format!(
        "source {{{}}}\nproc p {{}} {{set s 1; set s 2; peek}}\np\n",
        library.display()
    );
    std::fs::write(&main, &text).expect("write main");

    let mut lsp = Lsp::at_workspace_root(&root);
    let main_uri = tower_lsp_server::ls_types::Uri::from_file_path(&main).expect("main URI");
    let lib_uri = tower_lsp_server::ls_types::Uri::from_file_path(&library).expect("library URI");
    let dead_first_store = |diags: &[Value]| {
        diags.iter().any(|diagnostic| {
            diagnostic.get("code").and_then(Value::as_str) == Some("W220")
                && diagnostic
                    .pointer("/range/start/line")
                    .and_then(Value::as_u64)
                    == Some(1)
                && diagnostic
                    .pointer("/range/start/character")
                    .and_then(Value::as_u64)
                    == Some(15)
        })
    };
    let timeout = Duration::from_secs(20);
    lsp.open_document(main_uri.as_str(), &text);
    lsp.await_diagnostics_settled(main_uri.as_str(), timeout, dead_first_store);

    // A differing unsaved buffer cannot certify the disk source or leave a
    // proof attached to a stale project revision.
    lsp.open_document(lib_uri.as_str(), REBOUND);
    lsp.await_diagnostics_settled(main_uri.as_str(), timeout, |diags| !dead_first_store(diags));
    lsp.replace_document(lib_uri.as_str(), 2, CONTROL);
    lsp.await_diagnostics_settled(main_uri.as_str(), timeout, dead_first_store);

    // A disk edit must also revoke proof when the live buffer stays unchanged.
    std::fs::write(&library, REBOUND).expect("write rebound library");
    lsp.notify(
        "workspace/didChangeWatchedFiles",
        serde_json::json!({ "changes": [{ "uri": lib_uri.as_str(), "type": 2 }] }),
    );
    lsp.await_diagnostics_settled(main_uri.as_str(), timeout, |diags| !dead_first_store(diags));

    std::fs::write(&library, CONTROL).expect("restore ordinary library");
    lsp.notify(
        "workspace/didChangeWatchedFiles",
        serde_json::json!({ "changes": [{ "uri": lib_uri.as_str(), "type": 2 }] }),
    );
    lsp.await_diagnostics_settled(main_uri.as_str(), timeout, dead_first_store);

    // A workspace driver can make the dead store observable before it
    // executes the otherwise clean main script in the same interpreter.
    let driver = root.join("driver.tcl");
    let driver_uri = tower_lsp_server::ls_types::Uri::from_file_path(&driver).expect("driver URI");
    let source = format!("source {{{}}}", main.display());
    for invocation in [
        &source,
        &format!("list [{source}]"),
        &format!("if {{(\"x {{[{source}]}}\") ne \"\"}} {{}}"),
        &format!("proc run {{}} {{{source}}}; run"),
        &format!(
            "interp alias {{}} enter {{}} source; enter {{{}}}",
            main.display()
        ),
        &format!("set script {{{source}}}; eval $script"),
    ] {
        std::fs::write(
            &driver,
            format!(
                "proc ::observe {{command operation}} {{puts $command}}\n\
                 trace add execution ::set enter ::observe\n{invocation}\n"
            ),
        )
        .expect("write driver");
        lsp.notify(
            "workspace/didChangeWatchedFiles",
            serde_json::json!({ "changes": [{ "uri": driver_uri.as_str(), "type": 1 }] }),
        );
        lsp.await_diagnostics_settled(main_uri.as_str(), timeout, |diags| !dead_first_store(diags));

        std::fs::remove_file(&driver).expect("delete driver");
        lsp.notify(
            "workspace/didChangeWatchedFiles",
            serde_json::json!({ "changes": [{ "uri": driver_uri.as_str(), "type": 3 }] }),
        );
        lsp.await_diagnostics_settled(main_uri.as_str(), timeout, dead_first_store);
    }
    drop(lsp);
    std::fs::remove_dir_all(root).expect("remove workspace");
}

#[test]
fn w220_silent_when_value_is_read_between() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set x 1\n    puts $x\n    set x 2\n    return $x\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W220"));
}

#[test]
fn w220_silent_for_command_name_read_nested_in_dict_for_if() {
    // `$x` is read as the command name of `$x a $key`, nested inside
    // `if {$value}` inside `dict for`. `dict for` bodies are lowered into
    // real CFG blocks, so this read is visible and `set x set` does not
    // false-fire W220.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc demo {} {\n    set x set\n    set d [dict create a true b false c true]\n    dict for {key value} $d {\n        if {$value} {\n            $x a $key\n        }\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W220"), "{:?}", codes(&diags));
    assert!(!has_code(&diags, "W211"), "{:?}", codes(&diags));
}

#[test]
fn w220_dead_store_inside_dict_for_body_fires() {
    // A dead store *inside* a `dict for` body is a real W220, since the
    // body is lowered into real CFG blocks rather than treated as opaque.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc demo {d} {\n    dict for {k v} $d {\n        set tmp 1\n        set tmp 2\n        puts $tmp\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W220"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W220").contains(&2));
}

// A value word's embedded `{…}` run that survives, as ordinary literal
// content, inside a double-quoted or bareword-concatenated source word,
// must not hide the `$var` substitutions inside it from W220. The tcllib
// idiom is `modules/htmlparse/htmlparse.tcl`'s `eval "$cmd {$vroot} {} {}
// \{$html\}"`. tclsh 9.0/8.6 confirm `{$vroot}` here is an ordinary
// substitution, exactly like the bare `$cmd` beside it.

#[test]
fn w220_silent_for_a_var_wrapped_in_braces_inside_a_double_quoted_value_923_idx125() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc demo {} {\n    set a AA\n    set b BB\n    set c CC\n    set s \"prefix {$a} suffix $b $c\"\n    puts $s\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W220"), "{:?}", codes(&diags));
}

#[test]
fn w220_still_fires_for_a_genuinely_brace_quoted_value_923_idx125() {
    // TN — the whole value is brace-quoted (`{$a}` as ONE word, not
    // embedded inside a larger double-quoted string): Tcl performs zero
    // substitution on it at all (tclsh9.0/8.6-verified `set s {$a}` stores
    // the literal two characters `$a`), so `a` is genuinely never read and
    // must still warn.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc demo {} {\n    set a 1\n    set s {$a}\n    puts $s\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W220"), "{:?}", codes(&diags));
}

// `itcl::class` / `snit::widget` / `snit::type` / `snit::widgetadaptor`
// bodies carry the registry's `body_kind: Structural` classification, the
// same as `oo::class`, so their body argument is excluded as a separate
// definition scope rather than scanned as ordinary value text. Without
// that classification, the class/method body's own nested braces are
// mis-read as a single non-substituting brace-quoted word, which swallows
// every `$this` / instance-variable reference along with it.

#[test]
fn w210_silent_for_this_and_instance_vars_in_an_itcl_method_body_923_idx125() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "itcl::class C {\n    variable handler\n    common registry\n    method run {} {\n        $this configure\n        $handler process\n        return $registry\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
}

#[test]
fn w210_silent_for_self_and_instance_vars_in_a_snit_widget_method_body_923_idx125() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "snit::widget mywidget {\n    variable helper\n    component inner\n    method draw {} {\n        $self configure -bg white\n        $inner render\n        $helper compute\n        return $win\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
}

#[test]
fn uplevel_issue_837_body_is_silent_through_server() {
    // The recursed `uplevel` body is clean Tcl and must produce no
    // diagnostics through the packaged server.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc forgetXyce {} {\n    uplevel 1 {foreach nameSpc [namespace children ::Foo] {\n        namespace forget ${nameSpc}::*\n    }}\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        diags.is_empty(),
        "issue #837 repro must be silent: {:?}",
        codes(&diags)
    );
}

#[test]
fn uplevel_unbraced_substituted_body_fires_w105_through_server() {
    // Now that `uplevel`'s body is registry-known, an unbraced substituted body
    // fires W105 end-to-end, exactly as `eval` does — guiding the user to brace it.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    uplevel 1 \"puts $x\"\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W105"), "{:?}", codes(&diags));
}

// Clean code stays clean (cross-family negative control).

#[test]
fn clean_dataflow_has_no_diagnostics() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {x} {\n    set d [dict create a 1]\n    if {[dict exists $d a]} {\n        return [dict get $d a]\n    }\n    return $x\n}\n";
    assert!(lsp.open_ready(&uri, src).is_empty());
}

// FP-STY-12: `${var}(idx)` in a varname position is the indirect-array-element
// idiom (`var` holds the array name), not a broken `$var(idx)` — so neither
// W216 nor W212 fire through the server pipeline. A value-position `${arr}(x)`
// still fires W216.

#[test]
fn set_indirect_array_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set token ::http::1\nset ${token}(status) eof\n");
    assert!(!has_code(&diags, "W216"), "{:?}", codes(&diags));
    assert!(!has_code(&diags, "W212"), "{:?}", codes(&diags));
}

#[test]
fn info_exists_indirect_array_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "info exists ${token}(-pipeline)\n");
    assert!(!has_code(&diags, "W216"));
    assert!(!has_code(&diags, "W212"));
}

#[test]
fn unset_and_vwait_indirect_array_silent() {
    for src in ["unset ${tok}(socketcoro)\n", "vwait ${token}(status)\n"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        assert!(!has_code(&lsp.open_ready(&uri, src), "W216"), "{src:?}");
    }
}

/// A literal element no write made is read before it is set although
/// another element of its array is set; one a whole-array write may have
/// made is not (#2374).
#[test]
fn element_no_write_made_is_read_before_set() {
    for (source, expected) in [
        (
            "proc p {} {\n    set a(k) 1\n    if {[info exists a(k)]} { puts $a(j) }\n}\n",
            BTreeSet::from([2]),
        ),
        (
            "proc p {} {\n    array set a {j 1}\n    set a(k) 1\n    puts $a(j)\n}\n",
            BTreeSet::new(),
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let diags = lsp.open_ready(&unique_uri("tcl"), source);
        assert_eq!(on_line(&diags, "W210"), expected, "{source}: {diags:?}");
    }
}

#[test]
fn value_position_still_fires_w216() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "puts ${arr}(x)\n");
    assert!(has_code(&diags, "W216"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W216").contains(&0));
}

#[test]
fn bare_dollar_name_still_fires_w212() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(&lsp.open_ready(&uri, "set $x v\n"), "W212"));
}

// FP-STY-13: redefining an overridable Tcl *library* proc (`unknown`,
// `history`, `auto_*` …) is not shadowing a C built-in — no W113. Redefining a
// genuine built-in (`set`/`clock`) still fires.

#[test]
fn unknown_override_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(!has_code(
        &lsp.open_ready(&uri, "proc unknown args { return }\n"),
        "W113"
    ));
}

#[test]
fn library_procs_silent() {
    for name in ["history", "auto_execok", "tcl_findLibrary", "pkg_mkIndex"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!("proc {name} {{args}} {{ return }}\n");
        assert!(!has_code(&lsp.open_ready(&uri, &src), "W113"), "{name}");
    }
}

#[test]
fn c_builtin_override_still_fires() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(
        &lsp.open_ready(&uri, "proc set {a b} { return }\n"),
        "W113"
    ));
}

#[test]
fn non_bytecompiled_c_command_still_fires() {
    // clock/after/socket/glob are C commands (not byte-compiled) but must still
    // fire — the library-proc exemption must not over-reach.
    for name in ["clock", "after", "socket", "glob"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!("proc {name} {{a}} {{ return }}\n");
        assert!(has_code(&lsp.open_ready(&uri, &src), "W113"), "{name}");
    }
}

// FP-STY-14: a body argument that is a single bare variable substitution
// (`eval $cmd`, `$state(-command)`, `after 0 $coroName`) is a script-valued
// reference, not an inline block — no W105 through the server pipeline. A
// quoted/composite interpolated body still fires.

#[test]
fn eval_single_var_body_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(!has_code(&lsp.open_ready(&uri, "eval $cmd\n"), "W105"));
}

#[test]
fn callback_dispatch_body_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval :: $state(-command) $token\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W105"));
}

// #2288 / C13: a leading `+` appends a Tk binding only where the registry
// declares it. `eval` substitutes `+[build]`'s result a second time.

#[test]
fn eval_plus_command_body_fires_w105() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc build {} { return {puts $secret} }\neval +[build]\n";
    let diags = lsp.open_ready(&uri, src);
    assert_eq!(
        on_line(&diags, "W105"),
        BTreeSet::from([1]),
        "{:?}",
        codes(&diags)
    );
}

#[test]
fn w105_reaches_a_body_inside_a_command_substitution() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc a {x} {\n\
               set s [eval \"puts $x\"]\n\
               set ok [eval [list puts $x]]\n\
               return $s$ok\n\
               }\n";
    let diags = lsp.open_ready(&uri, src);
    assert_eq!(
        on_line(&diags, "W105"),
        BTreeSet::from([1]),
        "{:?}",
        codes(&diags)
    );
}

#[test]
fn w105_reaches_hook_owned_bodies() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc a {x} {\n\
               proc p {} \"puts $x\"\n\
               catch \"puts $x\"\n\
               foreach i $x {puts $i}\n\
               }\n";
    let diags = lsp.open_ready(&uri, src);
    assert_eq!(
        on_line(&diags, "W105"),
        BTreeSet::from([1, 2]),
        "{:?}",
        codes(&diags)
    );
}

#[test]
fn tk_additive_bindings_stay_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "package require Tk\n\
               proc go {w} {\n\
               bind $w <Destroy> +[list [self] destroy]\n\
               canvas .c\n\
               .c bind item <Button-1> +[list clicked $w]\n\
               text .t\n\
               .t tag bind sel <Key> +[list typed $w]\n\
               }\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W105"), "{:?}", codes(&diags));
}

#[test]
fn execution_trace_callback_exact_arities_reach_lsp_diagnostics() {
    let mut lsp = Lsp::with_config(serde_json::json!({
        "features": { "linkedEditingRange": true, "crossFileResolution": true }
    }));
    let uri = unique_uri("tcl");
    let source = "proc target {} {}\n\
                  proc enterOk {command op} {}\n\
                  proc leaveOk {command code result op} {}\n\
                  proc enterWrong {command code result op} {}\n\
                  proc leaveWrong {command op} {}\n\
                  trace add execution target enter enterOk\n\
                  trace add execution target leave leaveOk\n\
                  trace add execution target enter enterWrong\n\
                  trace add execution target leave leaveWrong\n";
    lsp.open_ready(&uri, source);
    let diagnostics = lsp.pull_diagnostics(&uri);
    assert_eq!(on_line(&diagnostics, "E002"), BTreeSet::from([7]));
    assert_eq!(on_line(&diagnostics, "E003"), BTreeSet::from([8]));
}

#[test]
fn mixed_execution_trace_accepts_defaulted_and_variadic_callbacks() {
    let mut lsp = Lsp::with_config(serde_json::json!({
        "features": { "linkedEditingRange": true, "crossFileResolution": true }
    }));
    let uri = unique_uri("tcl");
    let source = "proc target {} {}\n\
                  proc fixedThree {a b c} {}\n\
                  proc defaulted {a b {c default} {d default}} {}\n\
                  proc variadic {a b args} {}\n\
                  trace add execution target {enter leave} fixedThree\n\
                  trace add execution target {enter leave} defaulted\n\
                  trace add execution target {enter leave} variadic\n";
    lsp.open_ready(&uri, source);
    let diagnostics = lsp.pull_diagnostics(&uri);
    assert_eq!(on_line(&diagnostics, "E002"), BTreeSet::from([4]));
    assert!(on_line(&diagnostics, "E003").is_empty(), "{diagnostics:?}");
    assert!(on_line(&diagnostics, "E005").is_empty(), "{diagnostics:?}");
}

#[test]
fn execution_trace_dynamic_and_malformed_operation_lists_abstain_end_to_end() {
    let mut lsp = Lsp::with_config(serde_json::json!({
        "features": { "linkedEditingRange": true, "crossFileResolution": true }
    }));
    let uri = unique_uri("tcl");
    let source = "proc target {} {}\n\
                  proc fixedThree {a b c} {}\n\
                  set operations {enter leave}\n\
                  trace add execution target $operations fixedThree\n\
                  trace add execution target \"{enter\" fixedThree\n";
    lsp.open_ready(&uri, source);
    let diagnostics = lsp.pull_diagnostics(&uri);
    for code in ["E002", "E003", "E005"] {
        assert!(
            on_line(&diagnostics, code).is_empty(),
            "{code} must abstain for unproved operation lists: {diagnostics:?}"
        );
    }
}

#[test]
fn after_and_dynamic_proc_silent() {
    for src in ["after 0 $coroName\n", "proc $fakeName $arglist $body\n"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        assert!(!has_code(&lsp.open_ready(&uri, src), "W105"), "{src:?}");
    }
}

#[test]
fn quoted_interpolated_body_still_fires() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "eval \"do $script\"\n");
    assert!(has_code(&diags, "W105"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W105").contains(&0));
}

#[test]
fn composite_body_still_fires() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(&lsp.open_ready(&uri, "eval $cmd$args\n"), "W105"));
}

// FP-STY-15: a `$` immediately before a closing `"` (the regex end-anchor
// `"^foo$"` / `"\n$"`) is literal — the lexer must not merge the quoted word
// with the next, so no E002/E205 and no spurious W306. A live `$bar` in a quoted
// pattern still fires W306.

#[test]
fn regsub_end_anchor_no_errors() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "regsub \"\\n$\" $msg \"\" out\n");
    let cs = codes(&diags);
    assert!(!cs.contains("E002"), "{cs:?}");
    assert!(!cs.contains("E205"), "{cs:?}");
    assert!(!cs.contains("W306"), "{cs:?}");
}

#[test]
fn string_match_end_anchor_no_arity() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(!has_code(
        &lsp.open_ready(&uri, "string match \"abc$\" $x\n"),
        "E002"
    ));
}

#[test]
fn regex_end_anchor_no_w306() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(!has_code(
        &lsp.open_ready(&uri, "regexp -- \"^foo$\" $text\n"),
        "W306"
    ));
}

#[test]
fn live_var_in_quoted_pattern_still_fires() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(has_code(
        &lsp.open_ready(&uri, "regexp -- \"^foo$bar\" $text\n"),
        "W306"
    ));
}

#[test]
fn quoted_pure_var_pattern_no_w306() {
    // `"$pattern"` is byte-for-byte identical at runtime to the bare
    // `$pattern` parameterised-pattern idiom (the quotes group nothing) — the
    // canonical form, not a foot-gun. No W306.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(!has_code(
        &lsp.open_ready(&uri, "regexp -- \"$pattern\" $text\n"),
        "W306"
    ));
}

// W210 read-before-set, control-flow modelling family.

// Tailcall ends straight-line flow (FP-RBS-13).

#[test]
fn tailcall_terminated_branch_silent() {
    // `tailcall g` returns from the proc, so `return $result` is reached only
    // via the else branch where `result` is set.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {cond} {\n    if {$cond} {\n        tailcall g\n    } else {\n        set result 1\n    }\n    return $result\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn non_terminating_branch_still_fires() {
    // Replace the tailcall with a completing command → `result` is maybe-unset
    // on the then-path, so W210 must fire.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {cond} {\n    if {$cond} {\n        puts hi\n    } else {\n        set result 1\n    }\n    return $result\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W210"), "{:?}", codes(&diags));
}

// A non-empty-literal foreach runs its body (FP-RBS-17).

#[test]
fn foreach_non_empty_literal_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    foreach x {1 2 3} { set y $x }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn foreach_empty_literal_still_fires() {
    // An empty literal never runs the body → `y` is unset.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    foreach x {} { set y $x }\n    puts $y\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

/// An empty literal never binds the loop variable either (#2441); one bound
/// before the loop keeps its value.
#[test]
fn foreach_empty_literal_leaves_its_variable_unset() {
    for (source, expected) in [
        (
            "proc f {} {\n    foreach x {} {}\n    if {[info exists x]} { puts yes }\n    puts $x\n}\n\
             foreach y {} {}\nputs $y\n",
            BTreeSet::from([3, 6]),
        ),
        (
            "proc f {} {\n    set x 1\n    foreach x {} {}\n    puts $x\n}\n",
            BTreeSet::new(),
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let diags = lsp.open_ready(&unique_uri("tcl"), source);
        assert_eq!(on_line(&diags, "W210"), expected, "{source}: {diags:?}");
    }
}

// A for whose condition is true on entry runs its body (FP-RBS-18).

#[test]
fn for_true_on_entry_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    for {set i 0} {$i < 3} {incr i} { set y $i }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn for_false_on_entry_still_fires() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    for {set i 5} {$i < 3} {incr i} { set y $i }\n    puts $y\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// while 1 only exits via break, where the var is set (FP-RBS-16).

#[test]
fn while1_break_set_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    while 1 { set y 1; break }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn normal_while_body_defined_silent() {
    // FP-RBS-19: a non-constant `while` may run zero times, but its body
    // unconditionally sets `y`, so a read after the loop is defined whenever the
    // loop ran. Matching C Tcl (which errors only when the condition is false on
    // entry at runtime), we assume a may-run loop runs — no W210.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {n} {\n    while {$n > 0} { set y 1; incr n -1 }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn foreach_accumulator_after_loop_silent() {
    // FP-RBS-19: a `lappend` accumulator built inside a dynamic multi-group
    // `foreach`, read after the loop. The body defines the accumulators on
    // every iteration, so the after-loop reads are not read-before-set.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set data [getDataDict]\n\
        foreach time [dict get $data time] vout [dict get $data osc_out] {\n\
        \x20   lappend timeVout [list $time $vout]\n\
        }\n\
        puts $timeVout\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn foreach_empty_literal_after_loop_still_fires() {
    // TP control: a provably-empty literal list runs zero times, so tclsh always
    // errors — the after-loop read must keep firing.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    foreach x {} { lappend acc $x }\n    puts $acc\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn loop_merge_after_unseen_call_silent() {
    // #2335: `foo`, a command the file does not define, may set the global
    // `g`, so the loop header's entry operand may be bound: a read inside the
    // loop is no read before set. Without the call it is one.
    let mut lsp = Lsp::tcl();
    let body = "while {1} {\n    puts $g\n    if {$g == 1} break\n    set g 1\n}\n";
    let uri = unique_uri("tcl");
    assert!(!has_code(
        &lsp.open_ready(&uri, &format!("foo\n{body}")),
        "W210"
    ));
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, body);
    assert_eq!(
        on_line(&diags, "W210"),
        BTreeSet::from([1]),
        "{:?}",
        codes(&diags)
    );
}

// An opaque switch whose every arm exits is a terminator (FP-RBS-15).

#[test]
fn all_arms_return_makes_trailing_read_unreachable() {
    // Every arm returns, so `puts $y` is unreachable dead code → no W210.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {x} {\n    switch -glob -- $x { a* { return 1 } default { return 2 } }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn no_default_switch_falls_through_fires() {
    // Without a `default` an unmatched subject falls through to the read, so the
    // switch is not a terminator and `y` is maybe-unset.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {x} {\n    switch -glob -- $x { a* { return 1 } b* { return 2 } }\n    puts $y\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// -- opaque switch must-define excludes non-completing arms (FP-RBS-14) --

#[test]
fn returning_arm_excluded_from_must_define() {
    // The `a*` arm returns before reaching `puts $y`; the only path that does
    // (default) sets `y` → definitely defined, no W210.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {x} {\n    switch -glob -- $x { a* { return 0 } default { set y 2 } }\n    puts $y\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn break_arm_escaping_loop_still_fires() {
    // `break`/`continue` are loop-jumps, not proc-exits, so a break arm does
    // NOT define the other arm's var on the path that escapes the loop —
    // `y` is maybe-unset, W210 must fire.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    foreach x {a} { switch -glob -- $x { a* { break } default { set y 1 } } }\n    puts $y\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// `when` is an iRules-only builtin. Under plain Tcl it is an unknown
// would-be user command whose braced argument is opaque *data*, not a handler
// script — so its body must not be analysed.

#[test]
fn when_body_not_analysed_under_plain_tcl() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // Opened with the *versioned* `tcl8.6` language id, which is a deliberate
    // editor choice and outranks detection. The bare `tcl` id every editor
    // sends for a `.tcl` buffer defers to the shared detector, and a
    // `when EVENT {` handler is one of its iRules content signatures — so
    // this source would otherwise be analysed as an iRule, which is not the
    // case under test.
    let diags = lsp.open_ready_lang(
        &uri,
        "when HTTP_REQUEST {\n    boguscmd $undefvar\n}\n",
        "tcl8.6",
    );
    // `when` itself is unknown under Tcl, but the opaque body must not be
    // recursed into: no W123 naming the body command, no W210 on its var.
    let body_w123: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W123") && message(d).contains("boguscmd"))
        .collect();
    assert!(body_w123.is_empty(), "{diags:?}");
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
}

// I230 (always-true/false condition; alternate branch unreachable) folds
// `==`/`!=` on string operands, matching Tcl's polymorphic compare
// (`expr {"foo" == "foo"}` -> 1), the same as the `eq`/`ne` spelling.

#[test]
fn double_equals_string_condition_folds() {
    for op in ["==", "eq"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!("set x foo\nif {{$x {op} \"foo\"}} {{ puts hi }}\n");
        assert!(has_code(&lsp.open_ready(&uri, &src), "I230"), "{op}");
    }
}

#[test]
fn bang_equals_string_condition_folds() {
    for op in ["!=", "ne"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!("set x foo\nif {{$x {op} \"foo\"}} {{ puts hi }}\n");
        assert!(has_code(&lsp.open_ready(&uri, &src), "I230"), "{op}");
    }
}

// A method callee reached via `my` can be invisible to the caller's upvar
// context, so its `upvar 1 $refvar ref` caller-frame definition must not be
// treated as a no-op — `[info exists ref]` in the calling method must not
// fold to always-false. tclsh 9.0.4 / 8.6.14: after `my Reference? $lookup
// ref` returns true the guard is 1; on a miss, 0 — live code, so the fold
// must abstain.

#[test]
fn info_exists_after_my_dispatch_to_an_upvar_sibling_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Formatter {\n    method Reference? {lookup refvar} {\n        upvar 1 $refvar ref\n        if {$lookup eq \"x\"} { set ref 1; return 1 }\n        return 0\n    }\n    method ResolvableReference? {lookup} {\n        my Reference? $lookup ref\n        if {[info exists ref]} { puts hi }\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "an upvar-defined local across a `my` dispatch must not fold: {:?}",
        codes(&diags)
    );
}

/// Rooted helper identities do not close the runtime object's method surface.
/// Tcl 9.0.4: an `oo::objdefine` replacement of helper can upvar-define zzz in
/// m, changing info exists from 0 to 1 without changing this class body.
#[test]
fn info_exists_after_runtime_selected_object_dispatch_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create C {\n    method helper {} { ::return 1 }\n    method m {} {\n        [::oo::Helpers::self object] helper\n        ::if {[::info exists zzz]} { ::puts hi }\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "runtime method replacement must keep the existence query dynamic: {:?}",
        codes(&diags)
    );
}

/// A rooted registry command with no caller-frame effects retains precision.
#[test]
fn info_exists_still_fires_i230_after_safe_rooted_command_in_method() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create C {\n    method m {} {\n        ::string length value\n        ::if {[::info exists zzz]} { ::puts hi }\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "I230"), "{:?}", codes(&diags));
}

// `setter`'s `uplevel #0 {set x 99}` needs no `global` declaration, so an
// interprocedural summary that misses this global-frame write would let
// O102 rewrite `puts $x` to `puts 5`, where tclsh 9.0.3/9.0.4 prints 99.
// O102 is in the `constant_folding` category, outside the default
// `readability` profile, so the test opts into the `standard` profile.

#[test]
fn o102_does_not_forward_a_global_across_a_callees_uplevel_hash_zero_write() {
    let mut lsp = Lsp::with_config(serde_json::json!({ "optimiser": { "profile": "standard" } }));
    let uri = unique_uri("tcl");
    let src = "proc setter {} {\n    uplevel #0 {\n        set x 99\n    }\n}\nset x 5\nsetter\nputs $x\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "O102"),
        "the callee's `uplevel #0` write makes the forward unsound: {:?}",
        codes(&diags)
    );
}

/// TN control for the global-frame effect summary: a callee whose
/// `uplevel #0` script writes no variable has no global effect, so the
/// caller's constant still forwards (tclsh 9.0.4: prints `hi` then `5`).
#[test]
fn o102_still_fires_when_the_callees_uplevel_hash_zero_writes_nothing() {
    let mut lsp = Lsp::with_config(serde_json::json!({ "optimiser": { "profile": "standard" } }));
    let uri = unique_uri("tcl");
    let src = "proc shout {} {\n    uplevel #0 [list puts hi]\n}\nset x 5\nshout\nputs $x\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        has_code(&diags, "O102"),
        "a non-writing global-frame script must not block forwarding: {:?}",
        codes(&diags)
    );
}

/// Open `src` and wait for the publish its project evidence settles on.
///
/// A file seeds no parameter from its own call sites until the server hands
/// it the project's (#2134), and that evidence lands on a later publish than
/// the file's first, so a verdict that rests on the seed waits for it.
fn open_until_seeded(
    lsp: &mut Lsp,
    uri: &str,
    src: &str,
    seeded: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    lsp.open_document(uri, src);
    lsp.await_diagnostics_settled(uri, Duration::from_secs(20), seeded)
}

// A genuinely alternating parity check must not fold to
// "Condition '$count & 1' is always false". The interprocedural param-constant seed
// (`params_constants_from_call_sites`) must not trust a proc's parameter as
// a compile-time literal when a call site it cannot resolve exists — for
// example a namespaced proc's own bare-name recursive self-call, which a
// namespace-blind lookup would miss. Missing that call site (whose argument
// necessarily varies) would leave only the one external caller's literal
// `0` and fold `$count & 1` to a fixed `false`. See `compilation_unit.rs`'s
// `collect_call_site_constants` / `params_constants_from_call_sites`; the
// same hazard applies to a call site embedded inside a `catch` / `uplevel`
// body's `ArgRole::Body` argument.

#[test]
fn namespaced_recursive_proc_parity_check_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::graph {\n    proc dfs {count} {\n        if {$count & 1} {\n            set parity odd\n        } else {\n            set parity even\n        }\n        if {$count < 3} {\n            dfs [expr {$count + 1}]\n        }\n    }\n}\n::graph::dfs 0\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "recursive parity check on `count` must not fold: {:?}",
        codes(&diags)
    );
}

#[test]
fn call_site_hidden_inside_catch_body_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc is_even {n} {\n    if {$n % 2 == 0} { return 1 } else { return 0 }\n}\nproc main {} {\n    is_even 3\n    catch { is_even 4 }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "is_even is called with both 3 and 4 (the latter inside catch): {:?}",
        codes(&diags)
    );
}

/// TP control: the interprocedural seed must still fire I230 for a
/// genuinely proc-call-invariant parameter — two callers passing the
/// identical literal to a private helper.
#[test]
fn two_callers_with_uniform_literal_still_fires_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // The top level calls both callers: only a procedure code in the program
    // enters is seeded (#2522).
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }\n}\nproc caller1 {} { helper prod }\nproc caller2 {} { helper prod }\ncaller1\ncaller2\n";
    let diags = open_until_seeded(&mut lsp, &uri, src, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "two callers passing the identical literal should still fold: {:?}",
        codes(&diags)
    );
}

// The interprocedural seed above must account for a call dispatched
// through a variable (`set cmd helper; $cmd dev`), not just literal
// command words — otherwise such a call counts neither for nor against any
// proc's parameters, even when it demonstrably reaches one the scan
// already seeded from its literal call sites. The scan resolves a dispatch
// by value (`unit_scope.rs`): an enumerable one becomes an ordinary call
// site for each name it can hold, and an unenumerable one withdraws every
// seed in the module.

#[test]
fn dynamic_dispatch_with_a_differing_literal_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }\n}\nhelper prod\nhelper prod\nset cmd helper\n$cmd dev\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "`$cmd dev` also reaches helper, with a differing literal: {:?}",
        codes(&diags)
    );
}

/// TP control: the same dispatch passing the *same* literal every other
/// caller does must still fold — the fix resolves the dispatch rather than
/// blanket-disqualifying the module.
#[test]
fn dynamic_dispatch_agreeing_on_the_literal_still_fires_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }\n}\nhelper prod\nhelper prod\nset cmd helper\n$cmd prod\n";
    let diags = open_until_seeded(&mut lsp, &uri, src, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "every caller — dispatched or not — passes \"prod\": {:?}",
        codes(&diags)
    );
}

/// TP control: a dispatch that provably names a *different* proc must leave
/// an unrelated proc's fold alone.
#[test]
fn dynamic_dispatch_to_a_different_proc_still_fires_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }\n}\nproc other {a} { return $a }\nhelper prod\nhelper prod\nset cmd other\n$cmd dev\n";
    let diags = open_until_seeded(&mut lsp, &uri, src, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "the dispatch provably names `other`, never `helper`: {:?}",
        codes(&diags)
    );
}

#[test]
fn unenumerable_dynamic_dispatch_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set x 1 } else { set x 2 }\n}\nhelper prod\nhelper prod\nset cmd [gets stdin]\n$cmd dev\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "a dispatch whose target cannot be enumerated may reach helper: {:?}",
        codes(&diags)
    );
}

#[test]
fn command_prefix_callback_target_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc cmp {a b} {\n    if {$a eq \"x\"} { return -1 } else { return 1 }\n}\ncmp x x\ncmp x x\nlsort -command cmp {p q}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "`lsort -command cmp` invokes cmp with runtime-supplied arguments: {:?}",
        codes(&diags)
    );
}

// Tcl dispatches every unresolved command word to the module's own
// `unknown` handler, passing the word and that call's arguments — so the
// handler's *direct* callers are never its complete caller set, and a
// coincidentally-uniform set of them must not fold a condition that varies
// at runtime. tclsh 8.6/9.0 confirm: with `proc unknown {cmd args}` in
// scope, `bogus beta` runs the handler with `cmd` = `bogus`. The registry
// marks the handler with `Traits::UNRESOLVED_COMMAND_HANDLER`, so no
// compiler code spells the name.

#[test]
fn unresolved_word_reaching_the_unknown_handler_does_not_fire_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc unknown {cmd args} {\n    if {$cmd eq \"alpha\"} { return 1 } else { return 2 }\n}\nunknown alpha\nunknown alpha\nbogus beta\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "`bogus beta` also reaches unknown, with cmd = \"bogus\": {:?}",
        codes(&diags)
    );
}

/// End-to-end pair for the unit-level
/// `a_handler_never_seeds_even_when_every_visible_caller_agrees_1044`:
/// defining the handler is itself the unenumerable caller, so agreement
/// among the callers the scan can see proves nothing and no fold happens.
///
/// Tcl routes to the handler every word that resolves to nothing at the
/// instant of the call, and most of those (an autoloaded name, a name
/// another sourced file introduces, a name built by string arithmetic)
/// appear nowhere in the source for any scan to find, so "no unresolved
/// word in the file" does not mean "the direct callers are all of them".
///
/// tclsh8.6 confirms the seeded words are wrong in both directions: `Dog
/// new` after `oo::class create Dog` and `worker` after `coroutine worker
/// body` are recorded as dispatches yet never reach the handler, while a
/// `bogus beta` written before `proc unknown` is handled by the builtin
/// `::unknown` and errors.
#[test]
fn unknown_handler_never_fires_i230_even_with_agreeing_callers() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc unknown {cmd args} {\n    if {$cmd eq \"alpha\"} { return 1 } else { return 2 }\n}\nunknown alpha\nunknown alpha\nputs hi\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "I230"),
        "the handler's caller set is unenumerable, so it never seeds: {:?}",
        codes(&diags)
    );
}

/// TN control and the regression risk: a module with **no** handler is the
/// common case and must be entirely unaffected by the unresolved-word path.
#[test]
fn unresolved_word_without_an_unknown_handler_still_fires_i230() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // The top level calls both callers: only a procedure code in the program
    // enters is seeded (#2522).
    let src = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }\n}\nproc caller1 {} { helper prod }\nproc caller2 {} { helper prod }\ncaller1\ncaller2\nbogus beta\n";
    let diags = open_until_seeded(&mut lsp, &uri, src, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "with no handler defined, an unresolved word reaches nothing: {:?}",
        codes(&diags)
    );
}

// A plain library file with no `package provide`, `source`d by another file
// that calls its procs with a different literal, must not fold. `lib.tcl`
// sees only its own two `helper prod` callers, which on their own seed
// nothing (#2134). The project's call sites are threaded into the
// compilation unit (`tcl_lsp_db::project_call_site_evidence` →
// `SourceFile::external_call_sites` → `tcl_compiler::unit_scope`), so
// `main.tcl`'s `helper dev` retracts the fold.

/// The library file from the issue: no `package provide`, two agreeing
/// in-file callers.
const CROSS_FILE_LIB: &str = "proc helper {mode} {\n    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }\n}\nhelper prod\nhelper prod\n";

/// Also the standing proof that the project's call-site evidence is **not**
/// an opt-in refinement: this session leaves `tclLsp.features.
/// crossFileResolution` at its default (off), so gating the server's
/// evidence sync on that toggle would reinstate the unsound fold and fail
/// here.
#[test]
fn caller_in_a_sourcing_file_with_a_differing_literal_clears_i230() {
    let mut lsp = Lsp::tcl();
    let main_uri = unique_uri("tcl");
    let lib_uri = unique_uri("tcl");
    // Open the caller first so it is already in the project when the library
    // is analysed — the same ordering a workspace scan produces.
    lsp.open_ready(&main_uri, "source lib.tcl\nhelper dev\n");
    lsp.open_document(&lib_uri, CROSS_FILE_LIB);
    // The cross-file retraction lands on a *later* publish than the library's
    // own first result: the project's call-site evidence is refreshed after
    // publishing, not in front of it (putting it in front delayed the
    // semantic-token enrichment tier on a large document). Wait for the
    // converged state rather than the first publish.
    let diags = lsp.await_diagnostics_settled(&lib_uri, Duration::from_secs(20), |d| {
        !d.is_empty() && !has_code(d, "I230")
    });
    assert!(
        !has_code(&diags, "I230"),
        "helper is called with \"dev\" from the sourcing file; must not fold: {:?}",
        codes(&diags)
    );
}

/// TP control: with every project caller agreeing on the literal the seed is
/// sound and I230 still fires — the fix must not disable the mechanism.
#[test]
fn caller_in_another_file_agreeing_on_the_literal_still_fires_i230() {
    let mut lsp = Lsp::tcl();
    let main_uri = unique_uri("tcl");
    let lib_uri = unique_uri("tcl");
    lsp.open_ready(&main_uri, "source lib.tcl\nhelper prod\n");
    let diags = open_until_seeded(&mut lsp, &lib_uri, CROSS_FILE_LIB, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "every caller in the project passes \"prod\": {:?}",
        codes(&diags)
    );
}

/// TN control: a project file that never calls into the library contributes
/// no evidence and must not disturb a sound fold.
#[test]
fn unrelated_project_file_does_not_clear_i230() {
    let mut lsp = Lsp::tcl();
    let other_uri = unique_uri("tcl");
    let lib_uri = unique_uri("tcl");
    lsp.open_ready(&other_uri, "proc other {x} { return $x }\nother 1\n");
    let diags = open_until_seeded(&mut lsp, &lib_uri, CROSS_FILE_LIB, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "an unrelated file must not retract a sound fold: {:?}",
        codes(&diags)
    );
}

/// The other direction: the *sourcing* file's own proc is called back from
/// the file it sources. `main.tcl`'s two visible callers agree on `"prod"`,
/// but `lib.tcl` — whose script runs in the same interpreter — calls
/// `local dev`, so the fold must be retracted there too.
#[test]
fn callback_from_a_sourced_file_clears_i230_in_the_sourcing_file() {
    let mut lsp = Lsp::tcl();
    let lib_uri = unique_uri("tcl");
    let main_uri = unique_uri("tcl");
    lsp.open_ready(&lib_uri, "local dev\n");
    let src = "source lib.tcl\nproc local {mode} {\n    if {$mode eq \"prod\"} { set r 1 } else { set r 2 }\n}\nlocal prod\nlocal prod\n";
    lsp.open_document(&main_uri, src);
    let diags = lsp.await_diagnostics_settled(&main_uri, Duration::from_secs(20), |d| {
        !d.is_empty() && !has_code(d, "I230")
    });
    assert!(
        !has_code(&diags, "I230"),
        "the sourced script calls ::local with \"dev\": {:?}",
        codes(&diags)
    );
}

/// A workspace pools every file into one project, so an unrelated file that
/// happens to reuse a common proc name must not drag its call sites into
/// this one's evidence. The VS Code suite shares one workspace folder
/// across roughly 200 fixtures, so a second global `helper` (zero arity)
/// defined in an unrelated fixture must not suppress this control.
#[test]
fn an_unrelated_file_reusing_a_proc_name_does_not_clear_i230() {
    let mut lsp = Lsp::tcl();
    let unrelated_uri = unique_uri("tcl");
    let ctl_uri = unique_uri("tcl");
    lsp.open_ready(
        &unrelated_uri,
        "proc helper {} {}\nproc caller {} { helper }\n",
    );
    let diags = open_until_seeded(&mut lsp, &ctl_uri, CROSS_FILE_LIB, |d| has_code(d, "I230"));
    assert!(
        has_code(&diags, "I230"),
        "the unrelated file's own `helper` binds to its own definition: {:?}",
        codes(&diags)
    );
}

#[test]
fn fixing_the_source_clears_the_diagnostic() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "if $a {puts x}\n");
    assert!(has_code(&diags, "W100"));
    // Wrap the expression in braces via an incremental edit: `$a` -> `{$a}`.
    lsp.change_document(
        &uri,
        2,
        serde_json::json!([
            {
                "range": {
                    "start": { "line": 0, "character": 3 },
                    "end": { "line": 0, "character": 3 },
                },
                "text": "{",
            },
            {
                "range": {
                    "start": { "line": 0, "character": 6 },
                    "end": { "line": 0, "character": 6 },
                },
                "text": "}",
            },
        ]),
    );
    let cleared = lsp.await_diagnostics_version(&uri, Some(2), Duration::from_secs(30));
    assert!(!has_code(&cleared, "W100"));
}

#[test]
fn introducing_an_error_publishes_it() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    assert!(lsp.open_ready(&uri, "puts hello\n").is_empty());
    // Replace the whole line with an arity error.
    lsp.replace_document(&uri, 2, "set\n");
    let diags = lsp.await_diagnostics_version(&uri, Some(2), Duration::from_secs(30));
    assert!(has_code(&diags, "E002"));
}

// End-to-end coverage for three W210 soundness hazards, checked against
// real tclsh 9.0.3 as ground truth.

// Omitted-arg call-site constants are poisoned (interproc).

#[test]
fn omitted_default_arg_does_not_hide_read_before_set() {
    // `p` (slot 0 omitted → default `x == 0`) leaves `y` unset, so `puts $y` is
    // a real read-before-set; the literal `1` passed by `p 1` must not be bound
    // as a constant for `x`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {{x 0}} {\n    if {$x} {\n        set y 5\n    }\n    puts $y\n}\np\np 1\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(has_code(&diags, "W210"), "{:?}", codes(&diags));
    assert!(on_line(&diags, "W210").contains(&4));
}

#[test]
fn uniform_literal_arg_still_binds_silent() {
    // Every caller passes `1` at slot 0 → the constant binding holds, the
    // `if {$x}` body is provably taken, `y` is always set: stay silent.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc q {{x 0}} {\n    if {$x} {\n        set y 5\n    }\n    puts $y\n}\nq 1\nq 1\n";
    // The binding is the project's seed: I230 on `if {$x}` marks its arrival.
    let diags = open_until_seeded(&mut lsp, &uri, src, |d| has_code(d, "I230"));
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
}

// regexp `-expanded` is not unconditionally literal-safe.

#[test]
fn regexp_expanded_whitespace_pattern_silent() {
    // `-expanded` ignores unescaped whitespace, so `{a b}` matches the substring
    // `ab` and writes `v`; reading `v` must not fire W210.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc g {input} {\n    regexp -expanded {a b} $input v\n    puts $v\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn regexp_expanded_clean_literal_still_fires() {
    // A whitespace/`#`-free literal stays provably literal: `{x}` never matches
    // `X`, never writes `w` → reading `w` is read-before-set.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc g {} {\n    regexp -expanded {x} X w\n    puts $w\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// A try body throw keeps its handler exception edge.

#[test]
fn try_body_throw_keeps_handler_defs_silent() {
    // `x` is set before the only throw, so the handler always sees it (tclsh
    // prints `1`): stay silent.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {} {\n    try {\n        set x 1\n        error boom\n    } on error {} {\n        puts $x\n    }\n}\n";
    assert!(!has_code(&lsp.open_ready(&uri, src), "W210"));
}

#[test]
fn try_body_earlier_conditional_throw_fires() {
    // The handler is reachable from every throw point; `x` is unset on the
    // earlier `if {$c} {error a}` path, so the read is maybe-unset.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc f {c} {\n    try {\n        if {$c} { error a }\n        set x 1\n        error b\n    } on error {} {\n        puts $x\n    }\n}\n";
    assert!(has_code(&lsp.open_ready(&uri, src), "W210"));
}

// `CLASS create NAME` binds a command NAME.

#[test]
fn w307_silent_for_create_named_objects_iterated() {
    // Object commands are bound by `C create c1`, then iterated via
    // `foreach elem [list c1 l1 …]` and dispatched through `$elem`. The
    // created names are known commands, so W307 must not fire.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "\
C create c1 1 out 0 -c 1e-9
L create l1 1 out 0 -l 10e-6
C create c2 2 n002 0 -c 1e-9
foreach elem [list c1 l1 c2] {
    $elem actOnParam -set 1
}
";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W307"),
        "dispatch over created object names must not fire W307: {:?}",
        codes(&diags),
    );
}

#[test]
fn w123_silent_for_create_named_object_literal_dispatch() {
    // A known class's `create NAME` binds `NAME`; a literal `NAME method` call
    // is a real command, not an unknown (W123).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create C { method configure args {} }\nC create c1\nc1 configure -x 2\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !on_line(&diags, "W123").contains(&2),
        "`c1 configure` on line 2 must not be an unknown command: {:?}",
        codes(&diags),
    );
}

// `report::defstyle` scoped command environment.

#[test]
fn defstyle_body_scoped_commands_no_w123() {
    // The report configuration methods (top/data/columns/…) are scoped
    // commands inside the style script — no unknown-command diagnostic.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "::report::defstyle simpletable {} {\n\
               \x20   top set [split \"x\"]\n\
               \x20   data set [split \"y\"]\n\
               \x20   bottom enable\n\
               \x20   topdatasep enable\n\
               \x20   columns\n\
               }\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !has_code(&diags, "W123"),
        "no W123 in a valid style body: {diags:?}"
    );
}

#[test]
fn defstyle_body_typo_still_w123() {
    // A genuine typo inside the body is still an unknown command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "::report::defstyle st {} {\n    toop set x\n}\n");
    assert!(has_code(&diags, "W123"), "typo `toop` flagged: {diags:?}");
    assert!(
        diags.iter().any(|d| message(d).contains("toop")),
        "message names the typo: {diags:?}",
    );
}

#[test]
fn w123_call_chain_reaching_a_command_before_its_deletion_issue_1015() {
    // `inner` is never invoked at the top level — only `outer` is — but
    // `outer` calls `inner`, which calls `helper`, all before the `rename
    // helper {}`. tclsh 8.6/9.0 both run this clean (exit 0, no error), so
    // the analyser must not draw W123 on `helper`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc helper {} { return hi }\nproc inner {} { helper }\nproc outer {} { inner }\nouter\nrename helper {}\n",
    );
    assert!(
        !has_code(&diags, "W123"),
        "outer's top-level call reaches helper two bodies deep, before the rename: {diags:?}"
    );
}

#[test]
fn w123_unreached_mutual_recursion_cycle_still_flags_issue_1015() {
    // TP control for the same fix: neither cycle member is ever called, so
    // `helper` is genuinely unreachable before the rename and the call must
    // still be flagged — the reachability query must terminate on the
    // cycle, not treat it as proof of reachability.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc helper {} {}\nproc pingCaller {} { helper\n pongCaller }\nproc pongCaller {} { pingCaller }\nrename helper {}\n",
    );
    assert!(
        has_code(&diags, "W123"),
        "an unreached cycle proves nothing; helper is deleted: {diags:?}"
    );
}

#[test]
fn defstyle_bad_operation_is_w001() {
    // `top bogus` — unknown ensemble operation of a scoped command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "::report::defstyle st {} {\n    top bogus\n}\n");
    assert!(
        has_code(&diags, "W001"),
        "unknown scoped op → W001: {diags:?}"
    );
}

#[test]
fn report_object_methods_have_no_unknown_command() {
    // `report::report` binds `r`; `r <method>` resolves via the object class.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require report\n::report::report r 3\nr data set x\nr printmatrix m\n",
    );
    assert!(
        !has_code(&diags, "W123"),
        "report object methods resolve: {diags:?}"
    );
}

// A command a `tclIndex` on the configured `libraryPaths` auto-loads (the
// BLT/Rbc idiom: `Rbc_ZoomStack` / `Rbc_ActiveLegend`) must not be flagged
// "Unknown command" (W123), end-to-end against the packaged server, with
// `xcDiagnostics` left at its default (off). The package database resolves
// the command exactly as go-to-definition does; the diagnostic must agree.

/// Per-call counter so repeat runs don't collide on the temp dir.
static RBC_LIB_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[test]
fn autoload_library_command_not_unknown_issue_832() {
    use std::sync::atomic::Ordering;

    // A library dir with a `tclIndex` that auto-loads two global procs by bare
    // name — no `package require` needed, the exact shape from the issue.
    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-rbc-{}-{}",
        std::process::id(),
        RBC_LIB_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("rbc");
    std::fs::create_dir_all(&pkgdir).expect("mk rbc lib dir");
    std::fs::write(
        pkgdir.join("graph.tcl"),
        "proc Rbc_ActiveLegend {graph} {}\nproc Rbc_ZoomStack {graph args} {}\n",
    )
    .expect("write graph.tcl");
    std::fs::write(
        pkgdir.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n\
         set auto_index(Rbc_ZoomStack) [list source [file join $dir graph.tcl]]\n",
    )
    .expect("write tclIndex");

    // Point the server's auto_path (`libraryPaths`) at the library's parent dir;
    // `scan_path` descends into the `rbc/` subdir (C-Tcl auto_path rule) at
    // startup, so its `tclIndex` enters the package database.
    let mut lsp = Lsp::with_config(serde_json::json!({
        "features": { "linkedEditingRange": true },
        "libraryPaths": [ libdir.to_string_lossy() ],
    }));

    let uri = unique_uri("tcl");
    let src = "Rbc_ActiveLegend .g\nRbc_ZoomStack .g\n";
    lsp.open_document(&uri, src);

    // The package database is (re)built asynchronously at startup; poll the
    // deterministic pull path until it is live (W123 clears) or the deadline.
    let mut diags = lsp.pull_diagnostics(&uri);
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(15));
    while has_code(&diags, "W123") && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        diags = lsp.pull_diagnostics(&uri);
    }
    assert!(
        !has_code(&diags, "W123"),
        "auto_path library commands must not be W123 (#832), got: {:?}",
        codes(&diags),
    );

    // Control: a typo the `tclIndex` does not declare still fires W123 — the
    // database is loaded and the check is data-driven, not disabled wholesale.
    let typo = unique_uri("tcl");
    let tdiags = lsp.open_ready(&typo, "Rbc_ActveLegend .g\n");
    assert!(
        has_code(&tdiags, "W123"),
        "a command no index declares must still be W123, got: {:?}",
        codes(&tdiags),
    );

    let _ = std::fs::remove_dir_all(&libdir);
}

/// Per-call counter for the autoload go-to-definition fixture dir.
static AUTOLOAD_DEF_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[test]
fn autoload_library_command_go_to_definition_m8() {
    use std::sync::atomic::Ordering;

    // A library dir whose `tclIndex` auto-loads a global proc
    // `Rbc_ActiveLegend`, defined on line 0 of `graph.tcl`. The command is
    // defined nowhere in the open workspace, so go-to-definition must fall
    // through to the autoload tier (M8) and jump into the library file.
    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-autoload-def-{}-{}",
        std::process::id(),
        AUTOLOAD_DEF_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("rbc");
    std::fs::create_dir_all(&pkgdir).expect("mk lib dir");
    std::fs::write(
        pkgdir.join("graph.tcl"),
        "proc Rbc_ActiveLegend {graph} {}\nproc Rbc_ZoomStack {graph args} {}\n",
    )
    .expect("write graph.tcl");
    std::fs::write(
        pkgdir.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n\
         set auto_index(Rbc_ZoomStack) [list source [file join $dir graph.tcl]]\n",
    )
    .expect("write tclIndex");

    let mut lsp = Lsp::with_config(serde_json::json!({
        "libraryPaths": [ libdir.to_string_lossy() ],
    }));

    let uri = unique_uri("tcl");
    let src = "Rbc_ActiveLegend .g\n";
    lsp.open_document(&uri, src);

    // The package database loads asynchronously at startup; poll (via the W123
    // clearing on the pull path) until it is live, then go-to-definition.
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(15));
    let mut diags = lsp.pull_diagnostics(&uri);
    while has_code(&diags, "W123") && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        diags = lsp.pull_diagnostics(&uri);
    }

    // Cursor on the `Rbc_ActiveLegend` call head (line 0, col 2).
    let locs = crate::common::helpers::locations(&lsp.definition(&uri, 0, 2));
    assert!(
        !locs.is_empty(),
        "autoload go-to-definition must resolve the library proc (M8); diags {:?}",
        codes(&diags),
    );
    assert!(
        locs[0].uri.ends_with("graph.tcl"),
        "must jump into the library file graph.tcl, got {}",
        locs[0].uri,
    );
    let line = locs[0]
        .range
        .get("start")
        .and_then(|s| s.get("line"))
        .and_then(Value::as_i64);
    assert_eq!(
        line,
        Some(0),
        "Rbc_ActiveLegend is declared on line 0 of graph.tcl",
    );

    let _ = std::fs::remove_dir_all(&libdir);
}

// A `pkgIndex.tcl` that gates its `package ifneeded` behind
// `package vsatisfies [package provide Tcl] …` supplies its commands only on
// the releases the guard admits, so whether a call is "unknown" depends on the
// dialect the workspace targets.

/// Per-call counter for the guarded-pkgIndex fixture dir.
static GUARDED_PKG_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Build a library dir whose `pkgIndex.tcl` carries the tcllib `file::home`
/// gate — `if {[package vsatisfies [package provide Tcl] 9-]} { return }` —
/// in front of its only `package ifneeded`.
///
/// Oracle (both shapes verified by hand): `tclsh8.6` loads `mypkg` and runs
/// `mypkgHello`; `tclsh9.0` fails with `can't find package mypkg`, so the call
/// is a genuine `invalid command name` error there.
fn guarded_pkg_libdir() -> std::path::PathBuf {
    pkg_libdir_with_index(
        "if {[package vsatisfies [package provide Tcl] 9-]} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
    )
}

/// Build a `mypkg` library dir whose `pkgIndex.tcl` is exactly `index`, next to
/// a `mypkg.tcl` defining `mypkgHello`.
fn pkg_libdir_with_index(index: &str) -> std::path::PathBuf {
    use std::sync::atomic::Ordering;
    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-guardedpkg-{}-{}",
        std::process::id(),
        GUARDED_PKG_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("mypkg");
    std::fs::create_dir_all(&pkgdir).expect("mk mypkg lib dir");
    std::fs::write(pkgdir.join("pkgIndex.tcl"), index).expect("write pkgIndex.tcl");
    std::fs::write(
        pkgdir.join("mypkg.tcl"),
        "proc mypkgHello {} { return hi }\n",
    )
    .expect("write mypkg.tcl");
    libdir
}

/// Open `package require mypkg` + `source <child>` in one document and the
/// bare `mypkgHello` call in another after the package database has settled.
///
/// The call must live in a file with no `package require` of its own — the
/// analyser drops every W123 in a file that has one — so the requirement
/// reaches it through the `source` ancestor.
fn guarded_pkg_child_diagnostics(dialect: &str, libdir: &std::path::Path) -> Vec<Value> {
    let mut lsp = Lsp::with_config(serde_json::json!({
        "dialect": dialect,
        "libraryPaths": [ libdir.to_string_lossy() ],
    }));
    lsp.await_log(
        &["[timing] workspace_folders_scan"],
        scaled_timeout(Duration::from_secs(30)),
        0,
    );
    let child = unique_uri("tcl");
    let child_name = child.rsplit('/').next().expect("child basename").to_owned();
    let entry = unique_uri("tcl");
    lsp.open_ready(
        &entry,
        &format!("package require mypkg\nsource {child_name}\n"),
    );
    lsp.open_ready(&child, "mypkgHello\n");
    lsp.pull_diagnostics(&child)
}

/// TP: under a 9.x target the guard's `return` fires, `mypkg`
/// never registers, and the call really is an unknown command.
#[test]
fn guarded_pkgindex_unavailable_on_target_still_fires_w123_issue_1017() {
    let libdir = guarded_pkg_libdir();
    let diags = guarded_pkg_child_diagnostics("tcl9.0", &libdir);
    assert!(
        has_code(&diags, "W123"),
        "a package its pkgIndex guard excludes on 9.x must not suppress W123 (#1017), got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TN: under an 8.6 target the same guard does
/// not fire, the package registers, and flagging the call would be a false
/// positive.
#[test]
fn guarded_pkgindex_available_on_target_suppresses_w123_issue_1017() {
    let libdir = guarded_pkg_libdir();
    let diags = guarded_pkg_child_diagnostics("tcl8.6", &libdir);
    assert!(
        !has_code(&diags, "W123"),
        "a package the guard admits on 8.6 must suppress W123, got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// A package command that nothing imports is unknown, whether the package is
/// installed or not. `tclsh` 8.6 and 9.0 both say `invalid command name "test"`.
#[test]
fn installed_package_command_without_an_import_is_unknown() {
    use std::sync::atomic::Ordering;
    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-installed-tcltest-{}-{}",
        std::process::id(),
        GUARDED_PKG_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("tcltest");
    std::fs::create_dir_all(&pkgdir).expect("mk tcltest lib dir");
    std::fs::write(
        pkgdir.join("pkgIndex.tcl"),
        "package ifneeded tcltest 2.5 [list source [file join $dir tcltest.tcl]]\n",
    )
    .expect("write pkgIndex.tcl");
    std::fs::write(
        pkgdir.join("tcltest.tcl"),
        "namespace eval tcltest {namespace export test}\n\
         proc tcltest::test {name args} {}\n\
         proc tcltest::mine {} {}\n",
    )
    .expect("write tcltest.tcl");

    let root = libdir.join("project");
    std::fs::create_dir_all(&root).expect("mk project dir");
    let unknown = |setup: &str, call: &str| {
        let helper = format!("package require tcltest\n{setup}");
        std::fs::write(root.join("helper.tcl"), helper).expect("write helper.tcl");
        let text = format!("source helper.tcl\n{call}\n");
        let caller = root.join("caller.tcl");
        std::fs::write(&caller, &text).expect("write caller.tcl");
        let config = serde_json::json!({ "libraryPaths": [ libdir.to_string_lossy() ] });
        let mut lsp = Lsp::with_config_at_root(config, &root);
        lsp.await_log(
            &["[timing] workspace_folders_scan"],
            scaled_timeout(Duration::from_secs(30)),
            0,
        );
        let uri = format!("file://{}", caller.to_string_lossy());
        lsp.open_ready(&uri, &text);
        has_code(&lsp.pull_diagnostics(&uri), "W123")
    };
    assert!(unknown("", "test a-1 {} {} {}"), "nothing imports `test`");
    for (setup, call) in [
        ("namespace import ::tcltest::*\n", "test a-1 {} {} {}"),
        (
            "set n tcltest\nnamespace import ::${n}::*\n",
            "test a-1 {} {} {}",
        ),
        ("", "namespace eval tcltest {test a-1 {} {} {}}"),
        ("", "mine"),
    ] {
        assert!(!unknown(setup, call), "{setup}{call}");
    }
    let _ = std::fs::remove_dir_all(&libdir);
}

/// Inside the package's own namespace its commands need no import, and a
/// command the registry knows needs no installed copy of the package (#3789).
#[test]
fn package_command_in_its_own_namespace_needs_no_installed_copy() {
    use std::sync::atomic::Ordering;
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-own-namespace-{}-{}",
        std::process::id(),
        GUARDED_PKG_N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).expect("mk project dir");
    let unknown = |helper: &str, call: &str| {
        std::fs::write(root.join("helper.tcl"), helper).expect("write helper.tcl");
        let text = format!("source helper.tcl\n{call}\n");
        let caller = root.join("caller.tcl");
        std::fs::write(&caller, &text).expect("write caller.tcl");
        let mut lsp = Lsp::with_config_at_root(serde_json::json!({}), &root);
        lsp.await_log(
            &["[timing] workspace_folders_scan"],
            scaled_timeout(Duration::from_secs(30)),
            0,
        );
        let uri = format!("file://{}", caller.to_string_lossy());
        lsp.open_ready(&uri, &text);
        has_code(&lsp.pull_diagnostics(&uri), "W123")
    };
    let required = "package require tcltest\n";
    let inside = "namespace eval tcltest {test a-1 {} {} {}}";
    assert!(!unknown(required, inside));
    assert!(unknown("set x 1\n", inside), "nothing requires tcltest");
    assert!(unknown(required, "test a-1 {} {} {}"), "no import");
    assert!(unknown(
        required,
        "namespace eval other {test a-1 {} {} {}}"
    ));
    assert!(unknown(required, "namespace eval tcltest {nosuch a-1}"));
    let _ = std::fs::remove_dir_all(&root);
}

/// TN — Tcl 9's own core-package index shape: the `package ifneeded` lives
/// inside `apply {{dir} { … foreach … }} $dir` (the zipfs
/// `tcl_library/pkgIndex.tcl`).  The declaration is only *conditional* — this
/// analysis models neither the `apply` frame nor the loop — and a conditional
/// registration counts as loadable, so flagging the call would be a false
/// positive.
///
/// Oracle: `tclsh9.0` sources exactly this shape at startup and
/// `package require http` works, which is what makes an "unknown command"
/// verdict on such a package wrong.
#[test]
fn apply_wrapped_pkgindex_declaration_suppresses_w123() {
    let libdir = pkg_libdir_with_index(
        "apply {{dir} {\n\
         \x20 foreach f {mypkg.tcl} {\n\
         \x20   package ifneeded mypkg 1.0 [list source [file join $dir $f]]\n\
         \x20 }\n\
         }} $dir\n",
    );
    let diags = guarded_pkg_child_diagnostics("tcl9.0", &libdir);
    assert!(
        !has_code(&diags, "W123"),
        "a package declared inside an apply/foreach body must suppress W123, got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TN — a guard naming a **patch level** cannot be decided against the
/// `major.minor` release model, so it must not decide the package away.
///
/// Oracle (`tclsh9.0`, `[package provide Tcl]` = 9.0.4):
/// `package vsatisfies 9.0.4 9.0.1-` = 1, so the real interpreter takes the
/// guard's true arm, `mypkg` registers, and `mypkgHello` resolves.
#[test]
fn patch_level_guarded_pkgindex_suppresses_w123() {
    let libdir = pkg_libdir_with_index(
        "if {![package vsatisfies [package provide Tcl] 9.0.1-]} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
    );
    let diags = guarded_pkg_child_diagnostics("tcl9.0", &libdir);
    assert!(
        !has_code(&diags, "W123"),
        "a patch-level guard must abstain rather than exclude the package, got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TN — the shape `georgtree/tclopt`'s real `pkgIndex.tcl.in` has: a
/// TEA-style version branch whose **both** arms declare the same `package
/// ifneeded`. The package is available whichever arm runs, so flagging its
/// commands is a false positive.
///
/// This e2e test exists because the both-arms shape is otherwise pinned
/// only by a `package_resolver::reachability` unit test, which would not
/// catch a regression in how the server's diagnostics pipeline consumes
/// that module.
///
/// Oracle (tclsh 8.6.16 and 9.0.4, `TCLLIBPATH` pointing at the fixture):
/// `package require mypkg` succeeds and `mypkgHello` returns `hi` on both,
/// exactly as for a flat unguarded index.
#[test]
fn both_arms_of_a_version_branch_declaring_the_package_suppress_w123_923_idx42() {
    let libdir = pkg_libdir_with_index(
        "if {[package vsatisfies [package provide Tcl] 9-]} {\n\
         \x20   package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n\
         } else {\n\
         \x20   package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n\
         }\n",
    );
    for dialect in ["tcl8.6", "tcl9.0"] {
        let diags = guarded_pkg_child_diagnostics(dialect, &libdir);
        assert!(
            !has_code(&diags, "W123"),
            "{dialect}: a package declared in every arm of a version branch is \
             always available and must suppress W123, got: {:?}",
            codes(&diags),
        );
    }
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TP control for the above — the same both-arms index, but the sourced file
/// does not define the called command. The suppression must be
/// *command-specific* (the package resolved, this command genuinely is not in
/// it), not a blanket "package involved, stay quiet".
#[test]
fn a_command_absent_from_a_branch_declared_package_still_fires_w123_923_idx42() {
    let libdir = pkg_libdir_with_index(
        "if {[package vsatisfies [package provide Tcl] 9-]} {\n\
         \x20   package ifneeded mypkg 1.0 [list source [file join $dir other.tcl]]\n\
         } else {\n\
         \x20   package ifneeded mypkg 1.0 [list source [file join $dir other.tcl]]\n\
         }\n",
    );
    // `other.tcl` exists but defines something else entirely.
    std::fs::write(
        libdir.join("mypkg").join("other.tcl"),
        "proc somethingElse {} { return hi }\n",
    )
    .expect("write other.tcl");
    let diags = guarded_pkg_child_diagnostics("tcl9.0", &libdir);
    assert!(
        has_code(&diags, "W123"),
        "a command the resolved package does not provide must still be flagged, got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TN — a package whose `pkgIndex.tcl` only `load`s a binary extension has
/// **no** companion `.tcl` file at all (`pix`'s real shape). Such a
/// declaration is still a real, known package: treating it as unknowable
/// made the whole document's W120
/// "requires `package require …`" diagnostics vanish, including ones about
/// entirely unrelated packages.
///
/// The two committed regression tests for this call `parse_pkg_index` /
/// `refine_w120_diagnostics` directly; this drives the same fact through the
/// real server, a real on-disk library scan and the pull-diagnostics path.
#[test]
fn a_load_only_package_does_not_suppress_unrelated_w120s_923_idx72() {
    use std::sync::atomic::Ordering;
    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-loadonlypkg-{}-{}",
        std::process::id(),
        GUARDED_PKG_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("testpix");
    std::fs::create_dir_all(&pkgdir).expect("mk testpix lib dir");
    // Deliberately the *only* file in the directory — no companion `.tcl`.
    std::fs::write(
        pkgdir.join("pkgIndex.tcl"),
        "package ifneeded testpix 0.8 \
         [list apply {dir {load [file join $dir libtestpix.so] Pix}} $dir]\n",
    )
    .expect("write pkgIndex.tcl");

    let mut lsp = Lsp::with_config(serde_json::json!({
        "libraryPaths": [ libdir.to_string_lossy() ],
    }));
    let baseline_uri = unique_uri("tcl");
    lsp.open_ready(&baseline_uri, "http::register https 443 ::tls::socket\n");
    let baseline = lsp.pull_diagnostics(&baseline_uri);
    assert!(
        has_code(&baseline, "W120"),
        "baseline: an `http::register` with no `package require http` must draw \
         W120, got: {:?}",
        codes(&baseline),
    );

    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "package require testpix\nhttp::register https 443 ::tls::socket\n",
    );
    // The package database loads asynchronously; poll until the answer settles.
    let mut diags = lsp.pull_diagnostics(&uri);
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(15));
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        let next = lsp.pull_diagnostics(&uri);
        if has_code(&next, "W120") {
            diags = next;
            break;
        }
        diags = next;
    }
    assert!(
        has_code(&diags, "W120"),
        "requiring a load-only package must not silence an unrelated W120, got: {:?}",
        codes(&diags),
    );
    let _ = std::fs::remove_dir_all(&libdir);
}

/// TN — an unmatched literal `{` inside a *double-quoted* string does not
/// stop substitution, so the `$ns` beside it is a genuine read and the
/// `set` before it is not a dead store.
///
/// tclsh 8.6.16 and 9.0.4: `set ns "ctx"; puts "{ $ns"` prints `{ ctx` —
/// the variable really is read. This is the exact shape `pix`'s
/// `pixdoc.tcl` uses to emit generated `namespace eval` preambles. The
/// analyser's own `fires()` helper (FP-DS-13) pins this; this test drives
/// it through the server's publish path as well.
#[test]
fn an_unmatched_brace_in_a_quoted_string_keeps_the_read_923_idx64() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set ns \"ctx\"\nputs \"{ $ns\"\n");
    let diags = lsp.pull_diagnostics(&uri);
    assert!(
        !has_code(&diags, "W220"),
        "`$ns` after an unmatched `{{` in a quoted string is a real read, got: {:?}",
        codes(&diags),
    );

    // The fuller shape the finding came from: an if/elseif namespace remap
    // feeding a generated `namespace eval` preamble.
    let uri2 = unique_uri("tcl");
    lsp.open_ready(
        &uri2,
        "set fp [open /tmp/genned.tcl w]\n\
         foreach name {paths image} {\n\
         \x20   if {$name eq \"paths\"} { set ns path } elseif {$name eq \"image\"} \
         { set ns img } else { set ns other }\n\
         \x20   set preamble \"Docs for $name\"\n\
         \x20   puts $fp \"namespace eval ::pix {\\n    namespace eval $ns {\\n\
         \x20       variable _ruff_preamble $preamble\\n    }\\n}\"\n\
         }\n\
         close $fp\n",
    );
    let diags2 = lsp.pull_diagnostics(&uri2);
    assert!(
        !has_code(&diags2, "W220"),
        "the generated-preamble idiom must draw no dead-store warning, got: {:?}",
        codes(&diags2),
    );
}

/// Per-call counter for the autoload references/rename fixture dir.
static AUTOLOAD_REFS_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// M8's second half: once the autoload tier resolves a library command, the
/// defining library file is merged into the workspace index, so
/// **find-references** reaches the library declaration and the library's own
/// call sites, and **rename** rewrites them alongside the workspace call.
#[test]
fn autoload_library_command_references_and_rename_m8() {
    use std::sync::atomic::Ordering;

    let libdir = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-autoload-refs-{}-{}",
        std::process::id(),
        AUTOLOAD_REFS_N.fetch_add(1, Ordering::Relaxed)
    ));
    let pkgdir = libdir.join("rbc");
    std::fs::create_dir_all(&pkgdir).expect("mk lib dir");
    // `Rbc_Wire` calls `Rbc_ActiveLegend` inside the library, so the library
    // contributes an internal call site of its own (line 1).
    std::fs::write(
        pkgdir.join("graph.tcl"),
        "proc Rbc_ActiveLegend {graph} {}\nproc Rbc_Wire {} { Rbc_ActiveLegend .g }\n",
    )
    .expect("write graph.tcl");
    std::fs::write(
        pkgdir.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n\
         set auto_index(Rbc_Wire) [list source [file join $dir graph.tcl]]\n",
    )
    .expect("write tclIndex");

    let mut lsp = Lsp::with_config(serde_json::json!({
        "libraryPaths": [ libdir.to_string_lossy() ],
    }));

    let uri = unique_uri("tcl");
    let src = "Rbc_ActiveLegend .g\n";
    lsp.open_document(&uri, src);

    // The package database loads asynchronously at startup; poll (via the W123
    // clearing on the pull path) until it is live.
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(15));
    let mut diags = lsp.pull_diagnostics(&uri);
    while has_code(&diags, "W123") && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        diags = lsp.pull_diagnostics(&uri);
    }

    // References from the workspace call site (cursor on the head, incl. the
    // declaration): the library's declaration (line 0) and its internal call
    // site (line 1) must both surface.
    let refs = crate::common::helpers::locations(&lsp.references(&uri, 0, 2, true));
    let lib_lines: Vec<i64> = refs
        .iter()
        .filter(|l| l.uri.ends_with("graph.tcl"))
        .filter_map(|l| {
            l.range
                .get("start")
                .and_then(|s| s.get("line"))
                .and_then(Value::as_i64)
        })
        .collect();
    assert!(
        lib_lines.contains(&0),
        "library declaration must be a reference target, got {refs:?}",
    );
    assert!(
        lib_lines.contains(&1),
        "library-internal call site must be a reference, got {refs:?}",
    );

    // Rename from the same cursor rewrites the workspace call *and* both
    // library sites, so the family stays consistent.
    let edits = crate::common::helpers::rename_edits(&lsp.rename(&uri, 0, 2, "Rbc_Shiny"));
    let lib_edit_count = edits
        .iter()
        .filter(|(u, _)| u.ends_with("graph.tcl"))
        .map(|(_, es)| es.len())
        .next()
        .unwrap_or(0);
    assert_eq!(
        lib_edit_count, 2,
        "library declaration + internal call must be rewritten, got {edits:?}",
    );
    assert!(
        edits.iter().any(|(u, _)| *u == uri),
        "the workspace call site is rewritten too: {edits:?}",
    );

    let _ = std::fs::remove_dir_all(&libdir);
}

// Progressive (two-tier) diagnostics.

/// Build a large Tcl document (~`n` procs, ~10×`n` lines), plus one
/// proc whose unbraced `expr` yields a fast-tier **W100** (an analyser code) and
/// a deep-tier-only **O111** (the optimiser hint paired with W100) — so the two
/// progressive publishes are distinguishable regardless of package-database
/// state.
fn big_tcl_with_split_markers(n: usize) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(n * 200);
    s.push_str("namespace eval ::bench {\n    variable counter 0\n}\n\n");
    for i in 0..n {
        let _ = write!(
            s,
            "proc ::bench::step{i} {{a b}} {{\n\
             \x20   set v{i} [expr {{$a + $b}}]\n\
             \x20   if {{$v{i} > 10}} {{\n\
             \x20       set v{i} [expr {{$v{i} + 1}}]\n\
             \x20   }}\n\
             \x20   return $v{i}\n\
             }}\n\n"
        );
    }
    // The distinguishing pair: an unbraced `expr` → analyser W100 (fast tier),
    // whose paired optimiser hint O111 is produced only by the deep pass.
    s.push_str("proc ::bench::w100_probe {x} {\n    return [expr $x + 1]\n}\n");
    s
}

/// On a large / cold file the client sees the
/// workspace-independent **fast tier** first (analyser syntax / structural /
/// style diagnostics) and then the **deep tier** (adding compiler / optimiser
/// diagnostics), which is a strict superset and replaces it for the same
/// version.  The unbraced `expr` gives a fast-tier `W100`; its paired optimiser
/// hint `O111` is produced only by the deep pass, so the two publishes are
/// distinguishable regardless of package-database state.
///
/// A small / warm file settles inside `DIAGNOSTICS_FAST_TIER_BUDGET` and skips
/// the fast tier entirely (a single publish — the debounce-skip guarded by the
/// existing `diagnostics_delivery_smoke` single-publish tests). This test uses
/// a one-shot child-process seam to choose the same fast-tier branch without
/// making its coverage depend on host speed; other tests retain the actual
/// 40 ms budget race.
#[test]
fn large_file_publishes_fast_tier_before_deep_tier() {
    let mut lsp = Lsp::tcl_with_env(&[("TCL_LSP_TEST_FORCE_DIAGNOSTICS_FAST_TIER", "1")]);
    let uri = unique_uri("tcl");
    // 70 procs remain above the production 500-line progressive-tier floor,
    // while avoiding the unrelated scaling cost of the former 600-proc input.
    let big = big_tcl_with_split_markers(70);
    assert!(
        big.lines().count() >= 500,
        "fixture must enter the fast tier"
    );

    let since = lsp.notification_cursor();
    lsp.open_document_lang(&uri, &big, "tcl", 1);
    // The `[timing] deep diagnostics` log fires only from the deep publish, so it
    // is the reliable "deep pass finished" barrier; both publishes are buffered
    // by the time it arrives. This deadline observes eventual convergence rather
    // than imposing a deep-tier latency budget: the fast-tier deadline above is
    // the user-visible latency contract, while a loaded CI runner can legitimately
    // take longer to finish the deliberately large deep analysis.
    lsp.await_log(
        &["deep diagnostics", uri.as_str()],
        Duration::from_secs(75),
        since,
    );

    let pubs: Vec<Vec<Value>> = lsp
        .notifications()
        .into_iter()
        .skip(since)
        .filter(|n| {
            n.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
                && n.get("params")
                    .and_then(|p| p.get("uri"))
                    .and_then(Value::as_str)
                    == Some(uri.as_str())
        })
        .map(|n| {
            n.get("params")
                .and_then(|p| p.get("diagnostics"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .collect();

    let all_codes: Vec<BTreeSet<String>> = pubs.iter().map(|p| codes(p)).collect();
    let Some(deep_idx) = pubs.iter().position(|p| codes(p).contains("O111")) else {
        panic!(
            "no deep-tier publish (carrying the optimiser O111) arrived; publishes: {all_codes:?}"
        );
    };
    assert!(
        deep_idx >= 1,
        "the fast tier must be published before the deep tier on a large file, \
         but the first publish already carried the deep-only O111: {all_codes:?}",
    );

    let fast = codes(&pubs[deep_idx - 1]);
    let deep = codes(&pubs[deep_idx]);
    assert!(
        fast.contains("W100"),
        "the fast tier must carry the workspace-independent analyser W100: {fast:?}",
    );
    assert!(
        !fast.contains("O111") && !fast.contains("W120") && !fast.contains("W123"),
        "the fast tier must exclude deep-only optimiser and workspace-refined \
         codes: {fast:?}",
    );
    assert!(
        deep.contains("W100") && deep.contains("O111"),
        "the deep tier must carry both the analyser W100 and the optimiser O111: {deep:?}",
    );
    assert!(
        fast.is_subset(&deep),
        "the deep tier must be a strict superset of the fast tier (no fast-tier \
         diagnostic is ever removed by the deep pass): fast={fast:?} deep={deep:?}",
    );
}

// E100 / E102 stray-closer diagnostics.
//
// A bare `]` / `}` has no special meaning to Tcl outside `[...]` / `{...}`:
// they fire only where the call fails (the command word, or a call the
// closer pushes past its arity), and stay silent on a literal argument. The
// range must be tight around the offending character: it must not exclude
// the stray character itself, must not be a fix-less diagnostic spanning
// the whole command instead of just the character, and a repair must not
// corrupt an unrelated "Unknown command" diagnostic elsewhere in the file.

fn range_of(diags: &[Value], code: &str) -> (i64, i64, i64, i64) {
    let d = diags
        .iter()
        .find(|d| code_str(d).as_deref() == Some(code))
        .unwrap_or_else(|| panic!("no {code} in {diags:?}"));
    let r = &d["range"];
    (
        r["start"]["line"].as_i64().unwrap(),
        r["start"]["character"].as_i64().unwrap(),
        r["end"]["line"].as_i64().unwrap(),
        r["end"]["character"].as_i64().unwrap(),
    )
}

#[test]
fn e100_range_is_tight_around_bracket_without_a_fix() {
    // `blah]` — no known command / arity overflow, so no fix is
    // available; the highlighted range must be just the `]` (char 4..5),
    // not the whole command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "blah]\n");
    assert_eq!(range_of(&diags, "E100"), (0, 4, 0, 5));
}

#[test]
fn literal_closers_in_arguments_are_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x blah]\nputs a}\nputs [string length abc]]\n");
    assert!(!has_code(&diags, "E100"), "{:?}", codes(&diags));
    assert!(!has_code(&diags, "E102"), "{:?}", codes(&diags));
}

#[test]
fn e100_range_includes_the_bracket_with_a_fix() {
    // `set x string length]` — `string` is a known command before the
    // `]`; the range must still run through (and include) the `]` itself.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x string length]\n");
    let (l0, c0, l1, c1) = range_of(&diags, "E100");
    assert_eq!((l0, l1), (0, 0));
    assert_eq!(c1, 20, "range end must include the ']' at char 19");
    assert!(c0 < c1);
}

#[test]
fn e102_range_is_tight_around_embedded_brace() {
    // A `}` embedded in a bareword (not the whole token) must still be
    // flagged, with a range covering only the `}` character.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "foo}bar\n");
    assert_eq!(range_of(&diags, "E102"), (0, 3, 0, 4));
}

#[test]
fn e100_repair_does_not_corrupt_unrelated_command_name() {
    // A stray `]` after a call to an already-declared user proc must not
    // be "repaired" into a virtual command-substitution token with a
    // byte-offset bug — that would corrupt the recorded invocation and
    // fire a phantom "Unknown command" (W123) on a garbled substring of
    // the proc name, with no E100 fix to explain it either.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc myHelper {a b} {return $a}\nset y myHelper arg1 arg2]\n",
    );
    assert!(has_code(&diags, "E100"));
    assert!(
        !has_code(&diags, "W123"),
        "no phantom unknown-command diagnostic expected: {:?}",
        diags
            .iter()
            .map(|d| (code_str(d), message(d).to_string()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn e100_escaped_bracket_under_arity_overflow_is_silent() {
    // A genuinely escaped trailing `]` (`\]`) combined with an arity
    // overflow on the enclosing command must not fire E100 at all, and
    // must not trigger a repair that corrupts anything downstream.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set y bar baz\\]\n");
    assert!(!has_code(&diags, "E100"), "{:?}", codes(&diags));
    assert!(!has_code(&diags, "W123"), "{:?}", codes(&diags));
}

#[test]
fn e101_recovery_does_not_swallow_a_call_to_a_known_proc() {
    // Regression: only registry builtins were excluded from looking
    // like an orphaned switch case, so a genuine call to an
    // already-declared user proc with a single braced argument right
    // after the case list — `renderReport { prose text }` — was
    // swallowed as an extra case, corrupting the switch's argv and
    // running the braced prose through command analysis as if it were
    // Tcl (a phantom "Unknown command" on ordinary text).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc renderReport {body} {\n    puts $body\n}\n\nproc foo {x} {\n    switch $x\n    a {\n        return 1\n    }\n    renderReport {\n        Some unrelated braced-argument call, not a switch case.\n    }\n}\n",
    );
    assert!(has_code(&diags, "E101"), "{:?}", codes(&diags));
    assert!(
        !has_code(&diags, "W123"),
        "the renderReport call must not be parsed as switch-case body text: {:?}",
        diags
            .iter()
            .map(|d| (code_str(d), message(d).to_string()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn e103_abstains_when_missing_brace_swallows_more_than_one_statement() {
    // The "stolen close brace" heuristic must not fire on whichever `}` is
    // LAST in the swallowed text when that text spans more than one
    // top-level statement (here a sibling `proc` swallowed along with the
    // `if` that actually stole the brace) — picking that brace would parse
    // clean but silently nest the sibling proc inside the unclosed one
    // instead of closing it where the missing brace belongs, a structural
    // corruption, not just an imprecise diagnostic. Pure brace-counting
    // can't safely pick a location once more than one statement is
    // swallowed, so this must fall back to the generic (fix-less) E200
    // instead of guessing wrong.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc foo {} {\n    if {1} {\n        puts hi\n    }\nproc bar {} {\n    return 1\n}\n",
    );
    assert!(!has_code(&diags, "E103"), "{:?}", codes(&diags));
    assert!(has_code(&diags, "E200"), "{:?}", codes(&diags));
}

#[test]
fn variable_string_index_uses_the_documents_character_units_2653() {
    let mut lsp = Lsp::tcl();
    let source = "proc p {} {\n    set i 1\n    puts [scan [string index 😀 $i] %c]\n}\np\n";
    // Tcl 8.6 prints the second UTF-16 unit. Tcl 9.0 prints an empty line.
    let tcl86 = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl8.6");
    assert!(!has_code(&tcl86, "W232"), "{tcl86:?}");
    let tcl90 = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    assert!(has_code(&tcl90, "W232"), "{tcl90:?}");
}

#[test]
fn f5_string_index_counts_characters_as_big_ip_does_2151() {
    // BIG-IP 21.1 counts `😀` as 4 characters in TMM, tmsh, iApps and iCall
    // (measurements §4, *String character counts*): index 3 is the last one.
    let mut lsp = Lsp::tcl();
    let rule = |i: usize| {
        format!(
            "when RULE_INIT {{\n    set s \"😀\"\n    set i {i}\n    log local0. \"[string index $s $i]\"\n}}\n"
        )
    };
    let in_range = lsp.open_ready_lang(&unique_uri("irul"), &rule(3), "tcl-irule");
    assert!(!has_code(&in_range, "W232"), "{in_range:?}");
    let past_end = lsp.open_ready_lang(&unique_uri("irul"), &rule(4), "tcl-irule");
    let w232: Vec<_> = past_end
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W232"))
        .map(message)
        .collect();
    assert!(
        matches!(w232.as_slice(), [m] if m.contains("past the end (4)")),
        "{past_end:?}"
    );
    let script = "proc p {} {\n    set i 3\n    puts [string index 😀 $i]\n}\np\n";
    let tmsh = lsp.open_ready_lang(&unique_uri("tcl"), script, "tcl-tmsh");
    assert!(!has_code(&tmsh, "W232"), "{tmsh:?}");
}

#[test]
fn shimmer_committed_value_with_lindex_is_s100_info_with_tight_range() {
    // A *committed* Dict (from `[dict create]`) read as a list genuinely
    // shimmers — a pure string literal would promote for free. The range
    // must cover only the `$x` argument, not the whole `lindex $x 0` call.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x [dict create a 1 b 2]\nlindex $x 0\n");
    let s100: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S100"))
        .collect();
    assert_eq!(s100.len(), 1, "expected exactly one S100: {diags:?}");
    let range = &s100[0]["range"];
    assert_eq!(range["start"]["line"], 1);
    assert_eq!(range["start"]["character"], 7, "must start at '$x'");
    assert_eq!(range["end"]["line"], 1);
    assert_eq!(range["end"]["character"], 9, "must end after '$x'");
    assert_eq!(
        s100[0].get("severity").and_then(Value::as_i64),
        Some(3), // Information
        "S100 is informational: {:?}",
        s100[0]
    );
}

#[test]
fn clean_list_used_with_lindex_has_no_s100() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x [list 1 2 3]\nlindex $x 0\n");
    assert!(!has_code(&diags, "S100"), "unexpected S100: {diags:?}");
}

#[test]
fn issue_940_braced_list_literal_in_foreach_has_no_s100() {
    // A braced list literal is a pure string that `foreach` parses into a
    // list once, for free — no shimmer. Includes the `{}` empty-list case.
    let mut lsp = Lsp::tcl();
    for src in [
        "set fontSizes {10.0 12.0 16.0 24.0}\nforeach size $fontSizes { puts $size }\n",
        "set empty {}\nforeach x $empty { puts $x }\n",
        "set a 1\nforeach b $a { puts $b }\n",
        "set d {a 1 b 2}\ndict for {k v} $d { puts \"$k=$v\" }\n",
    ] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, src);
        assert!(
            !has_code(&diags, "S100") && !has_code(&diags, "S101"),
            "issue #940: pure list literal must not shimmer for {src:?}: {diags:?}"
        );
    }
}

#[test]
fn issue_940_committed_container_in_foreach_still_fires_s100() {
    // TP control: the check must not blanket-silence genuine shimmers — a
    // committed dict read as a list still fires.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set d [dict create a 1 b 2]\nforeach x $d { puts $x }\n",
    );
    assert!(
        has_code(&diags, "S100"),
        "committed dict in foreach must still shimmer: {diags:?}"
    );
}

#[test]
fn element_tracking_committed_lindex_retrieval_is_silent() {
    // container elements are shared objects, so a
    // committed numeric element retrieved by `lindex` is genuinely numeric —
    // arithmetic on it is not a shimmer.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set l [list [expr {2**20}] other]\nset first [lindex $l 0]\nset n [expr {$first + 1}]\nputs $n\n",
    );
    assert!(
        !has_code(&diags, "S100") && !has_code(&diags, "S101"),
        "a committed numeric element is numeric — no shimmer: {diags:?}"
    );
}

#[test]
fn union_lattice_three_way_merge_reports_every_type() {
    // a three-way differently-typed merge stays a tracked union rather
    // than collapsing to a silent OVERDEFINED; the phi message names every
    // member.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc f {c} {\n  if {$c == 1} { set x [list 1] } elseif {$c == 2} { set x [dict create a 1] } else { set x [expr {1+1}] }\n  return $x\n}\n",
    );
    let s100: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S100"))
        .collect();
    assert!(
        s100.iter().any(|d| {
            let m = d["message"].as_str().unwrap_or("");
            m.contains("merges") && m.contains("list") && m.contains("dict")
        }),
        "the 3-way merge message must name the merging types: {s100:?}"
    );
}

#[test]
fn bignum_values_raise_no_false_diagnostics() {
    // beyond-wide integers classify on the tower (`Bignum`, coarse Int)
    // and fold exactly — a bignum literal chain must publish no shimmer /
    // type diagnostics. (The exact fold value is pinned at the compiler
    // tier: `fp_sh_23_bignum_folds_are_exact` and the tcl_expr_eval oracle
    // corpus.)
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set big [expr {2**64}]\nset next [expr {$big + 1}]\nincr next\nputs $next\n",
    );
    assert!(
        !has_code(&diags, "S100") && !has_code(&diags, "S101"),
        "exact bignum arithmetic is not a shimmer: {diags:?}"
    );
}

#[test]
fn commit_dataflow_second_conversion_fires_s100_with_committed_from_type() {
    // First-use commit: `expr` commits the numeric intrep on a pure literal;
    // the later `lindex` genuinely re-represents it (oracle: rep int → list).
    // The message names the *committed* from-type, not the def-time shape.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set v 5\nexpr {$v + 1}\nlindex $v 0\n");
    let s100: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S100"))
        .collect();
    assert!(
        s100.iter().any(|d| {
            d["message"]
                .as_str()
                .is_some_and(|m| m.contains("numeric intrep") && m.contains("expects list"))
        }),
        "expected a numeric→list second-conversion S100: {diags:?}"
    );
}

#[test]
fn commit_dataflow_loop_rethunk_fires_s101_each_target() {
    // A pure literal read as two distinct intreps inside a loop re-thunks
    // per iteration (oracle: list ↔ dict every pass) — both reads are S101.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set l {a 1 b 2}\nforeach i {1 2 3} {\n    llength $l\n    dict size $l\n}\n",
    );
    let s101: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S101"))
        .collect();
    assert!(
        s101.len() >= 2,
        "expected two per-iteration re-thunk S101s: {diags:?}"
    );
}

#[test]
fn commit_dataflow_path_dependent_merge_message() {
    // Two branch arms commit two different intreps; a post-merge use matching
    // neither pays on both paths — the message names the possibilities.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc f {c} {\n  set a {1 2}\n  if {$c} { llength $a } else { dict size $a }\n  string length $a\n}\n",
    );
    assert!(
        diags.iter().any(|d| {
            code_str(d).as_deref() == Some("S100")
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("path-dependent"))
        }),
        "expected a path-dependent merge S100: {diags:?}"
    );
}

#[test]
fn w300_w103_silent_when_var_provably_literal() {
    // A `$var` proven to hold a compile-time literal path/filename is a known
    // constant — no more dangerous than writing it inline — so W300/W103 are
    // suppressed. A bare parameter stays flagged (the TP control).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let silent = lsp.open_ready(
        &uri,
        "set p \"./lib.tcl\"\nsource $p\nset f \"data.txt\"\nopen $f\n",
    );
    assert!(!has_code(&silent, "W300"), "W300 FP: {silent:?}");
    assert!(!has_code(&silent, "W103"), "W103 FP: {silent:?}");

    let uri2 = unique_uri("tcl");
    let fires = lsp.open_ready(&uri2, "proc f {p} { source $p }\nproc g {f} { open $f }\n");
    assert!(has_code(&fires, "W300"), "W300 TP (param): {fires:?}");
    assert!(has_code(&fires, "W103"), "W103 TP (param): {fires:?}");
}

#[test]
fn w213_unset_narrows_to_variable_and_carries_fix() {
    // `unset xs` on a possibly-undefined var → W213 squiggled on `xs` (col
    // 20..22 of the proc body), carrying the `-nocomplain` insert fix.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc foo {} { unset xs }\n");
    let w213: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W213"))
        .collect();
    assert_eq!(w213.len(), 1, "expected one W213: {diags:?}");
    assert_eq!(
        diag_range(w213[0]),
        ((0, 20), (0, 22)),
        "W213 must span only `xs`"
    );
}

#[test]
fn w214_unused_param_anchors_on_the_param_name() {
    // The squiggle must cover only the offending parameter's *name* (`unused`),
    // not the whole `proc` definition, so it aligns with go-to-definition/rename.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc f {unused x} { puts $x }\n");
    let w214: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W214"))
        .collect();
    assert_eq!(w214.len(), 1, "expected exactly one W214: {diags:?}");
    assert_eq!(
        diag_range(w214[0]),
        ((0, 8), (0, 14)),
        "W214 must span only `unused`"
    );
}

#[test]
fn w214_two_unused_params_get_separate_tight_ranges() {
    // Two unused params must yield two squiggles, each on its own name — not two
    // diagnostics stacked on the whole proc definition.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc g {aa bb} { return 0 }\n");
    let ranges: Vec<((i64, i64), (i64, i64))> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W214"))
        .map(diag_range)
        .collect();
    assert!(ranges.contains(&((0, 8), (0, 10))), "aa range: {ranges:?}");
    assert!(ranges.contains(&((0, 11), (0, 13))), "bb range: {ranges:?}");
}

#[test]
fn w214_nested_proc_names_its_defining_namespace_and_anchors_on_the_param() {
    // `proc a::outer` runs its body in `::a` (the namespace it is
    // *defined* in), so the `proc helper` it executes creates `::a::helper` —
    // NOT the lexical `::helper`. tclsh 9.0.4 / 8.6.16 agree:
    //
    //   namespace eval ::a {}
    //   proc a::outer {} { proc helper {x} {return $x} ; return [namespace current] }
    //   a::outer                  ;# -> ::a
    //   info commands ::helper    ;# -> {}
    //   info commands ::a::helper ;# -> ::a::helper
    //
    // Lowering must home `helper` to `::a::helper`, not lexically to
    // `::helper`, and the per-parameter name-span lookup (keyed on that FQN
    // against the analyser's `all_procs`) must find it — otherwise the
    // squiggle falls back to the whole `proc` definition. Both halves are
    // asserted here.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "namespace eval ::a {}\nproc a::outer {} {\n    proc helper {unusedp} { return 1 }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    let w214: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W214"))
        .collect();
    assert_eq!(w214.len(), 1, "expected exactly one W214: {diags:?}");
    let message = w214[0]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("'::a::helper'"),
        "W214 must name the defining-namespace FQN, got {message:?}",
    );
    // Line 2 (0-based), `    proc helper {unusedp} …` — `unusedp` starts at
    // column 17 and ends at 24.
    assert_eq!(
        diag_range(w214[0]),
        ((2, 17), (2, 24)),
        "W214 must span only `unusedp`, not the whole nested definition",
    );
}

#[test]
fn ordering_compare_on_strings_has_no_s100() {
    // `$s < "banana"` compares two strings — Tcl stays on the string path and
    // never coerces `$s` to a number, so its intrep is untouched (verified on
    // tclsh 8.6/9.0). No S100 (was a false positive before the ordering ops
    // were gated the same way as `==`/`!=`).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set s [string trim hello]\nexpr {$s < \"banana\"}\n");
    assert!(!has_code(&diags, "S100"), "unexpected S100: {diags:?}");
    assert!(!has_code(&diags, "S101"), "unexpected S101: {diags:?}");
}

#[test]
fn ordering_compare_string_vs_numeric_literal_stays_silent() {
    // FP guard: a numeric literal on one side does NOT force the other
    // operand onto the numeric path — C Tcl probes each operand's OWN value
    // (`GetNumberFromObj` per operand), and "hello" cannot parse, so the
    // comparison string-compares and `s` keeps its `string` intrep
    // (tclsh-verified; see FP-SH-20's addendum). The old "TP control"
    // asserting S100 here locked in a refuted claim.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set s [string trim hello]\nexpr {$s <= 5}\n");
    assert!(!has_code(&diags, "S100"), "unexpected S100: {diags:?}");
    assert!(!has_code(&diags, "S101"), "unexpected S101: {diags:?}");
}

#[test]
fn shimmer_fires_inside_tcloo_method_body() {
    // TclOO method bodies must get shimmer coverage (the compiler-checks
    // aggregator walks method/body units, not just the top level and
    // procedures). Exactly one, not two: `tcl-lsp-db::proc_taint_solve`
    // (the live server's memoised path) has its own top-up loop for
    // methods/body units, independent of `compiler_checks.rs`'s direct
    // path — if both the top-up loop *and* the main loop covered
    // methods/body units, every shimmer diagnostic inside one would be
    // double-emitted. Rooted builtins make the shimmer independent of
    // receiver-namespace command shadows.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create C {\n    method m {} {\n        ::set x hello\n        ::incr x\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    let s100: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S100"))
        .collect();
    assert_eq!(
        s100.len(),
        1,
        "expected exactly one S100 inside a TclOO method body: {diags:?}"
    );
}

#[test]
fn shimmer_fires_inside_namespace_eval_body() {
    // Same double-count guard as `shimmer_fires_inside_tcloo_method_body`,
    // for the other synthetic body-unit kind.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ns {\n    set x hello\n    incr x\n}\n";
    let diags = lsp.open_ready(&uri, src);
    let s100: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S100"))
        .collect();
    assert_eq!(
        s100.len(),
        1,
        "expected exactly one S100 inside a namespace eval body: {diags:?}"
    );
}

#[test]
fn no_shimmer_for_tcloo_instance_variable_linked_via_my_variable() {
    // (FP guard) `my variable count` links an object-instance variable whose
    // true intrep depends on another method's last write, not the nominal
    // return type of `my`. Before the registry fix (`oo_my.rs`'s `variable`
    // subcommand), this spuriously claimed a String->Int shimmer.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Counter {\n    method bump {} {\n        my variable count\n        incr count\n    }\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        !diags.iter().any(|d| {
            matches!(code_str(d).as_deref(), Some("S100" | "S101"))
                && d.get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .contains("'count'")
        }),
        "'my variable'-linked instance var must not spuriously shimmer: {diags:?}"
    );
}

/// (Regression guard) `my` dispatches to an arbitrary `TclOO` method name — the
/// registry only recognises `variable` (for the scope-alias trait) and must
/// keep `allow_unknown_subcommands` set, or every other `my <method>` call
/// (the overwhelmingly common form) would falsely draw W001.
#[test]
fn my_arbitrary_method_call_does_not_draw_w001() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Counter {\n    method bump {} {\n        my touch\n    }\n    method touch {} {}\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(!has_code(&diags, "W001"), "unexpected W001: {diags:?}");
}

#[test]
fn shimmer_fires_through_interp_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "interp alias {} myindex {} ::lindex\nset x [dict create a 1 b 2]\nmyindex $x 0\n";
    let diags = lsp.open_ready(&uri, src);
    assert!(
        has_code(&diags, "S100"),
        "expected S100 through an interp alias to a shimmering builtin: {diags:?}"
    );
}

#[test]
fn shimmer_noqa_suppresses_s100() {
    // `# noqa: S100` on the line before the shimmering command must
    // suppress it through the live publishDiagnostics pipeline.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set x [dict create a 1 b 2]\n# noqa: S100\nlindex $x 0\n",
    );
    assert!(
        !has_code(&diags, "S100"),
        "S100 must be suppressed by a preceding '# noqa: S100': {diags:?}"
    );
}

#[test]
fn analyser_noqa_suppresses_an_analyser_code() {
    // The analyser families (`E` / `W` / …) obey the same `# noqa` contract the
    // shimmer and optimiser families do: the analyser records `suppressed_lines`
    // without filtering by it, and the policy step applies it to every
    // finding before the report is published.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# noqa: W210\nputs $alpha\nputs $beta\n");
    assert!(
        diags.iter().all(|d| !message(d).contains("alpha")),
        "'# noqa: W210' must silence the W210 on the line it precedes: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| message(d).contains("beta")),
        "the unmarked read must still be reported: {diags:?}"
    );
}

#[test]
fn analyser_noqa_for_an_unrelated_code_does_not_suppress_w210() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# noqa: S100\nputs $alpha\n");
    assert!(
        has_code(&diags, "W210"),
        "a noqa naming another code must leave W210 alone: {diags:?}"
    );
}

#[test]
fn shimmer_noqa_for_unrelated_code_does_not_suppress_s100() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set x [dict create a 1 b 2]\n# noqa: W100\nlindex $x 0\n",
    );
    assert!(
        has_code(&diags, "S100"),
        "S100 must still fire when the preceding noqa names an unrelated code: {diags:?}"
    );
}

// S103 (shared-value copy-on-write).

#[test]
fn s103_fires_on_shared_copy_mutation_as_hint_with_tight_range() {
    // The tight pattern: `set b $a`, `lappend b y`, `a` read afterwards —
    // tclsh-verified (8.6.14): b holds the same object as a until the
    // lappend, which duplicates the whole list before appending. The
    // range covers the mutating command; the severity is Hint (4).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set a [lrepeat 1000 x]\nset b $a\nlappend b y\nputs [llength $a]\n",
    );
    let s103: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("S103"))
        .collect();
    assert_eq!(s103.len(), 1, "expected exactly one S103: {diags:?}");
    let range = &s103[0]["range"];
    assert_eq!(range["start"]["line"], 2);
    assert_eq!(range["start"]["character"], 0);
    assert_eq!(range["end"]["line"], 2);
    assert_eq!(range["end"]["character"], 11, "must cover `lappend b y`");
    assert_eq!(
        s103[0].get("severity").and_then(Value::as_i64),
        Some(4), // Hint
        "S103 is a hint: {:?}",
        s103[0]
    );
}

#[test]
fn s103_silent_for_param_mutation_and_explicit_copy_and_dead_source() {
    let mut lsp = Lsp::tcl();
    // FP guard: mutating a parameter directly is idiomatic (the caller's
    // copy is the normal case) — silent.
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc p {l} {\n    lappend l x\n    return $l\n}\n");
    assert!(!has_code(&diags, "S103"), "param mutation FP: {diags:?}");

    // FP guard: an explicit copy is not a pure-var-ref pair — silent.
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set a [list 1 2 3]\nset b [lrange $a 0 end]\nlappend b y\nputs [llength $a]\n",
    );
    assert!(!has_code(&diags, "S103"), "explicit copy FP: {diags:?}");

    // FP guard: the source is dead past the mutation — silent (the sharing
    // is unwanted; deliberate under-approximation).
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set a [list 1 2 3]\nset b $a\nlappend b y\nputs [llength $b]\n",
    );
    assert!(!has_code(&diags, "S103"), "dead source FP: {diags:?}");

    // FP guard: array elements conflate onto one SSA symbol — silent.
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set arr(src) [list 1 2 3]\nset b $arr(src)\nlappend b y\nputs [llength $arr(src)]\n",
    );
    assert!(!has_code(&diags, "S103"), "array element FP: {diags:?}");
}

#[test]
fn s103_noqa_suppresses_and_shimmer_toggle_disables() {
    // `# noqa: S103` on the preceding line suppresses it through the live
    // pipeline (the shimmer-family suppression path).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "set a [list 1 2 3]\nset b $a\n# noqa: S103\nlappend b y\nputs [llength $a]\n",
    );
    assert!(
        !has_code(&diags, "S103"),
        "S103 must be suppressed by a preceding '# noqa: S103': {diags:?}"
    );
}

// W003 (dialect-gated expr operators).

#[test]
fn w003_tight_span_covers_only_the_operator() {
    // The diagnostic must highlight just the 2-byte `lt`, not the whole
    // `{$a lt $b}` condition or the enclosing `if`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.4\nif {$a lt $b} { puts hi }\n");
    let w003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W003"))
        .collect();
    assert_eq!(w003.len(), 1, "{diags:?}");
    let range = &w003[0]["range"];
    assert_eq!(range["start"]["line"], 1);
    assert_eq!(range["start"]["character"], 7);
    assert_eq!(range["end"]["line"], 1);
    assert_eq!(range["end"]["character"], 9, "span must cover only 'lt'");
}

#[test]
fn w003_repeated_operators_get_distinct_ranges_over_the_wire() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.4\nif {$a in $b && $c in $d} { puts hi }\n",
    );
    let w003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W003"))
        .collect();
    assert_eq!(w003.len(), 2, "{diags:?}");
    assert_ne!(w003[0]["range"], w003[1]["range"]);
}

#[test]
fn w003_message_cites_the_relevant_tip() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.4\nexpr {2 in {1 2 3}}\n");
    let w003: Vec<&Value> = diags
        .iter()
        .filter(|d| code_str(d).as_deref() == Some("W003"))
        .collect();
    assert_eq!(w003.len(), 1, "{diags:?}");
    assert!(message(w003[0]).contains("TIP 201"), "{}", message(w003[0]));
}

#[test]
fn w003_eda_vendor_dialect_does_not_over_fire_on_in() {
    // `xilinx-eda-tcl` is documented as running on top of a real Tcl 8.5
    // core, so TIP 201's `in` must not be flagged there.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: xilinx-eda-tcl\nexpr {2 in {1 2 3}}\n");
    assert!(!has_code(&diags, "W003"), "{diags:?}");
}

#[test]
fn w003_f5_tmsh_flags_string_relational_operators() {
    // `f5-tmsh` needs its own `SpecSurface` bit for W003 to fire — without
    // it, string relational operators go unflagged.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: f5-tmsh\nif {$a lt $b} { puts hi }\n");
    assert!(has_code(&diags, "W003"), "{diags:?}");
}

/// Per-call counter for the workspace-folder consumer-rename fixture dir.
static WS_FOLDER_RENAME_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The VS Code fixture shape for M8's consumer rename, driven end-to-end
/// through a REAL workspace folder (no `libraryPaths` config): the library
/// lives in a `rbclib/` subdirectory of the folder (with a `tclIndex`), the
/// consumer at the folder root calls `Rbc_ActiveLegend` bare, and a rename at
/// the consumer's call site must rewrite the library declaration.  Mirrors
/// `editors/vscode/src/test/renameSymbol.test.ts`'s M8 test so the
/// environment-specific path (workspace-scan indexing, not the
/// `libraryPaths` autoload tier) is pinned in the fast harness too.
#[test]
fn consumer_rename_resolves_through_a_real_workspace_folder_m8() {
    use std::sync::atomic::Ordering;

    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-ws-rename-{}-{}",
        std::process::id(),
        WS_FOLDER_RENAME_N.fetch_add(1, Ordering::Relaxed)
    ));
    let libdir = root.join("rbclib");
    std::fs::create_dir_all(&libdir).expect("mk lib dir");
    std::fs::write(
        libdir.join("graph.tcl"),
        "# Auto-loaded library procs (BLT/Rbc idiom) — reachable by bare name via the\n\
         # sibling tclIndex, with no `package require` in the caller.\n\
         proc Rbc_ActiveLegend {graph} {}\n\
         proc Rbc_ZoomStack {graph args} {}\n",
    )
    .expect("write graph.tcl");
    std::fs::write(
        libdir.join("tclIndex"),
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n\
         set auto_index(Rbc_ZoomStack) [list source [file join $dir graph.tcl]]\n",
    )
    .expect("write tclIndex");
    let consumer_path = root.join("autoloadLibrary.tcl");
    std::fs::write(&consumer_path, "Rbc_ActiveLegend .g\nRbc_ZoomStack .g\n")
        .expect("write consumer");

    let mut lsp = Lsp::tcl();
    // Attach the real folder (the fake `initialize` root indexes nothing) and
    // let the rescan index rbclib/graph.tcl from disk.
    let folder_uri = format!("file://{}", root.to_string_lossy());
    lsp.notify(
        "workspace/didChangeWorkspaceFolders",
        serde_json::json!({
            "event": {
                "added": [{ "uri": folder_uri, "name": "fixture" }],
                "removed": []
            }
        }),
    );

    let uri = format!("file://{}", consumer_path.to_string_lossy());
    lsp.open_document(&uri, "Rbc_ActiveLegend .g\nRbc_ZoomStack .g\n");

    // The folder scan runs asynchronously; poll the rename until the library
    // edit appears (or the deadline), exactly like the editor test.
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(15));
    let mut lib_lines: Vec<i64> = Vec::new();
    while std::time::Instant::now() < deadline && lib_lines.is_empty() {
        let resp = lsp.request(
            "textDocument/rename",
            serde_json::json!({
                "textDocument": { "uri": uri },
                "position": { "line": 0, "character": 3 },
                "newName": "Rbc_ShinyLegend"
            }),
        );
        if let Some(changes) = resp.get("changes").and_then(|c| c.as_object()) {
            for (target, edits) in changes {
                if target.ends_with("graph.tcl") {
                    lib_lines = edits
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.pointer("/range/start/line").and_then(Value::as_i64))
                        .collect();
                }
            }
        }
        if lib_lines.is_empty() {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    assert!(
        lib_lines.contains(&2),
        "the library declaration (graph.tcl line 2) must be rewritten: {lib_lines:?}"
    );

    // VS Code gates every rename behind `textDocument/prepareRename` — the
    // consumer document has no local declaration, so prepare must take the
    // workspace fall-through and accept with the call-site word's own range
    // (a `null` here made the editor abort with "The element can't be
    // renamed." before ever sending the rename).
    let prep = lsp.request(
        "textDocument/prepareRename",
        serde_json::json!({
            "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 3 }
        }),
    );
    assert_eq!(
        prep.pointer("/placeholder").and_then(Value::as_str),
        Some("Rbc_ActiveLegend"),
        "prepare accepts the consumer call site: {prep:?}"
    );
    assert_eq!(
        prep.pointer("/range/start/character")
            .and_then(Value::as_i64),
        Some(0),
        "the highlighted range is the call-site word: {prep:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

// -- Dialect-profile availability (dialect-profile-model.md): vendor
// dialects resolve their embedded Tcl core end-to-end — server →
// JSON-RPC → publishDiagnostics — via the composed (version|vendor) profile
// masks; the version ladder and the restricted iRules view still hold.

#[test]
fn iapps_embedded_84_trunk_gates_the_85_core_end_to_end() {
    // iApps ride the `f5-tcl` trunk — a fork of Tcl at 8.4.6 (measured,
    // bigip-irule-parser-measurements.md §4a: `dict`, `lassign` and
    // `apply` all fail in `IAppImplementation`) — so the 8.5 core draws
    // the availability diagnostics, while the 8.4 core stays clean.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("iapp");
    let diags = lsp.open_ready_lang(
        &uri,
        "dict set cfg pool p1\nlassign {a b} x y\napply {{v} {return $v}} 1\n",
        "tcl-iapp",
    );
    assert!(
        has_code(&diags, "W123") || has_code(&diags, "W002"),
        "iApps (8.4.6 trunk, measured) must gate the 8.5 core: {:?}",
        codes(&diags)
    );
    let uri2 = unique_uri("iapp");
    let diags2 = lsp.open_ready_lang(&uri2, "lappend cfg p1\nexec ls\n", "tcl-iapp");
    assert!(
        !has_code(&diags2, "W123") && !has_code(&diags2, "W002"),
        "the 8.4 core and the host's `exec` stay clean: {:?}",
        codes(&diags2)
    );
}

#[test]
fn iapps_86_core_still_draws_w123_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("iapp");
    let diags = lsp.open_ready_lang(&uri, "lmap x {1 2} {set x}\n", "tcl-iapp");
    assert!(
        has_code(&diags, "W123"),
        "lmap is 8.6 — unavailable on the iApps 8.5 base: {:?}",
        codes(&diags)
    );
}

#[test]
fn expect_embedded_86_core_is_clean_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("exp");
    let diags = lsp.open_ready_lang(
        &uri,
        "spawn ssh host\ndict set cfg k v\ncoroutine pump ::apply {{} {}}\n",
        "tcl-expect",
    );
    assert!(
        !has_code(&diags, "W123") && !has_code(&diags, "W002"),
        "expect (Tcl 8.6 base) must resolve 8.6 core + expect surface cleanly: {:?}",
        codes(&diags)
    );
}

#[test]
fn irules_banned_commands_still_flag_end_to_end() {
    // The iRules profile is unchanged by the composed-mask fix: 8.4 core that
    // carries no iRules row still draws W002 in a `when` handler.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("irule");
    let diags = lsp.open_ready_lang(
        &uri,
        "when HTTP_REQUEST {\n  exec /bin/true\n}\n",
        "tcl-irule",
    );
    assert!(
        has_code(&diags, "W002"),
        "exec is banned in iRules: {:?}",
        codes(&diags)
    );
}

#[test]
fn argument_dsl_rung_gates_format_and_string_is_end_to_end() {
    // §6: the argument mini-languages validate against the
    // dialect's effective Tcl version. iRules embed Tcl 8.4.6, so the
    // 8.6-introduced `format %b` and the 9.0-introduced `string is dict`
    // both flag; the same source is clean on a 9.0 host.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("irule");
    let diags = lsp.open_ready_lang(
        &uri,
        "when HTTP_REQUEST {\n  set x [format %b 5]\n  set y [string is dict {a 1}]\n}\n",
        "tcl-irule",
    );
    assert!(
        has_code(&diags, "W138") && has_code(&diags, "W137"),
        "8.4-embedded iRules must flag %b (8.6+) and the dict class (9.0+): {:?}",
        codes(&diags)
    );
    let uri2 = unique_uri("tcl90");
    let diags2 = lsp.open_ready_lang(
        &uri2,
        "set x [format %b 5]\nset y [string is dict {a 1}]\n",
        "tcl9.0",
    );
    assert!(
        !has_code(&diags2, "W138") && !has_code(&diags2, "W137"),
        "a 9.0 host accepts both: {:?}",
        codes(&diags2)
    );
}

#[test]
fn tmsh_first_class_gates_both_directions_end_to_end() {
    // D8, corrected by measurement (bigip-irule-parser-measurements.md
    // §4a): a tmsh document analyses under TCL84|TMSH — the tmsh::
    // surface and the 8.4 core are clean, while the 8.5+ core draws the
    // availability diagnostics (a tmsh `cli script` fails every 8.5
    // discriminator, `dict` included).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tmsh");
    let diags = lsp.open_ready_lang(
        &uri,
        "tmsh::create ltm pool p1\nlappend cfg v\n",
        "tcl-tmsh",
    );
    assert!(
        !has_code(&diags, "W123") && !has_code(&diags, "W002"),
        "tmsh surface + 8.4 core must be clean: {:?}",
        codes(&diags)
    );
    let uri2 = unique_uri("tmsh");
    let diags2 = lsp.open_ready_lang(&uri2, "dict set cfg k v\n", "tcl-tmsh");
    assert!(
        has_code(&diags2, "W123") || has_code(&diags2, "W002"),
        "dict is 8.5 — unavailable on the tmsh 8.4.6 trunk: {:?}",
        codes(&diags2)
    );
}

#[test]
fn bpf_first_class_admits_90_core_end_to_end() {
    // bpf = TCL90|BPF — 9.0-era core (lmap, dict) is
    // real, and the bpf surface resolves.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("bpf");
    let diags = lsp.open_ready_lang(&uri, "dict set cfg k v\nlmap x {1 2} {set x}\n", "tcl-bpf");
    assert!(
        !has_code(&diags, "W123") && !has_code(&diags, "W002"),
        "9.0 core is real under bpf: {:?}",
        codes(&diags)
    );
}

#[test]
fn irules_subcommands_named_like_banned_commands_are_clean_end_to_end() {
    // `DNS::header cd` (the DNS Checking-Disabled flag) and `IP::stats in`
    // (inbound stats) are real iRules subcommands whose names collide with
    // the banned `cd` command and the `in` operator spelling. The old bulk
    // name-keyed tagging hid them and drew
    // spurious availability/subcommand diagnostics; exclusion is keyed on
    // the resolved spec now, never on a bare name.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("irule");
    let diags = lsp.open_ready_lang(
        &uri,
        "when DNS_REQUEST {\n  DNS::header cd\n}\nwhen CLIENT_ACCEPTED {\n  IP::stats in\n}\n",
        "tcl-irule",
    );
    assert!(
        !has_code(&diags, "W001") && !has_code(&diags, "W002") && !has_code(&diags, "W123"),
        "real iRules subcommands must not be hidden by name collisions: {:?}",
        codes(&diags)
    );
}

// Every built-in `expr` math function (`sin(...)`, `max(...)`, ...) must
// not fire W123. `expr_function_call_records_a_mathfunc_invocation`
// (commands.rs) resolves the call to `::tcl::mathfunc::<name>`; the W123
// pass must recognise that qualified name even when no same-named user
// proc shadows it.

#[test]
fn issue_968_builtin_expr_math_functions_are_clean_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x [expr {sin(1.0) + max(1, 2, 3)}]\nputs $x\n");
    assert!(
        !has_code(&diags, "W123"),
        "issue #968: built-in expr math functions must not draw W123: {:?}",
        codes(&diags)
    );
}

#[test]
fn issue_968_nested_expr_math_functions_are_clean_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x [expr {sqrt(abs($y))}]\n");
    assert!(
        !has_code(&diags, "W123"),
        "nested built-in expr math functions must not draw W123: {:?}",
        codes(&diags)
    );
}

#[test]
fn issue_968_unknown_expr_function_still_w123_end_to_end() {
    // Control: the fix must not swallow a genuinely unknown function name.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "set x [expr {frobnicate(1)}]\n");
    assert!(
        has_code(&diags, "W123"),
        "an unknown expr function must still draw W123: {:?}",
        codes(&diags)
    );
    assert!(
        diags.iter().any(|d| message(d).contains("frobnicate")),
        "message names the unknown function: {diags:?}",
    );
}

#[test]
fn issue_968_version_gated_math_function_dual_fires_end_to_end() {
    // `min`/`max` are TIP 232 (Tcl 8.5+) — under an 8.4 document the name
    // is a real function elsewhere but disabled here, so both the
    // dialect-availability diagnostic (W002) and the unresolved-command
    // diagnostic (W123) fire, matching the established dual-fire precedent
    // for a dialect-disabled registry builtin (e.g. `lmap` under an 8.5
    // host, exercised by `iapps_86_core_still_draws_w123_end_to_end` above).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl84");
    let diags = lsp.open_ready_lang(&uri, "set x [expr {min(1, 2)}]\n", "tcl8.4");
    assert!(
        has_code(&diags, "W002") && has_code(&diags, "W123"),
        "min() under tcl8.4 must draw both W002 and W123: {:?}",
        codes(&diags)
    );

    let uri2 = unique_uri("tcl86");
    let diags2 = lsp.open_ready_lang(&uri2, "set x [expr {min(1, 2)}]\n", "tcl8.6");
    assert!(
        !has_code(&diags2, "W002") && !has_code(&diags2, "W123"),
        "min() under tcl8.6 must be clean: {:?}",
        codes(&diags2)
    );
}

/// The **plain-command** spelling of a math function,
/// `tcl::mathfunc::isinf`, is a real, directly-callable, version-gated
/// command and not only an `expr` production. The registry carries it, so
/// the generic per-dispatch-site availability check fires for free; this pins
/// that it really reaches the wire, which the registry-level unit test
/// (`mathfunc_command_spellings_are_registered_and_gated`) cannot show.
///
/// Oracle:
///
/// ```text
/// $ tclsh8.6 -c 'set r [tcl::mathfunc::isinf 1.0]'
/// invalid command name "tcl::mathfunc::isinf"     (exit 1)
/// $ tclsh9.0 -c 'puts [tcl::mathfunc::isinf 1.0]'
/// 0                                                (exit 0)
/// ```
#[test]
fn issue_923_idx103_plain_command_mathfunc_is_dialect_gated_end_to_end() {
    let mut lsp = Lsp::tcl();
    let src = "set r [tcl::mathfunc::isinf 1.0]\n";

    let uri86 = unique_uri("idx103-86");
    let diags86 = lsp.open_ready_lang(&uri86, src, "tcl8.6");
    assert!(
        has_code(&diags86, "W002"),
        "`isinf` arrived in 9.0; calling `tcl::mathfunc::isinf` under an 8.6 \
         document is a real `invalid command name` and must draw W002: {:?}",
        codes(&diags86)
    );
    assert!(
        diags86
            .iter()
            .any(|d| code_str(d).as_deref() == Some("W002")
                && message(d).contains("tcl::mathfunc::isinf")),
        "the W002 must name the qualified command it gated: {diags86:?}",
    );

    let uri90 = unique_uri("idx103-90");
    let diags90 = lsp.open_ready_lang(&uri90, src, "tcl9.0");
    assert!(
        !has_code(&diags90, "W002") && !has_code(&diags90, "W123"),
        "under tcl9.0 the same call is valid and must be clean: {:?}",
        codes(&diags90)
    );

    // TN control: the `expr` spelling of the same function is gated
    // identically, so the two spellings cannot drift apart.
    let uri_expr = unique_uri("idx103-expr86");
    let diags_expr = lsp.open_ready_lang(&uri_expr, "set r [expr {isinf(1.0)}]\n", "tcl8.6");
    assert!(
        has_code(&diags_expr, "W002"),
        "the expr spelling must stay gated too: {:?}",
        codes(&diags_expr)
    );
}

/// The VS Code extension contributes *undotted* version-pinned language ids
/// (`tcl84` … `tcl91`) — a dotted id cannot carry a `configurationDefaults`
/// override. The server must resolve them to the same dialects
/// the dotted forms resolve to, while still accepting the dotted ids the other
/// editor integrations send.
#[test]
fn undotted_vscode_language_ids_resolve_to_the_same_dialect_end_to_end() {
    let mut lsp = Lsp::tcl();
    for language_id in ["tcl84", "tcl8.4"] {
        let uri = unique_uri("undotted84");
        let diags = lsp.open_ready_lang(&uri, "set x [expr {min(1, 2)}]\n", language_id);
        assert!(
            has_code(&diags, "W002") && has_code(&diags, "W123"),
            "min() under languageId {language_id} must resolve to the 8.4 dialect \
             and draw both W002 and W123: {:?}",
            codes(&diags)
        );
    }
    for language_id in ["tcl86", "tcl8.6"] {
        let uri = unique_uri("undotted86");
        let diags = lsp.open_ready_lang(&uri, "set x [expr {min(1, 2)}]\n", language_id);
        assert!(
            !has_code(&diags, "W002") && !has_code(&diags, "W123"),
            "min() under languageId {language_id} must resolve to the 8.6 dialect \
             and stay clean: {:?}",
            codes(&diags)
        );
    }
    for language_id in ["tcl90", "tcl9.0"] {
        let uri = unique_uri("undotted90");
        let diags = lsp.open_ready_lang(&uri, "set x [expr {min(1, 2)}]\n", language_id);
        assert!(
            !has_code(&diags, "W002") && !has_code(&diags, "W123"),
            "min() under languageId {language_id} must resolve to the 9.0 dialect \
             and stay clean: {:?}",
            codes(&diags)
        );
    }
}

#[test]
fn issue_968_expr_function_after_rename_away_still_w123_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "rename ::tcl::mathfunc::sin {}\nset x [expr {sin(1.0)}]\n",
    );
    assert!(
        has_code(&diags, "W123"),
        "a call through a renamed-away mathfunc must be unresolved: {:?}",
        codes(&diags)
    );
}

#[test]
fn issue_968_user_defined_mathfunc_override_still_resolves_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc ::tcl::mathfunc::myfunc {x} { return $x }\nset r [expr {myfunc(1)}]\n",
    );
    assert!(
        !has_code(&diags, "W123"),
        "a user-defined mathfunc override must resolve end-to-end: {:?}",
        codes(&diags)
    );
}

/// `Vector3d.tcl`'s `method * {type}` reads `$other`, a variable
/// belonging to a *sibling* method (`DotProduct {other}`), never bound in
/// `*`'s own scope — tclsh 8.6/9.0.4 both crash with `can't read "other":
/// no such variable` the instant `*` runs on an object operand. The entire
/// CFG/SSA dataflow diagnostic family (W210 read-before-set and its
/// siblings) must run on every `TclOO`/snit method body, not just plain
/// `proc` bodies — the per-function diagnostic loop must iterate
/// `cu.methods` as well as `cu.procedures`. The identical unbound-read
/// shape inside a plain `proc` already fires W210.
#[test]
fn method_body_unbound_sibling_parameter_read_flags_w210_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Vector3d {\n    variable _x\n    constructor {x} { ::set _x $x }\n    method DotProduct {other} { ::return [::expr {$_x * $other}] }\n    method Buggy {type} { ::return $other }\n}\n",
    );
    assert!(
        has_code(&diags, "W210"),
        "the unbound `$other` read inside Buggy must flag: {:?}",
        codes(&diags)
    );
}

/// FP guard: the check must not flood false W210s on ordinary
/// instance-variable reads or a method's own parameters —
/// `TclOO` auto-binds class-level `variable` declarations in every
/// method's scope with no visible `variable` statement in the body itself.
#[test]
fn method_body_instance_variable_and_own_parameter_reads_stay_clean_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create P {\n    variable _x\n    constructor {x} { set _x $x }\n    method DotProduct {other} { return [expr {$_x * $other}] }\n}\n",
    );
    assert!(
        !has_code(&diags, "W210"),
        "legitimate instance-variable / own-parameter reads must not flag: {:?}",
        codes(&diags)
    );
}

/// `tcl::OptProc` (the `opt` package's automatic-option-parsing proc
/// definer) needs its own `AnalyserHookId` — without one, `all_procs`
/// keeps the stub's `{}`-arity `ProcDef` and every real call falsely draws
/// "wrong number of arguments" (E003). tclsh 9.0/8.6 confirm the runtime
/// always installs `::proc $name args {...}`, so any call arity is
/// legitimate.
#[test]
fn opt_proc_real_call_draws_no_false_arity_diagnostic_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require opt\n::tcl::OptProc greet {child -use -display} { return $child }\ngreet a b c\n",
    );
    assert!(
        !has_code(&diags, "E003") && !has_code(&diags, "W123"),
        "a real tcl::OptProc call must never draw a false arity or unknown-command diagnostic: {:?}",
        codes(&diags)
    );
}

#[test]
fn dict_with_counts_its_dictionary_as_used() {
    for (head, private_call) in [("::tcl::dict::with", true), ("dict with", false)] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let source = format!(
            "proc show {{}} {{\n    set d {{a 1}}\n    {head} d {{puts $a}}\n}}\n\
             proc unused_control {{}} {{\n    set unused 1\n    return ok\n}}\n"
        );
        let diags = lsp.open_ready(&uri, &source);
        assert_eq!(
            on_line(&diags, "W211"),
            BTreeSet::from([5]),
            "{head}: {diags:?}"
        );
        let hits = with_code(&diags, "W143");
        if private_call {
            assert_eq!(
                on_line(&diags, "W143"),
                BTreeSet::from([2]),
                "{head}: {diags:?}"
            );
            assert_eq!(hits.len(), 1, "{head}: {diags:?}");
            assert!(message(&hits[0]).contains("dict with"), "{head}: {diags:?}");
        } else {
            assert!(hits.is_empty(), "{head}: {diags:?}");
        }
    }
}

/// A dictionary body binds the keys its dictionary holds when it runs: a
/// `dict unset` before it removes one and a `dict set` adds one (#2246).
#[test]
fn dict_body_binds_the_keys_its_dictionary_holds_when_it_runs() {
    for (source, expected) in [
        (
            "set d {a 1}\ndict unset d a\ndict with d {puts $a}\n",
            BTreeSet::from([2]),
        ),
        (
            "proc p {} {\n    set d {a 1}\n    dict unset d a\n    dict update d a v {puts $v}\n}\n",
            BTreeSet::from([3]),
        ),
        (
            "proc p {} {\n    set d {a 1}\n    dict set d b 2\n    dict with d {puts \"$a $b\"}\n}\n",
            BTreeSet::new(),
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let diags = lsp.open_ready(&unique_uri("tcl"), source);
        assert_eq!(on_line(&diags, "W210"), expected, "{source}: {diags:?}");
    }
}

/// An `[info exists x]` guard does not cover a read after an `unset` in its
/// body, inside the body or after it (#2371).
#[test]
fn existence_guard_does_not_cover_a_later_unset() {
    for (source, expected) in [
        (
            "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        puts $x\n    }\n}\n",
            BTreeSet::from([4]),
        ),
        (
            "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n    }\n    puts $x\n}\n",
            BTreeSet::from([5]),
        ),
        (
            "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        puts $x\n    }\n}\n",
            BTreeSet::new(),
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let diags = lsp.open_ready(&unique_uri("tcl"), source);
        assert_eq!(on_line(&diags, "W210"), expected, "{source}: {diags:?}");
    }
}

/// A direct call into a private `::tcl::` implementation
/// namespace is flagged W143 with a concrete public-command suggestion.
#[test]
fn direct_private_tcl_namespace_call_is_w143_with_suggestion() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "::tcl::dict::create a 1\n");
    let hits = with_code(&diags, "W143");
    assert_eq!(
        hits.len(),
        1,
        "expected exactly one W143: {:?}",
        codes(&diags)
    );
    assert!(
        message(&hits[0]).contains("dict create"),
        "expected the concrete 'dict create' suggestion in the message, got: {:?}",
        message(&hits[0])
    );
}

/// The ordinary public ensemble call is never flagged, nor is a user's own
/// namespace nested under `tcl::`, nor Tcl's own public `tcl::`-rooted
/// namespaces (`tcl::mathop`/`tcl::mathfunc`).
#[test]
fn public_and_user_owned_tcl_namespaces_are_not_w143() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "dict create a 1\n\
         namespace eval ::tcl::mycustom { proc foo {} {} }\n\
         ::tcl::mycustom::foo\n\
         ::tcl::mathop::+ 1 2\n\
         tcl::mathop::* 2 3\n\
         ::tcl::mathfunc::sin 0\n\
         tcl::mathfunc::max 1 2\n",
    );
    assert!(
        !has_code(&diags, "W143"),
        "no public/user-owned namespace call should draw W143: {:?}",
        codes(&diags)
    );
}

/// tcllib publishes public packages *inside* `::tcl::chan` (the whole
/// `virtchannel_base` module), so W143's namespace claim there is
/// tail-restricted to real `chan` ensemble subcommands — a
/// `tcl::chan::memchan` call must never be flagged, and must never draw
/// W143 alongside the W120 that asks for its `package require`.
#[test]
fn public_tcllib_channel_packages_are_not_w143() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require tcl::chan::memchan\n\
         set c [tcl::chan::memchan]\n\
         set f [tcl::chan::fifo]\n",
    );
    assert!(
        !has_code(&diags, "W143"),
        "public tcllib virtchannel packages must not draw W143: {:?}",
        codes(&diags)
    );
}

/// A file that defines the command itself owns that name — a user's own
/// `proc ::tcl::dict::mine` is not a call into Tcl's internals.
#[test]
fn own_proc_in_a_private_namespace_is_not_w143() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "namespace eval ::tcl::dict { proc mine {d} { return $d } }\n\
         ::tcl::dict::mine {a 1}\n",
    );
    assert!(
        !has_code(&diags, "W143"),
        "a self-defined private-namespace command must not draw W143: {:?}",
        codes(&diags)
    );
}

// Lowering's OO extraction is driven by the registry definer grammars, so
// `oo::objdefine`, snit, and itcl method bodies must be analysed end to
// end and produce diagnostics like any other method body.

/// TP: an unbound read inside an `oo::objdefine` method body reaches the
/// client as W210.
#[test]
fn objdefine_method_body_w210_reaches_the_client() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create C {}\n\
         set k [C new]\n\
         oo::objdefine $k {\n\
             method probe {} { ::return $neverBound }\n\
         }\n",
    );
    assert!(
        has_code(&diags, "W210"),
        "objdefine method body W210 must publish: {:?}",
        codes(&diags)
    );
}

/// FP guard: the objdefine block's own per-object `variable` binds the name
/// in the per-object method's frame — no W210.
#[test]
fn objdefine_per_object_variable_read_publishes_no_w210() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create C {}\n\
         set k [C new]\n\
         oo::objdefine $k {\n\
             variable z\n\
             method probe {} { if {[info exists z]} { return $z }\nreturn {} }\n\
         }\n",
    );
    assert!(
        !has_code(&diags, "W210"),
        "per-object variable read must not flag: {:?}",
        codes(&diags)
    );
}

// W315 covers `oo::objdefine` bodies, judged against the binding's
// cross-block per-object member state.

/// TP: a per-object retraction of a member nothing declares per-object
/// aborts the object definition in real Tcl (`method ghost does not exist`,
/// 9.0.4 / 8.6.14 — a per-object retraction never reaches a class member),
/// and the report reaches the client.
#[test]
fn objdefine_retraction_of_undeclared_member_publishes_w315() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create C { method ghost {} { return g } }\n\
         set k [C new]\n\
         oo::objdefine $k { deletemethod ghost }\n",
    );
    assert!(
        has_code(&diags, "W315"),
        "objdefine retract-of-undeclared must publish W315: {:?}",
        codes(&diags)
    );
}

/// TN (CRITICAL FP guard): the cross-block shape that kept W315 out of
/// `oo::objdefine` — a second block retracting what the first declared is
/// legal, and the seeded walk must stay silent.
#[test]
fn objdefine_cross_block_retraction_publishes_no_w315() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create C {}\n\
         set k [C new]\n\
         oo::objdefine $k { method im {} { return i } }\n\
         oo::objdefine $k { deletemethod im }\n",
    );
    assert!(
        !has_code(&diags, "W315"),
        "retracting a member an earlier block declared is legal: {:?}",
        codes(&diags)
    );
}

/// TP + FP guard in one: a snit method body is analysed (unbound read
/// flags) while the injected implicits (`self`/`type`/`options`) and the
/// declared type variable stay clean.
#[test]
fn snit_method_bodies_are_analysed_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "snit::type Dog {\n\
             variable name\n\
             method bark {} { return $neverBound }\n\
             method describe {} { return \"$self $type $name\" }\n\
         }\n",
    );
    assert_eq!(
        on_line(&diags, "W210"),
        [2].into_iter().collect::<BTreeSet<i64>>(),
        "exactly the unbound read must flag: {:?}",
        codes(&diags)
    );
}

/// TP: an itcl method body is analysed end to end; `this` and declared
/// instance/common variables stay clean.
#[test]
fn itcl_method_bodies_are_analysed_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "itcl::class Toaster {\n\
             variable crumbs 0\n\
             public method toast {} { return $neverBound }\n\
             public method status {} { return \"$this $crumbs\" }\n\
         }\n",
    );
    assert_eq!(
        on_line(&diags, "W210"),
        [2].into_iter().collect::<BTreeSet<i64>>(),
        "exactly the unbound read must flag: {:?}",
        codes(&diags)
    );
}

// Caller-frame injection through `upvar` / `uplevel`.
//
// The compiler-unit twins live in `tcl-compiler/tests/caller_frame_effects.rs`.
// These pin the same facts through the **live server**, whose incremental
// per-item analysis is a different code path from the whole-file walk those
// tests drive — a regression confined to the diagnostic-publishing pipeline
// would be invisible to them.

/// The `setdef` / `estruct` out-parameter shape: `upvar 1 $name local`
/// plus a write through the alias, called with a literal name. tclsh
/// 9.0.4 / 8.6.16: `things::estruct itemLegend1 tree1` leaves
/// `itemLegend1` set in the caller.
#[test]
fn an_upvar_out_parameter_draws_no_false_read_before_set_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "namespace eval things {\n    proc estruct {name value} {\n        upvar 1 $name obj\n        set obj [dict create v $value]\n    }\n}\nproc build {} {\n    things::estruct itemLegend1 tree1\n    return [dict get $itemLegend1 v]\n}\n",
    );
    assert!(
        !has_code(&diags, "W210"),
        "the helper's upvar creates `itemLegend1` in build's frame: {:?}",
        codes(&diags)
    );
}

/// TP control for the test above — the suppression is per-name, so a local
/// the helper never touches is still read-before-set (tclsh 9.0.4 / 8.6.16
/// raise `can't read "neverSet"`).
#[test]
fn an_unrelated_local_still_draws_read_before_set_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc estruct {name value} {\n    upvar 1 $name obj\n    set obj $value\n}\nproc build {} {\n    estruct itemLegend1 tree1\n    return $neverSet\n}\n",
    );
    let hits = with_code(&diags, "W210");
    assert_eq!(hits.len(), 1, "exactly one W210: {:?}", codes(&diags));
    assert!(
        message(&hits[0]).contains("neverSet"),
        "and it must be the unrelated local: {:?}",
        message(&hits[0])
    );
}

/// `argparse` injects caller-frame locals from its own definition
/// list, none of which the proc's own text assigns. tclsh 9.0.4 / 8.6.16
/// (argparse 0.5): `upvarProc p 1 2` prints `a=… b=1 c=2`.
#[test]
fn argparse_injected_locals_draw_no_false_read_before_set_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require argparse\nproc upvarProc {args} {\n    argparse {\n        {a -upvar}\n        b\n        c\n    }\n    puts \"a=$a b=$b c=$c\"\n}\n",
    );
    assert!(
        !has_code(&diags, "W210"),
        "argparse's DSL creates a/b/c in this very frame: {:?}",
        codes(&diags)
    );
}

/// The helper binds both names in the #2576 follow-up. Omitting `msg`
/// from the literal list leaves the read on the empty-input path unbound.
#[test]
fn loop_selected_caller_writes_match_the_actual_list_end_to_end_2960() {
    let helper = "proc ldset {varList to default} {\n    foreach var $varList {\n        \
                  upvar $var variable\n        set variable $default\n    }\n}\n";
    let body = "    ldset {opts msg} -to {}\n    foreach line [split $body \"\\n\"] {\n        \
                lappend opts [string trim $line]\n    }\n    if {[llength $opts]} {\n        \
                append msg \"some text\"\n    }\n";
    let mut lsp = Lsp::tcl();
    for tail in ["    return $msg\n", "    puts $msg\n"] {
        let uri = unique_uri("tcl");
        let src = format!("{helper}proc infoErrorProc {{body}} {{\n{body}{tail}}}\n");
        let diags = lsp.open_ready(&uri, &src);
        assert!(!has_code(&diags, "W210"), "{src}: {:?}", codes(&diags));
    }
    let uri = unique_uri("tcl");
    let missing = body.replace("{opts msg}", "{opts}");
    let src = format!("{helper}proc infoErrorProc {{body}} {{\n{missing}    return $msg\n}}\n");
    let diags = lsp.open_ready(&uri, &src);
    let read = src
        .lines()
        .position(|line| line == "    return $msg")
        .unwrap();
    assert_eq!(
        on_line(&diags, "W210"),
        BTreeSet::from([i64::try_from(read).unwrap()]),
        "{src}"
    );

    // With no such helper, a `return` of a name only one branch sets is one.
    let uri = unique_uri("tcl");
    let src = "proc p {c} {\n    if {$c} {\n        set msg x\n    }\n    return $msg\n}\n";
    let diags = lsp.open_ready(&uri, src);
    assert_eq!(
        on_line(&diags, "W210"),
        BTreeSet::from([4]),
        "{:?}",
        codes(&diags)
    );
}

#[test]
fn same_frame_alias_word_order_end_to_end_2658() {
    let source = |words| {
        format!("proc p {{}} {{\n    upvar 0 target alias\n    puts [list {words}]\n}}\np\n")
    };
    let mut lsp = Lsp::tcl();
    let safe = source("[set alias 7] $target");
    let diags = lsp.open_ready(&unique_uri("tcl"), &safe);
    assert!(!has_code(&diags, "W210"), "{:?}", codes(&diags));
    let reverse = source("$target [set alias 7]");
    let diags = lsp.open_ready(&unique_uri("tcl"), &reverse);
    assert_eq!(on_line(&diags, "W210"), BTreeSet::from([2]));

    let imported = format!(
        "namespace eval replacement {{proc set {{args}} {{return ignored}}; namespace export set}}\n\
         namespace import -force ::replacement::set\n{safe}"
    );
    let diags = lsp.open_ready(&unique_uri("tcl"), &imported);
    assert!(on_line(&diags, "W210").contains(&4), "{:?}", codes(&diags));
}

#[test]
fn computed_trace_subcommands_guard_same_frame_alias_proof_2658() {
    let mut lsp = Lsp::tcl();
    for registration in [
        "trace $operation execution set leave clear_target",
        "list [trace $operation execution set leave clear_target]",
        "interp alias {} installTrace {} trace\ninstallTrace $operation execution set leave clear_target",
        "interp alias {} installTrace {} trace\nlist [installTrace $operation execution set leave clear_target]",
    ] {
        let src = format!(
            "proc clear_target {{args}} {{upvar 1 target target; unset -nocomplain target}}\n\
             set operation add\n{registration}\n\
             proc p {{}} {{\n    upvar 0 target alias\n    puts [list [set alias 7] $target]\n}}\np\n"
        );
        let read_line = src
            .lines()
            .position(|line| line.contains("$target"))
            .unwrap();
        let diags = lsp.open_ready(&unique_uri("tcl"), &src);
        assert!(
            on_line(&diags, "W210").contains(&i64::try_from(read_line).unwrap()),
            "{src}: {:?}",
            codes(&diags)
        );
    }
}

/// A helper whose caller-frame script spells the one name it writes
/// (`uplevel 1 [list set from 1]`) may set `from` in its caller and nothing
/// else, so a read of a name nobody sets after the call is still one before
/// it is set (C214); a helper running a computed script there may set any
/// name, and a read after it is none. tclsh 8.6.18 / 9.0.5: `a` raises
/// `can't read "nodata"`, `d` prints 1 and `e` prints 1.
#[test]
fn a_caller_frame_write_sets_only_the_names_it_spells_end_to_end() {
    let src = "proc F {} {uplevel 1 [list set from 1]}\n\
               proc H {body} {uplevel 1 $body}\n\
               proc a {} {F; puts $nodata}\n\
               proc d {} {F; puts $from}\n\
               proc e {} {H {set x 1}; puts $x}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, src);
    assert_eq!(
        on_line(&diags, "W210"),
        BTreeSet::from([2]),
        "{:?}",
        codes(&diags)
    );
}

/// The **cross-file** half:
/// `setdef` lives in `utils.tcl`, the caller in `options.tcl`, and only a
/// `pkgIndex.tcl` ties them together, so the caller's compilation unit
/// holds no definition of `setdef` at all.  tclsh 9.0.4 / 8.6.16 running
/// the real four-file layout: `demo::build {a b c}` returns
/// `{nothing str no} {nothing str no} {nothing str no}`.
#[test]
fn a_cross_file_upvar_helper_draws_no_false_read_before_set_end_to_end() {
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-xfile-upvar-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos(),
    ));
    std::fs::create_dir_all(&root).expect("create workspace root");
    std::fs::write(
        root.join("utils.tcl"),
        "namespace eval demo {}\nproc demo::setdef {d key args} {\n    upvar 1 $d _dict\n    dict set _dict $key $args\n}\n",
    )
    .expect("write utils.tcl");
    let options = root.join("options.tcl");
    let text = "proc demo::build {items} {\n    set opts {}\n    foreach item $items {\n        setdef options name -default nothing\n        lappend opts [dict get $options name]\n        set options {}\n    }\n    return $opts\n}\n";
    std::fs::write(&options, text).expect("write options.tcl");

    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = format!("file://{}", options.to_string_lossy());
    let diags = lsp.open_ready(&uri, text);
    assert!(
        !has_code(&diags, "W210"),
        "a helper this file cannot see may create `options` through upvar: {:?}",
        codes(&diags)
    );

    // TP control, same session: a name the opaque call never spells is
    // still read-before-set.
    let control = root.join("control.tcl");
    let control_text = "proc demo::build2 {} {\n    setdef options name -default nothing\n    return $neverPassed\n}\n";
    std::fs::write(&control, control_text).expect("write control.tcl");
    let control_uri = format!("file://{}", control.to_string_lossy());
    let control_diags = lsp.open_ready(&control_uri, control_text);
    let hits = with_code(&control_diags, "W210");
    assert_eq!(
        hits.len(),
        1,
        "exactly one W210: {:?}",
        codes(&control_diags)
    );
    assert!(
        message(&hits[0]).contains("neverPassed"),
        "and it must be the name the call never spells: {:?}",
        message(&hits[0])
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The `tcl::OptProc` arity trade-off is a deliberate choice, not an
/// oversight.
///
/// The definer installs `::proc $name args {…}` at run time, so the
/// declared optlist says nothing about how many *positional* arguments a
/// call may pass; C Tcl enforces it from the parsed optlist at call time,
/// which is a runtime fact this analysis does not model. tclsh 9.0.4 /
/// 8.6.16 do raise `too many arguments` for the overflow below — and this
/// analysis deliberately stays silent about it, because the only
/// alternative was a false E003 on legitimate calls. Both halves are
/// asserted so the asymmetry cannot drift unnoticed.
#[test]
fn opt_proc_arity_is_deliberately_unchecked_in_both_directions_end_to_end() {
    let mut lsp = Lsp::tcl();
    for call in ["greet interp1", "greet interp1 extraPositionalArg"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(
            &uri,
            &format!(
                "package require opt\n::tcl::OptProc greet {{child -use -display}} {{ return $child }}\n{call}\n"
            ),
        );
        assert!(
            !has_code(&diags, "E002") && !has_code(&diags, "E003"),
            "OptProc calls draw no arity diagnostic either way — `{call}`: {:?}",
            codes(&diags)
        );
    }
    // TN control — an ordinary proc still gets real arity checking, so the
    // silence above is scoped to the definer and not a global retreat.
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc plain {a} { return $a }\nplain 1 2\n");
    assert!(
        has_code(&diags, "E002") || has_code(&diags, "E003"),
        "an ordinary proc must still be arity-checked: {:?}",
        codes(&diags)
    );
}

/// `rename OLD NEW` must validate that `OLD`
/// resolves to a known command.
///
/// tclsh 9.0.4 and 8.6.16 both abort the script:
/// `can't rename "definitelyNotDefinedAnywhere": command doesn't exist`
/// (exit 1). The whole rename statement is a guaranteed runtime error, so
/// the source word draws W123 end to end.
#[test]
fn w123_rename_of_a_nonexistent_command_is_published() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "rename definitelyNotDefinedAnywhere someAlias\n");
    assert!(
        has_code(&diags, "W123"),
        "the rename source must be resolved like any other command word: {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| message(d).contains("definitelyNotDefinedAnywhere")),
        "the message names the missing command: {diags:?}"
    );
}

/// The delete form of the same statement. tclsh: `can't delete
/// "totallyBogusCommand": command doesn't exist` (exit 1) — `rename X {}`
/// was the form the original fix nearly missed.
#[test]
fn w123_deleting_rename_of_a_nonexistent_command_is_published() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "rename totallyBogusCommand {}\nputs done\n");
    assert!(
        has_code(&diags, "W123"),
        "`rename X {{}}` deletes X, so X must exist: {diags:?}"
    );
    assert_eq!(
        on_line(&diags, "W123"),
        [0].into_iter().collect::<BTreeSet<i64>>(),
        "flagged at the rename statement, nowhere else: {diags:?}"
    );
}

/// TN control for the two above: renaming a command that really does exist
/// is silent, so the check is a resolution, not a blanket flag on `rename`.
#[test]
fn w123_rename_of_an_existing_command_is_silent() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc greet {} { return hi }\nrename greet hello\nrename puts _oldputs\n",
    );
    assert!(
        !has_code(&diags, "W123"),
        "a user proc and a builtin are both renameable: {diags:?}"
    );
}

/// A variable assigned indirectly through
/// `uplevel` in an outer frame is not read-before-set, however many ordinary
/// call frames sit between the writer and the frame it writes.
///
/// Oracle (tclsh 9.0.4 and 8.6.16, byte-identical): the script below prints
/// `99` — `answer` really is set in `outer`'s frame by a proc `outer` never
/// calls directly.
#[test]
fn w210_not_published_for_a_multi_frame_uplevel_assignment() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc setUp2 {var} {\n    uplevel 2 [list set $var 99]\n}\n\
         proc middle {} {\n    setUp2 answer\n}\n\
         proc outer {} {\n    middle\n    return $answer\n}\n",
    );
    assert!(
        !has_code(&diags, "W210"),
        "`uplevel 2` writes the plain caller's caller: {diags:?}"
    );
}

/// The one-hop spellings of the same idiom, both `[list …]`-built and
/// word-concatenated, must also stay silent.
#[test]
fn w210_not_published_for_a_single_hop_uplevel_assignment() {
    for body in [
        "uplevel 1 [list set $var 99]",
        "uplevel 1 set $var 99",
        "uplevel [expr {[info level] - 1}] [list set $var 99]",
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(
            &uri,
            &format!(
                "proc setInCaller {{var}} {{\n    {body}\n}}\n\
                 proc useIt {{}} {{\n    setInCaller answer\n    return $answer\n}}\n"
            ),
        );
        assert!(
            !has_code(&diags, "W210"),
            "`{body}` defines the caller's variable: {diags:?}"
        );
    }
}

/// TP control for both of the above: with the `uplevel` replaced by a
/// callee-local `set`, nothing reaches the caller's frame and W210 must
/// still be published.
#[test]
fn w210_still_published_when_nothing_writes_the_outer_frame() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc setInCaller {var} {\n    set $var 99\n}\n\
         proc useIt {} {\n    setInCaller answer\n    return $answer\n}\n",
    );
    assert!(
        has_code(&diags, "W210"),
        "a callee-local `set` never reaches the caller: {diags:?}"
    );
}

/// W212 must not read the literal word `set` inside a
/// `[list …]`-built script as a directly-written `set $var` confusion — the
/// substitution happens in the building frame and is the idiom itself.
#[test]
fn w212_not_published_for_a_list_built_variable_name_word() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc setInCaller {var} {\n    uplevel 1 [list set $var 99]\n}\n",
    );
    assert!(
        !has_code(&diags, "W212"),
        "a list-built name word is pre-substituted, not a confusion: {diags:?}"
    );
}

/// TP control: the directly-written spelling is exactly what W212 is for.
#[test]
fn w212_still_published_for_a_directly_written_name_word() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "proc setInCaller {var} {\n    set $var 99\n}\n");
    assert!(
        has_code(&diags, "W212"),
        "a written `$` in a name position is still W212: {diags:?}"
    );
}

/// The canonical caller-frame-injection idiom
/// the `tclopt` corpus is built from — a `[list set $varName $value]` built
/// inside a `foreach`, with both words substituted.
///
/// Oracle (tclsh 9.0.4 and 8.6.16): the script prints `1 1 1`, so all three
/// names really are materialised in `Qfrac2`'s frame. Neither the
/// read-before-set nor the name/value check may fire.
#[test]
fn neither_w210_nor_w212_is_published_for_a_looped_list_built_injection() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc NewArrays {varNames value} {\n\
         \x20   foreach varName $varNames {\n\
         \x20       uplevel 1 [list set $varName $value]\n\
         \x20   }\n\
         }\n\
         proc Qfrac2 {} {\n\
         \x20   NewArrays {rdiagArray acnormArray waArray} 1\n\
         \x20   return [list $rdiagArray $acnormArray $waArray]\n\
         }\n",
    );
    assert!(
        !has_code(&diags, "W212"),
        "a list-built name word is the idiom, not a confusion: {diags:?}"
    );
    assert!(
        !has_code(&diags, "W210"),
        "the three names are materialised in the caller's frame: {diags:?}"
    );
}

/// TP control: with the injecting call removed, nothing writes those names
/// and all three reads are genuinely unset (tclsh: `can't read
/// "rdiagArray": no such variable`).
#[test]
fn w210_still_published_without_the_injecting_call() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc Qfrac2 {} {\n\
         \x20   return [list $rdiagArray $acnormArray $waArray]\n\
         }\n",
    );
    assert!(
        has_code(&diags, "W210"),
        "nothing writes those names: {diags:?}"
    );
}

/// TP control for the W212 carve-out in the same proc shape: the directly
/// written `set $varName $value` is exactly the confusion the code is for.
#[test]
fn w212_still_published_for_a_directly_written_looped_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "proc NewArrays {varNames value} {\n\
         \x20   foreach varName $varNames {\n\
         \x20       set $varName $value\n\
         \x20   }\n\
         }\n",
    );
    assert!(
        has_code(&diags, "W212"),
        "a written `$` in a name position is still W212: {diags:?}"
    );
}

#[test]
fn bigip_saved_request_retry_reports_possible_unbounded_reentry() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("scf");
    let src = "#TMSH-VERSION: 21.1.0.1
ltm rule /Common/retry {
    when HTTP_REQUEST { set saved [HTTP::request] }
    when HTTP_RESPONSE {
        HTTP::retry $saved
    }
}
ltm virtual /Common/v {
    ip-protocol tcp
    profiles { /Common/tcp { } /Common/http { } }
    rules { /Common/retry }
}
";
    let timeout = std::time::Duration::from_secs(30);
    lsp.open_document_lang(&uri, src, "tcl-bigip", 1);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(1), timeout);
    let found = with_code(&diagnostics, "BIGIP6044");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    assert_eq!(diag_range(&found[0]), ((4, 8), (4, 19)));
    assert_eq!(found[0]["severity"], 4);
    assert!(message(&found[0]).contains("without an in-rule limit"));

    let bounded = src.replace(
        "HTTP::retry $saved",
        "if {$retries < 1} { incr retries; HTTP::retry $saved }",
    );
    lsp.replace_document(&uri, 2, &bounded);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(2), timeout);
    assert!(!has_code(&diagnostics, "BIGIP6044"), "{diagnostics:?}");

    let reset = src
        .replace(
            "set saved [HTTP::request]",
            "set retries 0; set saved [HTTP::request]",
        )
        .replace(
            "HTTP::retry $saved",
            "if {$retries == 0} { incr retries; HTTP::retry $saved }",
        );
    lsp.replace_document(&uri, 3, &reset);
    let diagnostics = lsp.await_diagnostics_version(&uri, Some(3), timeout);
    let found = with_code(&diagnostics, "BIGIP6044");
    assert_eq!(found.len(), 1, "{diagnostics:?}");
    let column = i64::try_from(reset.lines().nth(2).unwrap().find("retries").unwrap()).unwrap();
    assert_eq!(diag_range(&found[0]), ((2, column), (2, column + 7)));
    assert_eq!(found[0]["severity"], 4);
}

/// The store a procedure's one-word `set y` reads is used (#2264).
#[test]
fn a_one_word_set_uses_the_store_it_reads() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc p {} { set y 5; set y }\nputs [p]\n");
    let diags =
        lsp.await_diagnostics_settled(&uri, Duration::from_secs(20), |d| !has_code(d, "W211"));
    assert!(!has_code(&diags, "W211"), "{diags:?}");
    let unused_uri = unique_uri("tcl");
    let unused = lsp.open_ready(&unused_uri, "proc q {} { set unused 5; return ok }\n");
    assert!(has_code(&unused, "W211"), "{unused:?}");
}
