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

use std::fmt::Write as _;

use tcl_irule_test::LiveSession;

#[test]
fn measured_21_1_regex_command_restrictions_use_compiled_pattern_facts() {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    let source = r"when HTTP_REQUEST {
    set ::about_code [catch {regexp -about -- {abc}} ::about_message]
    set ::about_subject_code [catch {regexp -about -- {abc} subject} ::about_subject_message]
    set ::lsearch_code [catch {lsearch -regexp {abab} {(ab)\1}} ::lsearch_message]
    set ::switch_words_code [catch {switch -regexp -- abab {(ab)\1} {set ::switch_words_hit 1}} ::switch_words_message]
    set ::switch_list_code [catch {switch -regexp -- abab {{(ab)\1} {set ::switch_list_hit 1}}} ::switch_list_message]
    set ::lsearch_nocase_code [catch {lsearch -regexp -nocase {ABC} {abc}} ::lsearch_nocase_message]
    set ::switch_nocase_code [catch {switch -regexp -nocase -- ABC {abc} {set ::switch_nocase_hit 1}} ::switch_nocase_message]
}";

    session
        .eval("::orch::reset; ::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {TCP HTTP}")
        .expect("configure measured release");
    session.load_irule(source).expect("load measured iRule");
    session
        .fire_event("HTTP_REQUEST")
        .expect("run measured iRule");
    for var in [
        "about_code",
        "lsearch_code",
        "switch_words_code",
        "switch_list_code",
        "lsearch_nocase_code",
        "switch_nocase_code",
    ] {
        assert_eq!(session.eval(&format!("set ::{var}")).unwrap(), "1", "{var}");
    }
    assert_eq!(
        session.eval("set ::about_message").unwrap(),
        "wrong # args: regexp -about requires a subject"
    );
    for var in [
        "lsearch_message",
        "switch_words_message",
        "switch_list_message",
    ] {
        assert!(
            session
                .eval(&format!("set ::{var}"))
                .unwrap()
                .ends_with("invalid backreference number"),
            "{var}"
        );
    }
    for var in ["lsearch_nocase_message", "switch_nocase_message"] {
        assert_eq!(
            session.eval(&format!("set ::{var}")).unwrap(),
            "invalid switch: \"-nocase\"",
            "{var}"
        );
    }
    assert_eq!(session.eval("set ::about_subject_code").unwrap(), "0");

    // Stock Tcl controls: subject-free -about, backreferences, and the
    // tested -nocase command forms continue to use native Tcl behavior.
    session
        .eval("::orch::reset; ::orch::init -tmos_version 16.1.0; ::orch::configure -profiles {TCP HTTP}")
        .expect("configure stock Tcl control");
    session.load_irule(source).expect("load stock control");
    session
        .fire_event("HTTP_REQUEST")
        .expect("run stock control");
    for var in [
        "about_code",
        "lsearch_code",
        "switch_words_code",
        "switch_list_code",
    ] {
        assert_eq!(session.eval(&format!("set ::{var}")).unwrap(), "0", "{var}");
    }
    assert_eq!(session.eval("set ::about_message").unwrap(), "0 {}");
    assert_eq!(session.eval("set ::lsearch_message").unwrap(), "0");
    assert_eq!(session.eval("set ::switch_words_hit").unwrap(), "1");
    assert_eq!(session.eval("set ::switch_list_hit").unwrap(), "1");
    // The embedded stock runtime is Tcl 8.4, where neither lsearch -nocase
    // nor switch -nocase is available. Their native errors must remain
    // distinct from the measured BIG-IP 21.1 error; the system-Tcl 8.6 smoke
    // covers the supported forms.
    for (code, message) in [
        ("lsearch_nocase_code", "lsearch_nocase_message"),
        ("switch_nocase_code", "switch_nocase_message"),
    ] {
        assert_eq!(
            session.eval(&format!("set ::{code}")).unwrap(),
            "1",
            "{code}"
        );
        assert_ne!(
            session.eval(&format!("set ::{message}")).unwrap(),
            "invalid switch: \"-nocase\"",
            "{message}"
        );
    }
}

#[test]
fn measured_bare_matches_evaluates_globs_in_simulated_irules() {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    session
        .eval("::orch::reset; ::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {TCP HTTP}")
        .expect("configure measured release");
    session
        .load_irule(
            r#"when HTTP_REQUEST {
    set pattern ab*
    if {"abcd" matches $pattern} { set ::glob_hit 1 }
    set ::glob_miss [expr {"abcd" matches "bc"}]
    set ::word_or [expr {1 or 0 matches 0}]
    set ::word_or_grouped [expr {(1 or 0) matches 0}]
    set ::word_and [expr {0 and 0 matches 0}]
    set ::word_and_grouped [expr {(0 and 0) matches 0}]
    set ::glob_rhs_grouped [expr {"abcd" matches ($pattern)}]
}"#,
        )
        .expect("load measured iRule");
    session
        .fire_event("HTTP_REQUEST")
        .expect("run measured iRule");
    for (var, want) in [
        ("glob_hit", "1"),
        ("glob_miss", "0"),
        ("word_or", "1"),
        ("word_or_grouped", "0"),
        ("word_and", "0"),
        ("word_and_grouped", "1"),
        ("glob_rhs_grouped", "1"),
    ] {
        assert_eq!(
            session.eval(&format!("set ::{var}")).unwrap(),
            want,
            "{var}"
        );
    }
}

#[test]
fn measured_match_and_equality_operators_group_left_in_simulated_irules() {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    session
        .eval("::orch::reset; ::orch::init -tmos_version 21.1.0.1; ::orch::configure -profiles {TCP HTTP}")
        .expect("configure measured release");
    let mut source = String::from("when HTTP_REQUEST {\n    set ::results {}\n");
    let mut native = String::from("set native_results {}\n");
    let mut expected = Vec::new();
    // BIG-IP VE 21.1.0.1 build 0.0.26, follow-up RE-3 equality tier.
    for m in ["matches", "matches_glob", "matches_regex"] {
        for e in ["equals", "eq", "=="] {
            for (expression, result) in [
                (format!("{{a}} {m} {{a}} {e} 1"), "1"),
                (format!("({{a}} {m} {{a}}) {e} 1"), "1"),
                (format!("{{a}} {m} ({{a}} {e} 1)"), "0"),
                (format!("1 {e} {{a}} {m} {{a}}"), "0"),
                (format!("(1 {e} {{a}}) {m} {{a}}"), "0"),
                (format!("1 {e} ({{a}} {m} {{a}})"), "1"),
            ] {
                writeln!(
                    native,
                    "lappend native_results [::tmm::expr_ops::_orig_expr {{{expression}}}]"
                )
                .unwrap();
                writeln!(source, "    lappend ::results [expr {{{expression}}}]").unwrap();
                expected.push(result);
            }
        }
    }
    native.push_str("set native_results");
    let expected = expected.join(" ");
    assert_eq!(
        session.eval(&native).expect("run native expression matrix"),
        expected
    );
    source.push_str("    if {1 equals {a} matches {a}} { set ::left_grouped 0 } else { set ::left_grouped 1 }\n}");
    session.load_irule(&source).expect("load equality matrix");
    session
        .fire_event("HTTP_REQUEST")
        .expect("run equality matrix");
    assert_eq!(session.eval("set ::results").unwrap(), expected);
    assert_eq!(session.eval("set ::left_grouped").unwrap(), "1");
}

#[test]
fn simulator_equality_chains_preserve_command_order_and_short_circuiting() {
    let mut session = LiveSession::embedded().expect("start embedded simulator");
    let result = session
        .eval(
            r"proc ::record_equality_operand {label value} {
    lappend ::operand_order $label
    return $value
}
set ::operand_order {}
set first [expr {
    [::record_equality_operand left 1] eq [::record_equality_operand middle a]
     matches [::record_equality_operand right a]
}]
set second [expr {
    [::record_equality_operand first a] matches [::record_equality_operand pattern a]
     equals [::record_equality_operand compare 1]
}]
set or_expression {1 or [error eager] eq {a} matches {a}}
set ternary_expression {0 ? [error eager] matches {a} equals 1 : 3}
set skipped [expr $or_expression]
set ternary [expr $ternary_expression]
set invalid [expr {{a} matches_regex {[} equals 0}]
list $first $second $skipped $ternary $invalid $::operand_order",
        )
        .expect("run equality control expressions");
    assert_eq!(
        result,
        "0 1 1 3 1 {left middle right first pattern compare}"
    );
}
