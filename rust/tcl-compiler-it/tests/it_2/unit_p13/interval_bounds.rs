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

//! Moved from `tcl-compiler/src/interval_bounds/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;

/// The `op` of every W233 divide-by-zero finding for `src`'s top level.
fn divzero(src: &str) -> Vec<&'static str> {
    use tcl_compiler::compilation_unit::CompilationUnit;
    let context = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let profile = context.commands().profile().expect("actual C9 profile");
    let cu = CompilationUnit::build_for_profile(src, context.commands().facts(), false, profile);
    let fu = &cu.top_level;
    tcl_compiler::interval_bounds::find_divide_by_zero_with(
        &fu.cfg,
        &fu.ssa,
        (&fu.sccp, &fu.types),
        &fu.sccp.executable_blocks,
        tcl_dialect::NumberSyntax::of_profile(Some(profile)),
        profile.grammar,
    )
    .iter()
    .map(|d| d.op)
    .collect()
}

fn bounds(src: &str) -> Vec<(String, String)> {
    bounds_for(src, "tcl8.6")
}

fn bounds_for(src: &str, dialect: &str) -> Vec<(String, String)> {
    let mut a = Analyser::new();
    a.analyse(src, dialect)
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "W230" | "W231" | "W232"))
        .map(|d| (d.code.to_string(), d.message.clone()))
        .collect()
}

#[test]
fn append_slot_bounds_follow_each_c_runtime_release() {
    crate::install_surfaces();
    let source = "proc f {} {set l {a}; set i 1; lset l $i b}";
    for (dialect, expected) in [
        ("tcl8.4", 1),
        ("tcl8.5", 1),
        ("tcl8.6", 0),
        ("tcl9.0", 0),
        ("tcl9.1", 0),
    ] {
        let diagnostics = Analyser::new().analyse(source, dialect).diagnostics;
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code.as_str() == "W231")
                .count(),
            expected,
            "{dialect}: {diagnostics:?}"
        );
    }
}

#[test]
fn bounds_follow_live_command_identity_and_literal_body_quoting() {
    crate::install_surfaces();
    assert_eq!(
        bounds(
            "proc lindex {args} {return custom}; proc f {} {set l {a b}; set i 9; return [lindex $l $i]}"
        ),
        [] as [(String, String); 0]
    );
    assert_eq!(
        bounds("proc f {} {set l {a b}; set i 9; puts {[lindex $l $i]}"),
        [] as [(String, String); 0]
    );
    let renamed =
        bounds("rename lindex pick; proc f {} {set l {a b}; set i 9; return [pick $l $i]}");
    assert_eq!(renamed.len(), 1, "{renamed:?}");
    let prefixed =
        bounds("interp alias {} pick {} lindex {a b}; proc f {} {set i 9; return [pick $i]}");
    assert_eq!(prefixed.len(), 1, "{prefixed:?}");
}

#[test]
fn divisor_ranges_keep_literal_sigils_and_array_elements_separate() {
    crate::install_surfaces();
    assert_eq!(divzero("set {$d} 0; set d 3; expr {1 / ${$d}}"), vec!["/"]);
    assert_eq!(
        divzero("set {$d} 3; set d 0; expr {1 / ${$d}}"),
        [] as [&str; 0]
    );
    // A root and another element cannot donate a zero divisor range.
    assert_eq!(
        divzero("set a(k) 3; set a(j) 0; expr {1 / $a(k)}"),
        [] as [&str; 0]
    );
}

#[test]
fn dynamic_bounds_silent_when_not_provable() {
    crate::install_surfaces();
    // In-range index — no diagnostic.
    assert_eq!(
        bounds("proc f {} { set s \"hello\"\n set i 2\n return [string index $s $i] }").len(),
        0
    );
    // Unknown string + unknown index (both params) — not provable.
    assert_eq!(
        bounds("proc f {s i} { return [string index $s $i] }"),
        [] as [(std::string::String, std::string::String); 0]
    );
    // The legal append slot (`index == length`) for `lset` is silent.
    assert_eq!(
        bounds("proc f {v} { set l {a b c}\n set j 3\n lset l $j $v }"),
        [] as [(std::string::String, std::string::String); 0]
    );
}

#[test]
fn entered_operand_divisions_survive_parent_failure_and_respect_reachability() {
    crate::install_surfaces();
    for (source, expected) in [
        ("return [expr {1 / 0}]", 1),
        ("set d 0; return [expr {1 / $d}]", 1),
        ("error STOP; return [expr {1 / 0}]", 0),
        ("return [error STOP] [expr {1 / 0}]", 0),
        ("return {[expr {1 / 0}]}", 0),
        (
            "rename expr saved; proc expr args {return CUSTOM}; return [expr {1 / 0}]",
            0,
        ),
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            result
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code.as_str() == "W233")
                .count(),
            expected,
            "{source}: {:?}",
            result.diagnostics,
        );
    }
    assert!(
        !Analyser::new()
            .analyse("return [expr {1 / 0o0}]", "tcl8.4")
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_str() == "W233")
    );
    assert!(
        Analyser::new()
            .analyse("return [expr {1 / 0o0}]", "tcl9.1")
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_str() == "W233")
    );
}

#[test]
fn lset_after_length_growing_op_is_silent() {
    crate::install_surfaces();
    // (false-positive fix): a length-*growing* def
    // (`lappend`) in the loop body makes the list length unknown at the
    // `lset`, so no bound can be proven. The pre-loop length of 3 must NOT
    // be trusted — `lset l 5` is the legal append slot after two lappends.
    assert_eq!(
        bounds("proc f {v} { set l {a b c}\n foreach i {1} { lappend l x y\n lset l 5 $v }\n}",)
            .len(),
        0,
        "a length-growing op in the loop must poison the length, not trust the pre-loop value",
    );
    // `concat`/reassignment in the loop is equally opaque — no false W231.
    assert_eq!(
            bounds(
                "proc f {v} { set l {a b c}\n foreach i {1} { set l [concat $l x y z]\n lset l 5 $v }\n}",
            ).len(), 0,
        );
}

#[test]
fn lset_append_updates_following_length_without_an_old_length_warning() {
    crate::install_surfaces();
    assert_eq!(
        bounds("proc f {} {set l {a}; lset l 1 b; set i 1; return [lindex $l $i]}"),
        [] as [(String, String); 0]
    );
    let past = bounds("proc f {} {set l {a}; lset l 1 b; set i 2; return [lindex $l $i]}");
    assert_eq!(past.len(), 1, "{past:?}");
}

/// The index `$j` is the list's length: an append from 8.6, a raise on
/// tclsh 8.4.20 and 8.5.19; a document naming no release is not told.
#[test]
fn lset_index_at_the_length_follows_the_release() {
    crate::install_surfaces();
    let src = "proc f {v} { set l {a b c}\n set j 3\n lset l $j $v }";
    for dialect in ["tcl8.4", "tcl8.5"] {
        let v = bounds_for(src, dialect);
        assert_eq!(v.len(), 1, "{dialect}: {v:?}");
        assert_eq!(v[0].0, "W231");
        assert!(v[0].1.contains("past the end (3)"), "{v:?}");
    }
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1", "tcl"] {
        assert!(bounds_for(src, dialect).is_empty(), "{dialect}");
    }
    let past = "proc f {v} { set l {a b c}\n set j 4\n lset l $j $v }";
    for dialect in ["tcl8.4", "tcl8.6", "tcl"] {
        assert_eq!(bounds_for(past, dialect).len(), 1, "{dialect}");
    }
}

#[test]
fn lset_loop_counter_past_append_fires_w231() {
    crate::install_surfaces();
    // `$j ∈ [4, 8]` against a length-3 list — the interval domain proves
    // every iteration is past the append slot.  The list length is
    // recovered through the loop-header phi `lset` induces.
    let v = bounds(
        "proc f {v} {\n    set l {a b c}\n    for {set j 4} {$j < 9} {incr j} { lset l $j $v }\n}\n",
    );
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].0, "W231");
    assert!(v[0].1.contains("$j"), "{v:?}");
}

#[test]
fn lset_preserves_length_through_linear_chain_fires_w231() {
    crate::install_surfaces();
    // (precision gain): a length-preserving `lset` is now
    // seen through to its input, so the length survives a linear `lset`
    // chain. `lset l 99` on the (still length-3) list is a real Tcl error
    // ("list index out of range") — W231 correctly fires.
    let v = bounds("proc f {v w} { set l {a b c}\n lset l 0 $v\n set j 99\n lset l $j $w }");
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].0, "W231");
}

#[test]
fn nonzero_or_guarded_divisor_is_clean() {
    crate::install_surfaces();
    // A non-zero divisor: no finding.
    assert_eq!(divzero("set d 3\nset x [expr {1 / $d}]"), [] as [&str; 0]);
    // Guarded by `$d != 0`: SCCP marks the division block unreachable.
    assert_eq!(
        divzero("set d 0\nif {$d != 0} { expr {1 / $d} }"),
        [] as [&str; 0]
    );
    // No division at all.
    assert_eq!(divzero("set x 1\nset y 2"), [] as [&str; 0]);
}

#[test]
fn provably_zero_divisor_fires_w233() {
    crate::install_surfaces();
    // `$d` is the SCCP/interval constant 0 → `1 / $d` is a runtime error.
    assert_eq!(divzero("set d 0\nset x [expr {1 / $d}]"), vec!["/"]);
    assert_eq!(divzero("set d 0\nexpr {1 / $d}"), vec!["/"]);
    assert_eq!(divzero("set d 0\nexpr {5 % $d}"), vec!["%"]);
}

#[test]
fn string_index_const_var_past_end_fires_w232() {
    crate::install_surfaces();
    // `$i` is the SCCP constant 10 against a 5-char string — past end.
    let source =
        "proc f {} {\n    set s \"hello\"\n    set i 10\n    return [string index $s $i]\n}\n";
    let result = bounds(source);
    assert_eq!(
        result.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(),
        vec!["W232"]
    );
    // `$i == length` is also out of range for `string index`.
    assert_eq!(
        bounds("proc f {} { set s \"hello\"\n set i 5\n return [string index $s $i] }").len(),
        1
    );
}
