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

//! Parameter traits read from the original source: authored alias and call reports, formal references, conditions and forwarding.

use super::*;

#[test]
fn param_traits_inferred() {
    crate::install_surfaces();
    // `x` is returned → Passthrough; `y` never read → Unused.
    let ia = build("proc ::f {x y} { return $x }");
    let s = fixture_proc(&ia, "::f").unwrap();
    let x_traits = s.param_traits.get("x").expect("x traits");
    assert!(
        x_traits.contains(&ProcArgTrait::Passthrough),
        "expected Passthrough for x, got {x_traits:?}",
    );
    let y_traits = s.param_traits.get("y").expect("y traits");
    assert!(
        y_traits.contains(&ProcArgTrait::Unused),
        "expected Unused for y, got {y_traits:?}",
    );
}

#[test]
fn call_by_name_param_traits_inferred() {
    crate::install_surfaces();
    // `upvar 1 $n x; set x ...` → n is VarWrite;
    // `upvar 1 $n x; return $x` (read only) → n is VarRead.
    let w = build("proc ::setvar {n v} { upvar 1 $n x\nset x $v }");
    let s = fixture_proc(&w, "::setvar").unwrap();
    let nt = s.param_traits.get("n").expect("n traits");
    assert!(
        nt.contains(&ProcArgTrait::VarWrite),
        "expected VarWrite for n (write through upvar alias), got {nt:?}",
    );

    let r = build("proc ::getvar {n} { upvar 1 $n x\nreturn $x }");
    let s2 = fixture_proc(&r, "::getvar").unwrap();
    let nt2 = s2.param_traits.get("n").expect("n traits");
    assert!(
        nt2.contains(&ProcArgTrait::VarRead) && !nt2.contains(&ProcArgTrait::VarWrite),
        "expected VarRead (not VarWrite) for read-only upvar alias, got {nt2:?}",
    );

    // upvar #0 (global frame, not the caller) → VarRead only, no
    // write-back to the caller's passed variable.
    let g = build("proc ::gw {p} { upvar #0 $p x\nset x 1 }");
    let s3 = fixture_proc(&g, "::gw").unwrap();
    let pt = s3.param_traits.get("p").expect("p traits");
    assert!(
        pt.contains(&ProcArgTrait::VarRead) && !pt.contains(&ProcArgTrait::VarWrite),
        "upvar #0 is not a caller-frame write-back, got {pt:?}",
    );
}

/// `upvar $lvl $a b` has three words after the command, so `$lvl` is the
/// level and `($a, b)` the pair, by the argument-count parity
/// `Tcl_UpvarObjCmd` decides on; the text-sniffing reading took `$lvl`
/// for the other variable and paired `($lvl, $a)`. A computed level is no
/// known frame, so `a` names a variable the alias reads and no write-back
/// is claimed; at level 1 the same pair is the caller's write-back.
#[test]
fn upvar_level_word_is_read_by_argument_parity() {
    crate::install_surfaces();
    let ia = build("proc ::q {lvl a} { upvar $lvl $a b\nset b 1 }");
    let s = fixture_proc(&ia, "::q").unwrap();
    let a = s.param_traits.get("a").expect("a traits");
    assert!(
        a.contains(&ProcArgTrait::VarRead) && !a.contains(&ProcArgTrait::VarWrite),
        "{a:?}"
    );
    assert!(
        s.param_traits.get("lvl").is_none_or(|t| {
            !t.contains(&ProcArgTrait::VarRead) && !t.contains(&ProcArgTrait::VarWrite)
        }),
        "{:?}",
        s.param_traits.get("lvl")
    );
    let ia = build("proc ::q {lvl a} { upvar 1 $a b\nset b 1 }");
    let a = ia
        .procedures
        .get(&fixture_id(&ia.procedures, "::q"))
        .expect("authored fixture body")
        .param_traits
        .get("a")
        .expect("a traits");
    assert!(a.contains(&ProcArgTrait::VarWrite), "{a:?}");
}

#[test]
fn used_in_condition_detected() {
    crate::install_surfaces();
    let ia = build("proc ::f {n} { if {$n > 0} { return 1 } else { return 0 } }");
    let s = fixture_proc(&ia, "::f").unwrap();
    let traits = s.param_traits.get("n").expect("n traits");
    assert!(
        traits.contains(&ProcArgTrait::UsedInCondition),
        "expected UsedInCondition for n, got {traits:?}",
    );
}

#[test]
fn forwarded_to_callee_detected() {
    crate::install_surfaces();
    let ia = build("proc ::helper {v} { return $v }\nproc ::f {x} { ::helper $x }");
    let s = fixture_proc(&ia, "::f").unwrap();
    let traits = s.param_traits.get("x").expect("x traits");
    assert!(
        traits.contains(&ProcArgTrait::ForwardedToCallee),
        "expected ForwardedToCallee for x, got {traits:?}",
    );
}

// Item 264a: the tests below read the private per-body `LocalFacts`
// (`scan_all_procs` through `original_reference_facts`) and the private
// `finalise_param_traits`. They now read the public summary of the authored
// declaration body (`CompilationUnit::with_interprocedural`), whose
// `param_traits` are the finalised traits; raw facts with no summary field
// (`upvar_aliases`, `global_aliases`, `name_params`,
// `param_observations_incomplete`, `param_references`) are dropped.

/// The public summary of the authored declaration body named `name` in the
/// standalone-authored `source`.
fn authored_summary(source: &str, name: Option<&str>) -> ProcSummary {
    let (context, unit) = original_reference_unit(source);
    let id = *unit
        .ir_module
        .facts
        .original_authored_declaration_body_units
        .keys()
        .find(|id| {
            name.is_none_or(|name| {
                let shown = &unit.ir_module.body_units[*id].qualified_name;
                shown == name || shown.trim_start_matches("::") == name.trim_start_matches("::")
            })
        })
        .expect("authored declaration body");
    let profile = unit.ir_module.dialect_profile;
    unit.with_interprocedural(context.commands().facts(), profile)
        .interproc
        .expect("the summaries")
        .procedures
        .remove(&id)
        .expect("the authored body's summary")
}

fn has_trait(summary: &ProcSummary, param: &str, wanted: ProcArgTrait) -> bool {
    summary
        .param_traits
        .get(param)
        .is_some_and(|traits| traits.contains(&wanted))
}

#[test]
fn original_authored_alias_reports_keep_source_formals_frames_and_unknown_debts() {
    crate::install_surfaces();
    let observed = authored_summary("proc p {n v spare} {upvar 1 $n x; set x $v}", None);
    assert!(has_trait(&observed, "n", ProcArgTrait::VarRead));
    assert!(has_trait(&observed, "n", ProcArgTrait::VarWrite));
    assert!(observed.has_unknown_calls);
    assert!(
        observed
            .effect_writes
            .intersects(EffectRegion::UNKNOWN_STATE)
    );
    for body in [
        "upvar #0 $n x; set x 1",
        "upvar 0 $n x; set x 1",
        "upvar 2 $n x; set x 1",
        "upvar $level $n x; set x 1",
        "upvar 1 $n x; unknownCommand; set x 1",
        "upvar 1 $n x; global x; set x 1",
        "if {1} {upvar 1 $n x}; set x 1",
    ] {
        let summary = authored_summary(&format!("proc p {{n level}} {{{body}}}"), None);
        assert!(!has_trait(&summary, "n", ProcArgTrait::VarWrite), "{body}");
    }
    let summary = authored_summary("proc p {n} {upvar 1 $::n x; set x 1}", None);
    assert!(!has_trait(&summary, "n", ProcArgTrait::VarWrite));
    let summary = authored_summary(
        "proc p {n other} {upvar 1 $n x; upvar 1 $other x; set x 1}",
        None,
    );
    assert!(has_trait(&summary, "n", ProcArgTrait::VarRead));
    assert!(!has_trait(&summary, "n", ProcArgTrait::VarWrite));
    assert!(has_trait(&summary, "other", ProcArgTrait::VarWrite));
}

#[test]
fn original_authored_call_reports_keep_actual_source_target_formals_and_debts() {
    crate::install_surfaces();
    let observed = authored_summary(
        "proc ::helper {v} {return $v}\nproc ::f {x spare} {::helper $x}",
        Some("::f"),
    );
    assert!(has_trait(&observed, "x", ProcArgTrait::ForwardedToCallee));
    assert!(observed.has_unknown_calls);
    assert!(
        observed
            .effect_writes
            .intersects(EffectRegion::UNKNOWN_STATE)
    );
    // #2427: an autoload index entry keeps `unknownCommand` unbounded.
    for body in [
        "set ::auto_index(unknownCommand) {source lib.tcl}; unknownCommand; ::helper $x",
        "$name $x",
        "::helper",
    ] {
        let summary = authored_summary(
            &format!("proc ::helper {{v}} {{return $v}}\nproc ::f {{x name}} {{{body}}}"),
            Some("::f"),
        );
        assert!(
            !summary
                .param_traits
                .values()
                .any(|traits| traits.contains(&ProcArgTrait::ForwardedToCallee)),
            "{body}"
        );
    }
}

#[test]
fn conditional_authored_declaration_reports_do_not_close_unused_parameters() {
    crate::install_surfaces();
    let summary = authored_summary(
        "rename $old decl\nproc kept {unused} {return untouched}",
        Some("kept"),
    );
    assert!(!has_trait(&summary, "unused", ProcArgTrait::Unused));
}

#[test]
fn original_formal_reference_traits_keep_actual_body_function_and_cfg_owners() {
    crate::install_surfaces();
    let summary = authored_summary("proc p {used spare} {return $used}", None);
    assert!(has_trait(&summary, "used", ProcArgTrait::Passthrough));
    assert!(has_trait(&summary, "spare", ProcArgTrait::Unused));
}

#[test]
fn original_formal_reference_traits_keep_authored_conditions_and_unknown_obligations() {
    crate::install_surfaces();
    let summary = authored_summary(
        "proc p {n spare} {if {$n > 0} {return ONE} else {return TWO}}",
        None,
    );
    assert!(has_trait(&summary, "n", ProcArgTrait::UsedInCondition));
    let summary = authored_summary(
        "proc p {first other} {if {$first > 0} {return ONE} else {return TWO}}",
        None,
    );
    assert!(has_trait(&summary, "first", ProcArgTrait::UsedInCondition));
    let summary = authored_summary("proc p {used spare} {unknownCommand $used}", None);
    assert!(!has_trait(&summary, "spare", ProcArgTrait::Unused));
}
