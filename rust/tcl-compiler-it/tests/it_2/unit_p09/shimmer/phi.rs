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

#[allow(unused_imports)]
pub(crate) use tcl_compiler::shimmer::phi::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction};
        pub use tcl_compiler::sccp::{SccpResult, cfg_order};
        pub use tcl_compiler::shimmer::phi::*;
        pub use tcl_compiler::shimmer::span::def_range_map;
        pub use tcl_compiler::shimmer::{ShimmerWarning, type_name};
        pub use tcl_compiler::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
        pub use tcl_compiler::types::{TypeKind, TypeLattice, TypeShape};
        pub use tcl_core_types::DiagCode;
        pub use tcl_registry::TclType;
        pub use tcl_registry::value_transfer::Existence;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    /// The shipped catalogue projected for Tcl 8.6, the release these
    /// fixtures analyse.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    /// The merge-point (`<phi>`) shimmers of the whole shimmer pass.
    fn phi_shimmers(cu: &CompilationUnit) -> Vec<tcl_compiler::shimmer::ShimmerWarning> {
        tcl_compiler::shimmer::find_shimmer_warnings_for_cu(cu, &registry())
            .into_iter()
            .filter(|warning| warning.command == "<phi>")
            .collect()
    }

    /// Two branches both assign Int literals — phi has uniform type, no shimmer.
    #[test]
    fn no_phi_shimmer_for_uniform_int_type() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "if {1} { set x 1 } else { set x 2 }\nincr x",
            &registry(),
            false,
        );
        let warnings = phi_shimmers(&cu);
        // Both 1 and 2 are Int — no Shimmered phi expected.
        for w in &warnings {
            if w.command == "<phi>" {
                assert!(
                    !(w.from_type == tcl_registry::TclType::Int
                        && w.to_type == tcl_registry::TclType::Int),
                    "spurious Int/Int phi shimmer: {w:?}"
                );
            }
        }
    }

    /// The empty-accumulator promotion (`set r {}`; `foreach … {lappend r …}`)
    /// is a one-time STRING→LIST stabilisation, not a per-use shimmer — no S101.
    #[test]
    fn no_phi_shimmer_for_empty_accumulator() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {} { set r {}\n foreach x {1 2 3} { lappend r $x }\n return [llength $r] }",
            &registry(),
            false,
        );
        let warnings = phi_shimmers(&cu);
        assert!(
            !warnings.iter().any(|w| w.variable == "r"),
            "accumulator must not phi-shimmer: {warnings:?}"
        );
    }

    /// API smoke-test: function runs on empty source without panicking.
    #[test]
    fn phi_shimmers_empty_source() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for("", &registry(), false);
        let _ = phi_shimmers(&cu);
    }

    /// Array elements collapse onto one SSA symbol, so a phi over `arr` merges
    /// whatever different elements each branch last wrote — not one variable's
    /// own two intreps (FP-SH-13). `if {$c} {set arr(n) 5} else {set arr(s)
    /// "hi"}` must not phi-shimmer `arr`.
    #[test]
    fn no_phi_shimmer_for_array_element_conflation() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {c} { if {$c} { set arr(n) 5 } else { set arr(s) \"hi\" }\n \
             return [string length $arr(n)] }",
            &registry(),
            false,
        );
        let warnings = phi_shimmers(&cu);
        assert!(
            !warnings.iter().any(|w| w.variable == "arr"),
            "array-element conflation must not phi-shimmer: {warnings:?}"
        );
    }

    /// TP control: a plain scalar Int/String merge still phi-shimmers — the
    /// array guard must not blanket-silence the phi pass.
    #[test]
    fn phi_shimmer_still_fires_for_scalar_control() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set cond [gets stdin]\nif {$cond} { set y 1 } else { set y \"hi\" }\nputs $y",
            &registry(),
            false,
        );
        let warnings = phi_shimmers(&cu);
        assert!(
            warnings.iter().any(|w| w.variable == "y"),
            "plain scalar merge must still phi-shimmer: {warnings:?}"
        );
    }

    /// TP (range precision): an in-loop S101 merge anchors on the loop-body
    /// statement that produced one of the merging types, not on the pre-loop
    /// initialiser (`set v 5` above the loop) — mirroring the S102 thunking
    /// pass's `per_loop_type_span` preference.
    #[test]
    fn phi_shimmer_in_loop_anchors_on_in_loop_def() {
        crate::install_surfaces();
        let src = "set v 5\nforeach x {a b c} {\n  puts $v\n  if {$x eq \"b\"} { set v \"s\" } \
                   else { set v 7 }\n}\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let warnings = phi_shimmers(&cu);
        let w = warnings
            .iter()
            .find(|w| w.variable == "v" && w.in_loop)
            .unwrap_or_else(|| panic!("expected in-loop phi shimmer for v: {warnings:?}"));
        let loop_start = src.find("foreach").unwrap();
        assert!(
            (w.span.start() as usize) >= loop_start,
            "S101 must anchor inside the loop (>= {loop_start}), got {:?} \
             (pre-loop initialiser anchor)",
            w.span
        );
        // Precisely: one of the two in-loop `set v …` statements.
        let set_s = src.find("set v \"s\"").unwrap();
        let set_7 = src.find("set v 7").unwrap();
        assert!(
            (w.span.start() as usize) == set_s || (w.span.start() as usize) == set_7,
            "anchor must be an in-loop def of the merging type, got {:?}",
            w.span
        );
    }

    /// FP guard: the in-loop preference must not disturb the out-of-loop
    /// S100 merge anchor (no loop, no in-loop defs — the phi heuristic
    /// stays).
    #[test]
    fn phi_shimmer_out_of_loop_anchor_unchanged() {
        crate::install_surfaces();
        let src = "set cond [gets stdin]\nif {$cond} { set x 1 } else { set x \"hi\" }\nputs $x";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let warnings = phi_shimmers(&cu);
        let w = warnings
            .iter()
            .find(|w| w.variable == "x")
            .unwrap_or_else(|| panic!("expected phi shimmer for x: {warnings:?}"));
        // The earliest incoming def is `set x 1` — the existing anchor.
        let expected = src.find("set x 1").unwrap();
        assert_eq!(
            w.span.start() as usize,
            expected,
            "out-of-loop anchor must stay on the earliest incoming def"
        );
    }

    /// An if/else that assigns Int on one branch and String on the other
    /// produces an S100 warning at the phi merge point — the conversion is
    /// one-time (the merge is not inside a loop), so the code is S100, not
    /// the per-iteration S101.
    #[test]
    fn phi_shimmer_emitted_for_int_string_merge() {
        crate::install_surfaces();
        // Use [gets stdin] for the condition so SCCP cannot fold the branch;
        // both arms remain executable, and the phi merges Int and String.
        let cu = CompilationUnit::build_for(
            "set cond [gets stdin]\nif {$cond} { set x 1 } else { set x \"hello\" }\nputs $x",
            &registry(),
            false,
        );
        let warnings = phi_shimmers(&cu);
        let merge = warnings.iter().find(|w| w.variable == "x");
        assert!(
            merge.is_some(),
            "expected a phi shimmer for Int/String merge of 'x', got: {warnings:?}"
        );
        let merge = merge.unwrap();
        assert_eq!(merge.code, DiagCode::S100, "out-of-loop merge must be S100");
        assert!(!merge.in_loop);
    }

    /// The merge-point shimmers `source`'s procedure `::p` reports for `x`,
    /// through the whole shimmer pass.
    fn shimmers_of_x(source: &str) -> Vec<ShimmerWarning> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        tcl_compiler::shimmer::find_shimmer_warnings_for_cu(&cu, &registry())
            .into_iter()
            .filter(|w| w.variable == "x" && matches!(w.code, DiagCode::S100 | DiagCode::S101))
            .collect()
    }

    /// An arm that unsets the variable brings no representation to the
    /// merge (#2133): `set x 1; if {$c} {unset x}; puts $x` merges one
    /// intrep, the int, so no S100 — the kill is typed the lattice's bottom
    /// and its arm is unbound — and the read after the merge keeps its
    /// W210.
    #[test]
    fn s100_ignores_an_unset_arm() {
        crate::install_surfaces();
        let source = "proc p {c} {\n    set x 1\n    if {$c} {unset x}\n    puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        assert!(shimmers.is_empty(), "{shimmers:?}");
        let reported = tcl_compiler::analyser::Analyser::new()
            .analyse(source, "tcl8.6")
            .diagnostics;
        assert!(
            reported
                .iter()
                .any(|d| d.code == DiagCode::W210 && d.message.contains("'x'")),
            "{reported:?}"
        );
    }

    /// Dropping the unbound arm leaves the bound ones to merge: a three-way
    /// `switch` whose arms set `x` to 1, set it to "hi" and unset it still
    /// reports S100 for the int and the string.
    #[test]
    fn s100_still_fires_between_the_bound_arms_of_a_three_way_switch() {
        crate::install_surfaces();
        let source = "proc p {v} {\n    switch -- $v {\n        a {set x 1}\n        \
                      b {set x \"hi\"}\n        default {unset -nocomplain x}\n    }\n    \
                      puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        let [merge] = shimmers.as_slice() else {
            panic!("one merge shimmer for x: {shimmers:?}");
        };
        assert_eq!(merge.code, DiagCode::S100);
        let mut merged = [merge.from_type, merge.to_type];
        merged.sort_by_key(|t| format!("{t:?}"));
        assert_eq!(merged, [TclType::Int, TclType::String]);
    }
}
