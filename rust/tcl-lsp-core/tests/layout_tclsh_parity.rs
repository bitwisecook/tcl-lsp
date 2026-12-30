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

//! Every program here must behave the same after it is formatted and after it
//! is minified, under every pinned `tclsh` release it runs on.

use tcl_dialect::{DialectProfile, TclVersion};
use tcl_lsp_core::formatting::{FormatterConfig, format_tcl};
use tcl_lsp_core::minify::{minify_tcl, minify_tcl_aggressive, minify_tcl_compact};
use tcl_registry::model::ingress::static_context_for;
use tcl_test_support::{run_script_utf8, witness_tclsh};

const RELEASES: [TclVersion; 5] = [
    TclVersion::V8_4,
    TclVersion::V8_5,
    TclVersion::V8_6,
    TclVersion::V9_0,
    TclVersion::V9_1,
];

/// More characters than a line may have.
const LONG: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// `source` formatted under each configuration, and minified in each tier.
fn rewrites(source: &str, dialect: &'static DialectProfile, name: &str) -> Vec<String> {
    let registry = static_context_for(name).commands();
    let config = FormatterConfig::for_profile(dialect);
    let narrow = FormatterConfig {
        max_line_length: 30,
        ..config.clone()
    };
    let braced = FormatterConfig {
        enforce_braced_variables: true,
        enforce_braced_expr: true,
        ..config.clone()
    };
    let mut out: Vec<_> = [config, narrow, braced]
        .iter()
        .map(|config| format_tcl(source, config, registry))
        .collect();
    // A formatted document stays as it is.
    let config = FormatterConfig::for_profile(dialect);
    assert_eq!(format_tcl(&out[0], &config, registry), out[0]);
    out.push(minify_tcl(source, dialect, registry));
    out.push(minify_tcl_compact(source, dialect, true, registry).0);
    out.push(minify_tcl_aggressive(source, dialect, false, registry).source);
    out
}

fn assert_same_behaviour(first: TclVersion, programs: &[String]) {
    for version in RELEASES.into_iter().filter(|version| first <= *version) {
        let Some(tclsh) = witness_tclsh(version) else {
            continue;
        };
        let name = format!("tcl{}", version.version_string());
        let dialect = DialectProfile::find(&name).expect("release dialect");
        for source in programs {
            let run = |script: &str| {
                run_script_utf8(&tclsh.path, script.as_bytes()).expect("run program")
            };
            let original = run(source);
            assert_eq!(
                original.exit_code,
                Some(0),
                "{name}: {source}\n{}",
                String::from_utf8_lossy(&original.stderr)
            );
            for rewritten in rewrites(source, dialect, &name) {
                let result = run(&rewritten);
                assert_eq!(
                    (result.exit_code, &result.stdout),
                    (original.exit_code, &original.stdout),
                    "{name}: {source}\n=>\n{rewritten}\n{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        }
    }
}

#[test]
fn an_expanded_quoted_word_stays_one_word_3594() {
    let words = [
        r#""a $l b""#,
        r#""{a b} c""#,
        r#""[list x y] z""#,
        "\"\n a\n b\n\"",
        r#""a;b""#,
        r#""a\"b""#,
        "\"#a\"",
        r#""a ]""#,
        r#""""#,
        r#""x""#,
        "{a b}",
        "{a ;b}",
        "{}",
        "$l",
        r"a\ b",
        "[list x y]",
    ];
    let mut programs = Vec::new();
    for word in words {
        let setup = "set l {x y}\nproc show args {puts [llength $args]:$args}\n";
        programs.push(format!("{setup}show {{*}}{word}\n"));
        programs.push(format!("{setup}show 1 {{*}}{word} 2; puts z\n"));
        programs.push(format!("{setup}puts [list 1 {{*}}{word} 2]\n"));
        programs.push(format!("{setup}puts \"<[list {{*}}{word}]>\"\n"));
        programs.push(format!(
            "{setup}proc p l {{\n  show {{*}}{word}\n}}\np $l\n"
        ));
        programs.push(format!("{setup}if 1 {{show {{*}}{word}}}\n"));
    }
    assert_same_behaviour(TclVersion::V8_5, &programs);
}

/// The braces of `{show "a}  {b"}` end inside the quotes, so `eval` joins two
/// halves of a string. Neither half can be laid out as a script.
#[test]
fn a_script_with_an_open_delimiter_keeps_its_text() {
    let mut programs = Vec::new();
    for halves in [
        r#"{show "a}  {b"}"#,
        "{show   \"a}  {b\"\nshow   c}",
        "{show   x\nshow [list a}  {b]}",
    ] {
        programs.push(format!("proc show a {{puts <$a>}}\neval {halves}\n"));
        programs.push(format!(
            "proc show a {{puts <$a>}}\nif 1 {{\n eval   {halves}\n}}\n"
        ));
    }
    for body in [
        r#"show   "a"#,
        "show   [list a",
        "show   $l(a",
        "show   ${l",
    ] {
        programs.push(format!("puts [catch {{{body}}} m]:$m\n"));
        programs.push(format!(
            "puts [catch {{switch a {{a {{{body}}}   default {{}}}}}} m]:$m\n"
        ));
    }
    assert_same_behaviour(TclVersion::V8_4, &programs);
}

#[test]
fn a_wrapped_condition_keeps_its_operands_3595() {
    // Each is true.
    let operands = [
        "[string range $b 1 \\\n   end] eq {bcd}",
        "[string length \"x  \\\n  y\"] == 5",
        "[string length {x   y}] == 5",
        "$c eq \"x   y\"",
        "$c eq {x   y}",
        "$c ne \"x \\\n y\"",
        "1 \\\n  + 1",
        "[set n 5\nincr n] == 6",
        "[# a comment\nset n 5]",
        "\"&& ||\" ne {|| &&}",
        "($d || \\\n $d)",
        "$a(x  y) eq {v}",
    ];
    let mut programs = Vec::new();
    for operand in operands {
        let long = format!("{operand} && [string length \"{LONG}\"] > 3 || {operand}");
        let setup = "set a(x\\ \\ y) v; set b abcd; set c {x   y}; set d 1\n";
        for command in [
            format!("puts [expr {{{long}}}]\nset e [expr {{!({operand}) || {long}}}]\nputs $e\n"),
            format!("expr {{{long}}}\nputs z\n"),
            format!("if {{{long}}} {{puts yes}} else {{puts no}}\n"),
            format!("if {{!$d}} {{puts no}} elseif {{{long}}} {{puts yes}} else {{puts no}}\n"),
            format!("while {{{long}}} {{puts yes; break}}\nputs z\n"),
            format!(
                "for {{set i 0}} {{$i < 2 && ({operand}) && $i ne \"{LONG}\"}} {{incr i}} {{puts $i}}\n"
            ),
        ] {
            programs.push(format!("{setup}{command}"));
        }
    }
    assert_same_behaviour(TclVersion::V8_4, &programs);
}

#[test]
fn an_expression_comment_ends_at_its_line_3597() {
    assert_same_behaviour(
        TclVersion::V9_0,
        &[
            "puts [expr {1 # one\n + 2}]\n".to_owned(),
            "puts [expr {1 # one [f] \" {}\n + 2 # two\n}]\n".to_owned(),
            "if {1 # one\n && 0} {puts a} else {puts b}\n".to_owned(),
            format!("if {{1 # {LONG}\n && 0}} {{puts a}} else {{puts b}}\n"),
        ],
    );
}

#[test]
fn a_blank_in_a_word_is_kept_3596() {
    let programs = [
        "set x a\\ \nputs <$x>\n".to_owned(),
        "# a comment \\ \nputs z\n".to_owned(),
        "#code \\ \nputs z\n".to_owned(),
        "proc p {} {\n  # a comment \\ \n  puts z\n  set x a\\  \n}\nputs <[p]>\n".to_owned(),
        "puts [list \"a  \\\n  b\" {a  \\\n  b} \\\n  c]\n".to_owned(),
        "puts \"[string length \"a  \\\n b\"]\"\n".to_owned(),
        "puts a\"b\nputs \"c  \nd\"\n".to_owned(),
        "puts [list a\"b \"c d e f g h i j k l m n o p q r s t u v w x y z\"]\n".to_owned(),
        "puts \"xx [string length \"a b c d e f g h i j k l m n o p q\"] yy zz\"\n".to_owned(),
        format!("puts [list {LONG} \"a b c d\" {{e f  g}} h\\ i [list j k l]]\n"),
        "set a(x\\ y) 1\nputs [list aaaaaaaaaaaaaaaa $a(x y) $a(x y) $a(x y)]\n".to_owned(),
    ];
    assert_same_behaviour(TclVersion::V8_4, &programs);
}

#[test]
fn enforced_braces_keep_the_meaning_3603() {
    let programs = [
        "set k x; set b(x) 1; set b(x,y) 2\nputs $b($k); puts $b($k,[set z y]); puts $b(x)\n",
        "set a 1\nputs [expr \"$a + 1\"]; set r [expr \"$a + 1\"]\nexpr \"$a +\" 1\nputs $r\n",
        "set a 1\nif \"$a\" {puts y}\nif {$a} {puts y}\nif $a==1 {puts y}\n",
        "proc p {} {set a 2; expr \"$a * 3\"}\nputs [p]\n",
        "proc p {} {set a 2; expr {$a} * 3}\nputs [p]\n",
        "proc p {} {set a 2; expr $a\\ *3}\nputs [p]\n",
    ];
    assert_same_behaviour(TclVersion::V8_4, &programs.map(str::to_owned));
}
