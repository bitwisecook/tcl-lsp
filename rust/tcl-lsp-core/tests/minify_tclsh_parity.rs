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

//! Every program here must behave the same after each minify tier, under
//! every pinned `tclsh` release it runs on.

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

fn assert_every_tier_keeps_behaviour(programs: &[Program]) {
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
            let mut seen = vec![source.to_owned()];
            for (tier, minified) in [
                ("default", minify_tcl(source, dialect, registry)),
                (
                    "compact",
                    minify_tcl_compact(source, dialect, false, registry).0,
                ),
                (
                    "isolated",
                    minify_tcl_compact(source, dialect, true, registry).0,
                ),
                (
                    "aggressive",
                    minify_tcl_aggressive(source, dialect, false, registry).source,
                ),
                (
                    "aggressive isolated",
                    minify_tcl_aggressive(source, dialect, true, registry).source,
                ),
            ] {
                if seen.contains(&minified) {
                    continue;
                }
                let rewritten = run(&minified);
                assert_eq!(
                    (rewritten.exit_code, &rewritten.stdout),
                    (original.exit_code, &original.stdout),
                    "{name} {tier}: {minified}\n{}",
                    String::from_utf8_lossy(&rewritten.stderr)
                );
                seen.push(minified);
            }
        }
    }
}

/// #3324: these commands compare the whole option or method word.
#[test]
fn words_tcl_reads_in_full_are_not_shortened() {
    use TclVersion::{V8_4, V8_5, V8_6};
    assert_every_tier_keeps_behaviour(&[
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
    ]);
}

/// A word is an option only where its command reads it as one, and a braced
/// word is a script only where its command runs it.
#[test]
fn values_and_data_that_look_like_keywords_are_kept() {
    use TclVersion::{V8_4, V8_5};
    assert_every_tier_keeps_behaviour(&[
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
    ]);
}

/// The alias passes replace only words the script itself evaluates.
#[test]
fn aliases_leave_data_names_and_other_interpreters_alone() {
    use TclVersion::V8_4;
    assert_every_tier_keeps_behaviour(&[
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
    ]);
}

#[test]
fn string_aliases_keep_escapes_and_characters_whole() {
    use TclVersion::V8_4;
    assert_every_tier_keeps_behaviour(&[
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
    ]);
}
