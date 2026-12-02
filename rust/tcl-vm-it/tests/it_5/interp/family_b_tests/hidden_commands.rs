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

//! Hidden and imported procedures across a change of release, and the
//! standard channels across a change of profile.

use super::*;
use std::cell::RefCell;

#[test]
fn only_a_changed_root_profile_reestablishes_standard_channel_defaults() {
    crate::install_surfaces();
    let mut vm = compiled_vm();
    let v90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let v86 = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    vm.set_dialect_profile(v90);

    assert_eq!(
        eval_value(
            &mut vm,
            "fconfigure stdout -encoding ascii -translation crlf -profile replace; \
                 list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
        ),
        "ascii crlf replace"
    );

    vm.set_dialect_profile(v90);
    assert_eq!(
        eval_value(
            &mut vm,
            "list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
        ),
        "ascii crlf replace",
        "re-pinning the root to the same profile reset live channel state"
    );

    eval_value(&mut vm, "interp create child");
    assert!(vm.set_child_dialect_profile("child", v86));
    assert_eq!(
        eval_value(
            &mut vm,
            "list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
        ),
        "ascii crlf replace",
        "pinning a child profile reset the VM-wide standard channel"
    );

    vm.set_dialect_profile(v86);
    assert_eq!(
        eval_value(&mut vm, "fconfigure stdout -translation"),
        "lf",
        "changing the root profile did not establish release defaults"
    );
}

/// In the interpreter `path` (`{}` for this one): define `p`, hide it as
/// `held` and define a visible replacement under 8.5, then select 8.6.
fn prepare_stale_hidden_proc(vm: &mut Vm, path: &str) {
    select(vm, path, "tcl8.5");
    eval_value(
        vm,
        &format!("interp eval {path} {{proc p {{}} {{ return hidden }}}}"),
    );
    eval_value(vm, &format!("interp hide {path} p held"));
    eval_value(
        vm,
        &format!("interp eval {path} {{proc p {{}} {{ return replacement }}}}"),
    );
    select(vm, path, "tcl8.6");
}

fn select(vm: &mut Vm, path: &str, name: &str) {
    if path == "{}" {
        select_release(vm, name);
    } else {
        select_child_release(vm, path, name);
    }
}

/// As [`prepare_stale_hidden_proc`], with an enter trace on the hidden
/// procedure that deletes it and defines the replacement.
fn prepare_trace_deleted_hidden_proc(vm: &mut Vm, path: &str) {
    select(vm, path, "tcl8.5");
    eval_value(
        vm,
        &format!(
            "interp eval {path} {{proc p {{}} {{ return hidden }}; \
             proc replace args {{ rename p {{}}; interp expose {{}} held p; rename p {{}}; proc p {{}} {{ return replacement }} }}; \
             trace add execution p enter replace}}"
        ),
    );
    eval_value(vm, &format!("interp hide {path} p held"));
    eval_value(
        vm,
        &format!("interp eval {path} {{proc p {{}} {{ return initial }}}}"),
    );
    select(vm, path, "tcl8.6");
}

#[test]
fn refreshed_hidden_proc_stays_hidden_and_preserves_visible_replacement() {
    crate::install_surfaces();
    let mut vm = release_vm(tcl_dialect::TclVersion::V8_6);
    prepare_stale_hidden_proc(&mut vm, "{}");
    assert_eq!(eval_value(&mut vm, "interp invokehidden {} held"), "hidden");
    assert_eq!(eval_value(&mut vm, "p"), "replacement");
    assert_eq!(eval_value(&mut vm, "interp hidden {}"), "held");

    eval_value(&mut vm, "interp create child");
    prepare_stale_hidden_proc(&mut vm, "child");
    assert_eq!(
        eval_value(&mut vm, "interp invokehidden child held"),
        "hidden"
    );
    assert_eq!(eval_value(&mut vm, "child eval p"), "replacement");

    select_child_release(&mut vm, "child", "tcl8.5");
    assert_eq!(eval_value(&mut vm, "child invokehidden held"), "hidden");
    assert_eq!(eval_value(&mut vm, "child eval p"), "replacement");
    assert_eq!(eval_value(&mut vm, "interp hidden child"), "held");
}

#[test]
fn trace_deleted_hidden_refresh_never_resurrects_or_overwrites_replacement() {
    crate::install_surfaces();
    let mut vm = release_vm(tcl_dialect::TclVersion::V8_6);
    prepare_trace_deleted_hidden_proc(&mut vm, "{}");
    let deleted = "1 {attempt to invoke a deleted command}";
    assert_eq!(
        eval_value(&mut vm, "list [catch {interp invokehidden {} held} r] $r"),
        deleted
    );
    assert_eq!(eval_value(&mut vm, "p"), "replacement");
    assert_eq!(eval_value(&mut vm, "interp hidden {}"), "");

    for (child, invoke) in [
        ("a", "interp invokehidden a held"),
        ("b", "b invokehidden held"),
    ] {
        eval_value(&mut vm, &format!("interp create {child}"));
        prepare_trace_deleted_hidden_proc(&mut vm, child);
        assert_eq!(
            eval_value(&mut vm, &format!("list [catch {{{invoke}}} r] $r")),
            deleted,
            "{invoke}"
        );
        assert_eq!(
            eval_value(&mut vm, &format!("{child} eval p")),
            "replacement"
        );
        assert_eq!(eval_value(&mut vm, &format!("interp hidden {child}")), "");
    }
}

#[test]
fn relocated_hidden_refresh_persists_at_the_live_visible_key() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    select_release(&mut vm, "tcl8.5");
    eval_value(&mut vm, "proc p {} { return hidden }");
    eval_value(
        &mut vm,
        "proc expose args { rename p {}; interp expose {} held p; trace remove execution p enter expose }",
    );
    eval_value(&mut vm, "trace add execution p enter expose");
    eval_value(&mut vm, "interp hide {} p held");
    eval_value(&mut vm, "proc p {} { return replacement }");
    select_release(&mut vm, "tcl8.6");

    assert_eq!(eval_value(&mut vm, "interp invokehidden {} held"), "hidden");
    assert_eq!(eval_value(&mut vm, "interp hidden {}"), "");
    assert_eq!(eval_value(&mut vm, "p"), "hidden");
}

#[test]
fn imported_proc_profile_refresh_updates_the_resolved_import_not_its_source_name() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    select_release(&mut vm, "tcl8.5");
    assert_eq!(
        eval_value(
            &mut vm,
            "namespace eval src {proc p {} {return original}; namespace export p}; \\
                 namespace eval dst {namespace import ::src::p}; \\
                 rename ::src::p ::src::q; proc ::src::p {} {return replacement}",
        ),
        ""
    );

    select_release(&mut vm, "tcl8.6");
    assert_eq!(eval_value(&mut vm, "::dst::p"), "original");
    assert_eq!(eval_value(&mut vm, "::src::p"), "replacement");
    assert_eq!(eval_value(&mut vm, "::src::q"), "original");
}

fn analyser(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}

/// [`eval_value`] that returns the code and result of a script expected to
/// fail as well as succeed.
fn eval_completion(vm: &mut Vm, script: &str) -> (Code, String) {
    let completion = vm.eval_source(script).expect("script compiles");
    (completion.code, completion.result.to_str().to_string())
}

type Stated = Rc<
    RefCell<
        Option<(
            tcl_runtime_api::RuntimeContext,
            tcl_runtime_api::ArtefactIdentityManifest,
        )>,
    >,
>;

struct StateProbe(Stated);

impl tcl_vm::NativeCommand for StateProbe {
    fn invoke(&self, vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        *self.0.borrow_mut() = Some((vm.runtime_context().clone(), vm.held_identity().clone()));
        Completion::new(Code::Ok, Value::empty(), Value::empty())
    }
}

/// A child is another interpreter of the same build, so it states the
/// world its parent is pinned to, the overlay included, as a command running
/// in the child sees it.
#[test]
fn a_child_states_the_context_its_parent_is_pinned_to() {
    const OVERLAY: u64 = 0x0C0_1706;
    crate::install_surfaces();
    let profile = analyser("tcl8.6");
    tcl_registry::registry_for_profile_with_overlay(profile, OVERLAY, |_| {});
    let mut context = tcl_registry::model::runtime_context_for_profile(profile);
    context.overlay_generation = OVERLAY;
    context.packages = vec![("vendor".to_owned(), "2.1".to_owned())];
    let mut vm = compiled_vm();
    vm.pin_context(&context).expect("installed, so it pins");

    eval_value(&mut vm, "interp create child");
    let stated = Rc::new(RefCell::new(None));
    assert!(vm.register_child_native_command(
        "child",
        "probe",
        Rc::new(StateProbe(Rc::clone(&stated)))
    ));
    eval_value(&mut vm, "interp eval child probe");
    let (stated, held) = stated.take().expect("the probe ran in the child");
    assert_eq!(stated, context);
    assert_eq!(&held, vm.held_identity());
}

/// A builtin hidden under 8.5 is checked again against the child's 8.4
/// profile, where `lassign` does not exist, by both `interp invokehidden`
/// and the child's own command; it stays hidden.
#[test]
fn invokehidden_rechecks_a_hidden_builtin_against_the_child_profile() {
    crate::install_surfaces();
    let mut vm = compiled_vm();
    eval_value(&mut vm, "interp create child");
    assert!(vm.set_child_dialect_profile("child", analyser("tcl8.5")));
    eval_value(&mut vm, "interp hide child lassign held");
    assert!(vm.set_child_dialect_profile("child", analyser("tcl8.4")));
    assert_eq!(
        eval_completion(&mut vm, "interp invokehidden child held").0,
        Code::Error
    );
    assert_eq!(
        eval_completion(&mut vm, "child invokehidden held").0,
        Code::Error
    );
    assert_eq!(eval_value(&mut vm, "interp hidden child"), "held");
    assert_eq!(
        eval_value(&mut vm, "interp eval child {info commands held}"),
        ""
    );
}

/// The same recheck in the root, and the hidden table is as it was after
/// the error.
#[test]
fn root_invokehidden_rechecks_identity_and_restores_hidden_state_after_error() {
    crate::install_surfaces();
    let mut vm = compiled_vm();
    vm.set_dialect_profile(analyser("tcl8.5"));
    eval_value(&mut vm, "interp hide {} lassign held");
    vm.set_dialect_profile(analyser("tcl8.4"));
    assert_eq!(
        eval_completion(&mut vm, "interp invokehidden {} held").0,
        Code::Error
    );
    assert!(
        eval_value(&mut vm, "interp hidden {}")
            .split(' ')
            .any(|name| name == "held")
    );
    assert_eq!(eval_value(&mut vm, "info commands held"), "");
}

/// A hidden `tcl::mathfunc::isfinite` (Tcl 9.0) is checked again against
/// the child's 8.6 profile, which has no such function, on both paths.
#[test]
fn invokehidden_rechecks_a_hidden_native_identity_for_both_child_paths() {
    crate::install_surfaces();
    let mut vm = compiled_vm();
    eval_value(&mut vm, "interp create child");
    assert!(vm.set_child_dialect_profile("child", analyser("tcl9.0")));
    eval_value(
        &mut vm,
        "interp eval child {rename ::tcl::mathfunc::isfinite ::isfinite}; \
         interp hide child isfinite held",
    );
    assert!(vm.set_child_dialect_profile("child", analyser("tcl8.6")));
    assert_eq!(
        eval_completion(&mut vm, "interp invokehidden child held 1.0").0,
        Code::Error
    );
    assert_eq!(
        eval_completion(&mut vm, "child invokehidden held 1.0").0,
        Code::Error
    );
    assert_eq!(eval_value(&mut vm, "interp hidden child"), "held");
    assert_eq!(
        eval_value(&mut vm, "interp eval child {info commands held}"),
        ""
    );
}

struct OriginNative(Rc<RefCell<Option<(Code, String)>>>);

impl tcl_vm::NativeCommand for OriginNative {
    fn invoke(&self, vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        let origin = crate::fixture::call(
            vm,
            "namespace",
            &[Value::string("origin"), Value::string("held")],
        );
        *self.0.borrow_mut() = Some((origin.code, origin.result.to_str().to_string()));
        Completion::new(Code::Ok, Value::empty(), Value::empty())
    }
}

/// An imported command, hidden, runs through `invokehidden` without
/// becoming visible to ordinary lookup from its own body, and keeps its
/// import origin: exposed again, `namespace origin` names the source.
#[test]
fn invokehidden_temporarily_restores_imported_command_provenance() {
    crate::install_surfaces();
    let observed = Rc::new(RefCell::new(None));
    let mut vm = compiled_vm();
    vm.register_native_command("src::probe", Rc::new(OriginNative(Rc::clone(&observed))));
    assert_eq!(
        eval_value(
            &mut vm,
            "namespace eval src {namespace export *}; namespace import ::src::*; info commands probe"
        ),
        "probe"
    );
    eval_value(&mut vm, "interp hide {} probe held");
    eval_value(&mut vm, "interp invokehidden {} held");
    assert_eq!(
        observed.take(),
        Some((Code::Error, "invalid command name \"held\"".to_owned()))
    );
    assert_eq!(eval_value(&mut vm, "info commands held"), "");
    assert_eq!(
        eval_value(&mut vm, "interp expose {} held; namespace origin held"),
        "::src::probe"
    );
}
