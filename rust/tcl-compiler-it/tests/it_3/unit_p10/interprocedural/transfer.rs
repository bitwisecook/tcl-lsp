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
// p10-parent-use
// p10-parent-use
use std::collections::HashMap; // p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::compilation_unit::CompilationUnit;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_registry::value_transfer::BindingKind; // p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_registry::value_transfer::ExistenceOutcome; // p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use

const BIND: ExistenceOutcome = ExistenceOutcome::Bind(BindingKind::Scalar);

/// The unit a release build of `source` makes under the named Tcl release,
/// and the context it was built against.
fn release_unit(
    source: &str,
    environment: &str,
) -> (
    &'static tcl_registry::model::assembly::ContextRegistry,
    CompilationUnit,
) {
    let context = tcl_registry::model::ingress::static_context_for(environment);
    let unit =
        CompilationUnit::build_for_dialect(source, context.commands().facts(), false, environment);
    (context, unit)
}

// Item 264a: the src originals read the crate-private `TransferSummary`
// fields (`TransferSummaries.0`, `params`, `globals`, `completion`). These
// read the public `TransferSummaries::describe`, the Explorer's rendering
// of each parameter's role, the outer places a call may write and how it
// may complete; the expected roles are rendered the same way here. The
// fields `describe` does not show (`evidence`, `effects`, `links`,
// `result`) are not asserted.

/// One parameter's role, as the original assertions stated it.
enum Role {
    Value,
    Unused,
    /// A place one frame up, with the outcomes a call has on it.
    Name(Vec<ExistenceOutcome>),
}

fn name(outcomes: &[ExistenceOutcome]) -> Role {
    Role::Name(outcomes.to_vec())
}

fn outcomes_text(outcomes: &[ExistenceOutcome]) -> String {
    let kind = |kind: BindingKind| match kind {
        BindingKind::Scalar => "scalar",
        BindingKind::Array => "array",
        BindingKind::Either => "scalar or array",
    };
    outcomes
        .iter()
        .map(|outcome| match outcome {
            ExistenceOutcome::Bind(k) => format!("binds a {}", kind(*k)),
            ExistenceOutcome::Unbind => "unbinds".to_owned(),
            ExistenceOutcome::Preserve => "leaves it".to_owned(),
            ExistenceOutcome::MayBind(k) => format!("may bind a {}", kind(*k)),
        })
        .collect::<Vec<_>>()
        .join(" then ")
}

fn roles(roles: &[Role]) -> Vec<String> {
    roles
        .iter()
        .map(|role| match role {
            Role::Value => "value".to_owned(),
            Role::Unused => "unused".to_owned(),
            Role::Name(outcomes) => format!("names a place 1 up, {}", outcomes_text(outcomes)),
        })
        .collect()
}

fn globals(places: &[(&str, ExistenceOutcome)]) -> Option<String> {
    (!places.is_empty()).then(|| {
        places
            .iter()
            .map(|(place, outcome)| format!("{place} {}", outcomes_text(&[*outcome])))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// A procedure's transfer summary as `describe` renders it, split up.
#[derive(Debug)]
struct Described {
    params: Vec<String>,
    globals: Option<String>,
    completes: String,
}

/// Each summarised procedure of `unit`, by qualified name.
fn described(unit: &CompilationUnit) -> HashMap<String, Described> {
    let mut shown = HashMap::new();
    for (id, procedure) in unit.ir_module.procedures.iter() {
        let Some(text) = unit.transfers.describe(id, &procedure.params) else {
            continue;
        };
        let mut parts: Vec<&str> = text.split(" · ").collect();
        let completes = parts
            .pop()
            .and_then(|part| part.strip_prefix("completes: "))
            .expect("a completion part")
            .to_owned();
        let globals = parts
            .last()
            .and_then(|part| part.strip_prefix("globals: "))
            .map(str::to_owned);
        if globals.is_some() {
            parts.pop();
        }
        let params = parts
            .iter()
            .zip(&procedure.params)
            .map(|(part, param)| {
                part.strip_prefix(&format!("{param}: "))
                    .expect("a parameter part")
                    .to_owned()
            })
            .collect();
        assert!(
            shown
                .insert(
                    procedure.qualified_name.clone(),
                    Described {
                        params,
                        globals,
                        completes,
                    },
                )
                .is_none(),
            "authored transfer fixture labels must be unique"
        );
    }
    shown
}

/// The transfer summaries the release build of `source` computes under the
/// named Tcl release.
fn summaries(source: &str, environment: &str) -> HashMap<String, Described> {
    let (_, unit) = release_unit(source, environment);
    described(&unit)
}

const NORMAL_OR_ERROR: &str = "ok or error";

const CALLEES: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n\
        proc reset {name} {upvar 1 $name v; unset v}\n\
        proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc renew {name} {upvar 1 $name x; reset x; bump x}\n\
        proc clear {name} {upvar 1 $name y; bump y; reset y}\n\
        proc maybe {name c} {upvar 1 $name v; if {$c} {set v 1}}\n\
        proc ensure {name} {upvar 1 $name v; if {![info exists v]} {set v 0}}\n\
        proc peek {name} {upvar 1 $name v; return $v}\n";

/// A summary composes its callees' outcomes in the order the body
/// applies them: `twice`'s place is the two `bump` updates, a bind;
/// `reset` then `bump` binds and `bump` then `reset` unbinds. Each
/// procedure's two runs — the place bound on entry, then unbound — tell
/// a may-write (`maybe`) from a write whatever the prior (`ensure`), and
/// a place the body only reads is preserved. The composition is the
/// same under every release: `incr` of an unset variable raises in 8.4
/// and creates it from 8.5, and either way a normal completion leaves
/// the place bound.
#[test]
fn summaries_compose_through_two_callees() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let summaries = summaries(CALLEES, environment);
        let params = |qname: &str| -> &[String] {
            &summaries
                .get(qname)
                .unwrap_or_else(|| panic!("{environment}: {qname} has a summary"))
                .params
        };
        let may = ExistenceOutcome::MayBind(BindingKind::Either);
        assert_eq!(
            params("::bump"),
            roles(&[name(&[BIND]), Role::Value]),
            "{environment}"
        );
        assert_eq!(
            params("::reset"),
            roles(&[name(&[ExistenceOutcome::Unbind])]),
            "{environment}"
        );
        assert_eq!(params("::twice"), roles(&[name(&[BIND])]), "{environment}");
        assert_eq!(params("::renew"), roles(&[name(&[BIND])]), "{environment}");
        assert_eq!(
            params("::clear"),
            roles(&[name(&[ExistenceOutcome::Unbind])]),
            "{environment}"
        );
        assert_eq!(
            params("::maybe"),
            roles(&[name(&[may]), Role::Value]),
            "{environment}"
        );
        assert_eq!(
            params("::ensure"),
            roles(&[name(&[ExistenceOutcome::Bind(BindingKind::Either)])]),
            "{environment}"
        );
        assert_eq!(
            params("::peek"),
            roles(&[name(&[ExistenceOutcome::Preserve])]),
            "{environment}"
        );
        let twice = &summaries["::twice"];
        assert_eq!(twice.completes, NORMAL_OR_ERROR, "{environment}");
        assert!(twice.globals.is_none(), "{environment}");
    }
}

/// A procedure that reaches code the module cannot see, or a frame its
/// summary cannot name, has no summary, and neither has a caller of it.
#[test]
fn a_barrier_has_no_summary() {
    crate::install_surfaces();
    let source = "proc opaque {name} {upvar 1 $name v; mystery; incr v}\n\
            proc far {name} {upvar 2 $name v; incr v}\n\
            proc outer {name} {upvar 1 $name v; opaque v}\n\
            proc global_write {} {set ::counter 5}\n";
    let summaries = summaries(source, "tcl8.6");
    for barrier in ["::opaque", "::far", "::outer"] {
        assert!(!summaries.contains_key(barrier), "{barrier}: {summaries:?}");
    }
    assert_eq!(
        summaries["::global_write"].globals,
        globals(&[("::counter", ExistenceOutcome::MayBind(BindingKind::Either))])
    );
}

/// A `Name` argument naming a place outside the caller's frame — a
/// qualified name, or a local the caller links to a namespace's variable by
/// `upvar #0`, `global` or `variable` — is a write the caller's summary
/// states among its globals: with the callee's outcome where every
/// completion of the caller makes the call, may-bound where only some do,
/// and may-unbound too where the callee may unbind it. A local linked to one
/// of two places names a place the summary cannot, so that caller has no
/// summary. (The private `keeps_to_its_frame` check is dropped.)
#[test]
fn a_name_argument_naming_an_outer_place_is_a_global_write() {
    crate::install_surfaces();
    let source = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n\
            set g 1\n\
            proc c {} {bump ::g; return $::g}\n\
            proc d {} {upvar #0 g x; bump x}\n\
            proc e {} {global g; bump g}\n\
            proc h {c} {if {$c} {bump ::g}}\n\
            proc f {c} {if {$c} {upvar #0 g x} else {upvar #0 k x}; bump x}\n\
            namespace eval ns {variable v 1; proc w {} {variable v; bump v}}\n\
            proc reset {name} {upvar 1 $name v; unset v}\n\
            proc r {} {reset ::q}\n\
            proc s {c} {if {$c} {reset ::q}}\n";
    let summaries = summaries(source, "tcl8.6");
    let may = ExistenceOutcome::MayBind(BindingKind::Either);
    for caller in ["::c", "::d", "::e"] {
        assert_eq!(
            summaries[caller].globals,
            globals(&[("::g", BIND)]),
            "{caller}"
        );
    }
    assert_eq!(summaries["::h"].globals, globals(&[("::g", may)]));
    assert_eq!(summaries["::ns::w"].globals, globals(&[("::ns::v", BIND)]));
    assert_eq!(
        summaries["::r"].globals,
        globals(&[("::q", ExistenceOutcome::Unbind)])
    );
    assert_eq!(
        summaries["::s"].globals,
        globals(&[("::q", ExistenceOutcome::Unbind), ("::q", may)])
    );
    assert!(!summaries.contains_key("::f"));
    assert!(summaries.contains_key("::bump"));
}

/// A release unit summarises each procedure from its body as its own
/// declared frame runs it: a write to a qualified name and one through
/// `global` are may-binds of the global place, a procedure that names no
/// outer place has a summary, and a parameter a body links with `upvar` and
/// then increments is bound. (The private evidence bindings are not
/// asserted.)
#[test]
fn release_units_summarise_their_procedures() {
    crate::install_surfaces();
    let source = "proc g {} {set ::counter 5}\n\
            proc h {} {global k; set k 1}\n\
            proc a {} {set x 0; incr x; return $x}\n\
            proc bump {name} {upvar 1 $name v; incr v}\n\
            proc callee {} {return 1}\n\
            proc caller {} {callee}\n\
            proc user {} {set y 0; bump y}\n";
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let summaries = summaries(source, environment);
        let may = ExistenceOutcome::MayBind(BindingKind::Either);
        assert_eq!(
            summaries["::g"].globals,
            globals(&[("::counter", may)]),
            "{environment}"
        );
        assert_eq!(
            summaries["::h"].globals,
            globals(&[("::k", may)]),
            "{environment}"
        );
        assert!(summaries["::a"].globals.is_none(), "{environment}");
        assert!(summaries["::callee"].globals.is_none(), "{environment}");
        assert!(summaries.contains_key("::caller"), "{environment}");
        assert!(summaries.contains_key("::user"), "{environment}");
        assert_eq!(
            summaries["::bump"].params,
            roles(&[name(&[BIND])]),
            "{environment}"
        );
    }
}

/// A write through a local linked to a caller's place binds the place, and
/// the summary says so; a later `unset` through the link may leave it
/// unbound. tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 print `2 1 1 2 0`
/// for `set n 1; bump n; grow g; drop d; puts "$n [info exists g] $g [info
/// exists d]"`.
#[test]
fn a_write_through_a_caller_link_binds_the_place() {
    crate::install_surfaces();
    let source = "proc bump {name} {upvar 1 $name v; incr v}\n\
            proc grow {name} {upvar 1 $name v; set v 1; lappend v 2}\n\
            proc drop {name} {upvar 1 $name v; set v 1; unset v}\n";
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let summaries = summaries(source, environment);
        assert_eq!(
            summaries["::bump"].params,
            roles(&[name(&[BIND])]),
            "{environment}"
        );
        assert_eq!(
            summaries["::grow"].params,
            roles(&[name(&[BIND])]),
            "{environment}"
        );
        let drop = &summaries["::drop"].params[0];
        assert!(
            drop.starts_with("names a place"),
            "{environment}: drop links its parameter"
        );
        assert!(drop.contains("unbinds"), "{environment}: {drop}");
    }
}

/// A body only reads, may write, or writes whatever it found, the place it
/// links: `peek` preserves it, `maybe` may bind it, `ensure` binds it.
/// `renew` calls `reset`, which the walk enters only from `renew`'s
/// activation, so `reset` is summarised from its body walked again in its
/// declared frame, and `renew`'s summary composes the two callees.
#[test]
fn a_linked_place_is_preserved_may_bound_or_bound_as_the_body_says() {
    crate::install_surfaces();
    let source = "proc bump {name} {upvar 1 $name v; incr v}\n\
            proc reset {name} {upvar 1 $name v; unset v}\n\
            proc renew {name} {upvar 1 $name x; reset x; bump x}\n\
            proc peek {name} {upvar 1 $name v; return $v}\n\
            proc ensure {name} {upvar 1 $name v; if {![info exists v]} {set v 0}}\n\
            proc maybe {name c} {upvar 1 $name v; if {$c} {set v 1}}\n";
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let summaries = summaries(source, environment);
        let params = |qname: &str| -> &[String] {
            &summaries
                .get(qname)
                .unwrap_or_else(|| panic!("{environment}: {qname} has a summary"))
                .params
        };
        assert_eq!(
            params("::peek"),
            roles(&[name(&[ExistenceOutcome::Preserve])]),
            "{environment}"
        );
        assert_eq!(
            params("::maybe"),
            roles(&[
                name(&[ExistenceOutcome::MayBind(BindingKind::Either)]),
                Role::Value
            ]),
            "{environment}"
        );
        assert_eq!(
            params("::ensure"),
            roles(&[name(&[ExistenceOutcome::Bind(BindingKind::Either)])]),
            "{environment}"
        );
        assert!(summaries.contains_key("::reset"), "{environment}");
        assert_eq!(params("::renew"), roles(&[name(&[BIND])]), "{environment}");
    }
}

/// A module that shadows a builtin keeps the summary of every procedure
/// whose body never reaches the shadowed command: `bump` spells no `incr`,
/// so it keeps its own, while `user`, which lowers the rebound `incr` to a
/// typed statement, has none. A rebinding whose subject the scan cannot
/// name may have moved any command, so it keeps the module-wide answer.
#[test]
fn a_shadowed_builtin_keeps_the_summaries_that_never_reach_it() {
    crate::install_surfaces();
    let shadowed = "proc incr {args} {return 0}\n\
            proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
            proc user {} {set x 0; incr x; return $x}\n";
    let computed = "rename $old {}\n\
            proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n";
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let kept = summaries(shadowed, environment);
        assert!(kept.contains_key("::bump"), "{environment}: {kept:?}");
        assert!(!kept.contains_key("::user"), "{environment}: {kept:?}");
        assert!(
            summaries(computed, environment).is_empty(),
            "{environment}: an unnameable subject keeps every summary out"
        );
    }
}

/// A cycle is solved from its procedures never completing, round by round:
/// `up`, which passes its place to itself, settles on a may-write of the
/// place. (The one-round, unsettled half needs the private
/// `ModuleProcedures::with_rounds` and is dropped.)
#[test]
fn a_cycle_that_does_not_converge_is_may_bind() {
    crate::install_surfaces();
    let settled = summaries(
        "proc up {name n} {upvar 1 $name v; if {$n > 0} {incr v; up v [expr {$n - 1}]}}\n",
        "tcl8.6",
    );
    let summary = &settled["::up"];
    assert_eq!(
        summary.params,
        roles(&[
            name(&[ExistenceOutcome::MayBind(BindingKind::Either)]),
            Role::Value
        ]),
        "`up` settles"
    );
    assert_eq!(summary.completes, NORMAL_OR_ERROR);
}

#[test]
fn transfer_unused_formals_use_actual_variable_roots_and_metadata() {
    crate::install_surfaces();
    // naming.interprocedural.original-transfer-summary-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-transfer-summary-source-context.md
    // Conditional SSA use inventory, not native frame or replacement proof.
    let result = summaries(
        "proc p {{a b} {$tag} é unused} {return \"${a b}${$tag}${é}\"}",
        "tcl8.6",
    );
    assert_eq!(
        result["::p"].params,
        roles(&[Role::Value, Role::Value, Role::Value, Role::Unused])
    );
    let array = summaries("proc p {a(k)} {return 1}", "tcl8.6");
    assert!(
        !array.contains_key("::p"),
        "formal syntax supplies no scalar activation closure"
    );
}
