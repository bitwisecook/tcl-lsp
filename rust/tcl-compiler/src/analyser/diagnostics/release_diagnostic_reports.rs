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

use crate::analyser::Analyser;
use tcl_core_types::DiagCode;

fn assert_absent(source: &str, codes: &[DiagCode], names: &[&str]) {
    let result = Analyser::new().analyse(source, "tcl8.6");
    let wrong: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| {
            codes.contains(&d.code)
                && (names.is_empty() || names.iter().any(|name| d.message.contains(name)))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn compiler_findings(source: &str, codes: &[DiagCode]) -> Vec<crate::compiler_checks::Diagnostic> {
    compiler_findings_for("tcl8.6", source, codes)
}

fn compiler_findings_for(
    dialect: &str,
    source: &str,
    codes: &[DiagCode],
) -> Vec<crate::compiler_checks::Diagnostic> {
    let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
    let registry =
        tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry();
    let registry = registry.commands();
    let unit = crate::compilation_unit::CompilationUnit::build_for_profile(
        source, registry, false, profile,
    );
    crate::compiler_checks::run_all_checks(&unit, registry, Some(profile))
        .into_iter()
        .filter(|d| codes.contains(&d.code))
        .collect()
}

fn assert_no_compiler_findings(source: &str, codes: &[DiagCode]) {
    let findings = compiler_findings(source, codes);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn normalised_file_path_2555() {
    let source = r#"set targetdir [file normalize [if {[llength $argv] >= 1} {
    lindex $argv 0
} else {
    file join [file dirname [info script]] grill
}]]

file mkdir $targetdir
set foobar [open [file join $targetdir foo_bar.txt] w]
puts $foobar "foo bar"
close $foobar
"#;
    assert_absent(source, &[DiagCode::W103], &[]);
    assert_no_compiler_findings(source, &[DiagCode::T100]);
    for source in [
        "open [file normalize [gets stdin]]",
        "set p [file normalize [gets stdin]]; open $p",
        "set p [file normalize [gets stdin]]; open [file join $p a.b-c_d] w",
        "set p [gets stdin]; open [file join [file normalize $p] out.txt]",
    ] {
        assert_no_compiler_findings(source, &[DiagCode::T100]);
    }
    for source in [
        "proc file {sub path} {return $path}\nset raw [gets stdin]\nopen [file normalize $raw] w",
        "namespace eval app {\n    proc file {sub path} {return $path}\n    proc run {} {\n        set raw [gets stdin]\n        open [file normalize $raw] w\n    }\n}",
    ] {
        assert!(
            !compiler_findings(source, &[DiagCode::T100]).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn tcl84_keeps_open_warning_after_normalisation_2555() {
    let source = "set base [file normalize ~]; open [file join $base output.txt]";
    let result = Analyser::new().analyse(source, "tcl8.4");
    assert!(
        result.diagnostics.iter().any(|d| d.code == DiagCode::W103),
        "{:?}",
        result.diagnostics
    );
    assert_absent(source, &[DiagCode::W103], &[]);
    let source = "set base [file normalize [gets stdin]]; open [file join $base output.txt]";
    assert!(!compiler_findings_for("tcl8.4", source, &[DiagCode::T100]).is_empty());
    assert_no_compiler_findings(source, &[DiagCode::T100]);
}

#[test]
fn comparison_result_2506() {
    assert_no_compiler_findings(
        r##"set line [gets stdin]
set trimmed [string trimleft $line]
set is_empty [expr {$trimmed eq ""}]
set is_comment [expr {!$is_empty && [string index $trimmed 0] eq "#"}]
set is_code [expr {!$is_empty && !$is_comment}]
"##,
        &[DiagCode::T100],
    );
}

#[test]
fn multiline_list_script_2505() {
    assert_absent(
        r"uplevel #0 [list \
    puts hello \
]
",
        &[DiagCode::W301],
        &[],
    );
}

#[test]
fn numeric_foreach_values_2504() {
    assert_no_compiler_findings(
        r"proc rgbToLab {{r 255} {g 255} {b 255}} {
    foreach c [list $r $g $b] {
        set cs [expr {$c / 255.0}]
    }
}

rgbToLab 200 150 90
",
        &[DiagCode::S101],
    );
}

#[test]
fn quoted_operand_2503() {
    assert_absent(
        r#"set progress ""
expr {$progress eq "" ? "" : "[expr {round($progress * 100)}]%"}
"#,
        &[DiagCode::W114],
        &[],
    );
}

#[test]
fn dict_with_2502() {
    assert_absent(
        r#"set style [dict create \
    bg #ffffff \
    bc #cbd5e1 \
    bw 1 \
    radius {8 8 8 8} \
    pad {0 0 0 0} \
    shadow {} \
    snap 1]

dict with style {}

set radius [lmap r $radius {
    expr {min(1, 2 / 2.0, 3 / 2.0)}
}]

if {$bg ne ""} {
    # do something...
    set bg ""
}
"#,
        &[DiagCode::W210],
        &["'radius'", "'bg'"],
    );
}

#[test]
fn lassign_after_regexp_2501() {
    assert_absent(
        r#"set pos 0
set re {\{([A-Za-z0-9_]+)\|([^{}]*)\}}
set line "line"

while {[regexp -start $pos -indices $re $line all nameIdx textIdx]} {
    lassign $all start end
    if {$start > $pos} {
        # do something
    }
}
"#,
        &[DiagCode::W210],
        &["'start'"],
    );
}

#[test]
fn infinite_loop_initialisers_2500() {
    assert_no_compiler_findings(
        r"set x0 Inf
set x1 -Inf

foreach child {1 2 3 4} {
    lassign {10 20 30 40} x y w h
    set x0 [expr {min($x0, $x)}]
    set x1 [expr {max($x1, $x + $w)}]
}
",
        &[DiagCode::S100, DiagCode::S102],
    );
}

#[test]
fn computed_name_read_2499() {
    assert_absent(
        r"foreach side $sides {
    set value [set $side]
}
",
        &[DiagCode::W212],
        &[],
    );
}

#[test]
fn numeric_list_element_2498() {
    assert_no_compiler_findings(
        r"set steps {
    0.001 0.002 0.005 0.01 0.02 0.05 0.1 0.2 0.5
    1 2 5 10 15 30 60 120 300 600 900 1800
    3600 7200 10800 21600 43200 86400
}

set hi [lindex $steps end]

set pow  [expr {pow(10, floor(log10(5)))}]
set e    [expr {5 / $pow}]
set mult [expr {$e >= 5 ? 5 : ($e >= 2 ? 2 : 1)}]
set step [expr {$mult * $pow * $hi}]
",
        &[DiagCode::S100, DiagCode::S101],
    );
}

#[test]
fn additive_tk_binding_2288() {
    assert_absent(
        r"package require Tk
bind $frameName <Destroy> +[list [self] destroy]
",
        &[DiagCode::W105],
        &[],
    );
}

#[test]
fn plus_prefix_is_ordinary_script_text_for_eval_2288() {
    let result = Analyser::new().analyse(
        "proc build {} { return {puts $secret} }\neval +[build]\n",
        "tcl8.6",
    );
    assert!(
        result.diagnostics.iter().any(|d| d.code == DiagCode::W105),
        "{:?}",
        result.diagnostics
    );
}

fn w105_fixed(source: &str) -> String {
    let result = Analyser::new().analyse(source, "tcl8.6");
    let fix = result
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::W105)
        .and_then(|d| d.fixes.first())
        .unwrap_or_else(|| panic!("no W105 fix: {:?}", result.diagnostics));
    let mut fixed = source.to_owned();
    fixed.replace_range(fix.span.as_range(), &fix.new_text);
    fixed
}

#[test]
fn w105_fix_wraps_the_whole_written_word_2288() {
    for (source, want) in [
        ("eval +[build]\n", "eval {+[build]}\n"),
        ("eval +$x[build puts hi]\n", "eval {+$x[build puts hi]}\n"),
        ("eval a[build puts hi]\n", "eval {a[build puts hi]}\n"),
        ("eval $x[build]\n", "eval {$x[build]}\n"),
        ("eval \"puts [build $x]\"\n", "eval {puts [build $x]}\n"),
        (
            "eval \"if {$x > 1} {puts $x}\"\n",
            "eval {if {$x > 1} {puts $x}}\n",
        ),
    ] {
        assert_eq!(w105_fixed(source), want, "{source:?}");
    }
}

/// Oracle, all tclsh 8.4 to 9.1: `eval {$c}` is `invalid command name "puts hi"`,
/// and `eval {puts {$x}}` prints `$x`. With `a b` in `x`, `eval "puts [list $x]"`
/// prints `a b`, and `eval {puts [list $x]}` prints `{a b}`.
#[test]
fn w105_offers_no_braces_where_the_script_needs_the_first_round() {
    for source in [
        "set c {puts hi}\neval \"$c\"\n",
        "eval \"puts a; [build] b\"\n",
        "eval \"puts {$x}\"\n",
        "eval \"if 1 {puts {$x b}}\"\n",
        "eval \"puts [list $x]\"\n",
        "proc f {args} {eval \"puts $args\"}\n",
        "eval \"if 1 {cmd [lrange $x 1 end]}\"\n",
        "eval \"proc f {} {return $x}\"\n",
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        let fixes = result
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::W105);
        assert!(fixes.clone().count() == 1, "{source:?}");
        assert!(fixes.flat_map(|d| &d.fixes).next().is_none(), "{source:?}");
    }
}

fn w105_lines(source: &str) -> Vec<usize> {
    let result = Analyser::new().analyse(source, "tcl8.6");
    let mut lines: Vec<usize> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::W105)
        .map(|d| source[..d.span.start() as usize].matches('\n').count())
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn w105_reaches_bodies_written_inside_a_command_substitution() {
    let source = r#"proc a {x} {
    set s [eval "puts $x"]
    set r [eval +$x]
    set i [if 1 "puts $x"]
    set w [while 0 "puts $x"]
    set n [list [eval "puts $x"]]
    puts "a [eval "puts $x"] b"
    set b [if 1 {eval "puts $x"}]
    set ok [eval [list puts $x]]
    set ok [eval $x]
    set ok [eval {puts $x}]
    set u [uplevel 1 "puts $x"]
    set u [interp eval {} "puts $x"]
    set c [catch "puts $x"]
    set p [proc p {} "puts $x"]
    set n [namespace eval ns "puts $x"]
    set f [foreach i $x "puts $i"]
    eval "puts $x"
}
"#;
    assert_eq!(
        w105_lines(source),
        vec![1, 2, 3, 4, 5, 6, 7, 11, 12, 13, 14, 15, 16, 17]
    );
}

#[test]
fn w105_reaches_bodies_owned_by_hook_handlers() {
    let source = r#"proc a {x body} {
    proc p {} "puts $x"
    namespace eval ns "puts $x"
    foreach i $x "puts $i"
    switch $x a "puts $x"
    catch "puts $x"
    oo::define C "method m {} {}; puts $x"
    set y [proc p {} "puts $x"]
    set y [namespace eval ns "puts $x"]
    set y [foreach i $x "puts $i"]
    set y [switch $x a "puts $x"]
    set y [catch "puts $x"]
    proc q {} {puts $x}
    proc q {} $body
    proc q {} [list puts $x]
    foreach i $x {puts $i}
    catch {puts $x} msg
    switch $x {a {puts $x}}
    namespace eval ns {puts $x}
}
"#;
    assert_eq!(w105_lines(source), vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn w105_brace_fix_only_where_the_body_runs_in_its_own_frame() {
    for (source, fixed) in [
        ("catch \"puts $x\"\n", true),
        ("foreach i $l \"puts $i\"\n", true),
        ("uplevel 1 \"puts $x\"\n", false),
        ("uplevel 1 \"set count 0\"\n", true),
        ("set s [eval \"puts $x\"]\n", true),
        ("proc p {} \"puts hi\"\n", true),
        ("proc p {} \"puts $x\"\n", false),
        ("namespace eval ns \"puts $x\"\n", false),
        ("after 10 \"puts $x\"\n", false),
        ("set y [proc p {} \"puts $x\"]\n", false),
        ("proc p {} \"return }\"\n", false),
        ("eval \"puts {\"\n", false),
        ("proc p {} \"return \\}\"\n", true),
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        let w105: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::W105)
            .collect();
        assert_eq!(w105.len(), 1, "{source:?}: {:?}", result.diagnostics);
        assert_eq!(!w105[0].fixes.is_empty(), fixed, "{source:?}");
    }
}

#[test]
fn w105_inside_a_substitution_follows_a_rebound_head() {
    let source =
        "proc eval {s} {return $s}\nset x world\nset s [eval \"hello $x\"]\neval \"hello $x\"\n";
    assert_eq!(w105_lines(source), Vec::<usize>::new());
}

#[test]
fn w105_fix_inside_a_command_substitution_wraps_the_body_word() {
    assert_eq!(
        w105_fixed("set s [eval \"puts $x\"]\n"),
        "set s [eval {puts $x}]\n"
    );
    assert_eq!(
        w105_fixed("set r [eval +$x[b]]\n"),
        "set r [eval {+$x[b]}]\n"
    );
}

#[test]
fn created_child_interpreter_2289() {
    assert_absent(
        r"proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
    interp eval vectorCoreChild [list set auto_path $::auto_path]
}
proc Clean {} {catch {interp delete vectorCoreChild}}
New
interp eval vectorCoreChild {set value VALUE}
",
        &[DiagCode::W140],
        &[],
    );
}

/// Lines of the W140 sites in `source`, from the whole-file walk and the
/// per-item path, which must agree.
pub(super) fn w140_lines(source: &str) -> Vec<usize> {
    let lines = |result: crate::analyser::types::AnalysisResult| -> Vec<usize> {
        result
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::W140)
            .map(|d| source[..d.span.start() as usize].lines().count())
            .collect()
    };
    let whole = lines(Analyser::new().analyse(source, "tcl8.6"));
    assert_eq!(
        lines(Analyser::new().analyse_per_item(source, "tcl8.6")),
        whole
    );
    whole
}

#[test]
fn w140_tracks_interpreter_evals_inside_command_substitutions_2911() {
    for (source, expected) in [
        (
            "interp eval missingA {set x 1}\n\
             set v [interp eval missingB {set x 1}]\n\
             puts [interp eval missingC {set x 1}]\n",
            &[1, 2, 3][..],
        ),
        (
            "proc p {} { puts [interp eval vectorCoreChild {set x 1}] }; p\n",
            &[1],
        ),
        (
            "proc New {} {interp create child}\nputs [interp eval child {set x 1}]\n",
            &[2],
        ),
        (
            "puts [interp create child; interp eval child {set x 1}]\n",
            &[],
        ),
        (
            "puts [interp eval {} {interp create child}; interp eval child {set x 1}]\n",
            &[],
        ),
        (
            "puts [catch {interp create child}; interp eval child {set x 1}]\n",
            &[],
        ),
        (
            "puts [if 1 {interp create child}; interp eval child {set x 1}]\n",
            &[],
        ),
        ("puts [interp eval [interp create child] {set x 1}]\n", &[]),
        (
            "puts [interp eval [interp create parent] {interp create child}]\n\
             puts [interp eval {parent child} {set x 1}]\n",
            &[],
        ),
        (
            "puts [interp eval child {set x 1}; interp create child]\n",
            &[1],
        ),
        (
            "interp create child\nputs [interp delete child; interp eval child {set x 1}]\n",
            &[2],
        ),
        (
            "interp create child\n\
             puts [if 0 {interp delete child}; interp eval child {set x 1}]\n",
            &[],
        ),
        (
            "interp create child\nif {0 && [interp delete child]} {}\n\
             puts [interp eval child {set x 1}]\n",
            &[],
        ),
        (
            "interp create parent\ninterp eval parent {interp create child}\n\
             if {0 && [interp eval parent {interp delete child}]} {}\n\
             puts [interp eval {parent child} {set x 1}]\n",
            &[],
        ),
        (
            "proc interp {args} {return 1}\nputs [interp eval child {set x 1}]\n",
            &[],
        ),
        ("puts [interp eval {} {set x 1}]\n", &[]),
        ("puts [interp eval { } {set x 1}]\n", &[]),
        (
            "interp create parent\n\
             puts [interp eval parent {interp create child; interp eval child {set x 1}}]\n\
             puts [interp eval {parent child} {set x 1}]\n",
            &[],
        ),
        (
            "interp create parent\ninterp create child\n\
             puts [interp eval parent {interp eval child {set x 1}}]\n",
            &[3],
        ),
    ] {
        assert_eq!(w140_lines(source), expected, "{source}");
    }
}

#[test]
fn w140_preserves_standalone_interpreter_deletions_2911() {
    for deletion in [
        "if {1} {interp delete child}",
        "catch {interp delete child}",
    ] {
        let source =
            format!("interp create child\n{deletion}\ninterp eval child {{set x VALUE}}\n");
        assert_eq!(w140_lines(&source), [3], "{source}");
    }
}

#[test]
fn w140_sees_interpreter_created_in_later_argument_2911() {
    let source = "puts [interp eval child [if 1 {interp create child; list set x 1}]]\n";
    assert_eq!(w140_lines(source), [], "{source}");

    let skipped = "puts [interp eval child [if 0 {interp create child; list set x 1}]]\n";
    assert_eq!(w140_lines(skipped), [1], "{skipped}");
}

#[test]
fn w140_sees_interpreter_created_in_braced_condition_2911() {
    let source = "puts [if {[interp create child] ne \"\"} {interp eval child {set x 1}}]\n";
    assert_eq!(w140_lines(source), [], "{source}");
}

#[test]
fn w140_preserves_interpreter_when_protected_script_stops_before_deletion_2911() {
    for (body, expected) in [
        ("error early; interp delete child", &[][..]),
        ("interp delete child; error late", &[3][..]),
    ] {
        let source = format!(
            "interp create child\nset status [catch {{{body}}}]\n\
             puts [interp eval child {{set x VALUE}}]\n"
        );
        assert_eq!(w140_lines(&source), expected, "{source}");
    }
}

#[test]
fn w140_definite_deletion_ends_conditional_creation_2911() {
    for (source, expected) in [
        (
            "if 1 {interp create child}; interp delete child; interp eval child {set x 1}",
            &[1][..],
        ),
        (
            "catch {interp create child}\ninterp delete child\ninterp eval child {set x 1}\n",
            &[3][..],
        ),
        (
            "if 1 {interp create child}\nputs [interp eval child {set x 1}]\n\
             interp delete child\nputs [interp eval child {set x 1}]\n",
            &[4][..],
        ),
        (
            "if 1 {interp create child}\ninterp delete child\n\
             catch {interp create child}\nputs [interp eval child {set x 1}]\n",
            &[][..],
        ),
        (
            "if 1 {interp create child}\nif 0 {interp delete child}\n\
             puts [interp eval child {set x 1}]\n",
            &[][..],
        ),
        (
            "if 1 {interp create child}\nproc Remove {} {interp delete child}\n\
             puts [interp eval child {set x 1}]\n",
            &[][..],
        ),
        (
            "if 1 {interp create child}\ninterp delete child\n\
             proc New {} {interp create child}\nNew\nputs [interp eval child {set x 1}]\n",
            &[][..],
        ),
    ] {
        assert_eq!(w140_lines(source), expected, "{source}");
    }
}

#[test]
fn w140_standalone_protected_body_can_stop_before_deletion_2911() {
    let create = "if 1 {interp create child}; ";
    let read = "; puts [interp eval child {set x 1}]";
    for (body, expected) in [
        ("catch {error early; interp delete child}", &[][..]),
        ("catch {interp delete child; error later}", &[1][..]),
        ("catch {if 0 {interp delete child}}", &[][..]),
        (
            "catch {\n# leading comment\ninterp delete child\n}",
            &[4][..],
        ),
        ("catch {catch {error early; interp delete child}}", &[][..]),
        (
            "catch {error early; interp delete child}; interp delete child",
            &[1][..],
        ),
        (
            "try {error early; interp delete child} on error {} {}",
            &[][..],
        ),
        (
            "try {interp delete child; error later} on error {} {}",
            &[1][..],
        ),
        ("catch {list [error early] [interp delete child]}", &[][..]),
        ("catch {list [interp delete child] [error later]}", &[1][..]),
        (
            "catch {list \"[error early] [interp delete child]\"}",
            &[][..],
        ),
        ("catch {list [error early; interp delete child]}", &[][..]),
        ("catch {interp delete child [error early]}", &[][..]),
        (
            "set code [catch {list [error early] [interp delete child]}]",
            &[][..],
        ),
    ] {
        let source = format!("{create}{body}{read}");
        assert_eq!(w140_lines(&source), expected, "{source}");
    }
    let direct = "interp create child; catch {error early; interp delete child}; \
                  puts [interp eval child {set x 1}]";
    assert!(w140_lines(direct).is_empty(), "{direct}");
}

#[test]
fn w140_tracks_protected_word_fragments_in_order_2911() {
    let create = "if 1 {interp create child}; ";
    let read = "; puts [interp eval child {set x 1}]";
    for (body, expected) in [
        (
            r#"catch {list "prefix$missing [interp delete child]"}"#,
            &[][..],
        ),
        (
            r#"set code [catch {list "prefix$missing [interp delete child]"}]"#,
            &[][..],
        ),
        (
            r#"catch {list "prefix [interp delete child] $missing"}"#,
            &[1][..],
        ),
        (
            r#"catch {list "prefix\$missing [interp delete child]"}"#,
            &[1][..],
        ),
        ("catch {list {$missing} [interp delete child]}", &[1][..]),
        ("catch {list $missing [interp delete child]}", &[][..]),
        (r#"catch {"prefix$missing" [interp delete child]}"#, &[][..]),
        (
            r#"set a(other) 1; catch {list "prefix$a(missing) [interp delete child]"}"#,
            &[][..],
        ),
        (
            r#"set missing present; list "prefix$missing [interp delete child]""#,
            &[1][..],
        ),
    ] {
        let source = format!("{create}{body}{read}");
        assert_eq!(w140_lines(&source), expected, "{source}");
    }
}

#[test]
fn w140_deferred_deletion_preserves_a_load_time_child_2911() {
    let create = "interp create child; ";
    let read = "; puts [interp eval child {set x 1}]";
    for (middle, expected) in [
        (
            "proc Reset {} {set ignored [interp delete child]; interp create child}",
            &[][..],
        ),
        (
            "proc Reset {} {interp delete child; interp create child}",
            &[][..],
        ),
        (
            "proc Remove {} {set ignored [interp delete child]}",
            &[][..],
        ),
        (
            "proc Reset {} {set ignored [interp delete child]; interp create child}; Reset",
            &[][..],
        ),
        ("set ignored [interp delete child]", &[1][..]),
    ] {
        let source = format!("{create}{middle}{read}");
        assert_eq!(w140_lines(&source), expected, "{source}");
    }
    let sibling = "interp create child; proc Remove {} {set ignored [interp delete child]}; \
                   proc Read {} {puts [interp eval child {set x 1}]}; Read";
    assert!(w140_lines(sibling).is_empty(), "{sibling}");
}

#[test]
fn w140_follows_selected_case_list_bodies_in_substitutions_2911() {
    for (source, expected) in [
        (
            "puts [switch -- a {a {interp create child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -- a {b {set y 0} default {interp create child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -- a {a - b {interp create child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -- a a {interp create child}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -glob -- ab {a* {interp create child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -regexp -- abc {{^a} {interp create child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "puts [switch -- b {a {interp create child}}; interp eval child {set x 1}]",
            &[1][..],
        ),
        (
            "puts [switch -- a {a {set y 0} b {interp create child}}; interp eval child {set x 1}]",
            &[1][..],
        ),
        (
            "puts [switch -- a {{interp create child} {set y 0} default {set y 1}}; \
             interp eval child {set x 1}]",
            &[1][..],
        ),
        (
            "interp create child\n\
             puts [switch -- a {a {interp delete child}}; interp eval child {set x 1}]",
            &[2][..],
        ),
        (
            "interp create child\n\
             puts [switch -- b {a {interp delete child}}; interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "proc switch {args} {return ok}\n\
             puts [switch -- a {a {interp create child}}; interp eval child {set x 1}]",
            &[2][..],
        ),
    ] {
        assert_eq!(w140_lines(source), expected, "{source}");
    }
}

#[test]
fn w140_selects_case_list_patterns_with_escapes_2911() {
    let unselected = r"puts [switch -- a {a\? {interp create child}}; interp eval child {set x 1}]";
    assert_eq!(w140_lines(unselected), [1], "{unselected}");
    let deletion = r"interp create child
puts [switch -- a? {a\? {interp delete child}}; interp eval child {set x 1}]";
    assert_eq!(w140_lines(deletion), [2], "{deletion}");
}

#[test]
fn w140_visits_substitutions_after_a_variable_fragment_2911() {
    let create =
        r#"set prefix ""; puts $prefix[interp create child]; puts [interp eval child {set x 1}]"#;
    assert!(w140_lines(create).is_empty(), "{create}");
    let delete = r#"interp create child; set prefix ""; puts $prefix[interp delete child]; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(delete), [1], "{delete}");
    let skipped = "interp create child; catch {puts $missing[interp delete child]}; \
                   puts [interp eval child {set x 1}]";
    assert!(w140_lines(skipped).is_empty(), "{skipped}");
}

#[test]
fn w140_follows_concatenated_scripts_in_substitutions_2911() {
    let create = "puts [eval {interp create} child; interp eval child {set x 1}]";
    assert!(w140_lines(create).is_empty(), "{create}");
    let delete = "interp create child; \
                  puts [eval {interp delete} child; interp eval child {set x 1}]";
    assert_eq!(w140_lines(delete), [1], "{delete}");
    let shadowed = "proc eval {args} {return {}}; \
                    puts [eval {interp create} child; interp eval child {set x 1}]";
    assert_eq!(w140_lines(shadowed), [1], "{shadowed}");
}

#[test]
fn w140_uses_tcl_concatenation_at_script_word_boundaries_2911() {
    let lines = "puts [eval {interp create\n} child; interp eval child {set x 1}]";
    assert!(w140_lines(lines).is_empty(), "{lines}");
    let comment =
        "puts [eval {# skip this line\n} {interp create child}; interp eval child {set x 1}]";
    assert_eq!(w140_lines(comment), [2], "{comment}");
    let interior =
        "puts [eval {# skip this line\ninterp create} child; interp eval child {set x 1}]";
    assert!(w140_lines(interior).is_empty(), "{interior}");
    let split = r#"puts [eval "interp create {{" "child}}"; interp eval {{   child}} {set x 1}]"#;
    assert_eq!(w140_lines(split), [1], "{split}");
}

#[test]
fn w140_follows_a_substitution_after_a_protected_read_2911() {
    let present = r#"set prefix ""; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert!(w140_lines(present).is_empty(), "{present}");
    let absent = "catch {puts $missing[interp create child]}; puts [interp eval child {set x 1}]";
    assert_eq!(w140_lines(absent), [1], "{absent}");
    let deleted = r#"set prefix ""; unset prefix; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(deleted), [1], "{deleted}");
    let deleted_global = r#"set prefix ""; unset ::prefix; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(deleted_global), [1], "{deleted_global}");
    let deleted_by_name = r#"set prefix ""; set key prefix; unset $key; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(deleted_by_name), [1], "{deleted_by_name}");
    let deleted_in_word = r#"set prefix ""; catch {puts $prefix[unset prefix]$prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(deleted_in_word), [1], "{deleted_in_word}");
    let skipped = "interp create child; catch {puts $missing[interp delete child]}; \
                   puts [interp eval child {set x 1}]";
    assert!(w140_lines(skipped).is_empty(), "{skipped}");
}

#[test]
fn w140_uses_the_resolved_nested_script_head_2911() {
    let renamed = "rename eval run; puts [run {interp create child}]; \
                   puts [interp eval child {set x 1}]";
    assert!(w140_lines(renamed).is_empty(), "{renamed}");
    let joined = "rename eval run; puts [run {interp create} child]; \
                  puts [interp eval child {set x 1}]";
    assert!(w140_lines(joined).is_empty(), "{joined}");
    let deleted = "rename eval run; interp create child; puts [run {interp delete child}]; \
                   puts [interp eval child {set x 1}]";
    assert_eq!(w140_lines(deleted), [1], "{deleted}");
    let shadowed = "proc eval {args} {return {}}; puts [eval {interp create child}]; \
                    puts [interp eval child {set x 1}]";
    assert_eq!(w140_lines(shadowed), [1], "{shadowed}");
}

#[test]
fn w140_checks_the_cell_removed_before_a_protected_read_2911() {
    let root_alias = r#"set prefix ""; unset :::prefix; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(root_alias), [1], "{root_alias}");
    let root_relative = r#"set ::prefix ""; unset prefix; catch {puts ${::prefix}[interp create child]}; puts [interp eval child {set x 1}]"#;
    assert_eq!(w140_lines(root_relative), [1], "{root_relative}");
    let aliased = r#"proc p {} {global prefix; set prefix ""; unset ::prefix; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]}; p"#;
    assert_eq!(w140_lines(aliased), [1], "{aliased}");
    let namespace = r#"namespace eval demo {set prefix ""; unset ::demo::prefix; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]}"#;
    assert_eq!(w140_lines(namespace), [1], "{namespace}");
    let present = r#"namespace eval demo {set prefix ""; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]}"#;
    assert!(w140_lines(present).is_empty(), "{present}");
}

#[test]
fn w140_visits_array_index_substitutions_before_the_read_2911() {
    for (source, expected) in [
        (
            "set arr(child) ok; puts [list $arr([interp create child])]; \
             puts [interp eval child {set x 1}]",
            &[][..],
        ),
        (
            "set arr(other) ok; catch {puts [list $arr([interp create child])]}; \
             puts [interp eval child {set x 1}]",
            &[],
        ),
        (
            "interp create child; set arr() ok; catch {puts [list $arr([interp delete child])]}; \
             puts [interp eval child {set x 1}]",
            &[1],
        ),
        (
            r#"interp create child; catch {list "$arr([interp delete child])"}; puts [interp eval child {set x 1}]"#,
            &[1],
        ),
        (
            r#"interp create child; catch {list "$arr($missing[interp delete child])"}; puts [interp eval child {set x 1}]"#,
            &[],
        ),
        (
            "interp create child; catch {puts [list $arr($nested([interp delete child]))]}; \
             puts [interp eval child {set x 1}]",
            &[1],
        ),
        (
            "interp create child; catch {puts [list $arr($nested(k)[interp delete child])]}; \
             puts [interp eval child {set x 1}]",
            &[],
        ),
    ] {
        assert_eq!(w140_lines(source), expected, "{source}");
    }
}

#[test]
fn w140_requires_earlier_delete_targets_to_complete_2911() {
    for (setup, targets, expected) in [
        ("", "missing child", &[][..]),
        ("interp create other;", "other other child", &[]),
        ("if {0} {interp create other};", "other child", &[]),
        ("interp create other;", "other child", &[1]),
        ("if {1} {interp create other};", "other child", &[1]),
        ("", "child missing", &[1]),
        ("", "{} child", &[]),
        (
            "interp create other; if {[llength $argv]} {interp delete other};",
            "other child",
            &[],
        ),
    ] {
        let source = format!(
            "interp create child; {setup} set code [catch {{interp delete {targets}}}]; \
             puts [interp eval child {{set x 1}}]"
        );
        assert_eq!(w140_lines(&source), expected, "{source}");
    }
}

const FOLLOWS_A_DELETION_IN_A_CALLED_PROCEDURE: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc Remove {} {set i [interp delete child]}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set r [Remove]\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc A {} {interp delete child}\n\
         proc B {} {puts hi; A}\n\
         B\n\
         puts [interp eval child {set x 1}]\n",
        &[5],
    ),
    (
        "interp create child\n\
         proc g {} {return ok}\n\
         proc Remove {} {g; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[5],
    ),
    (
        "proc New {} {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         New\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[5],
    ),
    (
        "proc Cycle {} {interp create child; interp delete child}\n\
         Cycle\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
    (
        "interp create child\n\
         namespace eval app {proc Remove {} {interp delete child}}\n\
         app::Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         namespace eval app {puts [interp eval child {set x 1}]}\n",
        &[4],
    ),
    (
        "interp create p\n\
         interp create {p c}\n\
         proc Remove {} {interp delete p}\n\
         Remove\n\
         puts [interp eval {p c} {set x 1}]\n",
        &[5],
    ),
    (
        "interp create child\n\
         proc Remove {} {catch {interp delete child}}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         foreach i {1 2} {puts [interp eval child {foo $i}]}\n",
        &[4],
    ),
    (
        "interp create child\n\
         if 1 {proc Remove {} {interp delete child}}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         proc g {} {uplevel 1 {return}}\n\
         proc Remove {} {g; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[5],
    ),
    (
        "interp create child\n\
         proc Remove {} {foreach i {1 2} {break}; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
];

#[test]
fn w140_follows_a_deletion_in_a_called_procedure_2911() {
    for (source, expected) in FOLLOWS_A_DELETION_IN_A_CALLED_PROCEDURE {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const NEEDS_THE_CALLED_DELETION_PROVEN: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         interp alias {} mk {} eval New\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         mk\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc Outer {} {New}\n\
         interp alias {} mk {} eval Outer\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         mk\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         namespace eval a {proc New {} {interp create child}}\n\
         proc New {} {}\n\
         namespace eval b {namespace path ::a\n\
         proc go {} {interp delete child; New; interp eval child {set x 1}}}\n\
         b::go\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {if {[info exists ::keep]} {return}; interp delete child}\n\
         set keep 1\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {set x [return]; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc g {} {return -code return}\n\
         proc Remove {} {g; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {if {[info exists ::go]} {interp delete child}}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {error x; interp delete child}\n\
         catch {Remove}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         if {[info exists ::go]} {Remove}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "proc Remove {} {catch {interp delete child}}\n\
         Remove\n\
         interp create child\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         interp create child\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         if {![interp exists child]} {interp create child}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc New {} {interp create child}\n\
         Remove\n\
         New\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc New {} {interp create child}\n\
         proc Mid {} {New}\n\
         Remove\n\
         if 1 {set x [Mid]}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Reset {} {interp delete child; interp create child}\n\
         Reset\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         after 0 New\n\
         Remove\n\
         update\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         after 0 {interp create child}\n\
         Remove\n\
         update\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New args {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         trace add variable v write New\n\
         Remove\n\
         set v 1\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New args {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         trace add execution Remove leave New\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set s {interp create child}\n\
         Remove\n\
         eval $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         set c New\n\
         Remove\n\
         $c\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         rename Remove Old\n\
         proc Remove {} {}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc Remove {} {}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n\
         proc Remove {} {interp delete child}\n",
        &[],
    ),
    (
        "interp create child\n\
         if {[info exists ::q]} {proc Remove {} {interp delete child}} else {proc Remove {} {}}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Nop {} {}\n\
         proc Remove {} {interp delete child}\n\
         rename Remove {}\n\
         interp alias {} Remove {} Nop\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         namespace eval app {proc Remove {} {}\n\
         proc Go {} {Remove}}\n\
         proc Remove {} {interp delete child}\n\
         app::Go\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         interp create other\n\
         proc Remove {} {interp delete other}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create p\n\
         interp create {p c}\n\
         proc Remove {} {interp delete {p c}}\n\
         Remove\n\
         puts [interp eval p {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {catch {error e; interp delete child}}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         foreach i {1 2} {if {$i==2} {puts [interp eval child {set x 1}]}; catch {interp create child}}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {n} {if {$n} {Remove 0}; interp delete child}\n\
         catch {Remove 1}\n\
         catch {interp create child}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set v [if 0 {Remove}]\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child; return 1}\n\
         set v [expr {0 && [Remove]}]\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child; return 1}\n\
         if {0 && [Remove]} {}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         while 0 {Remove}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set v [list Remove]\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {error x; interp delete child}\n\
         set v [catch {Remove}]\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc nop {} {}\n\
         proc Remove {} {eval {return}; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         interp create o\n\
         proc New {} {interp create child}\n\
         proc Remove {} {interp delete child}\n\
         interp alias o mk {} New\n\
         Remove\n\
         interp eval o {mk}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         after 0 {puts [interp eval child {set x 1}]}\n\
         interp create child\n\
         update\n",
        &[],
    ),
];

#[test]
fn w140_needs_the_called_deletion_proven_2911() {
    for (source, expected) in NEEDS_THE_CALLED_DELETION_PROVEN {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const FOLLOWS_A_DELETION_IN_THE_SAME_BODY: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc P {} {\n\
         interp delete child\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[4],
    ),
    (
        "proc P {} {\n\
         interp create child\n\
         set i [interp delete child]\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[4],
    ),
    (
        "proc P {} {\n\
         interp create child\n\
         interp delete child\n\
         interp create child\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         if {[info exists ::q]} {interp delete child}\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         if {[info exists ::q]} {interp delete child; return}\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         puts [interp eval child {set x 1}]\n\
         interp delete child\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[5],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc P {} {\n\
         interp delete child\n\
         New\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         puts [interp delete child; interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[3],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         interp delete child\n\
         foreach i {1 2} {if {$i==2} {puts [interp eval child {set x 1}]}; catch {interp create child}}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc P {} {\n\
         after 0 New\n\
         interp delete child\n\
         update\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         interp delete child\n\
         puts hi\n\
         set a [expr {1+2}]\n\
         if {$a} {puts [interp eval child {set x 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
];

#[test]
fn w140_follows_a_deletion_in_the_same_body_2911() {
    for (source, expected) in FOLLOWS_A_DELETION_IN_THE_SAME_BODY {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const READS_SCRIPTS_A_VARIABLE_HOLDS: &[(&str, &[usize])] = &[
    (
        "set arms [list a {interp create child}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list b {interp create child}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[2],
    ),
    (
        "set arms [list b {set y 1} default {interp create child}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list a - b {interp create child}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms {a {interp create child}}\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms {b {interp create child}}\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[2],
    ),
    (
        "set arms [list a* {interp create child}]\n\
         puts [switch -glob -- ab $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list a {interp create child}]\n\
         switch -- a $arms\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list b {interp create child}]\n\
         switch -- a $arms\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
    (
        "set m a\n\
         set arms [list a {interp create child}]\n\
         switch -- $m $arms\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list a {interp create other}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[2],
    ),
    (
        "proc P {} {\n\
         set arms [list a {interp create child}]\n\
         switch -- a $arms\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "proc New {} {interp create child}\n\
         set arms [list a New]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set arms [list a {if 1 {interp create child}}]\n\
         puts [switch -- a $arms; interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         eval $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {set y 1}\n\
         eval $s\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
    (
        "set s {interp create child}\n\
         set t {set y 1}\n\
         eval $t\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "set s {interp create child}\n\
         puts [interp eval child {set x 1}]\n\
         eval $s\n",
        &[2],
    ),
    (
        "set s [list interp create child]\n\
         eval $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "proc run {s} {eval $s}\n\
         run {interp create child}\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "proc run {s} {uplevel 1 $s}\n\
         run {set y 1}\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
    (
        "set s {interp create child}\n\
         eval $s\n\
         interp delete child\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "set s {set y 1}\n\
         if {[clock seconds]} {set s {interp create child}}\n\
         eval $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         if 1 $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         catch $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         foreach i 1 $s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         puts $s\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
    (
        "proc New {} {interp create child}\n\
         set c New\n\
         eval $c\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
];

#[test]
fn w140_reads_scripts_a_variable_holds_2911() {
    for (source, expected) in READS_SCRIPTS_A_VARIABLE_HOLDS {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const LEAVES_AN_EVAL_THAT_ASKS_WHETHER_ITS_CHILD_EXISTS: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         if {[interp exists child]} {puts [interp eval child {set x 1}]}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc P {} {\n\
         interp delete child\n\
         if {[interp exists child]} {puts [interp eval child {set x 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         if {![interp exists child]} return\n\
         puts [interp eval child {set x 1}]\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc Has {} {return [interp exists child]}\n\
         Remove\n\
         if {[Has]} {puts [interp eval child {set x 1}]}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         foreach c [interp slaves] {puts [interp eval child {set x 1}]}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set c child\n\
         Remove\n\
         if {[interp exists $c]} {puts [interp eval child {set x 1}]}\n",
        &[],
    ),
    (
        "interp create p\n\
         interp create {p c}\n\
         proc Remove {} {interp delete p}\n\
         Remove\n\
         if {[interp exists p]} {puts [interp eval {p c} {set x 1}]}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {puts [interp exists child]; interp delete child}\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[4],
    ),
    (
        "interp create child\n\
         namespace eval a {proc Remove {} {}; namespace export Remove}\n\
         proc Remove {} {interp delete child}\n\
         namespace import -force a::Remove\n\
         Remove\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
];

#[test]
fn w140_leaves_an_eval_that_asks_whether_its_child_exists_2911() {
    for (source, expected) in LEAVES_AN_EVAL_THAT_ASKS_WHETHER_ITS_CHILD_EXISTS {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const JOINS_THE_WORDS_OF_A_SCRIPT_VARIABLES_HOLD: &[(&str, &[usize])] = &[
    (
        "set s {interp create}\n\
         eval $s child\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set a interp\n\
         set b {create child}\n\
         eval $a $b\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set b {create child}\n\
         eval interp $b\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         {*}$s\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create}\n\
         {*}$s child\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "set c interp\n\
         $c create child\n\
         puts [interp eval child {set x 1}]\n",
        &[],
    ),
    (
        "interp create p\n\
         set s {interp create c}\n\
         interp eval p $s\n\
         puts [interp eval {p c} {set x 1}]\n",
        &[],
    ),
    (
        "set s {interp create child}\n\
         puts [interp eval child $s]\n",
        &[2],
    ),
    (
        "set s {set y 1}\n\
         eval $s {}\n\
         puts [interp eval child {set x 1}]\n",
        &[3],
    ),
];

#[test]
fn w140_joins_the_words_of_a_script_variables_hold_2911() {
    for (source, expected) in JOINS_THE_WORDS_OF_A_SCRIPT_VARIABLES_HOLD {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const NEEDS_THE_PROCEDURE_THE_FILE_SHOWS: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         source inc.tcl\n\
         Remove\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         foreach n {Remove} {proc $n {} {}}\n\
         Remove\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc mock {n b} {uplevel #0 [list proc $n {} $b]}\n\
         mock Remove {}\n\
         Remove\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         interp eval {} {proc Remove {} {}}\n\
         Remove\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set n Rem\n\
         append n ove\n\
         eval [list proc $n {} {}]\n\
         Remove\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         namespace eval b {proc Remove {} {}}\n\
         namespace eval a {namespace path ::b; proc go {} {Remove}}\n\
         a::go\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
];

#[test]
fn w140_needs_the_procedure_the_file_shows_2911() {
    for (source, expected) in NEEDS_THE_PROCEDURE_THE_FILE_SHOWS {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

const LEAVES_A_CHILD_NAMED_ELSEWHERE: &[(&str, &[usize])] = &[
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         interp alias {} mk {} interp create child\n\
         mk\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc New {} {interp create child}\n\
         proc Outer {} {New}\n\
         interp alias {} mk {} Outer\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         mk\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         trace add variable ::v write {interp create child ;#}\n\
         set v 1\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         proc New args {interp create child}\n\
         proc Outer args {New}\n\
         trace add variable ::v write Outer\n\
         set v 1\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         if {[info commands child] ne {}} {puts [interp eval child {set y 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         if {[namespace which child] ne {}} {puts [interp eval child {set y 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         if {![catch {interp issafe child}]} {puts [interp eval child {set y 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         if 1 \"interp create child\"\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         subst {[interp create child]}\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         after idle interp create child\n\
         update\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         safe::interpCreate child\n\
         puts [interp eval child {set y 1}]\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         set live 1\n\
         Remove\n\
         set live 0\n\
         if {$live} {puts [interp eval child {set y 1}]}\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         proc P {} {\n\
         Remove\n\
         if {![catch {interp eval child {}}]} {puts [interp eval child {set y 1}]}\n\
         }\n\
         P\n",
        &[],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         # the child has gone\n\
         # Remove did it\n\
         puts [interp eval child {set y 1}]\n",
        &[6],
    ),
    (
        "interp create child\n\
         proc Remove {} {interp delete child}\n\
         Remove\n\
         set z 1\n\
         puts [interp eval child {set y 1}]\n",
        &[5],
    ),
    (
        "proc run s {eval $s}\n\
         run {set z 1}\n\
         set i [interp create]\n\
         interp eval missing {}\n",
        &[4],
    ),
];

#[test]
fn w140_leaves_a_child_named_elsewhere_2911() {
    for (source, expected) in LEAVES_A_CHILD_NAMED_ELSEWHERE {
        assert_eq!(w140_lines(source), *expected, "{source}");
    }
}

// Issue #2289: Tcl 8.4 to 9.1 all raise `could not find interpreter` when
// nothing that runs before the eval creates the child.
#[test]
fn creator_that_never_runs_first_leaves_the_child_missing_2289() {
    let uncalled = r"proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
}
interp eval vectorCoreChild {set x VALUE}
";
    assert_eq!(w140_lines(uncalled), [5]);
    let called_by_an_uncalled_proc = r"proc New {} {
    interp create vectorCoreChild
}
proc Setup {} { New }
interp eval vectorCoreChild {set x VALUE}
";
    assert_eq!(w140_lines(called_by_an_uncalled_proc), [5]);
    let called_after = r"proc New {} {
    interp create vectorCoreChild
}
interp eval vectorCoreChild {set x VALUE}
New
";
    assert_eq!(w140_lines(called_after), [4]);
    let bound_by_an_uncalled_proc = r"proc New {} {
    set h [interp create vectorCoreChild]
}
interp eval vectorCoreChild {set x VALUE}
";
    assert_eq!(w140_lines(bound_by_an_uncalled_proc), [4]);
}

// Issue #2289: each of these runs clean on Tcl 8.4 to 9.1.
#[test]
fn creator_that_may_run_first_keeps_the_child_2289() {
    for source in [
        // The eval's proc runs when called, after the whole file loaded.
        r"proc Use {} {
    interp eval vectorCoreChild {set x VALUE}
}
proc New {} {
    interp create vectorCoreChild
}
New
Use
",
        r"proc Use {} {
    interp eval vectorCoreChild {set x VALUE}
}
interp create vectorCoreChild
Use
",
        // Library procs, called from elsewhere.
        r"namespace eval lib {}
proc lib::init {} { interp create child }
proc lib::run {script} { interp eval child $script }
",
        r"proc New {} {
    interp create vectorCoreChild
}
proc Setup {} { New }
Setup
interp eval vectorCoreChild {set x VALUE}
",
        // A load-time creation stands though an uncalled body re-creates it.
        r"interp create vectorCoreChild
proc New {} {
    interp create vectorCoreChild
}
interp eval vectorCoreChild {set x VALUE}
",
        // A creation bound to a variable counts like a bare one.
        r"proc Use {} {
    interp eval vectorCoreChild {set x VALUE}
}
set h [interp create vectorCoreChild]
Use
",
        r"proc New {} {
    set h [interp create vectorCoreChild]
}
New
interp eval vectorCoreChild {set x VALUE}
",
        // Reached through a caller before the eval, though a direct call
        // comes later.
        r"proc New {} {interp create vectorCoreChild}
proc Setup {} {New}
Setup
interp eval vectorCoreChild {set x VALUE}
catch {New}
",
        // A creator called from a method may run whenever the method does.
        r"proc New {} {interp create vectorCoreChild}
oo::class create C {method m {} {New}}
[C new] m
interp eval vectorCoreChild {set x VALUE}
",
        // A dynamic path in a body makes existence unknowable on both paths.
        r"proc f {name} {interp create $name; interp eval vectorCoreChild {set x VALUE}}
f vectorCoreChild
",
        // A name reached through a value, not a call the walk resolves.
        r"proc New {} {
    interp create vectorCoreChild
}
set cmd New
eval $cmd
interp eval vectorCoreChild {set x VALUE}
",
        // A caller reached through a value reaches the creator too.
        r"proc New {} {interp create vectorCoreChild}
proc Setup {} {New}
set cmd Setup
eval $cmd
interp eval vectorCoreChild {set x VALUE}
",
        r"proc New {} {interp create vectorCoreChild}
proc Mid {} {New}
proc Top {} {Mid}
set cmd Top
$cmd
interp eval vectorCoreChild {set x VALUE}
",
    ] {
        assert_eq!(w140_lines(source), [] as [usize; 0], "{source}");
    }
}

// Issue #2289: only a reference the walk records, or a call no name shows,
// can run a creator; its name in a comment or a string runs nothing. Tcl
// 8.4.20 to 9.1.0 fail the first two programs with `could not find
// interpreter "c"` and run the rest clean (the sourced file calling `New`).
#[test]
fn only_a_recorded_reference_or_a_computed_call_runs_the_creator_2289() {
    let comment = "proc New {} {interp create c}\n# New\nputs \"New\"\ninterp eval c {set x 1}\n";
    assert_eq!(w140_lines(comment), [4]);
    let stored_by_an_uncalled_proc =
        "proc New {} {interp create c}\nproc Arm {} {after 0 New}\ninterp eval c {set x 1}\n";
    assert_eq!(w140_lines(stored_by_an_uncalled_proc), [3]);
    for source in [
        // A stored callback runs once the load enters the event loop.
        "proc New {} {interp create c}\nafter 0 New\nupdate\ninterp eval c {set x 1}\n",
        // A sourced file, or a computed head, may run any procedure.
        "proc New {} {interp create c}\nsource setup.tcl\ninterp eval c {set x 1}\n",
        "proc New {} {interp create c}\n[lindex {New} 0]\ninterp eval c {set x 1}\n",
    ] {
        assert_eq!(w140_lines(source), [] as [usize; 0], "{source}");
    }
}

// Issue #2289: `rename` moves the command that handles an interpreter, not
// its path. After `interp create c; rename c d`, Tcl 8.4.20 to 9.1.0 run `d
// eval` and `interp eval c`, and fail `interp eval d` with `could not find
// interpreter "d"` (`interp exists d` is 0), so a rename creates no child,
// in a body or at load time, on the whole-file and the per-item path alike.
#[test]
fn a_rename_moves_the_handle_not_the_interpreter_path_2289() {
    let renamed = "interp create c\nrename c d\ninterp eval c {set x 1}\ninterp eval d {set x 1}\n";
    assert_eq!(w140_lines(renamed), [4]);
    let in_a_body = "interp create c\nproc p {} {rename c d}\nproc q {} {interp eval d {set x 1}}\n\
                     p\nq\n";
    assert_eq!(w140_lines(in_a_body), [3]);
    let still_the_path = "interp create c\nproc p {} {rename c d}\nproc q {} {interp eval c {set x 1}}\n\
                          p\nq\n";
    assert_eq!(w140_lines(still_the_path), [] as [usize; 0]);
}

#[test]
fn conditional_list_append_940() {
    let shimmers = [DiagCode::S100, DiagCode::S101, DiagCode::S102];
    let accumulators = r"set ys {}
set pts {}
foreach pt {{1 2} {3 4} {5 6}} {
    set y [lindex $pt 1]
    if {$y > 2} {
        lappend ys $y
        lappend pts $pt
    }
}
puts [list $ys $pts]
";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let findings = compiler_findings_for(dialect, accumulators, &shimmers);
        assert!(findings.is_empty(), "{dialect}: {findings:?}");
    }
    assert_absent(accumulators, &shimmers, &[]);

    let genuine = "set x 1\nforeach i {1 2} {\n    if {[gets stdin] ne {}} {\n        \
                   set x [list a b]\n    }\n}\nputs [llength $x]\n";
    let merges: Vec<_> = compiler_findings(genuine, &[DiagCode::S100])
        .into_iter()
        .filter(|d| d.message.contains("'x' merges"))
        .collect();
    assert_eq!(merges.len(), 1, "{merges:?}");
}

#[test]
fn diagnostics_still_report_genuine_problems() {
    for (code, src) in [
        (
            DiagCode::W105,
            r#"package require Tk; proc f {x} {bind .b <Destroy> "puts $x"}"#,
        ),
        (DiagCode::W114, "expr {[expr {1+1}] + 1}"),
        (DiagCode::W140, "interp eval missing {set x 1}"),
        (
            DiagCode::W210,
            "proc f {} {set style [dict create other 1]; dict with style {}; puts $missing}",
        ),
        (DiagCode::W212, "proc f {name} {set $name 1}"),
        (DiagCode::W301, r#"proc f {x} {uplevel #0 "puts $x"}"#),
        (
            DiagCode::W103,
            "set base [file normalize {}]; open [file join $base $name]",
        ),
        (
            DiagCode::W103,
            "set base [file normalize /tmp]; set base $name; open [file join $base tail]",
        ),
    ] {
        let diagnostics = Analyser::new().analyse(src, "tcl8.6").diagnostics;
        assert!(
            diagnostics.iter().any(|d| d.code == code),
            "{code} for {src}: {diagnostics:?}"
        );
    }

    for (code, src) in [
        (DiagCode::T100, "set raw [gets stdin]; expr {$raw + 1}"),
        (DiagCode::T100, "set raw [gets stdin]; open $raw"),
        (
            DiagCode::T100,
            "set raw [gets stdin]; open [file join $raw out.txt]",
        ),
        (
            DiagCode::T100,
            "set base [file normalize [gets stdin]]; set tail [gets stdin]; open [file join $base $tail]",
        ),
        (
            DiagCode::S102,
            r#"proc g {items} {set acc {}; foreach x $items {lappend acc $x; set acc "$acc,"}; return $acc}"#,
        ),
    ] {
        assert!(
            !compiler_findings(src, &[code]).is_empty(),
            "{code} for {src}"
        );
    }
}

#[test]
fn hexadecimal_conversion_has_advice_without_a_brace_edit_2507() {
    let source =
        "set r [expr 0x[string range $hex 0 1]]; set g [expr 0X$hex]; set b [expr $hex + 1]";
    let diagnostics = Analyser::new().analyse(source, "tcl8.6").diagnostics;
    let warnings: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::W100)
        .collect();
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    for warning in &warnings[..2] {
        assert!(warning.message.contains("scan with %x"), "{warning:?}");
        assert!(warning.fixes.is_empty(), "{warning:?}");
    }
    assert_eq!(warnings[2].fixes.len(), 1, "{warnings:?}");
}

/// The whole-file walk and the per-item one the language server runs agree:
/// an imported `test` runs its `-setup`, `-body` and `-cleanup` scripts in one
/// frame, a `catch` in the body included (`MpfitClassTest-9`), while a name no
/// script sets is still read before it is set.
#[test]
fn tcltest_setup_body_and_cleanup_share_variables_2286() {
    let shared = "package require tcltest
namespace import ::tcltest::*
        test shared-1 {} -setup {set prepared 1; set result {}} \
        -body {lappend result $prepared} -cleanup {set value $result; unset prepared result}
";
    let caught = "package require tcltest
namespace import ::tcltest::*
test caught-1 {} -setup {
    set pdata [dict create x 1]
} -body {
    catch {set optimizer [Mpfit new -pdata $pdata]} errorStr
    return $errorStr
} -result {} -cleanup {
    unset pdata errorStr
}
";
    let missing = caught.replace("-pdata $pdata", "-pdata $missing");
    let w210 = |source: &str, dialect: &str, per_item: bool| -> Vec<String> {
        let mut analyser = Analyser::new();
        let result = if per_item {
            analyser.analyse_per_item(source, dialect)
        } else {
            analyser.analyse(source, dialect)
        };
        result
            .diagnostics
            .into_iter()
            .filter(|d| d.code == DiagCode::W210)
            .map(|d| d.message)
            .collect()
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for per_item in [false, true] {
            for source in [shared, caught] {
                assert_eq!(
                    w210(source, dialect, per_item),
                    Vec::<String>::new(),
                    "{dialect} per_item={per_item}: {source}"
                );
            }
            assert_eq!(
                w210(&missing, dialect, per_item),
                ["Variable 'missing' is read before it is set"],
                "{dialect} per_item={per_item}"
            );
        }
    }
}

/// A package command reached through `namespace import` is as well known as
/// under its full name, so a read before set after it is reported. An import
/// that this file drops, hides or does not spell out leaves the name to
/// `unknown`, which may set anything.
#[test]
fn imported_package_commands_do_not_hide_a_read_before_set_3147() {
    let w210 = |lines: &str, per_item: bool| -> usize {
        let source = format!("package require tcltest\n{lines}\nputs $x\n");
        let mut analyser = Analyser::new();
        let result = if per_item {
            analyser.analyse_per_item(&source, "tcl8.6")
        } else {
            analyser.analyse(&source, "tcl8.6")
        };
        result
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::W210)
            .count()
    };
    let calls = [
        "testConstraint no 0",
        "cleanupTests",
        "makeFile {} f.txt",
        "viewFile f.txt",
        "customMatch a b",
        "configure -verbose {}",
        "test t {d} -body {set y 1}",
    ];
    for per_item in [false, true] {
        for import in ["::tcltest::*", "-force ::tcltest::*", "tcltest::*"] {
            for call in calls {
                let lines = format!("namespace import {import}\n{call}");
                assert_eq!(w210(&lines, per_item), 1, "per_item={per_item}: {lines}");
            }
        }
        let seen = "namespace import ::tcltest::testConstraint\ntestConstraint no 0";
        assert_eq!(w210(seen, per_item), 1, "per_item={per_item}: {seen}");
        for unseen in [
            "namespace import ::tcltest::*\nnamespace forget ::tcltest::*\ntestConstraint no 0",
            "namespace import ::tcltest::*\nnamespace forget testC*\ntestConstraint no 0",
            "namespace import ::tcltest::*\nnamespace forget [lindex $argv 0]\ntestConstraint no 0",
            "namespace import ::tcltest::*\nrename ::tcltest::testConstraint {}\ntestConstraint no 0",
            "namespace eval n {namespace import ::tcltest::*}\ntestConstraint no 0",
            "set p ::tcltest::*\nnamespace import $p\ntestConstraint no 0",
            "namespace import ::tcltest::*\nhelper",
            "proc testConstraint args {uplevel 1 {set x 1}}\n\
             catch {namespace import ::tcltest::*}\ntestConstraint no 0",
        ] {
            assert_eq!(w210(unseen, per_item), 0, "per_item={per_item}: {unseen}");
        }
    }
}

/// The script `makeFile` writes is not run here, so what it names does not
/// taint the file name that an imported `makeFile` returns.
#[test]
fn an_imported_make_file_returns_no_tainted_name_3147() {
    for import in [
        "namespace import ::tcltest::*",
        "if {{::tcltest} ni [namespace children]} {\nnamespace import -force ::tcltest::*\n}",
    ] {
        let source = format!(
            "package require tcltest\n{import}\n\
             set path [makeFile {{puts $argv}} f]\nexec tclsh $path\n"
        );
        let result = Analyser::new().analyse(&source, "tcl8.6");
        assert!(
            result.diagnostics.iter().all(|d| d.code != DiagCode::T100),
            "{:?}",
            result.diagnostics
        );
    }
}

/// What an imported package command takes as text is no code of this frame,
/// as under its full name.
#[test]
fn braced_text_of_an_imported_package_command_reads_nothing_3147() {
    for call in [
        "mcset de key {a \"%1$s\" b}",
        "mcset de key {a \"%1$s\" b}\nmcset de other {a \"%2$d\" b}",
    ] {
        let source = format!("package require msgcat\nnamespace import ::msgcat::*\n{call}\n");
        let whole = Analyser::new().analyse(&source, "tcl8.6").diagnostics;
        let per_item = Analyser::new()
            .analyse_per_item(&source, "tcl8.6")
            .diagnostics;
        for found in [whole, per_item] {
            assert!(
                found.iter().all(|d| d.code != DiagCode::W210),
                "{call}: {found:?}"
            );
        }
    }
}

/// `variable x 1` in a test body sets `x` there, for the later scripts of the
/// test too, until something unsets it.
#[test]
fn variable_with_a_value_sets_it_in_a_test_body() {
    for (body, expected) in [
        ("-body {variable x 1 y 2; list $x $y}", 0),
        ("-setup {variable x 1} -body {set x}", 0),
        ("-body {variable x 1; unset x; set x}", 1),
        ("-body {variable x y; set y}", 1),
    ] {
        let source = format!("package require tcltest\ntcltest::test a b {body} -result {{}}\n");
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let found = Analyser::new().analyse(&source, dialect).diagnostics;
            let count = found.iter().filter(|d| d.code == DiagCode::W210).count();
            assert_eq!(count, expected, "{dialect}: {body}: {found:?}");
        }
    }
}

#[test]
fn existence_tests_cover_initialisation_paths_2290() {
    let source = r"
        proc measure {use_min use_max use_other args} {
            if {$use_min} {set min 1}
            if {$use_max} {set max 1}
            if {$use_other} {set other 1}
            if {[llength $args]} {set data [lindex $args 0]}
            set use_default [expr {![info exists data]}]
            set mode {}
            if {$use_default} {
                set data {}
                set mode default
            }
            if {[info exists min] || [info exists max]} {
                if {[info exists min]} {
                    set type min
                } elseif {[info exists max]} {
                    set type max
                }
                return [list $data $type]
            }
            return $data
        }
    ";
    assert_absent(source, &[DiagCode::W210], &[]);
    for changed in [
        source.replace("|| [info exists max]", "|| [info exists other]"),
        source.replace("set mode {}", "unset -nocomplain data"),
    ] {
        let diagnostics = Analyser::new().analyse(&changed, "tcl8.6").diagnostics;
        assert!(
            diagnostics.iter().any(|d| d.code == DiagCode::W210),
            "{changed}: {diagnostics:?}"
        );
    }
}

/// #3010 C141: a value one iRules event writes and a later event reads only in
/// an `if` condition is a cross-event flow, exactly as when the later event
/// reads it in a statement. Before the fix the condition read was invisible to
/// the connection scope, so W211, W210 and W220 fired on the condition form
/// alone.
#[test]
fn irules_cross_event_read_in_a_branch_condition_3010() {
    let condition = "when CLIENT_ACCEPTED {
    set mode 1
}
when SERVER_CONNECTED {
    if {$mode == 1} { log local0. \"one\" }
    set mode 2
}
";
    let statement = "when CLIENT_ACCEPTED {
    set mode 1
}
when SERVER_CONNECTED {
    log local0. \"mode $mode\"
    set mode 2
}
";
    for source in [condition, statement] {
        let result = Analyser::new().analyse(source, "f5-irules");
        let wrong: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code, DiagCode::W210 | DiagCode::W211 | DiagCode::W220))
            .collect();
        assert!(wrong.is_empty(), "{source}\n{wrong:?}");
    }
}
