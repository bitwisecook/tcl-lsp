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

//! Every program here must behave the same after it is minified, under every
//! pinned `tclsh` release it runs on.

use tcl_dialect::{DialectProfile, TclVersion};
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

/// `(first release the program runs on, program)`.
type Program = (TclVersion, &'static str);

#[derive(Clone, Copy)]
enum Tier {
    Default,
    Compact,
    Isolated,
    Aggressive,
    AggressiveIsolated,
}

const EVERY: &[Tier] = &[
    Tier::Default,
    Tier::Compact,
    Tier::Isolated,
    Tier::Aggressive,
    Tier::AggressiveIsolated,
];
const RENAMES: &[Tier] = &[Tier::Compact, Tier::Isolated];
const AGGRESSIVE: &[Tier] = &[Tier::Aggressive];

fn assert_same_behaviour(tiers: &[Tier], programs: &[Program]) {
    for version in RELEASES {
        let Some(tclsh) = witness_tclsh(version) else {
            continue;
        };
        let name = format!("tcl{}", version.version_string());
        let dialect = DialectProfile::find(&name).expect("release dialect");
        let registry = static_context_for(&name).commands();
        for &(_, source) in programs.iter().filter(|(first, _)| *first <= version) {
            let run = |script: &str| {
                run_script_utf8(&tclsh.path, script.as_bytes()).expect("run program")
            };
            let original = run(source);
            for tier in tiers {
                let minified = match tier {
                    Tier::Default => minify_tcl(source, dialect, registry),
                    Tier::Compact => minify_tcl_compact(source, dialect, false, registry).0,
                    Tier::Isolated => minify_tcl_compact(source, dialect, true, registry).0,
                    Tier::Aggressive => {
                        minify_tcl_aggressive(source, dialect, false, registry).source
                    }
                    Tier::AggressiveIsolated => {
                        minify_tcl_aggressive(source, dialect, true, registry).source
                    }
                };
                let rewritten = run(&minified);
                assert_eq!(
                    (rewritten.exit_code, &rewritten.stdout),
                    (original.exit_code, &original.stdout),
                    "{name}: {minified}\n{}",
                    String::from_utf8_lossy(&rewritten.stderr)
                );
            }
        }
    }
}

/// #3324: these commands compare the whole option or method word.
#[test]
fn words_tcl_reads_in_full_are_not_shortened() {
    use TclVersion::{V8_4, V8_5, V8_6};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                "proc p {} {return -code error oops}\nputs [catch p m]:$m\n",
            ),
            (
                V8_4,
                "proc e {} {return -code error -errorcode {A B} -errorinfo info m}\nputs [catch e m]:$m:$errorCode\n",
            ),
            (
                V8_4,
                "proc c {} {return -code break}\nproc d {} {return -code continue v}\nforeach i {1 2} {puts $i; d; puts no}\nforeach i {1 2} {puts $i; c}\n",
            ),
            (V8_4, "unset -nocomplain x\nputs ok\n"),
            (V8_4, "puts -nonewline a\nputs b\n"),
            (
                V8_4,
                "set f [open /dev/null]\nputs <[read -nonewline $f]>\n",
            ),
            (V8_4, "puts [exec -keepnewline echo hi]\n"),
            (
                V8_4,
                "namespace eval a {namespace export x; namespace export -clear foo; proc foo {} {puts foo}; puts [namespace export]}\nnamespace eval b {namespace import -force ::a::*; foo}\n",
            ),
            (
                V8_4,
                "puts [namespace which -command set][namespace which -variable tcl_version]\n",
            ),
            (
                V8_4,
                "catch {file delete -force /nonexistent/x} m\nputs $m\ncatch {file copy -force /nonexistent/x /nonexistent/y} m\nputs $m\n",
            ),
            (
                V8_5,
                "proc e {} {return -level 1 -code error m}\nputs [catch e m o]:$m:[dict get $o -level]\n",
            ),
            (V8_5, "chan puts -nonewline stdout hi\n"),
            (V8_5, "source -encoding utf-8 /dev/null\nputs ok\n"),
            (
                V8_6,
                "puts [binary encode base64 -maxlen 4 abcdefghi]\nputs [binary decode hex -strict 6162]\n",
            ),
            (
                V8_6,
                "oo::class create C {method m {} {my variable n; set n 1}}\nputs [[C new] m]\n",
            ),
            (V8_6, "oo::object create ob\nputs [info object class ob]\n"),
        ],
    );
}

/// A word is an option only where its command reads it as one, and a braced
/// word is a script only where its command runs it.
#[test]
fn values_and_data_that_look_like_keywords_are_kept() {
    use TclVersion::{V8_4, V8_5};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                "set x {string length abc}\nset y {return -code error}\nputs $x$y\n",
            ),
            (
                V8_4,
                "puts [lsearch {-exact -glob} -exact]\nputs [lsearch -exact {-exact -glob} -glob]\n",
            ),
            (
                V8_4,
                "puts [string equal -nocase -nocase]\nputs [string match -nocase -nocase]\n",
            ),
            (V8_4, "puts [clock format 0 -format -gmt -gmt 1]\n"),
            (
                V8_4,
                "set n case\nputs [string match -no$n A a]\nset s th\nputs [string leng$s abc]\n",
            ),
            (
                V8_4,
                "puts [switch -- -exact {-exact {list string length} default {}}]\n",
            ),
            (
                V8_4,
                "proc show {s} {puts $s}\nshow {string length lsort -integer}\n",
            ),
            (
                V8_4,
                "proc lsort {args} {puts $args}\nlsort -integer -unique x\n",
            ),
            (
                V8_5,
                "set o {-integer}\nputs [lsort {*}$o -decreasing {2 10}]\nputs [string {*}{length abc}]\n",
            ),
        ],
    );
}

/// The alias passes replace only words the script itself evaluates.
#[test]
fn aliases_leave_data_names_and_other_interpreters_alone() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                "set q {hello-world hello-world hello-world hello-world hello-world}\nputs $q\n",
            ),
            (
                V8_4,
                "puts {\"hello world abc\" \"hello world abc\" \"hello world abc\"}\nputs {\"hello world abc\" \"hello world abc\"}\n",
            ),
            (
                V8_4,
                "interp create k\nputs [interp eval k {list longvalue longvalue longvalue longvalue longvalue}]\n",
            ),
            (
                V8_4,
                "proc p {} {global longvalue; set longvalue 1; incr longvalue; incr longvalue; puts $longvalue}\np; set longvalue; puts [info exists longvalue]\n",
            ),
            (
                V8_4,
                "proc p {} {upvar #0 longvalue mylocal; set mylocal 1; incr mylocal; incr mylocal; append mylocal 2; puts $mylocal}\np; p; puts $longvalue\n",
            ),
        ],
    );
}

#[test]
fn string_aliases_keep_escapes_and_characters_whole() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                "puts \"line one\\nline one\\nline one\\n\"\nputs \"line one\\nline one\\nline one\\n\"\n",
            ),
            (
                V8_4,
                "puts \"aaa\\[bbb aaa\\[bbb aaa\\[bbb aaa\\[bbb\"\nputs \"a b c \\\"d a b c \\\"d a b c\"\n",
            ),
            (
                V8_4,
                "puts \"\\x4longtext one \\x4longtext one \\x4longtext one\"\n",
            ),
            (
                V8_4,
                "puts \"abababababababababababababababab\"\nputs \"abababababababababababababababab\"\n",
            ),
            (
                V8_4,
                "puts \"1© hello world one\"\nputs \"2é hello world one\"\nputs \"3© hello world one\"\n",
            ),
            (
                V8_4,
                "puts \"a} longtext { a} longtext { b\"\nputs \"b} longtext { b} longtext { c\"\n",
            ),
        ],
    );
}

/// Tcl 8.5 reads `clock scan -f` and then tests for `-format`; a bare `-` is
/// ambiguous to `zlib gunzip`.
#[test]
fn options_tested_by_spelling_are_kept() {
    use TclVersion::{V8_5, V8_6};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_5,
                r"puts [clock scan 03/02/2001 -format %d/%m/%Y -gmt 1]
puts [clock add 0 1 day -gmt 1][clock format 0 -format %Y -gmt 1 -locale C]",
            ),
            (
                V8_6,
                r"puts [zlib gunzip [zlib gzip hello] -headerVar h]; puts [info exists h]",
            ),
        ],
    );
}

/// A command the document gives another meaning keeps its words.
#[test]
fn words_of_a_rebound_command_are_kept() {
    use TclVersion::{V8_4, V8_5};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                r"proc t {} {lsort -integer -unique x}
proc lsort args {puts $args}
t",
            ),
            (
                V8_4,
                r"namespace eval qq {proc t {} {string length x}; proc string args {puts $args}; t}",
            ),
            (
                V8_4,
                r"proc lsearch args {puts $args}
puts [info args lsearch];puts [info args lsearch];puts [info args lsearch];puts [info args lsearch]
lsearch -exact -sorted",
            ),
            (
                V8_4,
                r#"proc setup {} {rename lsort ""; proc ::lsort args {puts $args}}
setup
lsort -integer -unique x"#,
            ),
            (
                V8_4,
                r"interp alias {} lsort {} mine
proc mine args {puts $args}
lsort -integer -unique x",
            ),
            (
                V8_4,
                r"namespace eval qq {}
set ns ::qq
proc ${ns}::lsort args {puts $args}
namespace eval qq {lsort -integer -unique x}",
            ),
            (
                V8_5,
                r"set m [namespace ensemble configure dict -map]
dict set m replaceall ::tcl::dict::replace
namespace ensemble configure dict -map $m
puts [dict replace {a 1} a 2]",
            ),
        ],
    );
}

/// An alias is a global: a method or class body reads it by its full name.
#[test]
fn aliases_resolve_in_every_frame() {
    use TclVersion::{V8_4, V8_5, V8_6};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_6,
                r"oo::class create C
oo::define C method m {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue; puts longvalue}
[C new] m",
            ),
            (
                V8_6,
                r"oo::class create C {constructor {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue}; destructor {puts longvalue;puts longvalue}}
[C new] destroy",
            ),
            (
                V8_6,
                r"oo::class create C {self method mm {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue}}
C mm",
            ),
            (
                V8_6,
                r"oo::class create C {method alphabet {} {puts 1}}
oo::define C {export alphabet; unexport alphabet; export alphabet; unexport alphabet; export alphabet}
[C new] alphabet",
            ),
            (
                V8_4,
                r#"set n a; set ::$n 5
puts "hello world abc"; puts "hello world abc"; puts "hello world abc"; puts $a"#,
            ),
            (
                V8_5,
                r"proc p {} {after 1 {puts longvalue; puts longvalue; puts longvalue; puts longvalue; set ::d 1}; vwait ::d; uplevel #0 {puts longvalue}}
p",
            ),
        ],
    );
}

/// #3325, #3164: a script or expression that is not written in place can use
/// any name of its scope.
#[test]
fn code_held_in_data_keeps_the_names_it_uses() {
    use TclVersion::{V8_4, V8_6};
    assert_same_behaviour(
        RENAMES,
        &[
            (
                V8_4,
                r#"proc p {} {set long 3; if 1 "puts \$long"}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 3; puts [subst "a\$long"]}
p"#,
            ),
            (
                V8_4,
                r"proc p {} {set long 3; puts [subst {a$long}]}
p",
            ),
            (
                V8_4,
                r#"proc p {} {set long 3; puts [expr "\$long+1"]}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 3; foreach qq {1 2} "puts \$long\$qq"}
p"#,
            ),
            (
                V8_4,
                r"proc p {} {set long 3; set body {puts $long}; if 1 $body}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set body {puts $long$item}; foreach item {1 2} $body}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set cond {$long==7}; if $cond {puts yes}}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set cond {$long+1}; puts [expr $cond]}
p",
            ),
            (
                V8_4,
                r"proc p {body} {set long 7; if 1 $body}
p {puts $long}",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set body {puts $long}; catch $body}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 0; set arms {a {puts $long}}; switch a $arms}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 0; set body {puts $long}; switch a a $body}
p",
            ),
            (
                V8_4,
                r#"proc p {} {set long 1; set body {{puts $long}}; switch a "a $body"}
p"#,
            ),
            (
                V8_6,
                r"proc p {} {set long 0; set body {puts $long}; try $body}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 3; if 1 puts\ \$long}
p",
            ),
            (
                V8_4,
                r"set long 3
set body {puts $long}
if 1 $body",
            ),
        ],
    );
}

/// #3325: a computed variable name can be any name of its scope.
#[test]
fn computed_variable_names_find_their_variable() {
    use TclVersion::{V8_4, V8_5, V8_6, V9_0};
    assert_same_behaviour(
        RENAMES,
        &[
            (
                V8_4,
                r"proc p {} {set long 7; set name long; puts [set $name]}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set name long; set $name 8; puts $long}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set name long; incr $name; puts $long}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 7; set name long; foreach $name {1 2} {}; puts $long}
p",
            ),
            (
                V8_5,
                r"proc p {} {set long 7; set name long; lassign {1} $name; puts $long}
p",
            ),
            (
                V8_4,
                r"proc p {} {set result 7; set name result; catch {expr 1} $name; puts $result}
p",
            ),
            (
                V8_4,
                r"proc p {} {set found x; set name found; regexp a(b) ab -> $name; puts $found}
p",
            ),
            (
                V8_5,
                r"proc p {} {set long x; set nm long; switch -regexp -matchvar $nm -- abc {a(b) {puts $long}}; puts $long}
p",
            ),
            (
                V8_6,
                r"proc p {} {set msg 1; set opts 2; set names {msg opts}; try {error a} on error $names {puts $msg}}
p",
            ),
            (
                V9_0,
                r"proc p {} {set long x; set nm long; encoding convertto -failindex $nm ascii abc; puts $long}
p",
            ),
            (
                V8_5,
                r"proc p {} {set long 1; set a {long 5}; set {*}$a; puts $long}
p",
            ),
            (
                V8_4,
                r"set long 3
set name long
puts [set $name]",
            ),
        ],
    );
}

/// Every word that spells a renamed variable changes with it, and no new name
/// captures one the scope reads.
#[test]
fn a_rename_reaches_every_spelling() {
    use TclVersion::{V8_4, V8_5, V9_0};
    assert_same_behaviour(
        RENAMES,
        &[
            (
                V8_5,
                r"proc p {} {set long x; switch -regexp -matchvar long -indexvar other -- abc {a(b) {puts $long$other}}; puts $long}
p",
            ),
            (
                V9_0,
                r"proc p {} {set long x; encoding convertto -failindex long ascii abc; puts $long}
p",
            ),
            (
                V8_4,
                r"proc p {} {set a: 5; set x [catch {puts $a:} m]; puts $x$m${a:}}
p",
            ),
            (
                V8_4,
                r#"proc p {} {set a: 5; set x [catch "puts \$a:" m]; puts $x$m${a:}}
p"#,
            ),
            (
                V8_4,
                r"proc p {} {set long 5; puts [catch {puts $a} m]; puts $long; puts [catch {set b} m]; puts [catch {set c} m]}
p",
            ),
            (
                V8_4,
                r"proc p {} {set long 5; puts [info loc]; puts [info ex long]}
p",
            ),
            (
                V8_5,
                r"proc p {} {set d [dict create alpha 1]; dict with d {incr alpha}; return $d}
puts [p]",
            ),
            (
                V8_5,
                r"proc p {d} {set second 4; dict with d {set alpha $second; puts $alpha}; return $d}
puts [p {alpha 1 beta 2}]",
            ),
            (
                V8_5,
                r"proc p {d} {dict update d alpha second {set second 9}; return $d}
puts [p {alpha 1 beta 2}]",
            ),
        ],
    );
}

/// A procedure name in data or a callback stays callable.
#[test]
fn procedure_names_in_data_are_kept() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        &[Tier::Isolated],
        &[
            (
                V8_4,
                r#"proc longname {} {puts hi}
if 1 "longname"
if 1 longname"#,
            ),
            (
                V8_4,
                r"proc mycompare {x y} {string compare $x $y}
puts [lsort -command mycompare {b a}]
set cc mycompare
puts [lsort -command $cc {b a}]",
            ),
            (
                V8_4,
                r"proc longname {} {error zz}
puts [catch longname]
puts [catch longname m]$m",
            ),
            (
                V8_4,
                r#"proc longname {} {puts hi}
set n long
if 1 "${n}name"
if 1 ${n}name"#,
            ),
            (
                V8_4,
                r"proc longname {} {return 1}
set c {[longname]}
if $c {puts yes}
puts [expr $c+1]",
            ),
            (
                V8_4,
                r"proc longname {} {return 1}
puts [subst {[longname]}]",
            ),
            (
                V8_4,
                r"proc longname {} {puts hi}
puts [catch a m]$m; puts [catch {b} m]$m
longname",
            ),
        ],
    );
}

/// #3326, #3164: Jim has no pinned interpreter here, so the text is checked.
#[test]
fn jim_keeps_names_that_dict_with_and_quoted_scripts_use() {
    let dialect = tcl_registry::model::ingress::resolve_environment("jim").analyser_profile();
    let registry = static_context_for("jim").commands();
    for (source, kept) in [
        (
            "proc p {} {set d [dict create alpha 1]; dict with d {incr alpha}; return $d}",
            "incr alpha",
        ),
        (
            "proc p {} {set sum 0; while {$sum<3} \"incr sum\"; return $sum}",
            "set sum 0",
        ),
    ] {
        let (minified, _) = minify_tcl_compact(source, dialect, false, registry);
        assert!(minified.contains(kept), "{minified}");
    }
}

/// The barrier covers one scope: another procedure is still compacted, and so
/// is one whose code is all written in place.
#[test]
fn code_written_in_place_is_still_renamed() {
    let dialect = DialectProfile::find("tcl9.0").expect("release dialect");
    let registry = static_context_for("tcl9.0").commands();
    let source = "proc p {} {set long 3; set name long; puts [set $name]}\n\
                  proc q {} {set other 4; if {$other > 3} {puts \"other $other\"}}\n";
    let (minified, _) = minify_tcl_compact(source, dialect, false, registry);
    assert!(minified.contains("set long 3;set name long"), "{minified}");
    assert!(
        minified.contains("set a 4;if {$a>3} {puts \"other $a\"}"),
        "{minified}"
    );
}

/// Code that runs in another frame leaves this one free to compact.
#[test]
fn code_computed_for_another_frame_bars_no_local() {
    let dialect = DialectProfile::find("tcl9.0").expect("release dialect");
    let registry = static_context_for("tcl9.0").commands();
    for body in [
        "after 0 [list g $item]",
        "fileevent stdin readable [list g $item]",
        "proc $item {} $item",
    ] {
        let source = format!("proc p {{}} {{set item 1; {body}}}\n");
        let (minified, _) = minify_tcl_compact(&source, dialect, false, registry);
        assert!(minified.contains("{set a 1;"), "{minified}");
    }
    // A lambda in a value may name a local of its caller (`upvar 1 item x`).
    let source = "proc p {} {set item 1; apply $item 1}\n";
    let (minified, _) = minify_tcl_compact(source, dialect, false, registry);
    assert!(minified.contains("{set item 1;"), "{minified}");
}

/// #3351: a backslash-newline separates the words of an expression.
#[test]
fn an_expression_can_continue_on_the_next_line() {
    use TclVersion::{V8_4, V8_5};
    assert_same_behaviour(
        EVERY,
        &[
            (
                V8_4,
                "proc p {a b} {\n    if {$a \\\n        && $b} {return yes}\n    return no\n}\nputs [p 1 1][p 1 0]\n",
            ),
            (
                V8_4,
                "proc p {a b} {\n    while {$a\\\n<\\\n  $b} {incr a}\n    return [expr {$a +\\\n -1}]\n}\nputs [p 1 4]\n",
            ),
            (
                V8_4,
                "proc p {a} {expr {$a eq \"x\\\n   y\" ? {b\\\n c} : [string length \\\n $a]}}\nputs [p {x y}][p abc]\n",
            ),
            (
                V8_5,
                "proc p {a} {expr {$a \\\n in \\\n {1 2}}}\nputs [p 1][p 3]\n",
            ),
        ],
    );
}

/// #3380: a quote after a bare `$` is ordinary text of its word.
#[test]
fn a_bare_dollar_before_a_quote_stays_one_word() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        EVERY,
        &[(
            V8_4,
            "proc lb args {return $args}\nproc m {} {expr {\"[lb $\"a b\"]\"}}\nputs [m]\n",
        )],
    );
}

/// #3374: a bracket or quote inside a command does not end the operand.
#[test]
fn an_expression_operand_ends_where_tcl_ends_it() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        EVERY,
        &[
            (
                V8_4,
                r#"proc p {test} {if {([regexp "\\\[m " $test] &&
 !([regexp -- {-} $test])) || $test eq "a"} {puts yes}}
p a
p {\[m }"#,
            ),
            (
                V8_4,
                r#"proc p {a} {if {[string length "\[$a"] == 2 &&
 [string length {[}] == 1} {puts two}}
p a"#,
            ),
            (
                V8_4,
                r#"proc id x {return $x}
proc p {a} {if {"a[id "b  $a"]" eq "ab  c" &&
 [id "]"] eq "]"} {puts three}; expr {"x[id {  y }]" eq {x  y }}}
puts [p c]"#,
            ),
        ],
    );
}

/// An alias must not hide which word of a command holds its code, and a
/// computed command name is not a constant.
#[test]
fn aliases_leave_options_before_code_and_computed_commands_alone() {
    use TclVersion::{V8_4, V8_5};
    assert_same_behaviour(
        AGGRESSIVE,
        &[
            (
                V8_4,
                "proc p {opt} {set x 0\n\
                 switch -exact $opt {\n  a { incr x 1 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 2 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 3 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 4 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 5 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 6 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 7 }\n  b { incr x }\n}\n\
                 switch -exact $opt {\n  a { incr x 8 }\n  b { incr x }\n}\n\
                 return $x}\nputs [p a][p b]\n",
            ),
            (
                V8_4,
                "proc one.cmd {x} {puts 1$x}\nproc two.cmd {x} {puts 2$x}\n\
                 proc p {svc} {${svc}.cmd a; ${svc}.cmd b; ${svc}.cmd c; ${svc}.cmd d}\np one\np two\n",
            ),
            (
                V8_5,
                "proc go {args} {puts $args}\n\
                 proc p {k} {$k[string trim { o }] aa; $k[string trim { o }] bb; $k[string trim { o }] cc}\np g\n",
            ),
        ],
    );
}

/// #3330: snit compiles a type definition in an interpreter of its own.
#[test]
fn a_snit_type_definition_gets_no_alias() {
    let dialect = DialectProfile::find("tcl9.0").expect("release dialect");
    let registry = static_context_for("tcl9.0").commands();
    let options = "    option -colour -default some-long-default\n".repeat(8);
    let source = format!("package require snit\nsnit::type dog {{\n{options}}}\n");
    let minified = minify_tcl_aggressive(&source, dialect, false, registry).source;
    assert!(!minified.contains("$::"), "{minified}");
}

/// #3352: an iRule's top level only declares, so it cannot set an alias.
#[test]
fn an_irule_gets_no_alias_variables() {
    let dialect = DialectProfile::find("f5-irules").expect("iRules dialect");
    let registry = static_context_for("f5-irules").commands();
    let call = " log local0. [HTTP::uri]\n log local0. {a long repeated string}\n";
    let source = format!("when HTTP_REQUEST {{\n{}}}\n", call.repeat(8));
    let minified = minify_tcl_aggressive(&source, dialect, false, registry).source;
    assert!(minified.starts_with("when HTTP_REQUEST"), "{minified}");
    assert!(!minified.contains("$::"), "{minified}");
}

/// #3325: a script that runs in another frame shares no variable with the
/// procedure that schedules it.
#[test]
fn a_script_for_another_frame_keeps_the_names_it_uses() {
    use TclVersion::{V8_4, V8_6, V9_1};
    assert_same_behaviour(
        RENAMES,
        &[
            (
                V8_4,
                "proc f {} {set status 1; after 1 {set status 0; set ::done 1}; puts $status}\nf\nvwait done\nputs $::status\n",
            ),
            (
                V8_4,
                "set value 1\nnamespace eval q {set value 4}\nputs $value\n",
            ),
            (
                V8_4,
                "set longglobal 5\nnamespace eval q {lappend a 7}\nputs $longglobal\n",
            ),
            (V8_4, "set tcl_precision 3\nputs [expr {1.0/3}]\n"),
            (
                V8_4,
                "set errorInfo zz\ncatch {error boo}\nputs [string range $errorInfo 0 2]\n",
            ),
            (
                V8_6,
                "proc f {} {set value 0; try {error x} {*}{on error {m o} {set value 1}}; puts $value}\nf\n",
            ),
            (
                V9_1,
                "proc gen {} {set count 7; yield; yield}\ncoroutine nxt gen\nproc p {} {set count 1; puts [coroprobe nxt set count]; puts $count}\np\n",
            ),
        ],
    );
}

/// #3325: a parameter is renamed where the list spells it, or not at all.
#[test]
fn parameters_and_locals_with_unusual_spellings_survive() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        RENAMES,
        &[
            (V8_4, "proc f {\"alpha\" beta} {puts $alpha$beta}\nf 1 2\n"),
            (V8_4, "proc f {al\\x70ha beta} {puts $alpha$beta}\nf 1 2\n"),
            (
                V8_4,
                "proc f {{{my par} 3} beta} {puts ${my par}$beta}\nf 1 2\n",
            ),
            (
                V8_4,
                "proc f {} {catch {error x} {my var}; unset {my var}; puts [info exists {my var}]}\nf\n",
            ),
        ],
    );
}

/// #3325: a procedure keeps its name when a word that is not a call spells it.
#[test]
fn procedure_names_in_callbacks_are_kept() {
    use TclVersion::{V8_4, V8_5, V8_6};
    assert_same_behaviour(
        &[Tier::Isolated],
        &[
            (
                V8_4,
                "namespace eval qq {}\nproc qq::value x {puts $x}\nqq::value 3\n",
            ),
            (
                V8_4,
                "proc cmpfn {x y} {expr {$x-$y}}\nputs [lsort -command \"cmpfn\" {3 1 2}]\n",
            ),
            (
                V8_4,
                "proc value {x y} {puts $x$y}\nafter 0 value 3 4\nafter 200 {set done 1}\nvwait done\n",
            ),
            (
                V8_4,
                "namespace eval qq {proc gamma {} {alpha}}\nproc alpha {} {puts 1}\nqq::gamma\nnamespace eval qq {proc alpha {} {puts 2}}\nqq::gamma\n",
            ),
            (
                V8_5,
                "proc tcl::mathfunc::sum3 {a b c} {expr {$a+$b+$c}}\nputs [expr {sum3(1,2,3)}]\n",
            ),
            (
                V8_5,
                "proc cmpfn {x y} {expr {$x-$y}}\nputs [lsort {*}{-command cmpfn} {3 1 2}]\n",
            ),
            (V8_6, "proc gen {x} {puts $x}\ncoroutine {*}{zz gen 1}\n"),
        ],
    );
}

/// #3327: a script Tcl rejects is still rejected, for the same reason.
#[test]
fn invalid_input_stays_invalid() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        EVERY,
        &[
            (V8_4, "puts [catch {expr {1 . 5}} m]:$m\n"),
            (V8_4, "puts [catch {expr {1 2}} m]:$m\n"),
            (V8_4, "puts [catch {expr {1 + }} m]:$m\n"),
            (V8_4, "puts [catch {if {1 . 5} {puts yes}} m]:$m\n"),
            (V8_4, "set a 1\nputs [catch {eval {puts \"$a(b\"}} m]:$m\n"),
        ],
    );
}

/// #3491, #3492: a constant put into a quoted word keeps the text around it.
#[test]
fn a_constant_in_a_quoted_word_keeps_its_neighbours() {
    use TclVersion::V8_4;
    assert_same_behaviour(
        EVERY,
        &[
            (
                V8_4,
                "proc p {} {set k \"日本\"; puts \"é$k\\}\"; puts z}\np\n",
            ),
            (
                V8_4,
                "proc p {} {set k \"日本\"; puts \"$k\\}\"; puts z}\np\n",
            ),
            (
                V8_4,
                "proc p {} {set k \"é b\"; puts \"x$k\\}\"; puts \"a b\"}\np\n",
            ),
            (
                V8_4,
                "proc p {} {set k \"日本\"; puts \"$k\\{ a\"; puts \"b c\"}\np\n",
            ),
            (
                V8_4,
                "proc p {} {set k \"日本\"; set v \"$k\\{ a\"; puts $v}\np\n",
            ),
            (V8_4, "set l 1\nputs \"\\x4$l\"\n"),
            (V8_4, "proc p {} {set l 1; puts \"\\x4$l\"}\np\n"),
            (V8_4, "proc p {} {set l 1; puts \"\\u4$l\"}\np\n"),
            (V8_4, "proc p {} {set l 1; puts \"\\6$l\"}\np\n"),
            (
                V8_4,
                "proc p {} {set l 1; puts \"\\x41$l\\a\\v\\r|\\101\"}\np\n",
            ),
            (V8_4, "proc p {} {set l 1; puts \"a\\\n   b$l\"}\np\n"),
            (V8_4, "proc p {} {set l 1; puts \"\\u00e9$l\"}\np\n"),
        ],
    );
}

/// #3493: a name keeps its spelling when a use spells it another way.
#[test]
fn a_name_with_several_spellings_is_kept() {
    use TclVersion::V8_4;
    // The aggressive tiers run the optimiser, which still reads these two
    // spellings as two variables (#3383).
    assert_same_behaviour(
        &[Tier::Default, Tier::Compact, Tier::Isolated],
        &[(V8_4, "proc f {} {set {a\\\nb} 1; puts [set {a b}]}\nf\n")],
    );
    assert_same_behaviour(
        EVERY,
        &[
            (
                V8_4,
                "proc f {} {set \"a{b\" 1; append \"a{b\" 2; puts [set \"a{b\"]; puts \"}}}\"}\nf\n",
            ),
            (V8_4, "proc f {} {set long 1; puts [set lon\\x67]}\nf\n"),
            (V8_4, "proc hid {} {return 1}\nputs [hi\\x64]\n"),
            (V8_4, "proc hid {} {return 1}\nputs [eval \"hi\\144\"]\n"),
            (V8_4, "proc hid {} {puts 1}\nforeach c {hi\\x64} {$c}\n"),
        ],
    );
}

/// #3494: a backslash that ends the file stands for itself, also when the
/// minified script is written with a newline after it.
#[test]
fn a_backslash_at_the_end_of_a_script_is_kept() {
    let (dialect, registry) = (
        DialectProfile::find("tcl8.6").expect("release dialect"),
        static_context_for("tcl8.6").commands(),
    );
    let source = "puts \"a b\"; puts a\\";
    for minified in [
        minify_tcl(source, dialect, registry),
        minify_tcl_compact(source, dialect, false, registry).0,
        minify_tcl_aggressive(source, dialect, false, registry).source,
    ] {
        assert!(minified.ends_with(r"puts a\\"), "{minified}");
    }
    assert_eq!(minify_tcl(r"puts a\\", dialect, registry), r"puts a\\");
}

/// #3455: two files minified on their own share an interpreter.
#[test]
fn the_aliases_of_two_files_do_not_collide() {
    let file = |name: &str, word: &str| {
        let calls = format!("puts {word}_a_long_repeated_word\n").repeat(3);
        format!("proc {name} {{}} {{\n{calls}}}\n")
    };
    let (one, two) = (file("one", "alpha"), file("two", "omega"));
    let original = format!("{one}\n{two}\none\ntwo\n");
    for version in RELEASES {
        let Some(tclsh) = witness_tclsh(version) else {
            continue;
        };
        let name = format!("tcl{}", version.version_string());
        let dialect = DialectProfile::find(&name).expect("release dialect");
        let registry = static_context_for(&name).commands();
        let [first, second] =
            [&one, &two].map(|text| minify_tcl_aggressive(text, dialect, false, registry).source);
        assert!(first.contains("set ::"), "{first}");
        let minified = format!("{first}\n{second}\none\ntwo\n");
        let run =
            |script: &str| run_script_utf8(&tclsh.path, script.as_bytes()).expect("run program");
        assert_eq!(run(&minified).stdout, run(&original).stdout, "{minified}");
    }
}

/// Stand-ins for the package procedures of
/// [`a_name_handed_to_a_package_keeps_its_variable`], with the way each finds
/// its variables. The programs are minified without them.
const PACKAGES: &str = r#"
namespace eval cmdline {
    proc getopt {argvVar options optVar valVar} {
        upvar 1 $argvVar argv $optVar option $valVar value
        if {![llength $argv]} {return 0}
        set option [lindex $argv 0]; set value [lindex $argv 1]
        set argv [lrange $argv 2 end]; return 1
    }
    proc getoptions {argvVar options} {
        upvar 1 $argvVar argv
        set first $argv; set argv {}; return [list first $first]
    }
}
namespace eval asn {
    proc asnGetInteger {data_var int_var} {
        upvar 1 $data_var data $int_var int
        set int [lindex $data 0]; set data [lrange $data 1 end]; return
    }
}
namespace eval html {
    proc foreach {vars vals body} {
        set out {}
        ::foreach v $vals {
            append out [uplevel 1 "::set $vars [list $v]; subst [list $body]"]
        }
        return $out
    }
}
namespace eval htmlparse {
    proc parse {args} {upvar 1 [lindex $args 1] rest; set rest 7; return}
}
"#;

/// A command of a package can use `upvar` on any word it is given.
#[test]
fn a_name_handed_to_a_package_keeps_its_variable() {
    let programs = [
        "set argv {-v file -w more}\n\
         while {[cmdline::getopt argv {v.arg w.arg} option value]} {puts $option,$value}\n\
         puts <$argv>",
        "set status [catch {cmdline::getopt words {v} option value} message]\nputs $status",
        "set arguments {-v file}; set options {{v {}}}\n\
         array set params [::cmdline::getoptions arguments $options]\n\
         puts $params(first),$arguments",
        "set payload {5 6}\nasn::asnGetInteger payload number\nputs $number,$payload",
        // The registry does not describe these words.
        "set items {a b}\nputs [html::foreach item $items {<$item>}]",
        "set text {<p}\nhtmlparse::parse -incvar rest $text\nputs $rest",
    ];
    // The optimiser does not follow a computed word to the variable it names.
    let computed = [
        "set total 4; set which total\nhtmlparse::parse -incvar $which x\nputs $total",
        "set total 4; set which \"to\\x74al\"\nhtmlparse::parse -incvar $which x\nputs $total",
    ];
    for version in [TclVersion::V8_6, TclVersion::V9_0] {
        let Some(tclsh) = witness_tclsh(version) else {
            continue;
        };
        let name = format!("tcl{}", version.version_string());
        let dialect = DialectProfile::find(&name).expect("release dialect");
        let registry = static_context_for(&name).commands();
        for program in programs.iter().chain(&computed) {
            for source in [
                format!("{program}\n"),
                format!("proc run {{argument}} {{\n{program}\n}}\nrun 1\n"),
                format!("apply {{{{argument}} {{\n{program}\n}}}} 1\n"),
            ] {
                let run = |script: &str| {
                    let script = format!("{PACKAGES}\n{script}");
                    run_script_utf8(&tclsh.path, script.as_bytes()).expect("run program")
                };
                let original = run(&source);
                assert_eq!(original.exit_code, Some(0), "{source}");
                for isolated in [false, true] {
                    let compact = minify_tcl_compact(&source, dialect, isolated, registry).0;
                    let mut minified = vec![compact];
                    if programs.contains(program) {
                        let aggressive =
                            minify_tcl_aggressive(&source, dialect, isolated, registry);
                        minified.push(aggressive.source);
                    }
                    for minified in minified {
                        let rewritten = run(&minified);
                        assert_eq!(
                            (rewritten.exit_code, &rewritten.stdout),
                            (original.exit_code, &original.stdout),
                            "{name}: {minified}\n{}",
                            String::from_utf8_lossy(&rewritten.stderr)
                        );
                    }
                }
            }
        }
    }
}

/// An alias can hold the name of a variable of its caller.
#[test]
fn a_name_held_by_an_alias_keeps_its_variable() {
    assert_same_behaviour(
        EVERY,
        &[
            (
                TclVersion::V8_4,
                "interp alias {} bump {} incr counter\n\
                 proc p {} {set counter 1; bump; bump 5; return $counter}\nputs [p]\n",
            ),
            (
                TclVersion::V8_4,
                "proc p {} {interp alias {} keep {} set saved; keep 5; return $saved}\n\
                 puts [p]\n",
            ),
            (
                TclVersion::V8_4,
                "set which counter\ninterp alias {} bump {} incr $which\n\
                 proc p {} {set counter 1; bump; return $counter}\nputs [p]\n",
            ),
        ],
    );
}

/// Only the variables a package's command can name keep their names.
#[test]
fn values_handed_to_a_package_are_still_renamed() {
    let dialect = DialectProfile::find("tcl9.0").expect("release dialect");
    let registry = static_context_for("tcl9.0").commands();
    for body in [
        "csv::join $record",
        "base32::encode $record; puts record",
        "cmdline::getopt argv {v} option value",
        "htmlparse::parse -incvar rest $record",
        "puts record",
    ] {
        let source = format!("proc p {{}} {{set record 1; {body}}}\n");
        let (minified, _) = minify_tcl_compact(&source, dialect, false, registry);
        assert!(!minified.contains("set record"), "{minified}");
    }
    let source = "proc p {} {set record 1; htmlparse::parse $record; puts record}\n";
    let (minified, _) = minify_tcl_compact(source, dialect, false, registry);
    assert!(minified.contains("{set record 1;"), "{minified}");
}
