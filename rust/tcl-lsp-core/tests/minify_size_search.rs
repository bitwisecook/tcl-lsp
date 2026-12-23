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

//! The aggressive minifier's search for shorter equivalent code.
//!
//! Expected texts are what the search should reach; that each behaves like
//! its input is checked by running both in the reference `tclsh`es.

use std::io::Write as _;
use std::process::{Command, Stdio};

use tcl_lsp_core::minify::{minify_tcl, minify_tcl_aggressive};
use tcl_registry::model::ingress::{resolve_environment, static_context_for};

fn aggressive_for(source: &str, dialect: &str) -> String {
    minify_tcl_aggressive(
        source,
        resolve_environment(dialect).analyser_profile(),
        false,
        static_context_for(dialect).commands(),
    )
    .source
}

fn aggressive(source: &str) -> String {
    aggressive_for(source, "tcl8.6")
}

/// The minified body of a proc over parameters the optimiser knows nothing of.
fn body(source: &str) -> String {
    let out = aggressive(&format!("proc p {{a b c d e}} {{{source}}}"));
    out.strip_prefix("proc p {a b c d e} {")
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or_else(|| panic!("unexpected shape: {out}"))
        .to_owned()
}

fn expr(text: &str) -> String {
    let out = body(&format!("return [expr {{{text}}}]"));
    out.strip_prefix("return [expr {")
        .and_then(|rest| rest.strip_suffix("}]"))
        .unwrap_or_else(|| panic!("unexpected shape: {out}"))
        .to_owned()
}

#[test]
fn de_morgan_goes_whichever_way_is_shorter() {
    assert_eq!(expr("!($a && $b)"), "!$a||!$b");
    assert_eq!(
        expr("!$a || !$b || !$c || !$d || !$e"),
        "!($a&&$b&&$c&&$d&&$e)"
    );
    assert_eq!(
        expr("!($a && $b && $c && $d && $e)"),
        "!($a&&$b&&$c&&$d&&$e)"
    );
    // Only the neighbours that gain are grouped.
    assert_eq!(
        expr("$e || !$a || !$b || !$c || !$d || !$a(1)"),
        "$e||!($a&&$b&&$c&&$d&&$a(1))"
    );
    assert_eq!(expr("!(!$a && $b != 1)"), "$a||$b==1");
}

#[test]
fn double_negation_goes_only_where_truth_is_all_that_matters() {
    assert_eq!(expr("!!$a"), "!!$a");
    assert_eq!(expr("!!$a && $b"), "$a&&$b");
}

#[test]
fn ordered_comparisons_keep_their_negation() {
    // `!(NaN < 1)` is 1 and `NaN >= 1` is 0.
    assert_eq!(expr("!($a < $b)"), "!($a<$b)");
}

#[test]
fn shared_leading_factors_are_taken_out() {
    assert_eq!(expr("$a && $b || $a && $c"), "$a&&($b||$c)");
    assert_eq!(expr("($a || $b) && ($a || $c)"), "$a||$b&&$c");
    // `[f]` may change what the second `$a` reads.
    assert_eq!(expr("$a && [f] || $a && $c"), "$a&&[f]||$a&&$c");
}

#[test]
fn ternaries_shrink() {
    assert_eq!(expr("!$a ? $b : $c"), "$a?$c:$b");
    assert_eq!(expr("$a ? 1 : 0"), "!!$a");
    assert_eq!(expr("$a == $b ? 0 : 1"), "$a!=$b");
    // `$b` need not be 0 or 1, so the result is not `$a&&$b`.
    assert_eq!(expr("$a ? $b : 0"), "$a?$b:0");
    // The nested ternary is the condition, not the false branch.
    assert_eq!(expr("!!(($a ? $b : $c) ? $d : $e)"), "!!(($a?$b:$c)?$d:$e)");
}

#[test]
fn string_comparison_uses_the_shorter_operator_when_neither_is_numeric() {
    assert_eq!(expr("$a eq \"x\""), "$a==\"x\"");
    // `5.0` equals `5` as a number only.
    assert_eq!(expr("$a eq \"5\""), "$a eq\"5\"");
    assert_eq!(expr("$a eq $b"), "$a eq$b");
}

#[test]
fn if_sheds_keywords_and_negation() {
    assert_eq!(body("if {$a} then {f} else {g}"), "if {$a} {f} {g}");
    assert_eq!(body("if {!$a} {f} else {g}"), "if {$a} {g} {f}");
    assert_eq!(body("if {$a} {} else {g}"), "if {!$a} {g}");
    assert_eq!(body("if {$a} {f} else {}"), "if {$a} {f}");
    assert_eq!(
        body("if {$a} {f} elseif {$b} {g} else {h}"),
        "if {$a} {f} {if {$b} {g} {h}}"
    );
}

#[test]
fn nested_ifs_merge() {
    assert_eq!(body("if {$a} {if {$b} {f}}"), "if {$a&&$b} {f}");
    assert_eq!(
        body("if {$a} {if {$b} {f} else {g}} else {g}"),
        "if {$a&&$b} {f} {g}"
    );
    assert_eq!(
        body("if {$a} {f} elseif {$b} {f} else {g}"),
        "if {$a||$b} {f} {g}"
    );
    // The inner `if` is not all the outer one runs.
    assert_eq!(body("if {$a} {if {$b} {f}; g}"), "if {$a} {if {$b} {f};g}");
}

#[test]
fn ifs_over_one_variable_become_a_switch() {
    let want = "switch $a {x {f} y {g} z {h} default {i}}";
    assert_eq!(
        body("if {$a eq \"x\"} {f} elseif {$a eq \"y\"} {g} elseif {$a eq \"z\"} {h} else {i}"),
        want
    );
    assert_eq!(
        body(
            "if {$a ne \"x\"} {if {$a eq \"y\"} {g} else {if {$a ne \"z\"} {i} else {h}}} \
             else {f}"
        ),
        want
    );
    assert_eq!(
        body("if {$a eq \"x\"} {f} else {switch -exact -- $a {y {g} z {h} default {i}}}"),
        want
    );
    // One arm can answer to several values.
    assert_eq!(
        body("if {$a in {x y}} {f} elseif {$a eq \"z\"} {g} elseif {$a eq \"w\"} {h}"),
        "switch $a {x - y {f} z {g} w {h}}"
    );
}

#[test]
fn a_switch_is_not_made_from_what_it_cannot_match() {
    for source in [
        // Numeric equality: `1.0` equals `1`.
        "if {$a == 1} {f} elseif {$a == 2} {g} elseif {$a == 3} {h}",
        // Two variables.
        "if {$a eq \"x\"} {f} elseif {$b eq \"y\"} {g} elseif {$a eq \"z\"} {h}",
        // The command would run once, not up to three times.
        "if {[k] eq \"x\"} {f} elseif {[k] eq \"y\"} {g} elseif {[k] eq \"z\"} {h}",
    ] {
        let out = body(source);
        assert!(!out.contains("switch"), "{out}");
    }
}

#[test]
fn a_small_switch_becomes_an_if() {
    assert_eq!(
        body("switch -exact -- $a {x {f} default {g}}"),
        "if {$a==\"x\"} {f} {g}".replace("\"x\"", "{x}")
    );
    assert_eq!(
        body("switch -exact -- $a {x {f} y {f} z {g} w {h} default {h}}"),
        "switch $a {x - y {f} z {g} default {h}}"
    );
    // A glob or regexp switch matches differently.
    let glob = body("switch -glob -- $a {x* {f} default {g}}");
    assert!(glob.contains("x*") && glob.contains("switch"), "{glob}");
}

#[test]
fn a_switch_keeps_what_dropping_its_default_would_change() {
    // Tcl rejects an empty clause list.
    let out = body("switch -exact -- $a {default {}}; f");
    assert!(!out.contains("{};"), "{out}");
    // Last, the literal pattern `default` would match everything.
    let out = body("switch -exact -- $a {x {g} y {h} z {i} w {j} default {f} default {}}");
    assert!(out.ends_with("default {f} default {}}"), "{out}");
}

#[test]
fn option_shaped_subjects_keep_their_terminator_where_it_matters() {
    let source = "proc p {a} {switch -- $a {x {f} y {g} z {h} w {i}}}";
    for (dialect, want) in [
        ("tcl8.4", "switch -- $a {"),
        ("tcl8.5", "switch $a {"),
        ("tcl9.1", "switch $a {"),
        // No release named, so 8.4 is still possible.
        ("tcl", "switch -- $a {"),
        ("f5-irules", "switch -- $a {"),
    ] {
        let out = aggressive_for(source, dialect);
        assert!(out.contains(want), "{dialect}: {out}");
    }
}

#[test]
fn redefined_commands_are_left_alone() {
    let source = "proc switch {args} {}\nproc p {a} {if {$a eq \"x\"} {f} elseif {$a eq \"y\"} \
                  {g} elseif {$a eq \"z\"} {h} else {i}}";
    let out = aggressive(source);
    assert!(!out.contains("switch $a"), "{out}");
    let source = "namespace eval n {proc switch {args} {}\nproc p {a} {if {$a eq \"x\"} {f} \
                  elseif {$a eq \"y\"} {g} elseif {$a eq \"z\"} {h} else {i}}}";
    let out = aggressive(source);
    assert!(!out.contains("switch $a"), "{out}");
}

#[test]
fn irules_word_operators_shrink() {
    let out = aggressive_for(
        "when HTTP_REQUEST { if { not ([HTTP::uri] starts_with \"/a\") or not ([HTTP::host] \
         contains \"b\") } { pool x } else { pool y } }",
        "f5-irules",
    );
    assert!(
        out.contains(
            "if {[HTTP::uri] starts_with \"/a\"&&[HTTP::host] contains \"b\"}{pool y}{pool x}"
        ),
        "{out}"
    );
}

#[test]
fn optimiser_rewrites_that_cost_bytes_are_dropped() {
    // The aggressive tier never does worse than the default one here.
    for source in [
        "proc p {a} {if {!($a && $a > 1 && $a > 2 && $a > 3 && $a > 4)} {return 1}}",
        "proc sq {x} {expr {$x * $x}}\nputs [sq 12345]\nputs [sq 23456]",
        "set x \"a long constant value\"\nputs $x\nputs $x\nputs $x",
    ] {
        let default = minify_tcl(
            source,
            resolve_environment("tcl8.6").analyser_profile(),
            static_context_for("tcl8.6").commands(),
        );
        let out = aggressive(source);
        assert!(out.len() <= default.len(), "{out}\nvs {default}");
    }
}

#[test]
fn other_tiers_do_not_search() {
    let out = minify_tcl(
        "if {!$a} {f} else {g}",
        resolve_environment("tcl8.6").analyser_profile(),
        static_context_for("tcl8.6").commands(),
    );
    assert_eq!(out, "if {!$a} {f} else {g}");
}

#[test]
fn braced_data_is_not_read_as_a_script() {
    // Nothing substitutes inside these words, whatever they look like.
    for source in [
        "puts {alphabet betamax alphabet alphabet alphabet}",
        "puts {lsort -decreasing}",
        "puts {note \"some quoted text\" \"some quoted text\" \"some quoted text\"}",
    ] {
        assert_eq!(aggressive(source), source);
    }
    // A command's own words still shrink, at any depth.
    assert_eq!(
        aggressive("proc p {l} {if {[lsort -decreasing $l] eq {x}} {g}}"),
        "proc p {l} {if {[lsort -de $l]==\"x\"} {g}}".replace("\"x\"", "{x}")
    );
}

#[test]
fn the_most_used_text_gets_a_short_name_and_builds_on_others() {
    let out = aggressive(
        "puts \"does not exist in tree one\"\nputs \"does not exist in tree two\"\n\
         puts \"node does not exist in tree three\"\nputs \"node does not exist in tree four\"\n\
         puts \"node does not exist in tree five\"\nputs \"node does not exist in tree six\"\n",
    );
    assert_eq!(
        out,
        "set a puts;set c {does not exist in tree };set b \"node $c\";$a ${c}one;$a ${c}two;\
         $a ${b}three;$a ${b}four;$a ${b}five;$a ${b}six"
    );
}

#[test]
fn several_aliases_share_one_command() {
    let source = "alphabetical betamax gammaray\n".repeat(4);
    assert!(aggressive(&source).starts_with("lassign {alphabetical gammaray betamax} a b c;"));
    assert!(
        aggressive_for(&source, "tcl8.4").starts_with("set a alphabetical;set b gammaray;"),
        "`foreach` costs more than it saves for three"
    );
}

#[test]
fn repeated_conditions_and_bodies_are_aliased() {
    let source = "proc a {first second} {if {$first > $second + 100} {incr first; f $first}}\n\
                  proc b {first second} {if {$first > $second + 100} {incr first; f $first}}\n\
                  proc c {first second} {if {$first > $second + 100} {incr first; f $first}}";
    let out = aggressive(source);
    assert_eq!(out.matches("+100").count(), 1, "{out}");
}

#[test]
fn irules_have_no_top_level_to_alias_at() {
    let out = aggressive_for(
        "when HTTP_REQUEST { log local0. \"some long text\"; log local0. \"some long text\"; \
         log local0. \"some long text\" }",
        "f5-irules",
    );
    assert!(out.starts_with("when HTTP_REQUEST"), "{out}");
}

#[test]
fn continued_lines_become_one_space() {
    assert_eq!(
        body("f \"one\\\n        two\\\\\\\n three\""),
        "f \"one two\\\\ three\""
    );
    // Every tier reads one inside an expression as white space.
    let source = "if {$a \\\n    && $b} {f}";
    let default = minify_tcl(
        source,
        resolve_environment("tcl8.6").analyser_profile(),
        static_context_for("tcl8.6").commands(),
    );
    assert_eq!(default, "if {$a&&$b} {f}");
}

fn run(tclsh: &str, script: &str) -> Option<String> {
    let mut child = Command::new(tclsh)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(script.as_bytes())
        .expect("tclsh reads its script");
    let out = child.wait_with_output().expect("tclsh finishes");
    Some(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// Every rewrite family, run over a grid of inputs before and after. Releases
/// without a `tclsh` on `PATH` are skipped.
#[test]
fn rewritten_scripts_behave_the_same_in_tclsh() {
    let source = r#"
proc note x {upvar 1 log log; lappend log $x; return $x}
proc run {a b c s} {
    set log {}
    foreach round {1 2} {
        lappend log [expr {!$a || !$b || !$c || !($a && $b)}]
        lappend log [expr {$a && $b || $a && $c}] [expr {!$a ? $s : $b}]
        lappend log [expr {!([note $a] && !([note $b] || $s eq "x"))}]
        lappend log [expr {$a ? $b : 0}] [expr {$b ? 1 : 0}]
        if {!$a} then {note 1} elseif {!$b && !$c} {note 2} else {if {$c} {note 3}}
        if {$s ne "x"} {
            if {$s eq "-"} {note dash} else {if {$s ne "a b"} {note other} else {break}}
        } else {note x}
        if {$s eq "x"} {note 4} elseif {$s eq "default"} {note 5} elseif {$s eq "5"} {note 6}
        switch -exact -- $s {x {note 7} default {note 8}}
        switch -exact -- [note $s] {x - y {} "a b" {note 9} 5 {note 10} default {note 10}}
        switch -exact -- $s {default {}}
        switch -exact -- $s {x {note 13} default {note 14} default {}}
        if {$a} {if {$b} {note 11} else {note 12}} else {note 12}
    }
    return $log
}
proc say {n} {
    puts "node \"$n\" does not exist in tree\t\x41bc does not exist in tree"
    puts "root \"$n\" does not exist in tree\t\x41bc does not exist in tree, wrong \# args:\
            (file) does not exist in tree {braced} and \
            (file) does not exist in tree {braced} and \{"
}
proc twice {n} {
    set list {some shared data {a b} \$x}
    while {$n < 3 \
        && [string length $list] > 3} {incr n; if {$n == 2} break; lappend ::seen $n}
    foreach word $list {lappend ::seen $word:[string length $word]}
}
proc again {n} {
    set list {some shared data {a b} \$x}
    while {$n < 3 \
        && [string length $list] > 3} {incr n; if {$n == 2} break; lappend ::seen $n}
    foreach word $list {lappend ::seen $word:[string length $word]}
}
twice 0; again 2; puts $seen
proc fail {n} {
    puts "error decoding data: \"$n\" is misplaced"
    puts "error decoding data: \"$n\" is missing"
    puts [string length "error decoding data: ]"][string length "error decoding data:]"]
}
say x
say {}
fail z
foreach a {0 2} {foreach b {0 1} {foreach c {0 yes} {foreach s {x - default 5 5.0 {a b} {}} {
    puts [catch {run $a $b $c $s} result]:$result
}}}}
"#;
    for (tclsh, dialect) in [
        ("tclsh8.4", "tcl8.4"),
        ("tclsh8.5", "tcl8.5"),
        ("tclsh8.6", "tcl8.6"),
        ("tclsh9.0", "tcl9.0"),
        ("tclsh9.1", "tcl9.1"),
    ] {
        let Some(want) = run(tclsh, source) else {
            continue;
        };
        assert!(want.contains("\n0:"), "{tclsh}: {want}");
        let minified = aggressive_for(source, dialect);
        assert_eq!(
            run(tclsh, &minified).as_deref(),
            Some(want.as_str()),
            "{tclsh}: {minified}"
        );
    }
}
