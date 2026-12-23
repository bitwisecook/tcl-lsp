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
use tcl_lsp_core::minify::{minify_tcl_aggressive, minify_tcl_compact};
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
    Compact,
    Isolated,
    Aggressive,
}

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
                    Tier::Compact => minify_tcl_compact(source, dialect, false, registry).0,
                    Tier::Isolated => minify_tcl_compact(source, dialect, true, registry).0,
                    Tier::Aggressive => {
                        minify_tcl_aggressive(source, dialect, false, registry).source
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
                r#"puts [clock scan 03/02/2001 -format %d/%m/%Y -gmt 1]
puts [clock add 0 1 day -gmt 1][clock format 0 -format %Y -gmt 1 -locale C]"#,
            ),
            (
                V8_6,
                r#"puts [zlib gunzip [zlib gzip hello] -headerVar h]; puts [info exists h]"#,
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
                r#"proc t {} {lsort -integer -unique x}
proc lsort args {puts $args}
t"#,
            ),
            (
                V8_4,
                r#"namespace eval qq {proc t {} {string length x}; proc string args {puts $args}; t}"#,
            ),
            (
                V8_4,
                r#"proc lsearch args {puts $args}
puts [info args lsearch];puts [info args lsearch];puts [info args lsearch];puts [info args lsearch]
lsearch -exact -sorted"#,
            ),
            (
                V8_4,
                r#"proc setup {} {rename lsort ""; proc ::lsort args {puts $args}}
setup
lsort -integer -unique x"#,
            ),
            (
                V8_4,
                r#"interp alias {} lsort {} mine
proc mine args {puts $args}
lsort -integer -unique x"#,
            ),
            (
                V8_4,
                r#"namespace eval qq {}
set ns ::qq
proc ${ns}::lsort args {puts $args}
namespace eval qq {lsort -integer -unique x}"#,
            ),
            (
                V8_5,
                r#"set m [namespace ensemble configure dict -map]
dict set m replaceall ::tcl::dict::replace
namespace ensemble configure dict -map $m
puts [dict replace {a 1} a 2]"#,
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
                r#"oo::class create C
oo::define C method m {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue; puts longvalue}
[C new] m"#,
            ),
            (
                V8_6,
                r#"oo::class create C {constructor {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue}; destructor {puts longvalue;puts longvalue}}
[C new] destroy"#,
            ),
            (
                V8_6,
                r#"oo::class create C {self method mm {} {puts longvalue; puts longvalue; puts longvalue; puts longvalue}}
C mm"#,
            ),
            (
                V8_6,
                r#"oo::class create C {method alphabet {} {puts 1}}
oo::define C {export alphabet; unexport alphabet; export alphabet; unexport alphabet; export alphabet}
[C new] alphabet"#,
            ),
            (
                V8_4,
                r#"set n a; set ::$n 5
puts "hello world abc"; puts "hello world abc"; puts "hello world abc"; puts $a"#,
            ),
            (
                V8_5,
                r#"proc p {} {after 1 {puts longvalue; puts longvalue; puts longvalue; puts longvalue; set ::d 1}; vwait ::d; uplevel #0 {puts longvalue}}
p"#,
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
                r#"proc p {} {set long 3; puts [subst {a$long}]}
p"#,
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
                r#"proc p {} {set long 3; set body {puts $long}; if 1 $body}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set body {puts $long$item}; foreach item {1 2} $body}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set cond {$long==7}; if $cond {puts yes}}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set cond {$long+1}; puts [expr $cond]}
p"#,
            ),
            (
                V8_4,
                r#"proc p {body} {set long 7; if 1 $body}
p {puts $long}"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set body {puts $long}; catch $body}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 0; set arms {a {puts $long}}; switch a $arms}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 0; set body {puts $long}; switch a a $body}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 1; set body {{puts $long}}; switch a "a $body"}
p"#,
            ),
            (
                V8_6,
                r#"proc p {} {set long 0; set body {puts $long}; try $body}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 3; if 1 puts\ \$long}
p"#,
            ),
            (
                V8_4,
                r#"set long 3
set body {puts $long}
if 1 $body"#,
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
                r#"proc p {} {set long 7; set name long; puts [set $name]}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set name long; set $name 8; puts $long}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set name long; incr $name; puts $long}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 7; set name long; foreach $name {1 2} {}; puts $long}
p"#,
            ),
            (
                V8_5,
                r#"proc p {} {set long 7; set name long; lassign {1} $name; puts $long}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set result 7; set name result; catch {expr 1} $name; puts $result}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set found x; set name found; regexp a(b) ab -> $name; puts $found}
p"#,
            ),
            (
                V8_5,
                r#"proc p {} {set long x; set nm long; switch -regexp -matchvar $nm -- abc {a(b) {puts $long}}; puts $long}
p"#,
            ),
            (
                V8_6,
                r#"proc p {} {set msg 1; set opts 2; set names {msg opts}; try {error a} on error $names {puts $msg}}
p"#,
            ),
            (
                V9_0,
                r#"proc p {} {set long x; set nm long; encoding convertto -failindex $nm ascii abc; puts $long}
p"#,
            ),
            (
                V8_5,
                r#"proc p {} {set long 1; set a {long 5}; set {*}$a; puts $long}
p"#,
            ),
            (
                V8_4,
                r#"set long 3
set name long
puts [set $name]"#,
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
                r#"proc p {} {set long x; switch -regexp -matchvar long -indexvar other -- abc {a(b) {puts $long$other}}; puts $long}
p"#,
            ),
            (
                V9_0,
                r#"proc p {} {set long x; encoding convertto -failindex long ascii abc; puts $long}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set a: 5; set x [catch {puts $a:} m]; puts $x$m${a:}}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set a: 5; set x [catch "puts \$a:" m]; puts $x$m${a:}}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 5; puts [catch {puts $a} m]; puts $long; puts [catch {set b} m]; puts [catch {set c} m]}
p"#,
            ),
            (
                V8_4,
                r#"proc p {} {set long 5; puts [info loc]; puts [info ex long]}
p"#,
            ),
            (
                V8_5,
                r#"proc p {} {set d [dict create alpha 1]; dict with d {incr alpha}; return $d}
puts [p]"#,
            ),
            (
                V8_5,
                r#"proc p {d} {set second 4; dict with d {set alpha $second; puts $alpha}; return $d}
puts [p {alpha 1 beta 2}]"#,
            ),
            (
                V8_5,
                r#"proc p {d} {dict update d alpha second {set second 9}; return $d}
puts [p {alpha 1 beta 2}]"#,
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
                r#"proc mycompare {x y} {string compare $x $y}
puts [lsort -command mycompare {b a}]
set cc mycompare
puts [lsort -command $cc {b a}]"#,
            ),
            (
                V8_4,
                r#"proc longname {} {error zz}
puts [catch longname]
puts [catch longname m]$m"#,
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
                r#"proc longname {} {return 1}
set c {[longname]}
if $c {puts yes}
puts [expr $c+1]"#,
            ),
            (
                V8_4,
                r#"proc longname {} {return 1}
puts [subst {[longname]}]"#,
            ),
            (
                V8_4,
                r#"proc longname {} {puts hi}
puts [catch a m]$m; puts [catch {b} m]$m
longname"#,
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
