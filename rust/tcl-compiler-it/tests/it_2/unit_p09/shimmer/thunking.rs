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
pub(crate) use tcl_compiler::shimmer::thunking::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction};
        pub use tcl_compiler::ir::Statement;
        pub use tcl_compiler::sccp::cfg_order;
        pub use tcl_compiler::shimmer::graph::loop_body_blocks;
        pub use tcl_compiler::shimmer::span::def_range_map;
        pub use tcl_compiler::shimmer::thunking::*;
        pub use tcl_compiler::shimmer::{ThunkingWarning, type_name};
        pub use tcl_compiler::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
        pub use tcl_compiler::types::{TypeKind, TypeLattice, TypeShape};
        pub use tcl_core_types::DiagCode;
        pub use tcl_lexer::Span;
        pub use tcl_registry::TclType;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    /// The shipped catalogue projected for Tcl 8.6, the release these
    /// fixtures analyse.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    /// A loop variable that is always Int — no thunking.
    #[test]
    fn no_thunking_for_uniform_int_loop_variable() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "for {set i 0} {$i < 10} {incr i} { set x 1 }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "unexpected thunking warnings: {w:?}");
    }

    /// Sibling (non-nested) loops that each set the same var to a different
    /// but per-loop-monomorphic type must not be reported as oscillating.
    #[test]
    fn no_s102_for_sibling_loops_with_different_types() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {items} { foreach a $items { set x \"value\" }\n \
             foreach b $items { set x [list 1 2] } }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "sibling loops must not thunk: {w:?}");
    }

    /// The empty-accumulator promotion (`set r {}; foreach … {lappend r …}`)
    /// is a one-time STRING→LIST stabilisation, not per-iteration oscillation.
    #[test]
    fn no_s102_for_empty_accumulator_promotion() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {} { set r {}\n foreach x {1 2 3} { lappend r $x }\n return [llength $r] }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "accumulator promotion must not thunk: {w:?}");
    }

    /// TP: intra-iteration oscillation — the body converts list→string
    /// within each pass (`lappend acc …; set acc "$acc,"`), so the header
    /// phi sees a consistent string yet every iteration pays both
    /// conversions.  The `Shimmered`-header gate alone does not catch it.
    #[test]
    fn s102_for_intra_iteration_oscillation() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc g {items} { set acc \"\"\n foreach x $items { lappend acc $x\n set acc \"$acc,\" }\n return $acc }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 1, "intra-iteration oscillation must thunk: {w:?}");
        assert_eq!(w[0].variable, "acc");
        assert_eq!(w[0].code, tcl_core_types::DiagCode::S102);
    }

    /// FP guard: a variable reset from independent literals of different
    /// types each pass (never reading its own prior value) has no
    /// prior-pass value to reinterpret — the intra-iteration path must not
    /// fire without self-reference.
    #[test]
    fn no_intra_iteration_s102_for_fresh_per_pass_variable() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc h {items c} { foreach x $items { if {$c} { set v 1 } else { set v \"s\" }\n puts $v } }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "fresh-per-pass variable must not thunk: {w:?}");
    }

    /// TN: a self-referential accumulator held at ONE intrep throughout
    /// (`set n [expr {$n + 1}]`) — a single body type is not oscillation.
    #[test]
    fn no_intra_iteration_s102_for_uniform_self_reference() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc k {items} { set n 0\n foreach x $items { set n [expr {$n + 1}] }\n return $n }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "uniform self-reference must not thunk: {w:?}");
    }

    /// Empty source: no thunking warnings and no panic.
    #[test]
    fn thunking_empty_source() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for("", &registry(), false);
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w, [] as [tcl_compiler::shimmer::ThunkingWarning; 0]);
    }

    /// A while loop with no variables — no thunking.
    #[test]
    fn no_thunking_for_no_loop_variables() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for("while {1} { puts \"hello\" }", &registry(), false);
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "unexpected thunking: {w:?}");
    }

    /// A loop body that produces ≥2 distinct intrep types in one iteration
    /// (`set x "s"; set x [list 1]` — STRING then LIST) genuinely re-thunks
    /// every pass and fires S102.  (A *one-time* promotion — `set x 0; while …
    /// { set x "hello" }`, where x stabilises at STRING after the first pass —
    /// is suppressed; see the sibling/accumulator tests.)
    #[test]
    fn thunking_detected_for_two_type_loop_body() {
        crate::install_surfaces();
        // Non-constant condition so SCCP keeps both edges executable.
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x 0\n while {$n} { set x \"s\"\n set x [list 1] }\n return $x }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        let has_thunking = w
            .iter()
            .any(|tw| tw.variable == "x" && tw.code == DiagCode::S102);
        assert!(
            has_thunking,
            "expected S102 thunking for 'x' with a two-type loop body, got: {w:?}"
        );
    }

    /// The warning's primary span must anchor inside the loop body (on the
    /// statement that actually produces the surprising type), not on the
    /// pre-loop initialiser — the textually-first def is almost never where
    /// the developer needs to look.
    #[test]
    fn span_anchors_inside_loop_not_pre_loop_initialiser() {
        crate::install_surfaces();
        let src = "proc f {} { set x 0\n while {1} { set x [expr {$x + 1}]\n \
                    set x [string range $x 0 end] } }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 1, "expected exactly one S102 warning: {w:?}");
        let while_pos = u32::try_from(src.find("while").unwrap()).unwrap();
        assert!(
            w[0].span.start() > while_pos,
            "S102 span should anchor inside the loop body (after offset {while_pos}), got {:?}",
            w[0].span
        );
    }

    /// A variable that reads its own prior value in one loop-body branch and
    /// is reset to an unrelated type in the other (`if {...} {set x [string
    /// range $x 0 end]} else {set x [list 1 2]}`) genuinely oscillates: the
    /// direct loop-internal predecessor into the header phi is itself a
    /// SHIMMERED merge (not a single KNOWN type, since it is the join of the
    /// two branches), which the self-reference check must still recognise as
    /// body evidence.
    #[test]
    fn thunking_detected_for_self_referential_branchy_oscillation() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x \"seed\"\n while {$n} { \
             if {$n % 2} { set x [string range $x 0 end] } else { set x [list 1 2] }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "expected S102 for the self-referential branchy oscillation, got: {w:?}"
        );
    }

    /// Control for the above: when NEITHER branch reads `$x` (both assign
    /// unrelated fresh literals), the variable is not self-referential — it
    /// creates a new, unrelated value each pass with nothing to reinterpret,
    /// so it must NOT be reported as thunking even though the header phi is
    /// still SHIMMERED and the direct predecessor is still a merge.
    #[test]
    fn no_s102_for_non_self_referential_branchy_reset() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x \"seed\"\n while {$n} { \
             if {$n % 2} { set x \"value\" } else { set x [list 1 2] }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(
            w.len(),
            0,
            "non-self-referential branchy reset must not thunk: {w:?}"
        );
    }

    /// Two array elements that are each individually type-stable but differ
    /// from each other must not be reported as one variable oscillating: they
    /// are independent runtime slots, not the same value shimmering back and
    /// forth. The same element genuinely oscillating still fires.
    #[test]
    fn no_s102_for_array_element_conflation() {
        crate::install_surfaces();
        // Independent elements: `arr(a)` holds ints, `arr(b)` strings — with
        // per-element SSA symbols neither oscillates, so no S102.
        let cu = CompilationUnit::build_for(
            "proc f {} { set arr(a) 0\n while {1} { \
             set arr(a) [expr {$arr(a) + 1}]\n set arr(b) [string range x 0 end] } }",
            &registry(),
            false,
        );
        assert!(cu.function("::f").is_some());
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(
            w.len(),
            0,
            "independent array elements must not merge into an S102 report: {w:?}"
        );
        // The SAME element oscillating int ↔ string every iteration is a
        // genuine per-element re-thunk, and the per-key symbol shows it.
        let cu = CompilationUnit::build_for(
            "proc f {} { set arr(x) 0\n while {1} { \
             set arr(x) [expr {$arr(x) + 1}]\n set arr(x) [string range $arr(x) 0 end] } }",
            &registry(),
            false,
        );
        assert!(cu.function("::f").is_some());
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert!(
            w.iter().any(|w| w.variable == "arr(x)"),
            "the same element oscillating every iteration is a real S102: {w:?}"
        );
    }

    /// A `trace add variable … write …` callback can rewrite a variable's
    /// value (and therefore its intrep) immediately after any assignment —
    /// so a `set`-only view of a traced variable's literal types must not
    /// report S102: [`tcl_compiler::type_infer::propagate_types`] forces every def
    /// of a traced name to OVERDEFINED via the shared
    /// [`tcl_compiler::var_observability::ModuleVariableTraces`] fact, the same one
    /// [`tcl_compiler::sccp::sccp`] already consumes for its own lattice.
    #[test]
    fn no_s102_for_traced_variable() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {} { trace add variable x write {apply {{n1 n2 op} {}}}\n set x 0\n \
             while {1} { set x [expr {$x + 1}]\n set x [string range $x 0 end] } }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert_eq!(w.len(), 0, "traced variable must not thunk: {w:?}");
    }

    /// A self-referential loop whose body-exit is `SHIMMERED(Numeric, String)`
    /// merging with an `Int` loop entry. `type_join`'s numeric refinement
    /// keeps `Known(Int) ⊔ SHIMMERED(Numeric, String)` shimmered rather than
    /// degrading it to OVERDEFINED, so the header phi carries the oscillation
    /// and S102 fires.
    #[test]
    fn thunking_detected_for_numeric_shimmer_masked_by_int_entry() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x 0\n \
             while {$n > 0} { if {$n % 2} { set x [expr {$x + $n}] } else { set x \"s$x\" }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "numeric/string oscillation seeded by an Int entry must fire S102: {w:?}"
        );
    }

    /// TP control for `no_s102_for_traced_variable`: the identical loop shape,
    /// untraced, must still fire — the trace check must not blanket-silence
    /// S102.
    #[test]
    fn thunking_still_fires_for_untraced_control() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "proc f {} { set x 0\n \
             while {1} { set x [expr {$x + 1}]\n set x [string range $x 0 end] } }",
            &registry(),
            false,
        );
        let w = tcl_compiler::shimmer::find_thunking_warnings_for_cu(&cu, &registry());
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "untraced control must still fire S102: {w:?}"
        );
    }
}
