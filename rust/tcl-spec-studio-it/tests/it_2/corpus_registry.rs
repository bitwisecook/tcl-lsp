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

//! What the corpus scanner recovers from a procedure body: options, mode-word
//! subcommands, dispatch values and callbacks, through its public `scan`.

use serde_json::json;
use tcl_compiler::signature_scan::types::ParamDef;
use tcl_spec_studio::corpus::{Appended, Callback, DispatchValues, OptionShape, scan};
use tcl_spec_studio::draft;

fn param(name: &str) -> ParamDef {
    ParamDef {
        name: name.to_owned(),
        has_default: false,
        default_value: None,
    }
}

#[test]
fn a_variadic_option_loop_supplies_candidate_spellings() {
    crate::install_surfaces();
    let body = r#"
        foreach opt $args {
            switch -- $opt {
                -loud { set loud 1 }
                -times { set n [lindex $args [incr i]] }
                default { error "bad option $opt" }
            }
        }
    "#;
    let shape = scan(body, &[param("args")], "tcl9.0");
    assert!(shape.options.is_empty(), "the loop proves no option arity");
    assert!(shape.evidence.iter().any(|e| e.contains("-loud")));
    assert!(
        shape.evidence.iter().any(|e| e.contains("-times")),
        "{:?}",
        shape.evidence
    );
}

#[test]
fn the_option_terminator_is_noticed() {
    crate::install_surfaces();
    let body = r"
        foreach opt $args {
            switch -- $opt {
                -- { break }
                -x { set x 1 }
            }
        }
    ";
    let shape = scan(body, &[param("args")], "tcl9.0");
    assert!(shape.option_terminator);
    assert_eq!(shape.options, [] as [OptionShape; 0]);
    assert!(shape.evidence.iter().any(|e| e.contains("-x")));
}

#[test]
fn a_fall_through_arm_takes_the_next_arms_body() {
    crate::install_surfaces();
    let body = r"
        switch -- $opt {
            -q -
            -quiet { set verbose 0 }
            -n { set n [lindex $args 1] }
        }
    ";
    let shape = scan(body, &[param("opt")], "tcl9.0");
    let names: Vec<&str> = shape.options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, vec!["-q", "-quiet", "-n"]);
    assert!(shape.options.iter().all(|o| !o.takes_value));
}

#[test]
fn a_mode_word_dispatch_on_a_variadic_first_parameter_becomes_subcommands() {
    crate::install_surfaces();
    let body = r"
        switch -- $mode {
            add { return [addit $args] }
            remove { return [rm $args] }
            list { return $items }
        }
    ";
    let shape = scan(body, &[param("mode"), param("args")], "tcl9.0");
    assert_eq!(shape.subcommands, vec!["add", "remove", "list"]);
    assert!(
        shape.arg_values.is_none(),
        "a subcommand table is not a value set"
    );
    assert!(
        shape.evidence.iter().any(|e| e.contains("subcommands")),
        "{:?}",
        shape.evidence
    );
}

#[test]
fn switch_patterns_suggest_values_without_closing_the_argument() {
    crate::install_surfaces();
    // tclsh 8.4–9.1 and Jim: passing "other" to this proc completes normally
    // both with the default arm and without it.
    for default in ["", "default {set n 3}"] {
        let body =
            format!("switch -- $how {{fast {{set n 1}} slow {{set n 2}} {default}}}; return $how");
        let shape = scan(&body, &[param("what"), param("how")], "tcl9.0");
        let mut draft = draft::default_command_draft();
        shape.apply(&mut draft, &mut Vec::new());
        assert_eq!(draft["closed_value_args"], json!([]));
        let values = &draft["arg_values"][0];
        assert_eq!(values["index"], 1);
        assert_eq!(values["values"][0]["value"], "fast");
        assert_eq!(values["values"][1]["value"], "slow");
    }
}

#[test]
fn a_callback_carries_its_appended_arity() {
    crate::install_surfaces();
    let body = r"
        foreach item $items {
            $callback $item $index
        }
    ";
    let shape = scan(body, &[param("items"), param("callback")], "tcl9.0");
    assert_eq!(
        shape.callbacks,
        vec![Callback {
            index: 1,
            appended: Appended::Exactly(2)
        }]
    );
    assert!(
        shape
            .evidence
            .iter()
            .any(|e| e.contains("2 word(s) appended")),
        "{:?}",
        shape.evidence
    );
}

#[test]
fn disagreeing_call_sites_report_the_smallest_appended_arity() {
    crate::install_surfaces();
    let body = r"
        if {$early} {
            $cb $a
        } else {
            $cb $a $b
        }
    ";
    let shape = scan(body, &[param("cb"), param("a"), param("b")], "tcl9.0");
    assert_eq!(shape.callbacks[0].appended, Appended::AtLeast(1));
}

#[test]
fn a_body_that_says_nothing_yields_nothing() {
    crate::install_surfaces();
    let shape = scan(
        "return [expr {$a + $b}]",
        &[param("a"), param("b")],
        "tcl9.0",
    );
    assert!(shape.is_empty(), "{shape:?}");
    assert_eq!(shape.evidence, [] as [String; 0]);
}

#[test]
fn arithmetic_is_never_mistaken_for_an_option() {
    crate::install_surfaces();
    let body = r"
        if {$n - 1 > 0} { set n [expr {$n - 1}] }
        if {$x == -1} { set x 0 }
    ";
    let shape = scan(body, &[param("n"), param("x")], "tcl9.0");
    assert!(shape.options.is_empty(), "{:?}", shape.options);
}

#[test]
fn the_findings_land_in_the_draft_in_its_own_shapes() {
    crate::install_surfaces();
    let body = r"
        switch -- $opt {
            -loud { set loud 1 }
            -times { set n [lindex $args 1] }
        }
        $cb $item
    ";
    let shape = scan(body, &[param("opt"), param("cb"), param("args")], "tcl9.0");
    let mut d = draft::default_command_draft();
    let mut notes = Vec::new();
    shape.apply(&mut d, &mut notes);
    let options = d["options"].as_array().expect("option rows");
    assert_eq!(options.as_slice(), [] as [serde_json::Value; 0]);
    assert!(notes.iter().any(|e| e.contains("-loud")));
    assert!(notes.iter().any(|e| e.contains("-times")));
    assert_eq!(d["command_prefixes"][0]["index"], json!(1));
    assert_eq!(d["command_prefixes"][0]["arity"]["kind"], json!("Exactly"));
    assert_ne!(notes, [] as [String; 0]);
}

#[test]
fn corpus_parameter_reads_use_original_whole_scalar_words_and_selected_grammar() {
    crate::install_surfaces();
    for name in ["a b", "a$b", "", "::qualified"] {
        let body = format!("\"${{{name}}}\" first second");
        let shape = scan(&body, &[param(name)], "tcl9.0");
        assert_eq!(
            shape.callbacks,
            vec![Callback {
                index: 0,
                appended: Appended::Exactly(2)
            }],
            "{body}"
        );
        let body = format!("switch -- \"${{{name}}}\" {{one {{}} two {{}}}}");
        let shape = scan(&body, &[param(name)], "tcl9.0");
        assert_eq!(
            shape.arg_values,
            Some(DispatchValues {
                index: 0,
                values: vec!["one".into(), "two".into()]
            }),
            "{body}"
        );
    }
    for word in [
        "{$cb}",
        "{${cb}}",
        "pre-$cb",
        "$cb-post",
        "$cb(index)",
        "${cb(index)}",
        "{*}$cb",
        "\\$cb",
    ] {
        let shape = scan(&format!("{word} payload"), &[param("cb")], "tcl9.0");
        assert!(shape.callbacks.is_empty(), "{word}");
        let shape = scan(
            &format!("switch -- {word} {{one {{}} two {{}}}}"),
            &[param("cb")],
            "tcl9.0",
        );
        assert!(shape.arg_values.is_none(), "{word}");
    }
    assert_eq!(
        scan("$café payload", &[param("café")], "tcl9.0").callbacks,
        [] as [Callback; 0]
    );
    assert_eq!(
        scan("$café payload", &[param("café")], "jim").callbacks,
        vec![Callback {
            index: 0,
            appended: Appended::Exactly(1)
        }]
    );
}

/// The values a `switch` on the second parameter lists, in order. `word` is the
/// arm table as the script spells it, braces and all.
fn switch_values(word: &str, dialect: &str) -> Option<Vec<String>> {
    let body = format!("switch -- $how {word}");
    scan(&body, &[param("what"), param("how")], dialect)
        .arg_values
        .map(|observed| observed.values)
}

/// The `switch` arms are read with the selected dialect's grammar: patterns keep
/// their list-element values, and a malformed arm list is refused under Tcl and
/// tolerated under Jim.
// naming.source.original-configured-script-completeness
// docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
#[test]
fn original_corpus_switch_pairs_use_selected_list_values_and_nested_body_purpose() {
    crate::install_surfaces();
    assert_eq!(
        switch_values(
            "{a; {return ONE} #literal {return TWO} a\\ b {return THREE}}",
            "tcl9.0"
        ),
        // `a b` is a pair too, but a value with a space is not offered.
        Some(vec!["a;".to_owned(), "#literal".to_owned()])
    );
    // A dangling pattern or an unfinished brace is not a pair under Tcl.
    assert_eq!(switch_values("{y {ok} x body dangling}", "tcl9.0"), None);
    assert_eq!(switch_values("\"y {ok} x {unfinished\"", "tcl9.0"), None);
    // Jim's tolerant list parse closes the brace at the end of the text.
    assert_eq!(
        switch_values("\"y {ok} x {unfinished\"", "jim"),
        Some(vec!["y".to_owned(), "x".to_owned()])
    );
    // A byte-order mark makes a different command name: no switch is read.
    let marked = scan(
        "\u{feff}switch -- $how {fast {}}",
        &[param("what"), param("how")],
        "tcl9.0",
    );
    assert!(marked.is_empty(), "{marked:?}");
}
