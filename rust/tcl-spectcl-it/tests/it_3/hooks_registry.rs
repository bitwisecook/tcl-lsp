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

//! Hook bodies against the live registry: a pack's declared bodies get slots
//! that survive a reload of the same content, a published change reaches the
//! worker's cached answer, and an owned application folds only the selected
//! hook's answer and runs the rewritten candidate.
//!
//! The published plan and the hook host are process-wide, so each test holds
//! the lock the hook service tests take.

use std::path::PathBuf;
use std::sync::{Arc, MutexGuard, PoisonError};

use tcl_registry::pack_hooks;
use tcl_runtime_api::closed_native_consumer::ClosedSourceRefusal;
use tcl_spec_hooks::HookOwner;
use tcl_spectcl::PackSet;
use tcl_spectcl::discovery::{Origin, PackFile, Tier};
use tcl_spectcl::hooks::{
    FoldAuthority, ensure_thread_host, execute_owned_application_source,
    fold_owned_application_source, plan_for, publish, specialise,
};

const SOURCE: &str = r"
speclib hooked 1 {
    command hooked::strlen {
        arity 1
        arg 0 -role Value
        const_fold -inputs {words} {words ctx} {
            fold [string length [lindex $words 0]]
        }
    }
}
";

fn guard() -> MutexGuard<'static, ()> {
    crate::hook_service::SERVICE_TEST
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn pack_set(name: &str, source: &str) -> PackSet {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-hooks-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path: PathBuf = dir.join("pack.tclspec");
    std::fs::write(&path, source).expect("write pack");
    tcl_spectcl::pack::load(&[PackFile {
        tier: Tier::Workspace,
        path,
        origin: Origin::DotDir,
        dependency_tier: None,
    }])
}

/// Drop the loader's in-memory snapshots (and a private cache directory with
/// them), so the next load of the same source builds fresh declarations.
fn forget_snapshots() {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-hooks-private-cache-{}",
        std::process::id()
    ));
    tcl_spectcl::cache::redirect_for_test(Some((dir, false)));
    tcl_spectcl::cache::clear().expect("clear the private cache");
    tcl_spectcl::cache::redirect_for_test(None);
}

/// A reload that changes nothing must not spend a slot: 64 per family is
/// a compile-time bound, and an editor reloads a pack on every save.
#[test]
fn the_same_pack_content_keeps_the_same_slots() {
    crate::install_surfaces();
    let _hooks = guard();
    let a = pack_set("same", SOURCE);
    let b = pack_set("same", SOURCE);
    assert_eq!(a.key, b.key, "same path, same bytes, same key");
    let (x, y) = (plan_for(&a), plan_for(&b));
    assert_eq!(x.packs()[0].programs[0].slot, y.packs()[0].programs[0].slot);
    assert!(x.packs()[0].programs[0].slot.is_some());
}

#[test]
fn a_declared_body_replaces_the_abstaining_placeholder() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = pack_set("specialise", SOURCE);
    let plan = plan_for(&packs);
    let command = packs.packs[0]
        .command("hooked::strlen")
        .expect("the pack declares it");
    assert!(
        command.spec.const_fold.is_some(),
        "the loader installs an abstaining placeholder"
    );
    let specialised = specialise(command, &plan);
    assert!(specialised.const_fold.is_some());
    assert!(
        !std::ptr::eq(specialised, command.spec),
        "a specialised spec is a distinct leak, so the loaded one is untouched"
    );
}

#[test]
fn a_pack_with_no_bodies_is_not_respecified() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = pack_set(
        "bodiless",
        "speclib plain 1 {\n  command plain::thing { arity 1 }\n}\n",
    );
    let plan = plan_for(&packs);
    assert!(plan.is_empty());
    let command = packs.packs[0].command("plain::thing").expect("declared");
    assert!(std::ptr::eq(specialise(command, &plan), command.spec));
}

#[test]
fn actual_worker_cached_answer_rejoins_reload_and_retirement_before_dispatch() {
    crate::install_surfaces();
    let _hooks = guard();
    let first = pack_set("current-plan-cache", SOURCE);
    let first_plan = plan_for(&first);
    let slot = first_plan.packs()[0].programs[0].slot.unwrap();
    let fold = pack_hooks::const_fold_fn(slot).unwrap();
    publish(&first);
    let (ready_send, ready_receive) = std::sync::mpsc::channel();
    let (advance_send, advance_receive) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        pack_hooks::clear_host();
        // No caller-side generation query or manual host synchronization.
        assert!(pack_hooks::slot_available(slot));
        assert_eq!(fold(&["abc"]), Some("3".to_owned()));
        assert_eq!(fold(&["abc"]), Some("3".to_owned()));
        ready_send.send(()).unwrap();
        advance_receive
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        assert_eq!(fold(&["abc"]), Some("99".to_owned()));
        assert_eq!(fold(&["abc"]), Some("99".to_owned()));
        ready_send.send(()).unwrap();
        advance_receive
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        assert_eq!(fold(&["abc"]), None);
        assert!(!pack_hooks::slot_available(slot));
        pack_hooks::clear_host();
    });
    ready_receive
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap();
    let changed = SOURCE.replace("fold [string length [lindex $words 0]]", "fold 99");
    let second = pack_set("current-plan-cache", &changed);
    let second_plan = plan_for(&second);
    assert_eq!(second_plan.packs()[0].programs[0].slot, Some(slot));
    publish(&second);
    advance_send.send(()).unwrap();
    ready_receive
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap();
    publish(&PackSet::default());
    advance_send.send(()).unwrap();
    worker.join().expect("actual worker finished");
}

#[test]
fn actual_distinct_option_fields_have_distinct_stable_slots() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = pack_set(
        "option-owner-fields",
        "speclib options 1 {command shared {option -first -arity-hook {words ctx} {consume 1}; option -second -arity-hook {words ctx} {consume 2}}}",
    );
    let plan = plan_for(&packs);
    let programs = &plan.packs()[0].programs;
    assert_eq!(programs.len(), 2);
    assert!(matches!(&programs[0].owner, HookOwner::Option { option, .. } if option == "-first"));
    assert!(matches!(&programs[1].owner, HookOwner::Option { option, .. } if option == "-second"));
    assert_ne!(
        programs[0].slot, programs[1].slot,
        "actual option components cannot share a host slot"
    );
}

#[test]
fn same_display_command_from_distinct_actual_declarations_keeps_its_own_binding() {
    crate::install_surfaces();
    let _hooks = guard();
    let first = pack_set(
        "first-source-owner",
        "speclib first 1 {command shared {const_fold -inputs {words} {words ctx} {fold 1}}}",
    );
    let second = pack_set(
        "second-source-owner",
        "speclib second 1 {command shared {const_fold -inputs {words} {words ctx} {fold 2}}}",
    );
    let files = first
        .files()
        .into_iter()
        .chain(second.files())
        .map(|path| PackFile {
            tier: Tier::Workspace,
            path,
            origin: Origin::DotDir,
            dependency_tier: None,
        })
        .collect::<Vec<_>>();
    let packs = tcl_spectcl::pack::load(&files);
    let plan = plan_for(&packs);
    assert_eq!(plan.packs().len(), 2);
    let one = packs
        .packs
        .iter()
        .find(|pack| pack.name == "first")
        .unwrap()
        .command("shared")
        .unwrap();
    let two = packs
        .packs
        .iter()
        .find(|pack| pack.name == "second")
        .unwrap()
        .command("shared")
        .unwrap();
    let first_fn = specialise(one, &plan).const_fold.unwrap();
    let second_fn = specialise(two, &plan).const_fold.unwrap();
    assert!(!std::ptr::fn_addr_eq(first_fn, second_fn));
    let first_slot = plan
        .packs()
        .iter()
        .find(|pack| pack.pack == "first")
        .unwrap()
        .programs[0]
        .slot
        .unwrap();
    let second_slot = plan
        .packs()
        .iter()
        .find(|pack| pack.pack == "second")
        .unwrap()
        .programs[0]
        .slot
        .unwrap();
    assert!(std::ptr::fn_addr_eq(
        first_fn,
        pack_hooks::const_fold_fn(first_slot).unwrap()
    ));
    assert!(std::ptr::fn_addr_eq(
        second_fn,
        pack_hooks::const_fold_fn(second_slot).unwrap()
    ));
}

#[test]
fn freshly_reissued_same_content_declaration_retains_live_binding_and_stable_slot() {
    crate::install_surfaces();
    let _hooks = guard();
    let first = pack_set("reissued-owner", SOURCE);
    let first_plan = plan_for(&first);
    forget_snapshots();
    let second = pack_set("reissued-owner", SOURCE);
    assert_eq!(first.key, second.key);
    let one = first.packs[0].command("hooked::strlen").unwrap();
    let two = second.packs[0].command("hooked::strlen").unwrap();
    assert!(
        !std::ptr::eq(one.spec, two.spec),
        "actual fresh loader allocation"
    );
    let second_plan = plan_for(&second);
    assert_eq!(
        first_plan.packs()[0].programs[0].slot,
        second_plan.packs()[0].programs[0].slot
    );
    assert!(
        !std::ptr::eq(specialise(two, &second_plan), two.spec),
        "same source content must not lose its newly selected declaration binding"
    );
}

#[test]
fn same_key_fresh_declarations_do_not_retain_historical_unheld_plans() {
    crate::install_surfaces();
    let _hooks = guard();
    let first = pack_set("bounded-owner-reissue", SOURCE);
    let live = plan_for(&first);
    let mut previous: Option<std::sync::Weak<tcl_spectcl::hooks::HookPlan>> = None;
    for _ in 0..4 {
        forget_snapshots();
        let reissued = pack_set("bounded-owner-reissue", SOURCE);
        assert_eq!(reissued.key, first.key);
        let current = plan_for(&reissued);
        if let Some(previous) = previous.take() {
            assert!(
                previous.upgrade().is_none(),
                "replaced unheld same-key plan must not remain retained by memo history"
            );
        }
        let declaration = reissued.packs[0].command("hooked::strlen").unwrap();
        assert!(!std::ptr::eq(
            specialise(declaration, &current),
            declaration.spec
        ));
        previous = Some(Arc::downgrade(&current));
    }
    assert!(
        previous.unwrap().upgrade().is_some(),
        "only current memo plan remains held"
    );
    let original = first.packs[0].command("hooked::strlen").unwrap();
    assert!(
        !std::ptr::eq(specialise(original, &live), original.spec),
        "external live Arc keeps its own genuine original declaration binding"
    );
}

fn owned_hook_pack(name: &str, body: &str) -> PackSet {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-owned-application-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("owner.tclspec");
    std::fs::write(
        &path,
        format!(
            "speclib owner 2.0 {{\n    command owner::f {{\n        arity 1\n        \
             arg 0 -role Value\n        const_fold -inputs {{words}} {{words ctx}} {{\n{body}\n        }}\n    }}\n}}\n"
        ),
    )
    .unwrap();
    let packs = tcl_spectcl::pack::load(&[PackFile {
        tier: Tier::Workspace,
        path,
        origin: Origin::DotDir,
        dependency_tier: None,
    }]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(packs.notices.is_empty(), "{:?}", packs.notices);
    packs
}

fn length_pack() -> PackSet {
    owned_hook_pack("length", "fold [string length [lindex $words 0]]")
}

fn executed(packs: &PackSet, source: &str) -> Result<(String, String), ClosedSourceRefusal> {
    let execution = execute_owned_application_source(packs, source.to_owned())?;
    assert_eq!(
        execution.receipt.authority,
        FoldAuthority::O129GatesWithQuietHost
    );
    assert!(!execution.receipt.runtime_cross_checked);
    Ok((
        String::from_utf8(execution.output.transcript.stdout).unwrap(),
        execution.output.rewritten_source,
    ))
}

#[test]
fn an_answered_fold_runs_as_its_rewritten_candidate() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = length_pack();
    assert_eq!(
        executed(&packs, "puts [owner::f abcde]\n").unwrap(),
        ("5\n".to_owned(), "puts 5\n".to_owned())
    );
    assert_eq!(
        executed(&packs, "set y [owner::f abc]\nputs $y\n")
            .unwrap()
            .0,
        "3\n"
    );
    assert_eq!(
        executed(&packs, "puts [owner::f ab]\nputs [owner::f abcd]\n")
            .unwrap()
            .0,
        "2\n4\n"
    );
}

#[test]
fn the_receipt_names_each_installed_program() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = length_pack();
    let execution =
        execute_owned_application_source(&packs, "puts [owner::f ab]\nputs [owner::f a]\n".into())
            .unwrap();
    assert_eq!(execution.receipt.folds.len(), 2);
    assert!(
        execution
            .receipt
            .folds
            .iter()
            .all(|fold| fold.pack == "owner" && fold.command == "owner::f")
    );
}

/// N17: `$arr($a:b)` reads element `x:b` in C Tcl.
#[test]
fn a_colon_suffixed_element_answer_runs_as_c_tcl_reads_it() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = owned_hook_pack(
        "colon",
        "set a x\nset a:b BAD\nset arr(x:b) good\nset arr(BAD) bad\nfold $arr($a:b)",
    );
    assert_eq!(executed(&packs, "puts [owner::f q]\n").unwrap().0, "good\n");
}

#[test]
fn an_answer_with_spaces_braces_and_a_newline_renders_and_relexes() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = owned_hook_pack("render", "fold \"a \\{b\\nc\"");
    let (stdout, rewritten) = executed(&packs, "puts [owner::f q]\n").unwrap();
    assert_eq!(stdout, "a {b\nc\n");
    assert_ne!(rewritten, "puts [owner::f q]\n");
}

#[test]
fn commands_outside_the_inventory_are_refused() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = length_pack();
    for extra in [
        "catch {puts hi}",
        "eval {puts hi}",
        "rename puts p",
        "trace add variable y write t",
        "interp limit {} commands 1",
        "puts stderr hi",
        "coroutine c puts hi",
        "set c puts\n$c x",
    ] {
        assert_eq!(
            executed(&packs, &format!("puts [owner::f ab]\n{extra}\n")).err(),
            Some(ClosedSourceRefusal::Source),
            "{extra}"
        );
    }
}

#[test]
fn substitutions_outside_whole_argument_words_are_not_rewritten() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = length_pack();
    for source in [
        "puts {*}[owner::f ab]\n",
        "[owner::f ab] x\n",
        "puts \"[owner::f ab]\"\n",
    ] {
        assert_eq!(
            executed(&packs, source).err(),
            Some(ClosedSourceRefusal::Source),
            "{source}"
        );
    }
}

#[test]
fn a_long_answer_breaches_the_output_bound() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = owned_hook_pack("long", "fold [string repeat x 300]");
    assert_eq!(
        executed(&packs, "puts [owner::f q]\n").err(),
        Some(ClosedSourceRefusal::Execution)
    );
}

#[test]
fn a_quarantined_hook_retires_the_evaluator() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = owned_hook_pack("spin", "while 1 {}");
    assert_eq!(
        executed(&packs, "puts [owner::f q]\n").err(),
        Some(ClosedSourceRefusal::Currency)
    );
}

/// A hook that tries to write output or raises abstains, so nothing folds
/// and the source is unsupported. The hook sandbox exposes no command
/// that reaches the private host's output; a write that did would leave
/// it non-quiet and retire the evaluator (`check_quiet_host`).
#[test]
fn a_hook_that_writes_or_errors_folds_nothing() {
    crate::install_surfaces();
    let _hooks = guard();
    for (name, body) in [
        ("noisy", "puts noise\nfold 1"),
        ("noisy-channel", "puts stdout noise\nfold 1"),
        ("raising", "error boom"),
    ] {
        let packs = owned_hook_pack(name, body);
        assert_eq!(
            executed(&packs, "puts [owner::f q]\n").err(),
            Some(ClosedSourceRefusal::Source),
            "{body}"
        );
    }
}

fn evaluator_hook_pack(name: &str, body: &str) -> PackSet {
    pack_set(
        name,
        &format!(
            "speclib owner 2.0 {{\n    command owner::f {{\n        arity 1\n        \
             arg 0 -role Value\n        const_fold -inputs {{words}} {{words ctx}} {{\n{body}\n        }}\n    }}\n}}\n"
        ),
    )
}

#[test]
fn an_owned_evaluator_answers_only_the_selected_pack_hook_request() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = evaluator_hook_pack("length", "fold [string length [lindex $words 0]]");
    let source = "puts [owner::f abcde]\nputs [string length abc]\n";
    let answered =
        fold_owned_application_source(&packs, source.to_owned()).expect("owned evaluation");
    let [fold] = answered.folds.as_slice() else {
        panic!("one owned fold: {answered:?}");
    };
    assert_eq!(&source[fold.span.clone()], "[owner::f abcde]");
    assert_eq!(fold.value, "5");
    assert_eq!(answered.telemetry.invocations, 1);
    assert_eq!(answered.telemetry.fold_answers, 1);
    assert_eq!(answered.telemetry.errors, 0);
    assert_eq!(answered.telemetry.crashes, 0);
    assert_eq!(answered.telemetry.quarantined, 0);
    assert!(!pack_hooks::has_host(), "the caller's thread is untouched");
}

/// N17: `$arr($a:b)` reads element `x:b` of `arr` in C Tcl, so the
/// hook's own substitution answers `good`.
#[test]
fn an_owned_hook_body_substitutes_a_colon_suffixed_element_as_c_tcl_does() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = evaluator_hook_pack(
        "colon",
        "set a x\nset a:b BAD\nset arr(x:b) good\nset arr(BAD) bad\nfold $arr($a:b)",
    );
    let answered = fold_owned_application_source(&packs, "puts [owner::f abcde]\n".to_owned())
        .expect("owned evaluation");
    assert_eq!(
        answered
            .folds
            .iter()
            .map(|fold| fold.value.as_str())
            .collect::<Vec<_>>(),
        ["good"]
    );
}

#[test]
fn procedure_source_is_refused_before_any_hook_runs() {
    crate::install_surfaces();
    let _hooks = guard();
    let packs = evaluator_hook_pack("procedure", "fold 1");
    assert_eq!(
        fold_owned_application_source(&packs, "proc p {} {owner::f abcde}\nputs [p]\n".to_owned())
            .unwrap_err(),
        ClosedSourceRefusal::Source
    );
}

/// A thread that asks for the hook host after a publication gets that
/// publication's plan: the changed body's answer, and no host at all once an
/// empty set is published.
#[test]
fn publication_reads_keep_plan_emptiness_and_host_generation_coherent() {
    crate::install_surfaces();
    let _hooks = guard();
    let first = pack_set("coherent-publication", SOURCE);
    publish(&first);
    let slot = plan_for(&first).packs()[0].programs[0].slot.unwrap();
    std::thread::spawn(move || {
        ensure_thread_host();
        assert_eq!(
            pack_hooks::const_fold_fn(slot).unwrap()(&["abc"]),
            Some("3".to_owned())
        );
        pack_hooks::clear_host();
    })
    .join()
    .expect("first worker finished");

    let changed = SOURCE.replace("fold [string length [lindex $words 0]]", "fold 99");
    let second = pack_set("coherent-publication", &changed);
    publish(&second);
    std::thread::spawn(move || {
        ensure_thread_host();
        assert_eq!(
            pack_hooks::const_fold_fn(slot).unwrap()(&["abc"]),
            Some("99".to_owned()),
            "a host acquired after publication answers from that publication's plan"
        );
        pack_hooks::clear_host();
    })
    .join()
    .expect("publication worker finished");

    publish(&PackSet::default());
    std::thread::spawn(move || {
        ensure_thread_host();
        assert_eq!(
            pack_hooks::evaluator_generation(),
            tcl_registry::value_transfer::EvaluatorGeneration::NO_HOST
        );
    })
    .join()
    .expect("empty publication worker finished");
}
