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

//! The value-transfer design's `tcl opt` witnesses: what the shipped
//! binary rewrites, keeps and prints, under each release, against tclsh.

use crate::common::{run_tcl, run_tclsh_file, tclshs_from};
use crate::reports::{assert_tclsh_output, diagnostics_at, run_tclsh};
use crate::rewrite::{
    opt_under, rewrite_behaves_alike, rewrite_behaves_alike_under, statements_of,
};
use std::path::Path;

#[test]
fn string_is_double_folds_under_the_selected_release() {
    let source = "puts [string is double 09]\nputs [string is double 0x1p3]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
    }
}

/// Direct forwarding must preserve the compiled increment dispatch chosen by
/// Tcl, whether the candidate edit changes the amount, the head, or both.
#[test]
fn direct_increment_forwarding_preserves_dispatch() {
    let programs = [
        "rename incr plus\nproc p {} {set n 9223372036854775807; set d 1; plus n $d; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set d 1; set cmd incr; $cmd n $d; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set cmd incr; $cmd n 1; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set d 1; incr n $d; puts $n}\np\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "off",
                "--enable",
                "O102",
                "--dialect",
                &format!("tcl{series}"),
            ]);
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
        }
    }
}

#[test]
fn direct_interpolation_keeps_dynamic_increment_heads() {
    let programs = [
        (
            "proc p {} {set n 9223372036854775807; set prefix in; \"${prefix}cr\" n 1; puts $n}\np\n",
            false,
        ),
        (
            "proc p {} {set n 9223372036854775807; set argv {incr n 1}; {*}$argv; puts $n}\np\n",
            true,
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (source, expands) in programs {
            if expands && series == "8.4" {
                continue;
            }
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "off",
                "--enable",
                "O100",
                "--dialect",
                &dialect,
            ]);
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
        }
        let control = "proc p {} {set d 42; puts \"value=$d\"}\np\n";
        let optimised = run_tcl(&[
            "opt",
            "--source",
            control,
            "--profile",
            "off",
            "--enable",
            "O100",
            "--dialect",
            &dialect,
        ]);
        assert!(
            optimised.contains("puts \"value=42\""),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// `tcl opt --profile full --dialect tcl8.6` forwards program
/// (3)'s constant return into its call site (O100 / O103).
#[test]
fn opt_forwards_program_three() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; incr n; incr n 2; return $n}\nputs [p]",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("puts 4"), "{out}");
}

/// A value-position cell update whose read the host statement does
/// not hold keeps its store — `set n 1` stays ahead of `set result [incr
/// n]` rather than being read by a join the optimiser cannot see through.
#[test]
fn opt_keeps_the_store_behind_a_nested_increment() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; set result [incr n]; puts $result; puts $n}\np",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("set n 1"), "{out}");
}

/// Runs `source` and its `opt` rewrite under every release, asserts they
/// behave alike, and returns each rewrite with its release.
fn rewrites_that_behave_alike(source: &str, options: &[&str]) -> Vec<(&'static str, String)> {
    tclshs_from("8.4")
        .into_iter()
        .map(|(series, tclsh)| {
            let dialect = format!("tcl{series}");
            let mut args = vec!["opt", "--source", source, "--dialect", &dialect];
            args.extend(options);
            let optimised = statements_of(&run_tcl(&args));
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            (series, optimised)
        })
        .collect()
}

/// #3244: the one bareword a propagated store may leave is its own target, so
/// a quoted or braced target does not hide a by-name read.
#[test]
fn a_store_with_a_quoted_target_stays_for_a_by_name_read() {
    let source = r#"proc quoted {} {set "q" 41; puts a; puts "v=[set q]"; puts $q}
proc braced {} {set {b} 41; puts a; puts "v=[set b]"; puts $b}
proc nested {x} {set "n" 41; puts a; if {$x} {puts [set n]; puts $n}}
quoted
braced
nested 1
"#;
    for (series, optimised) in rewrites_that_behave_alike(source, &["--profile", "full"]) {
        for store in [r#"set "q" 41"#, "set {b} 41", r#"set "n" 41"#] {
            assert!(optimised.contains(store), "tclsh{series}: {optimised}");
        }
    }
}

/// A known array name may contain spaces or punctuation, and some updates
/// can create their array when it is absent.
#[test]
fn computed_key_updates_observe_stores_and_can_create_arrays() {
    let source = "proc p {k} {\n    set a-b(x) 1\n    set {a b(x)} 1\n    \
                  puts [incr a-b($k)]\n    puts [incr \"a b($k)\"]\n    \
                  puts [append new($k) y]\n}\np x\n";
    let optimised = opt_under(source, "8.6");
    assert!(optimised.contains("set a-b(x) 1"), "{optimised}");
    assert!(optimised.contains("set {a b(x)} 1"), "{optimised}");
    let warnings = diagnostics_at(source, "tcl8.6", &[]);
    assert!(
        !warnings
            .iter()
            .any(|(_, _, code)| matches!(code.as_str(), "W210" | "W211")),
        "{warnings:?}"
    );
}

/// #2410: a procedure that hands a callee a name the callee writes through
/// `upvar 1` writes that variable, and a `::` spelling or the caller's own
/// `upvar #0` alias makes it a global, so the top level keeps `set g 1` and
/// reads `g` after the call rather than forwarding the stale value.
#[test]
fn opt_sees_a_global_a_callee_writes_through_a_caller_link() {
    let bump = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";
    let twice = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n";
    let programs = [
        (
            "set g 1\nproc c {} {bump ::g; return $::g}\nputs [c]\nputs $g\n",
            "2\n2\n",
        ),
        ("set g 1\nproc c {} {bump ::g}\nc\nputs $g\n", "2\n"),
        (
            "set g 1\nproc c {} {upvar #0 g x; bump x}\nc\nputs $g\n",
            "2\n",
        ),
        ("set g 1\nproc c {} {twice ::g}\nc\nputs $g\n", "3\n"),
        (
            "set g 1\nproc c {} {set r [bump ::g]; return $r}\nc\nputs $g\n",
            "2\n",
        ),
        ("set g 1\nproc c {} {global g; bump g}\nc\nputs $g\n", "2\n"),
        ("set g 1\nbump ::g\nputs $g\n", "2\n"),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed) in programs {
            let source = format!("{bump}{twice}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert!(optimised.contains("set g 1"), "tclsh{series}:\n{optimised}");
        }
    }
}

/// #3168: a call the optimiser cannot resolve to a known body may link the
/// caller's local to a global through `uplevel 1`, so its local stays live.
#[test]
fn opt_keeps_a_local_that_an_unresolved_call_may_link() {
    let callees =
        "proc linkg {} {uplevel 1 {global n}}\nproc ginc {} {global n; incr n}\nset ::n 0\n";
    let oo = "oo::class create C {method l {} {uplevel 1 {global n}}; forward l2 my l}\n";
    let programs = [
        (
            "proc q {} {set c linkg; $c; set n 1; ginc; return $n}\nputs [q]\n",
            "8.4",
        ),
        (
            "proc q {} {linkg; set n 1; ginc; return $n}\nputs [q]\n",
            "8.4",
        ),
        (
            "proc q {} {set c linkg; {*}$c; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace export l; namespace ensemble create}\n\
             proc q {} {ens l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "namespace eval ens {proc _l {} {uplevel 1 {global n}}; namespace ensemble create -map {l _l}}\n\
             proc q {} {ens l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "C create o\nproc q {} {o l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "C create o\nproc q {} {o l2; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "proc q {} {[C new] l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "proc q {} {o l; set n 1; ginc; return $n}\nC create o\nputs [q]\n",
            "8.6",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, from) in programs {
            if series < from {
                continue;
            }
            let prelude = if from == "8.6" { oo } else { "" };
            let source = format!("{callees}{prelude}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, "2\n".to_owned())),
                "tclsh{series}: {program}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert!(
                !optimised.contains("return 1}"),
                "tclsh{series}:\n{optimised}"
            );
        }
    }
}

/// #3184: a callee that links a caller variable through a computed name
/// (`upvar 1 $v x`) can read and write any caller local, wherever its call
/// sits: an `if` condition defines the caller's `n`, and a store ahead of a
/// call that reads it stays live.
#[test]
fn opt_keeps_a_local_a_computed_upvar_callee_reaches() {
    let callees = "proc ginc {} {set v n; upvar 1 $v x; incr x}\n\
                   proc gread {} {set v n; upvar 1 $v x; return $x}\n";
    let programs = [
        (
            "proc q {} {set n 1; if {[ginc]} {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; if {[ginc] > 0} {} else {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; if {0} {} elseif {[ginc]} {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; ginc; set n 2; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 5; set r [gread]; set n 2; return $r}\nputs [q]\n",
            "5\n",
        ),
        ("proc q {} {set n 5; puts [gread]; set n 2}\nq\n", "5\n"),
        (
            "proc q {} {set n 5; if {[gread] == 5} {puts yes}; set n 2}\nq\n",
            "yes\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed) in programs {
            let source = format!("{callees}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3191, #3190: `tailcall` runs its command in the caller's frame, so a
/// known callee that tailcalls can link or write any caller local.
#[test]
fn opt_keeps_a_local_a_tailcalling_callee_reaches() {
    let callees = "proc ginc {} {global n; incr n}\nproc lk {} {uplevel 1 {global n}}\n\
                   proc w {} {upvar 1 n x; set x 7}\nset ::n 0\n";
    let programs = [
        (
            "proc t {} {tailcall global n}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall upvar #0 n n}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall lk}\nproc q {} {t; set n 1; ginc; set r $n; return $r}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall {*}[list lk]}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "namespace eval ns2 {variable n 0; proc t {} {tailcall variable n}; \
             proc q {} {t; set n 1; incr ::ns2::n; return $n}}\nputs [ns2::q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall w}\nproc q {} {set n 1; t; return $n}\nputs [q]\n",
            "7\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.6") {
        for (program, printed) in programs {
            let source = format!("{callees}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3198: a tailcalled command can read or write an ancestor of the
/// caller's frame. Each intervening ordinary call must carry that effect.
#[test]
fn opt_keeps_ancestor_stores_and_reads_across_tailcalls() {
    let programs = [
        (
            "proc t {} {tailcall uplevel 1 {set n 7}}\nproc q {} {t}\n\
             proc r {} {set n 1; q; return $n}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc w {} {upvar 2 n x; set x 7}\nproc t {} {tailcall w}\nproc q {} {t}\n\
             proc r {} {set n 1; set call [q]; set value $n; return $value}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc t {} {tailcall upvar 1 n x}\nproc q {} {t; incr x}\n\
             proc r {} {set n 1; if {[q] > 0} {}; return $n}\nputs [r]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall uplevel 2 {set n 7}}\nproc q {} {t}\nproc r {} {q}\n\
             proc s {} {set n 1; r; return $n}\nputs [s]\n",
            "7\n",
        ),
        (
            "proc t {} {tailcall uplevel 1 {puts $n}}\nproc q {} {t}\n\
             proc r {} {set n 5; q; set n 2; return $n}\nputs [r]\n",
            "5\n2\n",
        ),
        (
            "proc t {} {return [tailcall uplevel 1 {set n 7}]}\nproc q {} {t}\n\
             proc r {} {set n 1; q; return $n}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc t {} {uplevel 1 {::tailcall ::uplevel 1 {set n 9}}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 1; r; return $n}\nputs [s]\n",
            "9\n",
        ),
        (
            "interp alias {} tc {} ::tailcall\n\
             proc t {} {uplevel 1 {return [::tc ::uplevel 1 {puts $n}]}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
        (
            "interp alias {} tc {} ::tailcall\n\
             proc t {} {uplevel 1 {return [tc ::uplevel 1 {puts $n}]}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
        (
            "namespace eval room {interp alias {} ::room::tc {} ::tailcall; proc q {} {::t}}\n\
             proc t {} {uplevel 1 {return [tc ::uplevel 1 {puts $n}]}}\n\
             proc r {} {room::q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.6") {
        for (program, printed) in programs {
            assert_tclsh_output(&tclsh, program, printed, series);
            for profile in ["full", "aggressive"] {
                rewrite_behaves_alike_under(program, series, &tclsh, profile);
            }
        }
    }
}

/// #3134: a relatively qualified name (`a::b`, `c::d` inside `a`) names a
/// namespace variable that outlives the procedure, as a rooted `::a::b`
/// does, so O126, the manager's const-dead-store coupling and O108
/// (`aggressive`, after the read is folded) keep the store. tclsh 8.4 to 9.1 print the stored value
/// where the rewrite had deleted it. A local array whose index holds `::`
/// is still a local, and its unused store still goes.
#[test]
fn opt_keeps_a_store_to_a_relatively_qualified_variable() {
    let programs = [
        (
            "namespace eval a {}\nproc p {} {set a::b 3; return}\np\nputs $a::b\n",
            "3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set x 1; set a::b $x; set x 2; return}\n\
             p\nputs $a::b\n",
            "1\n",
        ),
        (
            "namespace eval a::c {variable d 0}\nproc p {} {set a::c::d 3; return}\np\n\
             puts $a::c::d\n",
            "3\n",
        ),
        (
            "namespace eval a {namespace eval c {variable d 0}; proc p {} {set c::d 3; return}}\n\
             a::p\nputs $a::c::d\n",
            "3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set a::b 3; set y $a::b; return $y}\n\
             puts [p]\nputs $a::b\n",
            "3\n3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set a::b 3; puts $a::b; return}\n\
             p\nputs $a::b\n",
            "3\n3\n",
        ),
    ];
    let control = "proc p {} {set y(a::b) 3; return 5}\nputs [p]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {source}"
            );
            for profile in ["full", "aggressive"] {
                rewrite_behaves_alike_under(source, series, &tclsh, profile);
            }
        }
        for profile in ["full", "aggressive"] {
            let optimised = rewrite_behaves_alike_under(control, series, &tclsh, profile);
            assert!(
                !optimised.contains("set y(a::b) 3"),
                "tclsh{series} {profile}:\n{optimised}"
            );
        }
    }
}

/// #2307: a procedure that falls off the end of its body returns its final
/// command's result, so no store in that command is dead, even in a nested
/// arm. A store before the final command that nothing reads still goes.
#[test]
fn opt_keeps_the_stores_that_make_the_implicit_result() {
    let programs = [
        (
            "proc p {} {\n    set go 0\n    for {} {$go} {} { puts x }\n    incr go\n}\nputs [p]\n",
            "1\n",
            Some("incr go"),
        ),
        (
            "proc p {} {set go 0; incr go}\nset c p\nputs [$c]\n",
            "1\n",
            Some("incr go"),
        ),
        (
            "proc p {c} {if {$c} {set x 1} else {set x 2}}\nset f p\nputs [$f 1]\nputs [$f 0]\n",
            "1\n2\n",
            Some("set x 2"),
        ),
        (
            "proc p {} {set v a; append v b}\nset c p\nputs [$c]\n",
            "ab\n",
            // Folding the pair into `set v ab` keeps the result.
            None,
        ),
    ];
    let control = "proc p {} {set u 1; puts hi; return done}\nputs [p]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed, kept) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {source}"
            );
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            if let Some(kept) = kept {
                assert!(optimised.contains(kept), "tclsh{series}:\n{optimised}");
            }
        }
        let optimised = rewrite_behaves_alike(control, series, &tclsh);
        assert!(
            !optimised.contains("set u 1"),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// #2263: a nested `[unset x]`, in whatever word it stands, ends the value
/// `x` held, so `tcl opt` forwards no read past it and decides no `info
/// exists` from the store before it. tclsh 8.4 to 9.1 print an empty line for
/// the issue's program and then raise `can't read "x"`, where the rewrite had
/// printed `1`. An `unset` that a `catch` or a short circuit skips, and the
/// `array unset` and `dict unset` writes, keep what the original prints.
#[test]
fn opt_forwards_no_value_past_a_nested_unset() {
    let source = "proc p {} {\n    set x 1\n    puts [unset x]\n    puts $x\n}\np\n";
    let hosts = [
        (source, "puts $x"),
        (
            "proc p {} {set x 1; set r [unset x]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; if {[unset x] eq \"\"} {puts $x}}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; foreach i [unset x] {}; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; set y [expr {[unset x] eq \"\"}]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [unset -nocomplain x]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; switch [unset x] {default {}}; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [string length [unset x]]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [unset x] $x}\np\n",
            "[unset x] $x",
        ),
        ("set x 1\nputs [unset x]\nputs $x\n", "puts $x"),
        (
            "proc p {} {puts [unset ::g]}\nset g 1\np\nputs $g\n",
            "puts $g",
        ),
    ];
    let existence = [
        "proc p {} {set x 1; puts [unset x]; if {[info exists x]} {puts yes} else {puts no}}\np\n",
        "proc p {} {set x 1; set r [unset x]; if {[info exists x]} {puts yes} else {puts no}}\np\n",
    ];
    let controls = [
        "proc p {} {set x 1; puts [unset x]; set rc [catch {set x} m]; puts [list $rc $m]}\np\n",
        "proc p {} {set x 1; puts [catch {error stop; unset x}]; puts $x}\np\n",
        "proc p {} {set x 1; puts [expr {0 && [unset x]}]; puts $x}\np\n",
        "proc p {} {set a(k) 1; puts [array unset a]; puts [info exists a(k)]}\np\n",
        "proc p {} {set d {k 1 j 2}; puts [dict unset d k]; puts $d}\np\n",
    ];
    for (program, read) in hosts {
        let optimised = statements_of(&opt_under(program, "8.6"));
        assert!(optimised.contains(read), "{program}---\n{optimised}");
    }
    for program in existence {
        let optimised = statements_of(&opt_under(program, "8.6"));
        assert!(
            !optimised.contains("puts yes\n"),
            "{program}---\n{optimised}"
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((false, "\n".to_owned())),
            "tclsh{series}"
        );
        let programs = hosts.iter().map(|(program, _)| *program);
        for program in programs.chain(existence).chain(controls) {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
}

/// #2214: a `::`-qualified global a nested `incr` writes is a
/// global write in its procedure's summary, so `set hits 0` and `puts
/// $hits` around `bump`'s `[incr ::hits]` are both kept — the program
/// prints `1` under `tclsh8.4` to `tclsh9.1`, as the original does.
#[test]
fn opt_keeps_a_global_a_nested_increment_writes() {
    let source = "set hits 0\nproc bump {} {set y [incr ::hits]; return $y}\nbump\nputs $hits\n";
    let out = run_tcl(&["opt", "--source", source, "--profile", "full"]);
    assert!(out.contains("set hits 0"), "{out}");
    assert!(out.contains("puts $hits"), "{out}");
}

/// A command substitution in an assignment's target word runs before the
/// store, so its writes reach every later read (#2339). The braced target is
/// the control: its `[incr i]` is literal text and never runs.
#[test]
fn opt_keeps_what_an_assignment_target_word_writes() {
    let programs = [
        "proc p {} {\n set i 0\n set a([incr i]) 5\n if {$i == 0} {return zero} else {return nonzero}\n}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) [expr {1+1}]; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set \"a([incr i])\" 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([string length [incr i]]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; set a(x) 1; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a(1) 0; incr a([incr i]); return $i/$a(1)}\nputs [p]\n",
        "set i 0\nset a([incr i]) 5\nputs $i\n",
        "proc p {} {set i 0; set {a([incr i])} 5; return $i}\nputs [p]\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

/// Each program prints `printed` under every tclsh from `first`, and so does
/// its `tcl opt` rewrite; the rewrite under 8.6 is returned.
fn substitution_program(source: &str, first: &str, printed: &str) -> String {
    for (series, tclsh) in tclshs_from(first) {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, printed.to_owned())),
            "tclsh{series}:\n{source}"
        );
        rewrite_behaves_alike(source, series, &tclsh);
    }
    statements_of(&opt_under(source, "8.6"))
}

/// The W230 columns `tcl diag` reports for `source` under Tcl 8.6.
fn w230_columns(source: &str) -> Vec<u64> {
    diagnostics_at(source, "tcl8.6", &[])
        .into_iter()
        .filter(|(_, _, code)| code == "W230")
        .map(|(_, column, _)| column)
        .collect()
}

/// The head of a substitution is the command its binding reaches: a module
/// procedure shadowing a builtin answers for it, and so does one replacing
/// the command an ensemble's subcommand dispatches to (Tcl 8.5 on). An alias
/// with prepended words is no builtin either.
#[test]
fn a_substitution_whose_head_is_rebound_or_an_ensemble() {
    let shadowed = "proc llength {args} {return 99}\n\
                    proc p {} {set n [llength {a b}]; return $n}\nputs [p]\n";
    let rewritten = substitution_program(shadowed, "8.4", "99\n");
    assert!(!rewritten.contains("set n 2"), "{rewritten}");
    let ensemble = "proc ::tcl::string::length {s} {return 42}\n\
                    proc p {} {set n [string length abc]; return $n}\nputs [p]\n";
    let rewritten = substitution_program(ensemble, "8.5", "42\n");
    assert!(!rewritten.contains("set n 3"), "{rewritten}");
    assert_eq!(
        w230_columns(
            "proc ::tcl::string::length {s} {return 0}\n\
             proc p {} {set l {a b}; puts [lindex $l [string length abcdef]]}"
        ),
        [] as [u64; 0]
    );
    assert_eq!(
        w230_columns(
            "interp alias {} sl {} string length\n\
             proc p {} {set l {a b}; puts [lindex $l [sl abcdef]]}"
        ),
        [] as [u64; 0]
    );
}

/// A `return`, `break` or error inside `[...]` leaves the enclosing script
/// rather than giving the substitution a value: nothing after it in the
/// statement runs, and no store the statement makes happens.
#[test]
fn a_substitution_that_leaves_its_script_gives_no_value() {
    let source = "proc p {} {set x 1; set x [return 5]; return $x}\nputs [p]\n\
                  proc q {} {set n 0; foreach i {1 2 3} {set n $i; set y [break]}; return $n}\n\
                  puts [q]\n\
                  proc r {} {set n 1; catch {set n [error boom]}; return $n}\nputs [r]\n";
    substitution_program(source, "8.4", "5\n1\n1\n");
    assert_eq!(
        w230_columns("proc p {} {set l {a b}; puts [lindex $l [return 5]]}"),
        [] as [u64; 0]
    );
}

/// A substitution in a template word runs when the template is substituted,
/// after the variable reads before it, and its writes are the frame's.
#[test]
fn a_substitution_in_a_template_word_runs_in_order() {
    let source = "proc p {} {set a 1; set r [subst {$a [string length [incr a]]}]; \
                  return $r/$a}\nputs [p]\n";
    substitution_program(source, "8.4", "1 1/2\n");
    let found = diagnostics_at(
        "proc p {} {set opt -nocommands; set t {[x] $y}; set r [subst $opt $t]}",
        "tcl8.6",
        &[],
    );
    assert!(found.iter().any(|(_, _, code)| code == "W102"), "{found:?}");
}
