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

//! One test per reported issue, on the issue's own program, through `tcl`.

use super::diag_findings::diag_messages;
use super::*;

/// The messages of `tcl diag` for `source`, each led by its code.
pub(super) fn diagnose(dialect: &str, source: &str) -> Vec<String> {
    diag_messages(&["diag", "--json", "--dialect", dialect, "--source", source])
}

pub(super) fn assert_reported(dialect: &str, source: &str, code: &str, needle: &str) {
    let messages = diagnose(dialect, source);
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with(code) && message.contains(needle)),
        "{dialect}: no {code} naming {needle:?} in {messages:?}\n{source}"
    );
}

pub(super) fn assert_silent(dialect: &str, source: &str, codes: &[&str]) {
    let messages = diagnose(dialect, source);
    assert!(
        !messages
            .iter()
            .any(|message| codes.iter().any(|code| message.starts_with(code))),
        "{dialect}: {messages:?}\n{source}"
    );
}

/// `source` after `tcl opt`.
fn optimised(dialect: &str, source: &str) -> String {
    let scratch = Scratch::new("issue-opt");
    let path = scratch.write("doc.tcl", source);
    String::from_utf8(run_tcl_allow_failure(&[
        "opt",
        "--dialect",
        dialect,
        path.to_str().expect("utf-8 path"),
    ]))
    .expect("utf-8 output")
}

/// tclsh 8.6.18 prints `int` for each of these elements.
#[test]
fn issue_2612_int_indices_survive_calls_and_list_commands() {
    assert_silent(
        "tcl8.6",
        "proc hits {m} { return [lsearch -all $m *S*] }\n\
         set m {aS b cS dS}; set idx [lsearch -all $m *S*]\n\
         puts [expr {[lindex [hits $m] 0] + 1}]\n\
         puts [expr {[lindex [lrange $idx 1 end] 0] + 1}]\n\
         puts [expr {[lindex [lreverse $idx] 0] + 1}]\n\
         puts [expr {[lindex [lsort -integer [list 3 1 2]] 0] + 1}]\n\
         puts [expr {[lindex [lmap j $idx {expr {$j + 1}}] 0] + 1}]\n",
        &["S100", "S101"],
    );
}

/// tclsh prints the word: a lone `-nonewline` is the string.
#[test]
fn issue_2645_puts_reads_its_option_only_before_a_string() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        assert_silent(dialect, "puts -nonewline\n", &["E002", "E003"]);
        assert_silent(
            dialect,
            "set flag -nonewline\nputs $flag stdout ok\n",
            &["E002", "E003"],
        );
    }
}

/// tclsh prints 2: `bump` writes the global through the name `wrap` hands on.
#[test]
fn issue_3085_a_forwarded_link_name_keeps_the_global_read() {
    let rewritten = optimised(
        "tcl8.6",
        "proc bump {n} {upvar 1 $n v; incr v}\n\
         proc wrap {n} {bump $n}\n\
         proc c {} {wrap ::g}\n\
         set g 1\nc\nputs $g\n",
    );
    assert!(rewritten.contains("puts $g"), "{rewritten}");
}

/// tclsh: `invalid command name "other"`; the only `other` is in `lib`.
#[test]
fn issue_3117_a_proc_in_another_namespace_does_not_answer_a_bare_call() {
    assert_reported(
        "tcl8.6",
        "namespace eval lib {proc other {} {}}\nnamespace eval n {catch {other}}\n",
        "W123",
        "other",
    );
}

/// `lappend` to a literal list converts it once, not on every pass.
#[test]
fn issue_3155_a_literal_accumulator_does_not_shimmer() {
    assert_silent(
        "tcl8.6",
        "set ys {a b}\nforeach i {1 2 3 4 5} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]\n",
        &["S100", "S102"],
    );
}

#[test]
fn issue_3175_a_tool_definition_supplies_option() {
    assert_silent(
        "tcl8.6",
        "package require tool\ntool::define Foo {\n    option color {default red}\n    \
         method m {} {return [my cget color]}\n}\nFoo create x\nputs [x cget color]\n",
        &["W120"],
    );
}

/// tclsh fails: the first map write is deferred, and `beta` is no subcommand
/// when the call runs.
#[test]
fn issue_3188_a_deferred_map_write_adds_no_subcommand_yet() {
    assert_reported(
        "tcl8.6",
        "proc ::value {k} { return $k }\n\
         after idle {namespace ensemble configure ::dict -map \
         [dict replace [namespace ensemble configure ::dict -map] beta ::value]}\n\
         puts [dict beta x]\n",
        "W001",
        "beta",
    );
}

/// tclsh 8.6.18 and 9.0.4 print 7: the script runs in `r`'s frame.
#[test]
fn issue_3198_a_tailcalled_uplevel_reaches_the_callers_caller() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let rewritten = optimised(
            dialect,
            "proc t {} {tailcall uplevel 1 {set n 7}}\nproc q {} {t}\n\
             proc r {} {set n 1; q; return $n}\nputs [r]\n",
        );
        assert!(rewritten.contains("return $n"), "{dialect}: {rewritten}");
    }
}

/// tclsh 8.6.18 and 9.0.5 print 7 for each: the command a `tailcall` names
/// runs with the caller's frame as its own.
#[test]
fn issue_3198_a_tail_call_writes_its_callers_variables() {
    for body in [
        "proc q {} {tailcall set n 7}",
        "proc q {} {tailcall {*}{set n 7}}",
        "proc t {} {uplevel 1 {set n 7}}\nproc q {} {tailcall t}",
        "proc t {v} {upvar 1 $v w; set w 7}\nproc q {} {tailcall t n}",
        "proc t {} {tailcall set n 7}\nproc q {} {tailcall t}",
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            let program = format!("{body}\nproc r {{}} {{set n 1; q; return $n}}\nlindex [r]\n");
            let rewritten = optimised(dialect, &program);
            assert!(rewritten.contains("return $n"), "{dialect}: {rewritten}");
        }
    }
    for body in [
        "proc q {} {tailcall string length abc}",
        "proc t {} {return 5}\nproc q {} {tailcall t}",
        "proc q {} {tailcall uplevel 1 {set n 7}}",
    ] {
        let program = format!("{body}\nproc r {{}} {{set n 1; q; return $n}}\nlindex [r]\n");
        let rewritten = optimised("tcl8.6", &program);
        assert!(rewritten.contains("return 1"), "{rewritten}");
    }
}

/// tclsh prints `x` then 1.
#[test]
fn issue_3295_an_array_index_command_runs_before_later_reads() {
    let rewritten = optimised(
        "tcl8.6",
        "array set a {1 x 2 y}\n\
         proc p {} { global a; set i 0; puts $a([incr i]); puts $i }\np\n",
    );
    assert!(!rewritten.contains("puts 0"), "{rewritten}");
}

/// The report order is the same on every run.
#[test]
fn issue_3192_symbols_of_loop_defined_procs_have_one_order() {
    let scratch = Scratch::new("issue-3192");
    let path = scratch.write(
        "doc.tcl",
        "foreach n {alpha beta gamma delta epsilon} {\n    proc $n {} {return 1}\n}\n\
         proc zeta {} {}\nproc eta {} {}\n",
    );
    let run = || run_tcl_allow_failure(&["symbols", path.to_str().expect("utf-8 path")]);
    let first = run();
    assert_ne!(first, [] as [u8; 0]);
    for _ in 0..8 {
        assert_eq!(run(), first);
    }
}

const CHANNEL_CLASSES: &str = "\
package require tcl::chan::core\n\
package require tcl::chan::events\n\
package require tcl::transform::core\n";

/// The Tcllib channel packages define `TclOO` classes, so `create` and `new`
/// take an object name and not the class's own.
#[test]
fn issue_3060_tcllib_channel_classes_construct_objects() {
    let source = format!(
        "{CHANNEL_CLASSES}\
         oo::class create Handler {{superclass ::tcl::chan::events}}\n\
         set core [::tcl::chan::core create ::AuditCore]\n\
         set events [::tcl::chan::events create ::AuditEvents]\n\
         set transform [::tcl::transform::core create ::AuditTransform]\n\
         set made [list [::tcl::chan::core new] [tcl::chan::events new] [::tcl::transform::core new]]\n\
         set handler [Handler create ::AuditHandler]\n\
         puts [list $core $events $transform $made $handler]\n"
    );
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_silent(dialect, &source, &["E0", "W120"]);
    }
}

/// Tcllib 2.0: `unknown method "bogus": must be create, destroy or new`.
#[test]
fn issue_3138_a_wrong_word_on_a_channel_class_is_reported() {
    assert_reported(
        "tcl8.6",
        &format!("{CHANNEL_CLASSES}::tcl::chan::core bogus x\n"),
        "W",
        "bogus",
    );
}

/// Tcllib's `cat` constructor takes any number of channels, none included.
#[test]
fn issue_3140_chan_cat_accepts_no_channels() {
    assert_silent(
        "tcl8.6",
        "package require tcl::chan::cat\nset c [::tcl::chan::cat]\n",
        &["E002"],
    );
}

/// A widget command's name is an object handle wherever it was assigned.
#[test]
fn issue_2324_a_widget_path_is_a_known_receiver() {
    for call in ["$e configure", "puts [$e configure]"] {
        for body in [
            format!("set e [ttk::entry .e]\n{call}\n"),
            format!("proc build {{}} {{\n set e [ttk::entry .e]\n {call}\n}}\nbuild\n"),
        ] {
            assert_silent(
                "tcl8.6",
                &format!("package require Tk\n{body}"),
                &["W307", "W123"],
            );
        }
    }
}

/// tclsh 8.6.18, 9.0.4 and 9.1.0 raise `invalid command name "obj"` at the
/// last call of the first program, and run the controls.
#[test]
fn issue_3224_an_inherited_destroy_removes_the_object_command() {
    let program = |destroy: &str, victim: &str| {
        format!(
            "oo::class create K {{\n method alpha {{}} {{return hit}}\n{destroy}}}\n\
             namespace eval shim {{}}\n\
             K create ::shim::obj\n\
             K create ::shim::other\n\
             namespace eval app {{namespace path ::shim; obj alpha}}\n\
             ::shim::{victim} destroy\n\
             namespace eval app {{obj alpha}}\n"
        )
    };
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_reported(dialect, &program("", "obj"), "W123", "'obj'");
        assert_silent(dialect, &program("", "other"), &["W123"]);
        assert_silent(
            dialect,
            &program(" method destroy {} {return kept}\n", "obj"),
            &["W123"],
        );
    }
}

/// Another factory may make the destroyed object again.
#[test]
fn issue_3224_an_object_made_again_by_any_class_is_a_command() {
    for again in ["C create o", "oo::object create o", "make o"] {
        assert_silent(
            "tcl9.0",
            &format!(
                "proc make name {{oo::object create $name}}\n\
                 oo::class create C {{}}\nC create o\no destroy\n{again}\no destroy\n"
            ),
            &["W123"],
        );
    }
}

/// `my` is a command in a method body, whether or not the method is called.
#[test]
fn my_resolves_in_a_method_the_document_calls() {
    assert_silent(
        "tcl8.6",
        "oo::class create C {\n variable n\n constructor {} {my variable m; set m 1}\n\
         \x20method go {} {my helper}\n method helper {} {return ok}\n}\n\
         set c [C new]\nputs [$c go]\n",
        &["W123"],
    );
}

/// tclsh creates `b` from the key, or leaves it unset when `d` has no `a`.
#[test]
fn dict_update_names_are_not_read_before_set() {
    assert_silent(
        "tcl8.6",
        "proc r {} {\n set d {a 1}\n dict update d a b {incr b}\n return $d\n}\nputs [r]\n",
        &["W210"],
    );
}

/// The provider of each command is the package Tcllib 2.0's own index names.
#[test]
fn issue_3039_channel_and_filetype_packages_are_the_real_providers() {
    let loaded = format!(
        "{CHANNEL_CLASSES}package require fileutil::magic::filetype\n\
         oo::class create ChannelBase {{superclass ::tcl::chan::core}}\n\
         oo::class create ChannelEvents {{superclass ::tcl::chan::events}}\n\
         oo::class create TransformBase {{superclass ::tcl::transform::core}}\n\
         puts [expr {{[fileutil::magic::filetype [info script]] ne \"\"}}]\n"
    );
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_silent(dialect, &loaded, &["W120"]);
        for (call, package) in [
            ("::tcl::chan::core create ::a", "tcl::chan::core"),
            ("::tcl::chan::events create ::a", "tcl::chan::events"),
            ("::tcl::transform::core create ::a", "tcl::transform::core"),
            ("fileutil::magic::filetype x", "fileutil::magic::filetype"),
        ] {
            assert_reported(
                dialect,
                &format!("{call}\n"),
                "W120",
                &format!("`package require {package}`"),
            );
        }
    }
}

/// tclsh 8.4.20 to 9.1.0 run the user's `format` in each program (8.5.19 on
/// for `namespace path`), which takes these words.
#[test]
fn issue_3115_a_visible_user_command_is_not_checked_as_the_builtin() {
    let lib = "namespace eval lib {proc format args {return U}; namespace export format}\n";
    for user in [
        "namespace eval n {namespace import ::lib::format; namespace export format}\n\
         namespace eval m {namespace import ::n::format\nputs [format %b 5]}\n",
        "namespace eval n {catch {namespace import ::lib::format}\nputs [format %b 5]}\n",
        "namespace eval n {namespace path ::lib\nputs [format %b 5]}\n",
        "namespace eval n {proc f {} {return [format %b 5]}\n\
         namespace import ::lib::format\nputs [f]}\n",
    ] {
        assert_silent("tcl8.5", &format!("{lib}{user}"), &["W138"]);
    }
    assert_reported("tcl8.5", "puts [format %b 5]\n", "W138", "%b");
}

/// Braces stop substitution, so `string length` measures eight characters and
/// `helper` never runs.
#[test]
fn issue_3165_a_braced_command_word_is_no_call() {
    let source = "proc helper {} { return 1 }\nputs [string length {[helper]}]\n";
    let graph = String::from_utf8(run_tcl(&[
        "callgraph",
        "--dialect",
        "tcl8.6",
        "--source",
        source,
    ]))
    .expect("utf-8 output");
    assert!(graph.contains("edges=0"), "{graph}");
    let rewritten = optimised("tcl8.6", source);
    assert!(rewritten.contains("puts 8"), "{rewritten}");
}

/// tclsh 8.6.18 with Tcllib 2.0 prints 0 for `info object isa class Ghost`.
#[test]
fn issue_3176_a_replaced_definer_in_a_proc_declares_no_class() {
    let source = "package require clay\n\
        proc ::clay::define {n b} {return replaced}\n\
        proc mk {} {\n    clay::define Ghost {\n        method m {} {return 1}\n    }\n}\nmk\n";
    let symbols = String::from_utf8(run_tcl(&[
        "symbols",
        "--dialect",
        "tcl8.6",
        "--source",
        source,
    ]))
    .expect("utf-8 output");
    assert!(symbols.contains("mk"), "{symbols}");
    assert!(!symbols.contains("Ghost"), "{symbols}");
}

/// tclsh 8.4.20 to 9.1.0 print `12z`.
#[test]
fn issue_3359_a_quote_inside_a_variable_reference_stays_in_the_word() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        assert_silent(dialect, "set {o \"p} 12\nputs \"${o \"p}z\"\n", &["E"]);
    }
}

/// Tcllib 2.0 on tclsh 9.0: `unknown method "nosuch": must be allow, destroy,
/// disallow, finalize, initialize or watch`, and `wrong # args` for `watch ch`.
#[test]
fn issue_3139_methods_of_a_package_class_are_checked() {
    for (made, receiver) in [
        ("set e [::tcl::chan::events create ::E1]", "$e"),
        ("set e [::tcl::chan::events new]", "$e"),
        ("::tcl::chan::events create ::E1", "::E1"),
    ] {
        let script =
            |rest: &str| format!("package require tcl::chan::events\n{made}\n{receiver} {rest}\n");
        assert_reported("tcl9.0", &script("nosuch"), "W308", "nosuch");
        assert_reported("tcl9.0", &script("watch ch"), "E002", "watch");
        for valid in [
            "watch ch {read write}",
            "allow read",
            "finalize ch",
            "destroy",
        ] {
            assert_silent("tcl9.0", &script(valid), &["W308", "E00"]);
        }
    }
    for extension in [
        "oo::define ::tcl::chan::events method extra {} {return 1}",
        "oo::objdefine $e method extra {} {return 1}",
    ] {
        assert_silent(
            "tcl9.0",
            &format!(
                "package require tcl::chan::events\nset e [::tcl::chan::events new]\n\
                 {extension}\n$e extra\n"
            ),
            &["W308", "E00"],
        );
    }
}

/// Each script is an error on every tclsh, and stays one after `tcl minify`.
#[test]
fn issue_3327_a_script_tcl_rejects_is_not_repaired_by_minify() {
    let scratch = Scratch::new("issue-3327");
    for source in ["puts [expr {1 . 5}]\n", "puts \"$a(b\"\n"] {
        let path = scratch.write("doc.tcl", source);
        for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
            let minified = run_tcl_allow_failure(&[
                "minify",
                "--dialect",
                dialect,
                path.to_str().expect("utf-8 path"),
            ]);
            assert_eq!(
                String::from_utf8(minified).expect("utf-8 output").trim(),
                source.trim(),
                "{dialect}"
            );
        }
    }
}

/// `%` names itself in the error for a bad operand, so it is rewritten only
/// where the operand is known to be a number.
#[test]
fn issue_3348_an_operator_keeps_its_name_in_the_error_for_an_unknown_operand() {
    let source =
        "proc f {x} {expr {$x % 8}}\nproc g {x} {expr {$x ** 2}}\nputs [f $argv][g $argv]\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let output = optimised(dialect, source);
        assert!(
            output.contains("$x % 8") && output.contains("$x ** 2"),
            "{output}"
        );
    }
}

/// `ttk::style theme settings name script` and `theme create … -settings
/// script` run a script, so its commands are checked and highlighted.
#[test]
fn issue_3137_a_ttk_theme_settings_script_is_code() {
    for head in [
        "ttk::style theme settings equilux",
        "ttk::style theme create equilux -parent clam -settings",
    ] {
        let source = format!(
            "package require Tk\n{head} {{\n    ttk::style map Treeview -background {{selected #48596a}}\n    string nosuch x\n}}\n"
        );
        assert_reported("tcl8.6", &source, "W001", "nosuch");
        let html = String::from_utf8(run_tcl(&[
            "highlight",
            "--source",
            &source,
            "--format",
            "html",
        ]))
        .expect("utf-8 output");
        assert!(
            html.matches(">ttk::style</span>").count() == 2,
            "{head}: {html}"
        );
    }
}

/// A quoted `if` script reads the names each release's lexer ends: tclsh
/// 8.4.20 to 9.1.0 print `3` for the colon run, and 8.4.20 prints `3` and the
/// second letter for the Arabic name.
#[test]
fn issue_2996_a_store_a_quoted_script_reads_is_kept() {
    let colon_run = "namespace eval a {}\nproc p {} {set a:::b 3; if 1 \"puts \\$a:::b\"}\np\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let output = optimised(dialect, colon_run);
        assert!(output.contains("set a:::b 3"), "{dialect}: {output}");
    }
    let arabic = "proc p {} {set \u{645} 3; if 1 \"puts \\$\u{645}\u{62a}\"}\np\n";
    let output = optimised("tcl8.4", arabic);
    assert!(output.contains("set \u{645} 3"), "{output}");
}

/// The unread file may replace `set`, or read `s` through `peek`.
#[test]
fn issue_2953_a_store_after_an_unread_source_is_kept() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let output = optimised(
            dialect,
            "source lib.tcl\nproc p {} {set s 1; set s 2; peek}\np\n",
        );
        assert!(output.contains("set s 1"), "{dialect}: {output}");
    }
}

/// Past the widest integer 8.4 and 9.0 wrap in a procedure, so the step is not
/// folded there. 8.5 and 8.6 carry on past it.
#[test]
fn issue_2933_an_increment_past_the_wide_edge_is_not_folded() {
    let source =
        "proc step {} {\n set n 9223372036854775807\n incr n\n return $n\n}\nputs [step]\n";
    for dialect in ["tcl8.4", "tcl9.0", "tcl9.1"] {
        let output = optimised(dialect, source);
        assert!(output.contains("puts [step]"), "{dialect}: {output}");
    }
    for dialect in ["tcl8.5", "tcl8.6"] {
        let output = optimised(dialect, source);
        assert!(
            output.contains("puts 9223372036854775808") || output.contains("puts [step]"),
            "{dialect}: {output}"
        );
    }
}

/// A helper declared for method bodies answers no call outside one: tclsh
/// 9.0.4 rejects the last line and runs the method.
#[test]
fn issue_2956_a_method_helper_does_not_answer_a_global_call() {
    let helper = "proc ::oo::Helpers::callback {m args} {list my $m {*}$args}\n";
    assert_reported(
        "tcl9.0",
        &format!("{helper}callback foo\n"),
        "W123",
        "callback",
    );
    let method = format!(
        "{helper}oo::class create C {{method m {{}} {{callback foo}}}}\nputs [[C new] m]\n"
    );
    assert_silent("tcl9.0", &method, &["W123"]);
}

/// `010` counts eight on 8.5 and 8.6 and ten from 9.0, and `lrepeat 0` is an
/// error on 8.5.
#[test]
fn issue_3003_a_repeat_count_is_read_as_its_release_reads_it() {
    let source = "puts [llength [lrepeat 010 a]]\nputs [string length [string repeat a 010]]\n";
    for (dialect, wrong) in [
        ("tcl8.5", "puts 10"),
        ("tcl8.6", "puts 10"),
        ("tcl9.0", "puts 8"),
    ] {
        let output = optimised(dialect, source);
        assert!(!output.contains(wrong), "{dialect}: {output}");
    }
    let output = optimised("tcl8.5", "puts [lrepeat 0 a]\n");
    assert!(output.contains("lrepeat 0 a"), "{output}");
}

/// `binary encode` arrived in 8.6, so before it the procedure raises.
#[test]
fn issue_3014_a_procedure_calling_a_missing_subcommand_is_not_folded() {
    let source = "proc f {} {binary encode base64 abc; return ok}\nputs [f]\n";
    for dialect in ["tcl8.4", "tcl8.5"] {
        let output = optimised(dialect, source);
        assert!(output.contains("puts [f]"), "{dialect}: {output}");
    }
}

/// tcltest exports its commands, so a glob import binds them all.
#[test]
fn issue_3012_a_glob_import_binds_every_tcltest_command() {
    let calls = "testConstraint fast 1\ncleanupTests\n";
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let imported = format!("package require tcltest\nnamespace import ::tcltest::*\n{calls}");
        assert_silent(dialect, &imported, &["W123"]);
        let bare = format!("package require tcltest\n{calls}");
        assert_reported(dialect, &bare, "W123", "testConstraint");
    }
}

/// C compiles a `catch` body and a `list` the same way whether or not their
/// value is used.
#[test]
fn issue_2958_catch_and_list_compile_in_every_position() {
    let source = "proc p {x} {\nif {[catch {set q $x}]} {return 1}\n\
                  set r [catch {set q $x}]\nlist [info exists pub]\nreturn $q\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let output = tcl()
            .args(["dis", "--dialect", dialect, "--source", source])
            .reused_output()
            .expect("failed to spawn tcl binary");
        let listing = String::from_utf8(output.stdout).expect("listing");
        let (_, body) = listing.split_once("ByteCode ::p,").expect("procedure p");
        assert!(!body.contains("invokeStk"), "{dialect}: {body}");
        assert_eq!(
            body.matches("storeScalar1 %v1").count(),
            2,
            "{dialect}: {body}"
        );
        assert!(body.contains(" list 1"), "{dialect}: {body}");
    }
}

/// A backslash that ends a script stands for itself, and the newline the
/// verbs write after it must not turn it into a continuation.
#[test]
fn issue_3494_a_final_backslash_is_not_continued() {
    let scratch = Scratch::new("issue-3494");
    let path = scratch.write("doc.tcl", "puts \"a b\"; puts a\\");
    let path = path.to_str().expect("utf-8 path");
    for verb in [
        &["minify"][..],
        &["minify", "--compact"],
        &["minify", "--aggressive"],
        &["opt"],
        &["format"],
    ] {
        let output = run_tcl_allow_failure(&[verb, &["--dialect", "tcl8.6", path]].concat());
        let output = String::from_utf8(output).expect("utf-8 output");
        assert!(output.contains("puts a\\\\\n"), "{verb:?}: {output}");
    }
}

/// `interp create NAME` replaces a builtin called NAME.
#[test]
fn issue_3421_a_replaced_builtin_is_not_checked_for_its_argument_count() {
    assert_silent(
        "tcl8.6",
        "interp create llength\nputs [llength eval {set x 1}]\n",
        &["E002", "E003"],
    );
}

/// BIG-IP refuses a shortened `class` subcommand, so it is an unknown one.
#[test]
fn issue_3490_a_shortened_irule_subcommand_is_unknown() {
    let source = |word: &str| {
        format!(
            "when HTTP_REQUEST {{\n    if {{[class {word} -- a equals my_dg]}} {{ pool a }}\n}}\n"
        )
    };
    assert_silent("f5-irules", &source("match"), &["W001"]);
    let messages = diagnose("f5-irules", &source("m"));
    assert!(
        messages.iter().any(|message| message.starts_with("W001")),
        "{messages:?}"
    );
}

/// A literal pattern Tcl cannot compile is reported in every command that
/// reads one, and a computed pattern is not.
#[test]
fn issue_2711_an_invalid_literal_pattern_is_reported() {
    for (dialect, source) in [
        ("tcl8.6", "regexp {(} abc\n"),
        ("tcl8.6", "regexp {a{1,300}} abc\n"),
        ("tcl8.6", "regsub {(} abc x\n"),
        ("tcl8.6", "lsearch -regexp {a b} {(}\n"),
        ("tcl8.6", "switch -regexp abc {{(} {puts a}}\n"),
        ("tcl8.6", "switch -regexp abc {(} {puts a}\n"),
        (
            "f5-irules",
            "when HTTP_REQUEST {\n    if {[HTTP::uri] matches_regex {(}} { pool a }\n}\n",
        ),
    ] {
        let messages = diagnose(dialect, source);
        assert!(
            messages.iter().any(|message| message.starts_with("E208")),
            "{dialect}: {messages:?}\n{source}"
        );
    }
    assert_silent(
        "tcl8.6",
        "proc p {re} {regexp $re abc}\nregexp {(a)} abc\n",
        &["E208"],
    );
}

/// A `foreach` over a list of unknown type gives its elements no known type.
#[test]
fn a_foreach_element_of_an_unknown_list_is_not_called_a_string() {
    let loop_over = |setup: &str, rest: &str| {
        format!(
            "proc q {{n}} {{\n    {setup}\n    foreach p $l {{\n        \
             puts [expr {{$p - 2}}]\n        {rest}\n    }}\n}}\n\
             proc mk {{x}} {{return [$x a]}}\n"
        )
    };
    for setup in [
        "lappend l [llength $n]",
        "set l {}\n    lappend l [llength $n]",
    ] {
        for rest in ["", "mk 1", "$n"] {
            for dialect in ["tcl8.6", "tcl9.0"] {
                assert_silent(dialect, &loop_over(setup, rest), &["S100", "S101"]);
            }
        }
    }
    let split = loop_over("set l [split $n ,]", "");
    assert_reported("tcl8.6", &split, "S101", "'p'");
}

/// A script passed to a procedure that runs it is analysed in the frame the
/// procedure runs it in. Every tclsh from 8.4 to 9.1 agrees on the frames.
#[test]
fn issue_2551_a_script_argument_is_analysed_where_it_runs() {
    let runners = "proc caller {label script} {\n\
                   \x20   if {[catch {uplevel 1 $script} r]} { return \"ERR $r\" } else { return $r }\n\
                   }\n\
                   proc own {script} { eval $script }\n\
                   proc global {script} { uplevel #0 $script }\n";
    let in_caller = format!(
        "{runners}proc p {{}} {{\n    caller a {{nosuchcommand 1; string length -bogus x y}}\n    \
         caller b {{set x 1}}\n    puts $x\n}}\np\n"
    );
    assert_reported("tcl8.6", &in_caller, "W123", "nosuchcommand");
    assert_reported("tcl8.6", &in_caller, "E003", "string length");
    assert_silent("tcl8.6", &in_caller, &["W210"]);

    let in_own =
        format!("{runners}proc q {{}} {{\n    set local 1\n    own {{puts $local}}\n}}\nq\n");
    assert_reported("tcl8.6", &in_own, "W210", "local");

    let in_global =
        format!("{runners}proc r {{}} {{\n    global {{set z 3}}\n    puts $::z\n}}\nr\n");
    assert_silent("tcl8.6", &in_global, &["W210"]);

    let channel = format!("{runners}set f [open /tmp/x w]\ncaller bad-dir {{close $f sideways}}\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_reported(dialect, &channel, "W127", "sideways");
    }
}

/// `tcl diag` checks its files on every processor and still answers in the
/// order they were named, with what each file gives on its own.
#[test]
fn issue_2961_many_files_answer_like_one_at_a_time() {
    let scratch = Scratch::new("issue-2961");
    let files: Vec<String> = (0..6)
        .map(|index| {
            let name = format!("f{index}.tcl");
            let text = format!("proc p{index} {{}} {{ puts $missing{index} }}\np{index}\n");
            let path = scratch.write(&name, &text);
            path.to_str().expect("utf-8 path").to_owned()
        })
        .collect();
    let diag = |files: &[String]| {
        let mut args = vec!["diag", "--json", "--dialect", "tcl8.6"];
        args.extend(files.iter().map(String::as_str));
        diag_messages(&args)
    };
    let one_at_a_time: Vec<String> = files
        .iter()
        .flat_map(|file| diag(std::slice::from_ref(file)))
        .collect();
    assert!(one_at_a_time.len() >= files.len(), "{one_at_a_time:?}");
    assert_eq!(diag(&files), one_at_a_time);
}

/// A document is read once for its commands and for the place Tcl stops
/// parsing it: the commands before that place are still checked.
#[test]
fn issue_2950_a_document_cut_short_keeps_its_earlier_commands() {
    let source = "string length -bogus x y\nproc p {} {\n    set a \"b\n}\nputs \"open\n";
    assert_reported("tcl8.6", source, "E003", "string length");
    assert_reported("tcl8.6", source, "E202", "missing");
}

/// `foreach` holds its list before the loop runs, so code the body calls
/// cannot turn an integer element into a string.
#[test]
fn issue_3515_a_foreach_element_keeps_its_type_when_the_body_runs_unseen_code() {
    for unseen in ["mk 1", "$n"] {
        let source = format!(
            "proc q {{n}} {{\n    set l {{}}\n    lappend l [llength $n]\n    \
             foreach p $l {{\n        puts [expr {{$p - 2}}]\n        {unseen}\n    }}\n}}\n\
             proc mk {{x}} {{return [$x a]}}\n"
        );
        assert_silent("tcl8.6", &source, &["S100", "S101"]);
    }
    let string = "proc q {n} {\n    set p [string trim $n]\n    puts [expr {$p - 2}]\n}\n";
    assert_reported("tcl8.6", string, "S100", "'p'");
}

/// #2990: folds that stand beside each other, and an escape that an empty fold
/// leaves beside the next one. tclsh prints the same for every rewrite.
#[test]
fn issue_2990_neighbouring_folds_keep_the_word() {
    for (word, folded) in [
        ("a[string length foo][string length bar]", "a33"),
        (
            "x[string length foo][string length ab][string length a] [string length abcd]",
            "x321 4",
        ),
        ("[string length foo][string length ab]", "32"),
        ("\\x4z[string length foo][string length abc]", "\\x4z33"),
    ] {
        let rewritten = optimised("tcl8.6", &format!("proc p {{}} {{puts \"{word}\"}}\np\n"));
        assert!(
            rewritten.contains(&format!("puts \"{folded}\"")),
            "{word}: {rewritten}"
        );
    }
    for escape in ["\\x", "\\x4", "\\u00", "\\1"] {
        let word = format!("{escape}[string repeat a 0][string length abc]");
        let rewritten = optimised("tcl8.6", &format!("proc p {{}} {{puts \"{word}\"}}\np\n"));
        assert!(
            !rewritten.contains(&format!("{escape}3")),
            "{word}: {rewritten}"
        );
    }
}

/// BIG-IP's REST service refuses `proc p {n}{...}`.
#[test]
fn issue_3498_minify_keeps_the_space_before_a_procedure_body() {
    let source = "proc shorten {value} { return [string range $value 0 3] }\n\
                  when HTTP_REQUEST { log local0. [call shorten [HTTP::host]] }\n";
    for level in [&[][..], &["--compact"], &["--aggressive"]] {
        let args = [
            &["minify"],
            level,
            &["--dialect", "f5-irules", "--source", source],
        ]
        .concat();
        let minified = String::from_utf8(run_tcl_allow_failure(&args)).expect("utf-8 output");
        assert!(minified.contains("proc shorten {"), "{level:?}: {minified}");
        assert!(!minified.contains("}{"), "{level:?}: {minified}");
    }
}

/// Vivado's `set_property -dict` takes the names and values as one word.
#[test]
fn issue_3546_set_property_takes_a_dictionary() {
    assert_silent(
        "vivado",
        "set_property -dict {PACKAGE_PIN A1 IOSTANDARD LVCMOS33} [get_ports clk]\n\
         set_property -dict [list PACKAGE_PIN A1] [get_ports clk]\n\
         set_property -quiet -dict {PACKAGE_PIN A1} [get_ports clk]\n\
         set_property -quiet -verbose PACKAGE_PIN A1 [get_ports clk]\n",
        &["E00", "W1"],
    );
    assert_reported("vivado", "set_property -dict\n", "E002", "set_property");
}

/// A renamed procedure keeps its own arguments when a new one takes its name.
#[test]
fn issue_3557_a_renamed_procedure_keeps_its_arguments() {
    let wrapper = "rename f g\nproc f {a b} {return n[g $a]$b}\nputs [f 1 2]\nputs [g 1]\n";
    for (origin, line) in [
        ("proc f {a} {return o$a}\n", 6),
        (
            "namespace eval m {proc f {a} {return o$a}}\ninterp alias {} f {} m::f\n",
            7,
        ),
        (
            "namespace eval m {proc f {a} {return o$a}; namespace export f}\n\
             namespace import m::f\n",
            7,
        ),
    ] {
        let source = format!("{origin}{wrapper}");
        assert_silent("tcl8.6", &source, &["E002", "E003"]);
        let source = format!("{source}g 1 2\n");
        assert_eq!(source.lines().count(), line, "{source}");
        assert_reported("tcl8.6", &source, "E003", "'g'");
    }
}

/// `coroutine NAME` replaces a builtin called NAME, from there on.
#[test]
fn issue_3421_a_coroutine_takes_the_name_of_a_builtin() {
    let generator = "proc gen {args} {while 1 {yield ok}}\n";
    assert_silent(
        "tcl8.6",
        &format!("{generator}coroutine llength gen\nputs [llength]\n"),
        &["E002", "E003"],
    );
    assert_reported(
        "tcl8.6",
        &format!("{generator}puts [llength]\ncoroutine llength gen\n"),
        "E002",
        "'llength'",
    );
}

/// Each program calls a method that tclsh 8.6 and 9.0 find.
#[test]
fn issue_3616_methods_defined_out_of_sight_are_not_unknown() {
    let class = "oo::class create C {method a {} {}}\n";
    for definition in [
        "foreach n {red green} { oo::define C method $n {} [list return $n] }",
        "set words {method red {} {return 1}}\noo::define C {*}$words",
        "proc add {cls n} { oo::define $cls method $n {} {return 1} }\nadd C red",
        "proc add {cls} { oo::define $cls method red {} {return 1} }\nadd ::C",
        "proc add {cls body} { oo::define $cls $body }\nadd C {method red {} {return 1}}",
        "oo::define C constructor {} { oo::define [self class] method red {} {return 1} }",
        "oo::define C constructor {} {\n    \
             oo::define [info object class [self]] method red {} {return 1}\n}",
    ] {
        for call in ["puts [[C new] red]", "set c [C new]\nputs [$c red]"] {
            let source = format!("{class}{definition}\n{call}\n");
            for dialect in ["tcl8.6", "tcl9.0"] {
                assert_silent(dialect, &source, &["W308"]);
            }
        }
    }
}

/// A definition that names its method tells what it adds, and a member that
/// adds no method hides nothing.
#[test]
fn issue_3616_an_unknown_method_beside_a_helper_is_still_reported() {
    for helper in [
        "proc add {cls} { oo::define $cls method red {} {return 1} }\nadd C",
        "proc add {cls} { oo::define $cls variable v }\nadd C",
        "oo::define C method red {} {return 1}",
    ] {
        let source =
            format!("oo::class create C {{method a {{}} {{}}}}\n{helper}\nputs [[C new] blue]\n");
        for dialect in ["tcl8.6", "tcl9.0"] {
            assert_reported(dialect, &source, "W308", "blue");
        }
    }
}
