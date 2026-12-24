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

//! Runtime enforcement of `interp create -safe` command hiding, for every
//! indirection shape the W129 static lint statically
//! flags — and a couple it deliberately does not (dynamic dispatch), which
//! must still be rejected here since the runtime is the actual enforcement
//! mechanism regardless of what the static lint catches.
//!
//! Before this file, `rust/tcl-vm` had no test at all asserting a hidden
//! command raises `invalid command name` inside a `-safe` interpreter — its
//! only "safe child" vector (`cross_interp_reentry_e2e.rs`,
//! `"TP: a safe child can still call a parent-target alias"`) tests the
//! opposite direction (an explicitly-wired alias still working). This file
//! closes that gap.
//!
//! Also pins the `after`/`vwait` fix: confirmed against real tclsh 8.6.14
//! (`interp create -safe s; s hidden` does not list either; `s eval {info
//! commands after}` returns `after`) that a prior version of `make_safe`'s
//! `UNSAFE` list incorrectly hid both, which would have broken legitimate
//! safe-interp code using `after idle`/`after cancel`.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_compiler::cfg_builder::build_cfg_codegen;
use tcl_compiler::codegen::codegen_module;
use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_compiler::lowering::lower_to_ir;
use tcl_dialect::TclVersion;
use tcl_registry::CommandRegistry;
use tcl_vm::Vm;

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Compile + run `src`; return `(ok, stdout)`, mirroring
/// `command_resolution_conformance.rs`'s helper of the same shape.
fn run(src: &str) -> (bool, String) {
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(src, &registry);
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, &registry);
    let cap = Capture::default();
    let mut vm = Vm::with_output(Box::new(cap.clone()));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let c = vm.run_module(&asm);
    let out = String::from_utf8_lossy(&cap.0.borrow()).trim().to_string();
    (c.code.is_ok(), out)
}

/// [`run`] with the VM (and its compiler) pinned to a Tcl release, so a
/// release-gated command is genuinely absent from the surface rather than
/// merely unhidden — the shape `tclvm --tcl-version` builds.
fn run_at(version: TclVersion, src: &str) -> (bool, String) {
    let profile = tcl_registry::model::ingress::resolve_environment(version.dialect_profile_name())
        .analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let ir = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
        src,
        registry,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        Some(profile),
    );
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, registry);
    let cap = Capture::default();
    let mut vm = Vm::with_output(Box::new(cap.clone()));
    vm.set_dialect_profile(profile);
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let c = vm.run_module(&asm);
    let out = String::from_utf8_lossy(&cap.0.borrow()).trim().to_string();
    (c.code.is_ok(), out)
}

#[test]
fn interp_cancel_is_release_gated_and_consumed_once() {
    let src = "interp create child\n\
        set canceled [catch {interp cancel child} result]\n\
        puts [list $canceled [string match {bad option \"cancel\":*} $result]]\n\
        puts [list [catch {interp eval child {list ready}} result] $result]\n\
        puts [child eval {list again}]";
    for version in [TclVersion::V8_4, TclVersion::V8_5] {
        assert_eq!(run_at(version, src), (true, "1 1\n0 ready\nagain".into()));
    }
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        assert_eq!(
            run_at(version, src),
            (true, "0 0\n1 {eval canceled}\nagain".into()),
            "{version:?}"
        );
    }
}

#[test]
fn interp_cancel_unwinds_the_target_and_leaves_the_caller_running() {
    let src = "interp create -- -child\n\
        interp create -- {-child nested}\n\
        interp can -u -- {-child nested} {stop now}\n\
        set status [catch {interp eval {-child nested} {list unreachable}} result options]\n\
        puts [list $status $result [dict get $options -errorcode]]\n\
        set status [catch {-child eval {catch {interp cancel -unwind}; list unreachable}} result options]\n\
        puts [list $status $result [dict get $options -errorcode]]\n\
        puts [-child eval {list recovered}]";
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        assert_eq!(
            run_at(version, src),
            (
                true,
                "1 {stop now} {TCL CANCEL IUNWIND {stop now}}\n\
                 1 {eval unwound} {TCL CANCEL IUNWIND {eval unwound}}\nrecovered"
                    .into()
            ),
            "{version:?}"
        );
    }
}

#[test]
fn child_and_safe_platform_schemas_come_from_the_shared_owner() {
    let mut child_keys = tcl_platform::bootstrap::entries()
        .iter()
        .map(|entry| entry.name())
        .collect::<Vec<_>>();
    child_keys.sort_unstable();
    let (ok, out) = run("interp create child\n\
         puts [child eval {lsort [array names ::tcl_platform]}]\n");
    assert!(ok, "normal child schema query failed: {out}");
    assert_eq!(out, child_keys.join(" "));

    let scrubbed = tcl_platform::bootstrap::safe_scrub_keys().collect::<Vec<_>>();
    let mut safe_keys = tcl_platform::bootstrap::entries()
        .iter()
        .map(|entry| entry.name())
        .filter(|name| !scrubbed.contains(name))
        .collect::<Vec<_>>();
    safe_keys.sort_unstable();
    let (ok, out) = run("interp create -safe safe\n\
         puts [safe eval {lsort [array names ::tcl_platform]}]\n");
    assert!(ok, "safe child schema query failed: {out}");
    assert_eq!(out, safe_keys.join(" "));
    assert!(safe_keys.contains(&"threaded"));

    let (ok, out) = run("interp create -safe safe\n\
         puts [safe eval {list [info exists ::env] \
           [info exists ::tcl_library] [info exists ::auto_path] \
           [info exists ::tclDefaultLibrary] [info exists ::tcl_pkgPath]}]\n");
    assert!(ok, "safe child path query failed: {out}");
    assert_eq!(out, "0 0 0 0 0");
}

/// TP: a hidden command called directly inside a safe child's `interp eval`
/// body raises `invalid command name` — the direct case (no indirection).
#[test]
fn hidden_command_direct_call_raises_invalid_command_name() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s { source b.tcl }} err]\n\
         puts \"$rc $err\"\n");
    assert!(ok, "the catch itself must not error: {out}");
    assert!(out.starts_with("1 "), "source must fail: {out}");
    assert!(
        out.contains("invalid command name"),
        "expected the C-Tcl-faithful error text: {out}"
    );
}

#[test]
fn marktrusted_preserves_a_visible_command_colliding_with_hidden_token() {
    let (ok, out) = run("interp create -safe s\n\
         s eval {proc open args {return mine}}\n\
         interp marktrusted s\n\
         puts [list [s eval {open}] [expr {[lsearch -exact [interp hidden s] open] >= 0}]]\n");
    assert!(ok, "marktrusted collision vector must complete: {out}");
    assert_eq!(out, "mine 1");
}

/// TP: the same hidden command reached via `{*}[list source ...]` — the
/// runtime must reject this exactly like the direct call, independent of
/// whether the static W129 lint catches the shape.
#[test]
fn hidden_command_via_expand_list_quoting_raises_invalid_command_name() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s { {*}[list source b.tcl] }} err]\n\
         puts \"$rc $err\"\n");
    assert!(ok, "the catch itself must not error: {out}");
    assert!(out.starts_with("1 "), "source must fail: {out}");
    assert!(
        out.contains("invalid command name"),
        "expected the C-Tcl-faithful error text: {out}"
    );
}

/// TP: `eval` of a dynamically-built string naming a hidden command — the
/// runtime resolves the evaluated script's command the same way it would
/// resolve any other, so this must fail too.
#[test]
fn hidden_command_via_eval_of_built_string_raises_invalid_command_name() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s { eval [list source b.tcl] }} err]\n\
         puts \"$rc $err\"\n");
    assert!(ok, "the catch itself must not error: {out}");
    assert!(out.starts_with("1 "), "source must fail: {out}");
    assert!(
        out.contains("invalid command name"),
        "expected the C-Tcl-faithful error text: {out}"
    );
}

/// TP: a `namespace ensemble` `-map` redirect to a hidden command still
/// dispatches through the same visible-table-only lookup, so it must fail
/// too — the runtime has no ensemble-specific bypass.
#[test]
fn hidden_command_via_ensemble_map_redirect_raises_invalid_command_name() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s {\n\
             namespace eval myns { namespace ensemble create -command myens -map {go source} }\n\
             myns::myens go b.tcl\n\
         }} err]\n\
         puts \"$rc $err\"\n");
    assert!(ok, "the catch itself must not error: {out}");
    assert!(
        out.starts_with("1 "),
        "the ensemble redirect must fail: {out}"
    );
    assert!(
        out.contains("invalid command name"),
        "expected the C-Tcl-faithful error text: {out}"
    );
}

/// TN (runtime side of the rename/alias behaviour documented in the
/// KCS doc): `rename` can only rename a command already in the *visible*
/// table, so it cannot resurrect a hidden command's callability — attempting
/// to rename an already-hidden `source` fails ("doesn't exist"), it does not
/// silently succeed and leave the renamed target callable.
#[test]
fn rename_cannot_resurrect_a_hidden_command() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s { rename source mySource }} err]\n\
         puts \"$rc $err\"\n");
    assert!(ok, "the catch itself must not error: {out}");
    assert!(
        out.starts_with("1 "),
        "renaming an already-hidden command must fail: {out}"
    );
}

/// Regression guard for the `after`/`vwait` fix: both stay present and
/// callable inside a safe interpreter (confirmed against real tclsh
/// 8.6.14 — see this file's module doc) — a prior version of `make_safe`
/// incorrectly hid them.
#[test]
fn after_and_vwait_remain_callable_in_a_safe_interp() {
    let (ok, out) = run("interp create -safe s\n\
         set rc [catch {interp eval s { after idle {} }} err]\n\
         puts \"$rc $err\"\n\
         puts [interp eval s { info commands after }]\n\
         puts [interp eval s { info commands vwait }]\n\
         puts [expr {[lsearch [interp hidden s] after] < 0}]\n\
         puts [expr {[lsearch [interp hidden s] vwait] < 0}]\n");
    assert!(ok, "must not error: {out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        lines.first().is_some_and(|l| l.starts_with("0 ")),
        "`after idle {{}}` must succeed inside a safe interp: {out}"
    );
    assert_eq!(lines.get(1), Some(&"after"), "after must be visible: {out}");
    assert_eq!(lines.get(2), Some(&"vwait"), "vwait must be visible: {out}");
    assert_eq!(
        lines.get(3),
        Some(&"1"),
        "after must not be in the hidden set: {out}"
    );
    assert_eq!(
        lines.get(4),
        Some(&"1"),
        "vwait must not be in the hidden set: {out}"
    );
}

/// Every command `interp create -safe` hides, per release, measured on the
/// reference interpreters with
/// `interp create -safe s; lsort [interp hidden s]` — top-level command
/// names only. The `tcl:file:*` entries 8.6 and later also list are the unsafe
/// members of ensembles, which the registry names
/// (`unsafe_ensemble_members`).
///
/// Patch levels measured: 8.4.20, 8.5.19, 8.6.14, 9.0.4, 9.1b0.
const MEASURED_HIDDEN: &[(TclVersion, &[&str])] = &[
    (
        TclVersion::V8_4,
        &[
            "cd",
            "encoding",
            "exec",
            "exit",
            "fconfigure",
            "file",
            "glob",
            "load",
            "open",
            "pwd",
            "socket",
            "source",
        ],
    ),
    // 8.5 adds `unload` (TIP 100).
    (
        TclVersion::V8_5,
        &[
            "cd",
            "encoding",
            "exec",
            "exit",
            "fconfigure",
            "file",
            "glob",
            "load",
            "open",
            "pwd",
            "socket",
            "source",
            "unload",
        ],
    ),
    (
        TclVersion::V8_6,
        &[
            "cd",
            "encoding",
            "exec",
            "exit",
            "fconfigure",
            "file",
            "glob",
            "load",
            "open",
            "pwd",
            "socket",
            "source",
            "unload",
        ],
    ),
    // 9.0 adds `zipfs`.
    (
        TclVersion::V9_0,
        &[
            "cd",
            "encoding",
            "exec",
            "exit",
            "fconfigure",
            "file",
            "glob",
            "load",
            "open",
            "pwd",
            "socket",
            "source",
            "unload",
            "zipfs",
        ],
    ),
    // 9.1 additionally lists `clock`. That is *not* an unsafety fact and is
    // deliberately not in the registry's trait: 9.1 hides the C `clock` and
    // immediately re-provides a safe one, so `clock format 0 -gmt 1` works
    // inside a 9.1 safe child exactly as it does inside an 8.6 one
    // (measured). See `NOT_IMPLEMENTED` below.
    (
        TclVersion::V9_1,
        &[
            "cd",
            "clock",
            "encoding",
            "exec",
            "exit",
            "fconfigure",
            "file",
            "glob",
            "load",
            "open",
            "pwd",
            "socket",
            "source",
            "unload",
            "zipfs",
        ],
    ),
];

/// The measured names this VM cannot hide, with why. Listing them explicitly
/// rather than intersecting silently means implementing any of them forces
/// this test to be revisited.
const NOT_IMPLEMENTED: &[&str] = &[
    // Not commands in this VM at all: `info commands` is empty for each in a
    // plain, non-safe interpreter, so calling one already fails with
    // "invalid command name" for an unrelated reason and there is nothing to
    // park in the hidden table.
    "load", "unload", "socket", "zipfs",
    // `clock` is implemented and stays *visible*, which is what a real 9.1
    // safe child does behaviourally. Only its appearance in `interp hidden`
    // differs, and that is the safe base's hide-then-alias artefact.
    "clock",
];

/// The names `release` hides the unsafe members of its ensembles under, sorted.
fn unsafe_member_names(release: TclVersion) -> Vec<String> {
    let mut names: Vec<String> = tcl_registry::shipped_ensembles::unsafe_ensemble_members(release)
        .map(|(ensemble, member)| format!("tcl:{ensemble}:{member}"))
        .collect();
    names.sort();
    names
}

/// The hidden set under each pinned release is exactly the measured tclsh
/// set, narrowed to the commands this VM implements — no name list in
/// `make_safe`, which is the registry's `Traits::SAFE_INTERP_HIDDEN`
/// query.
///
/// The narrowing is not a fudge: it is the mechanism. `unload` (8.5+) and
/// `zipfs` (9.0+) are release-gated commands, so "hide what the trait names,
/// if this interpreter carries it" reproduces the per-release differences
/// with no second availability rule — which is why the 8.4 row below has no
/// `unload` even though the trait does.
#[test]
fn safe_interp_hidden_set_matches_the_measured_tclsh_sets() {
    for &(version, measured) in MEASURED_HIDDEN {
        let expected: Vec<&str> = measured
            .iter()
            .copied()
            .filter(|name| !NOT_IMPLEMENTED.contains(name))
            .collect();
        let (ok, out) = run_at(
            version,
            "interp create -safe s\nputs [lsort [interp hidden s]]\n",
        );
        assert!(ok, "[{version:?}] must not error: {out}");
        let (members, actual): (Vec<&str>, Vec<&str>) = out
            .split_whitespace()
            .partition(|name| name.starts_with("tcl:"));
        assert_eq!(actual, expected, "[{version:?}] hidden set");
        let unsafe_members = unsafe_member_names(version);
        assert!(
            members
                .iter()
                .all(|name| unsafe_members.iter().any(|known| known == name)),
            "[{version:?}] hidden members {members:?}"
        );
        assert_eq!(
            members.contains(&"tcl:file:exists"),
            version >= TclVersion::V8_6,
            "[{version:?}] hidden members {members:?}"
        );
    }
}

/// FP guard on `NOT_IMPLEMENTED`'s first four entries: they are absent
/// because the VM has no such command, not because `make_safe` skipped
/// them. If one is ever implemented this fails, and the row above becomes
/// the right answer.
#[test]
fn the_unhidden_residue_is_genuinely_unimplemented() {
    let (ok, out) = run_at(
        TclVersion::V9_1,
        "foreach c {load unload socket zipfs} { puts \"$c [info commands $c]\" }\n",
    );
    assert!(ok, "must not error: {out}");
    for line in out.lines() {
        let (name, found) = line.split_once(' ').unwrap_or((line, ""));
        assert!(
            found.trim().is_empty(),
            "{name} is implemented now — move it out of NOT_IMPLEMENTED and \
             expect it in the hidden set"
        );
    }
}

/// TP: `clock` stays callable inside a safe child, on every release —
/// measured on tclsh 8.6.14, 9.0.4 and 9.1b0, where
/// `s eval {clock format 0 -gmt 1}` succeeds even though 9.1 lists `clock`
/// in `interp hidden`.
#[test]
fn clock_remains_callable_in_a_safe_child() {
    for &(version, _) in MEASURED_HIDDEN {
        let (ok, out) = run_at(
            version,
            "interp create -safe s\nputs [s eval {clock format 0 -gmt 1 -format %Y}]\n",
        );
        assert!(ok, "[{version:?}] must not error: {out}");
        assert_eq!(out, "1970", "[{version:?}] safe clock");
    }
}

/// Byte-compare the measured sets against a real interpreter when one is on
/// `PATH`; skips silently otherwise. This is the half that keeps
/// `MEASURED_HIDDEN` honest — the hermetic test above only pins what this
/// engine does with it.
#[test]
fn measured_hidden_sets_match_real_tclsh_when_available() {
    let mut checked = 0usize;
    for &(version, measured) in MEASURED_HIDDEN {
        let bin = format!("tclsh{}", version.version_string());
        let env = format!("TCLSH{}", version.version_string().replace('.', ""));
        let Some(out) = tclsh_output(
            &env,
            &[&bin],
            "interp create -safe s\nputs [lsort [interp hidden s]]\n",
        ) else {
            continue;
        };
        let (members, actual): (Vec<&str>, Vec<&str>) = out
            .split_whitespace()
            // `tcl::unsupported` is no ensemble, and neither runtime has
            // `tcl::process` or `zipfs`.
            .filter(|name| {
                !["tcl:unsupported:", "tcl:process:", "tcl:zipfs:"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            })
            .partition(|name| name.starts_with("tcl:"));
        assert_eq!(actual, measured, "[{version:?}] real tclsh hidden set");
        assert_eq!(
            members,
            unsafe_member_names(version),
            "[{version:?}] real tclsh hidden members"
        );
        checked += 1;
    }
    if checked == 0 {
        eprintln!("no system tclsh found — pinned expectations still verified");
    }
}

/// Run `src` under a real tclsh, or `None` when that binary isn't available.
fn tclsh_output(bin_env: &str, names: &[&str], src: &str) -> Option<String> {
    use std::io::Write as _;
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(explicit) = std::env::var(bin_env) {
        candidates.push(explicit);
    }
    candidates.extend(names.iter().map(ToString::to_string));
    for name in candidates {
        let Ok(mut child) = std::process::Command::new(&name)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(src.as_bytes());
        }
        let Ok(out) = child.wait_with_output() else {
            continue;
        };
        return Some(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    None
}

/// A safe parent's children are safe with or without `-safe`, down every
/// level; an ordinary parent's are not, and a `marktrusted` parent's are not
/// either (tclsh 8.6.18 and 9.0.4 print `1 1 1 0 1` then `0`).
#[test]
fn children_of_a_safe_interp_inherit_safety() {
    let (ok, out) = run("interp create -safe s\n\
         interp create n\n\
         puts [list [s eval {interp issafe [interp create]}] \
           [s eval {interp issafe [interp create -safe]}] \
           [s eval {interp create t; t eval {interp issafe [interp create]}}] \
           [n eval {interp issafe [interp create]}] \
           [s eval {interp issafe t}]]\n\
         interp marktrusted s\n\
         puts [s eval {interp issafe [interp create]}]\n");
    assert!(ok, "safe-inheritance script failed: {out}");
    assert_eq!(out, "1 1 1 0 1\n0");
}

/// `interp create` places a multi-element path's last element beneath the
/// interpreter its leading elements name (#2276); a one-element path keeps its
/// whole word as the name. tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all
/// print the lines below.
#[test]
fn interp_create_places_a_nested_path_beneath_its_parent() {
    let src = "interp create a\n\
         puts [list [interp create {a x2}] [interp slaves a] [a eval {interp exists x2}]]\n\
         puts [list [interp eval {a x2} {set v 5}] [a eval {x2 eval {set v}}]]\n\
         puts [list [interp create [list {a b}]] [lsort [interp slaves]]]\n\
         puts [list [catch {interp create {a x2}} m] $m]\n\
         puts [list [catch {interp create {q r}} m] $m]\n\
         puts [list [interp create {a x2 y}] [a eval {x2 eval {interp slaves}}]]\n\
         puts [list [interp create -safe {a s}] [a eval {interp issafe s}]]\n\
         interp create -safe sp\n\
         puts [list [interp create {sp k}] [sp eval {interp issafe k}]]\n\
         puts [list [interp delete {a x2}] [interp slaves a]]\n\
         puts [list [catch {interp create \"a \\{\"} m] $m]\n";
    let expected = "{a x2} x2 1\n\
         5 5\n\
         {{a b}} {a {{a b}}}\n\
         1 {interpreter named \"x2\" already exists, cannot create}\n\
         1 {could not find interpreter \"q\"}\n\
         {a x2 y} y\n\
         {a s} 1\n\
         {sp k} 1\n\
         {} s\n\
         1 {unmatched open brace in list}";
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let (ok, out) = run_at(version, src);
        assert!(ok, "{version:?}: {out}");
        assert_eq!(out, expected, "{version:?}");
    }
}

#[test]
fn safe_child_alias_keeps_error_code_and_discards_trusted_traceback() {
    let (ok, output) = run(r#"
        proc fail {secret} {
            return -code error -errorcode {MY ERROR} msg
        }
        proc parentAlias args {
            fail "some secret"
        }
        interp create -safe child
        interp alias child test {} parentAlias
        puts [child eval {
            catch {test arg} msg opts
            list $msg [dict get $opts -errorcode] [dict get $opts -errorstack] \
                [dict get $opts -errorline] [dict get $opts -errorinfo]
        }]
        "#);
    assert!(ok);
    assert_eq!(
        output,
        "msg {MY ERROR} {INNER {invokeStk1 test arg}} 1 {msg\n    while executing\n\"test arg\"}"
    );
}

/// Every `interp` subcommand that takes a path resolves a nested list path
/// (#2273, C45): tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print the
/// lines below, and a missing nested path is `could not find interpreter`.
/// `marktrusted` only clears the safe flag: tclsh 8.4.20 through 9.1.0 keep
/// every hidden command hidden, for the current interpreter, an ordinary
/// child and a safe child alike.
#[test]
fn marktrusted_keeps_hidden_commands_hidden() {
    let src = "interp hide {} concat\n\
         interp marktrusted {}\n\
         puts [list [info commands concat] [lsearch [interp hidden] concat]]\n\
         interp create c\n\
         interp hide c list\n\
         interp marktrusted c\n\
         puts [list [c eval {info commands list}] [lsearch [interp hidden c] list]]\n\
         interp create -safe s\n\
         set before [llength [interp hidden s]]\n\
         interp marktrusted s\n\
         puts [list [interp issafe s] [expr {[llength [interp hidden s]] == $before}] [s eval {info commands file}]]\n";
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let (ok, out) = run_at(version, src);
        assert!(ok, "{version:?}: {out}");
        assert_eq!(out, "{} 0\n{} 0\n0 1 {}", "{version:?}");
    }
}

#[test]
fn interp_path_subcommands_resolve_nested_paths() {
    let src = "interp create a\n\
         a eval {interp create -safe b; interp create c}\n\
         puts [list [interp exists {a b}] [interp exists {a z}] [interp exists {a b z}]]\n\
         puts [list [interp issafe {a b}] [interp issafe {a c}] [catch {interp issafe {a z}} m] $m]\n\
         puts [list [interp slaves {a b}] [catch {interp slaves {a z}} m] $m]\n\
         puts [list [interp recursionlimit {a c} 77] [interp recursionlimit {a c}] [a eval {interp recursionlimit c}]]\n\
         puts [list [interp hide {a c} list] [interp hidden {a c}] [interp invokehidden {a c} list x y]]\n\
         puts [list [interp expose {a c} list] [interp eval {a c} {list p q}] [interp hidden {a c}]]\n\
         puts [list [catch {interp hide {a z} list} m] $m [catch {interp invokehidden {a z} list} m] $m]\n\
         puts [list [interp marktrusted {a b}] [interp issafe {a b}] [catch {interp marktrusted {a z}} m] $m]\n";
    let expected = "1 0 0\n\
         1 0 1 {could not find interpreter \"a z\"}\n\
         {} 1 {could not find interpreter \"a z\"}\n\
         77 77 77\n\
         {} list {x y}\n\
         {} {p q} {}\n\
         1 {could not find interpreter \"a z\"} 1 {could not find interpreter \"a z\"}\n\
         {} 0 1 {could not find interpreter \"a z\"}";
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let (ok, out) = run_at(version, src);
        assert!(ok, "{version:?}: {out}");
        assert_eq!(out, expected, "{version:?}");
    }
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let (ok, out) = run_at(
            version,
            "interp create a\na eval {interp create b}\n\
             puts [list [interp children {a b}] [interp children a] [catch {interp children {a z}} m] $m]\n",
        );
        assert!(ok, "{version:?}: {out}");
        assert_eq!(
            out, "{} b 1 {could not find interpreter \"a z\"}",
            "{version:?}"
        );
    }
}
