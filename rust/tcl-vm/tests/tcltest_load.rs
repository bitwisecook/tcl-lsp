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

//! Integration: startup uses a selected Tcl library and discovers `tcltest`
//! through ordinary package machinery.

use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_dialect::{DialectProfile, TclVersion};
use tcl_test_support::{locate_source_tree, upstream_test_definition};
use tcl_vm::{Value, Vm};

fn configure_vm(mut vm: Vm, library: &Path) -> Vm {
    vm.set_runtime_version(TclVersion::V9_0);
    let profile = DialectProfile::find("tcl9.0").expect("Tcl 9.0 profile exists");
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    vm.set_var(
        "::tcl_library",
        Value::string(library.to_string_lossy().into_owned()),
    )
    .expect("test library path is settable");
    vm
}

fn vm_for_library(library: &Path) -> Vm {
    configure_vm(Vm::new(), library)
}

#[derive(Clone)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct FixtureDir(PathBuf);

impl FixtureDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "tcl-vm-init-library-{}-{suffix}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create isolated startup fixture");
        Self(path)
    }
}

impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// This intentionally uses a library which process startup cannot know about.
/// It catches an implementation that merely reports success, sources a fixed
/// built-in script, or bypasses `package unknown` / `package ifneeded`.
#[test]
fn init_library_sources_the_selected_init_and_require_discovers_its_package() {
    let library = FixtureDir::new();
    fs::write(
        library.0.join("init.tcl"),
        "set ::startup_marker [file tail [info script]]\n\
         namespace eval ::fixture {\n\
             proc discover {name args} {\n\
                 if {$name eq {fixture_package}} {\n\
                     package ifneeded fixture_package 1.0 {\n\
                         set ::package_marker loaded\n\
                         package provide fixture_package 1.0\n\
                     }\n\
                 }\n\
             }\n\
         }\n\
         package unknown ::fixture::discover\n",
    )
    .expect("write init.tcl");

    let mut vm = vm_for_library(&library.0);
    let init = vm.init_library();
    assert!(
        init.code.is_ok(),
        "selected init.tcl failed: {}",
        init.result.to_str()
    );
    assert_eq!(
        &*vm.get_var("::startup_marker")
            .expect("init.tcl marker")
            .to_str(),
        "init.tcl"
    );

    let required = vm
        .eval_source("package require -exact fixture_package 1.0")
        .expect("compile fixture package require");
    assert!(
        required.code.is_ok(),
        "fixture package was not discovered: {}",
        required.result.to_str()
    );
    assert_eq!(&*required.result.to_str(), "1.0");
    assert_eq!(
        &*vm.get_var("::package_marker")
            .expect("ifneeded loader marker")
            .to_str(),
        "loaded"
    );
}

/// Each trusted child sources the exact selected library once. Bare and safe
/// children do not adopt the full-library policy from variables or commands.
#[test]
fn explicit_library_initialisation_is_inherited_by_trusted_children_only() {
    fn run(vm: &mut Vm, script: &str) -> String {
        let completion = vm
            .eval_source(script)
            .expect("compile child startup fixture");
        assert!(completion.code.is_ok(), "{}", completion.result.to_str());
        completion.result.to_str().to_string()
    }

    let library = FixtureDir::new();
    let init_path = library.0.join("init.tcl");
    let startup = r"
        incr ::startup_count
        set ::startup_library [file dirname [info script]]
        proc ::fixture_unknown args {}
        package unknown ::fixture_unknown
    ";
    fs::write(&init_path, startup).expect("write selected init");
    let mut vm = vm_for_library(&library.0);
    let init = vm.init_library();
    assert!(init.code.is_ok(), "{}", init.result.to_str());

    assert_eq!(
        run(
            &mut vm,
            r"
            set selected $::tcl_library
            set ::tcl_library /parent-only
            set ::auto_path /parent-only
            proc ::parent_only {} {}
            package unknown ::parent_only
            interp create trusted
            interp eval trusted {interp create nested}
            interp create -safe restricted
            interp eval restricted {interp create nested}

            set probe {
                list $::startup_count $::startup_library $::tcl_library \
                    [package unknown] [namespace which ::parent_only] \
                    [expr {[lsearch -exact $::auto_path /parent-only] < 0}]
            }
            set expected [list 1 $selected $selected ::fixture_unknown {} 1]
            set guard {
                list [interp issafe] [namespace which ::source] \
                    [info exists ::startup_count] [namespace which ::fixture_unknown]
            }
            list $::startup_count \
                [expr {[interp eval trusted $probe] eq $expected}] \
                [expr {[interp eval {trusted nested} $probe] eq $expected}] \
                [interp eval restricted $guard] \
                [interp eval {restricted nested} $guard] \
                $::tcl_library $::auto_path [package unknown]
        "
        ),
        "1 1 1 {1 {} 0 {}} {1 {} 0 {}} /parent-only /parent-only ::parent_only",
    );

    let mut bare = vm_for_library(&library.0);
    assert_eq!(
        run(
            &mut bare,
            "interp create child; interp eval child {info exists ::startup_count}"
        ),
        "0",
    );

    fs::write(
        &init_path,
        "set ::partially_initialised 1\nerror {child init failed} {} {BOOTSTRAP CHILD FAILED}\n",
    )
    .expect("write failing child init");
    assert_eq!(
        run(
            &mut vm,
            r"
            set rc [catch {interp create retry} msg opts]
            set code {}
            if {$rc} {set code [dict get $opts -errorcode]}
            list $rc $msg $code [interp exists retry] [namespace which ::retry] \
                [info exists ::partially_initialised]
        "
        ),
        "1 {child init failed} {BOOTSTRAP CHILD FAILED} 0 {} 0",
    );

    fs::write(&init_path, startup).expect("restore selected init");
    assert_eq!(
        run(
            &mut vm,
            r"
            interp create retry
            set child_count [interp eval retry {set ::startup_count}]
            interp delete retry trusted restricted
            list $::startup_count $child_count [interp exists retry] [namespace which ::retry]
        "
        ),
        "1 1 0 {}",
    );
}

#[test]
fn initialised_child_replaces_a_traced_command_through_its_lifecycle() {
    let library = FixtureDir::new();
    fs::write(library.0.join("init.tcl"), "incr ::startup_count\n").expect("write selected init");
    let mut vm = vm_for_library(&library.0);
    assert!(vm.init_library().is_ok());

    let completion = vm
        .eval_source(
            r"
            set events {}
            proc startup_target {} {return ordinary}
            proc observe_replacement {old new operation} {
                lappend ::events [list $old $new $operation]
            }
            trace add command startup_target delete observe_replacement
            set name [interp create startup_target]
            set state [list $events $name [interp exists startup_target] \
                [startup_target eval {set ::startup_count}]]
            interp delete startup_target
            list $state [interp exists startup_target] [info commands startup_target]
            ",
        )
        .expect("compile child replacement fixture");
    assert!(completion.is_ok(), "{}", completion.result.to_str());
    assert_eq!(
        &*completion.result.to_str(),
        "{{{::startup_target {} delete}} startup_target 1 1} 0 {}",
    );
}

/// Preserve the real `package.test` child prelude and cleanup and run its first
/// `pkg::create` witness in the child that the upstream file constructs.
#[test]
fn upstream_package_create_autoloads_in_the_child() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(source_tree) = locate_source_tree(&repo_root, TclVersion::V9_0, None)
        .expect("Tcl 9 source tree discovery")
    else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert_eq!(source_tree.patchlevel, "9.0.4", "real-library oracle pin");

    std::thread::Builder::new()
        .name("tcltest-package-child".to_owned())
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let upstream = fs::read_to_string(source_tree.tests_dir().join("package.test"))
                .expect("read package.test");
            let (prelude, _) = upstream
                .split_once("test package-1.1 {")
                .expect("child prelude");
            let definition =
                upstream_test_definition(&upstream, "test package-1.1 {", "test package-1.2 {")
                    .expect("extract upstream package-1.1");
            let cleanup = "\nset auto_path $oldPath\n";
            let (_, cleanup_tail) = upstream.rsplit_once(cleanup).expect("child cleanup");
            let fixture = FixtureDir::new();
            let script = fixture.0.join("package-child.test");
            fs::write(
                &script,
                format!("{prelude}{definition}{cleanup}{cleanup_tail}"),
            )
            .expect("write focused untouched upstream sections");

            let bytes = Rc::new(RefCell::new(Vec::new()));
            let mut vm = configure_vm(
                Vm::with_output(Box::new(Capture(Rc::clone(&bytes)))),
                &source_tree.library_dir(),
            );
            let init = vm.init_library();
            assert!(init.code.is_ok(), "{}", init.result.to_str());
            let script = format!(
                "source {}",
                tcl_syntax::list::list_element(&script.to_string_lossy())
            );
            let completion = vm
                .eval_source(&script)
                .expect("compile focused upstream child");
            let output = String::from_utf8_lossy(&bytes.borrow()).into_owned();
            assert!(
                completion.code.is_ok(),
                "{}\n{output}",
                completion.result.to_str()
            );
            assert!(
                output.contains("Total\t1\tPassed\t1\tSkipped\t0\tFailed\t0"),
                "{output}"
            );
        })
        .expect("spawn upstream package child")
        .join()
        .expect("upstream package child fixture");
}

/// The selected upstream Tcl 9.0.4 library is the production proof: init must
/// install its package-unknown callback, and `tcltest` must be found by normal
/// `package require`, never by a direct source in the driver.
#[test]
fn real_tcl_9_0_4_init_discovers_tcltest_via_package_require() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(source_tree) = locate_source_tree(&repo_root, TclVersion::V9_0, None)
        .expect("Tcl 9 source tree discovery")
    else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert_eq!(source_tree.patchlevel, "9.0.4", "real-library oracle pin");

    let mut vm = vm_for_library(&source_tree.library_dir());
    let init = vm.init_library();
    assert!(
        init.code.is_ok(),
        "real Tcl 9.0.4 init.tcl failed: {}",
        init.result.to_str()
    );
    let required = vm
        .eval_source("package require -exact tcltest 2.5.11")
        .expect("compile tcltest package require");
    assert!(
        required.code.is_ok(),
        "tcltest package discovery failed: {}",
        required.result.to_str()
    );
    assert_eq!(&*required.result.to_str(), "2.5.11");
    assert!(
        vm.get_var("::tcltest::numTests(Total)").is_some(),
        "package require did not load the tcltest namespace"
    );
}

/// All sixteen original `package-1.*` definitions use the autoloaded
/// qualified alias provided by the real Tcl 9.0.4 library (#2188).
#[test]
fn upstream_package_create_autoloads_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "package.test",
        "test package-1.1 {",
        "test package-2.1 {",
        "tcltest-package-create",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "upstream package creation failed: {error}\n{output}");
    assert!(
        output.contains("Total\t16\tPassed\t16\tSkipped\t0\tFailed\t0"),
        "{output}"
    );
}

/// Run the Tcl 9.0.4 package loader completion cases verbatim, including
/// break, continue, return, and custom return codes in both discovery hooks.
#[test]
fn upstream_package_badresult_definitions_pass_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "package.test",
        "test package-3.35.1 {",
        "test package-3.44 {",
        "tcltest-package-badresult",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(
        ok,
        "focused upstream package.test failed: {error}\n{output}"
    );
    assert!(
        output.contains("Total\t9\tPassed\t9\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream package BADRESULT summary: {output:?}"
    );
}

/// Run Tcl 9.0.4's package-3.54 verbatim: a coroutine suspends inside the
/// `package ifneeded` loader and its resume completes the require (#2200).
#[test]
fn upstream_package_require_coroutine_support_passes_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "package.test",
        "test package-3.54 {",
        "test package-4.1 {",
        "tcltest-package-coroutine",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(
        ok,
        "focused upstream package.test failed: {error}\n{output}"
    );
    assert!(
        output.contains("Total\t1\tPassed\t1\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream package-3.54 summary: {output:?}"
    );
}

/// Execute a bounded slice of one pinned upstream test file through the real
/// Tcl 9.0.4 `init.tcl` and `tcltest` package.
fn run_upstream_definitions(
    test_file: &'static str,
    start_marker: &'static str,
    next_marker: &'static str,
    thread_name: &'static str,
) -> Option<(bool, String, String)> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source_tree = locate_source_tree(&repo_root, TclVersion::V9_0, None)
        .expect("Tcl 9 source tree discovery")?;
    assert_eq!(source_tree.patchlevel, "9.0.4", "real-library oracle pin");

    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name(thread_name.to_owned())
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let bytes = Rc::new(RefCell::new(Vec::new()));
            let vm = Vm::with_output(Box::new(Capture(Rc::clone(&bytes))));
            let mut vm = configure_vm(vm, &source_tree.library_dir());
            let init = vm.init_library();
            if !init.code.is_ok() {
                sender
                    .send((false, init.result.to_str().to_string(), String::new()))
                    .expect("report init failure");
                return;
            }
            let test_path = source_tree.tests_dir().join(test_file);
            let test_source = fs::read_to_string(&test_path).expect("read pinned upstream test");
            let definitions = upstream_test_definition(&test_source, start_marker, next_marker)
                .expect("extract pinned upstream definition");
            let script = format!(
                "package require tcltest\n\
                 namespace import -force ::tcltest::*\n\
                 {definitions}\n\
                 ::tcltest::cleanupTests\n",
            );
            let run = vm
                .eval_source(&script)
                .expect("compile focused upstream definitions");
            let output = String::from_utf8_lossy(&bytes.borrow()).into_owned();
            sender
                .send((run.code.is_ok(), run.result.to_str().to_string(), output))
                .expect("report focused upstream definitions");
        })
        .expect("spawn focused upstream definitions");

    // Loading real init.tcl/tcltest dominates these small slices and can take
    // several minutes under a contended test runner.
    let result = match receiver.recv_timeout(Duration::from_secs(300)) {
        Ok(result) => result,
        Err(RecvTimeoutError::Disconnected) => {
            worker.join().expect("focused upstream worker panicked");
            unreachable!("worker exited without reporting")
        }
        Err(RecvTimeoutError::Timeout) => {
            panic!("focused upstream {test_file} did not finish within 300 seconds")
        }
    };
    worker.join().expect("focused upstream worker panicked");
    Some(result)
}

/// Run the upstream binary/UTF-8 channel cases through the real
/// Tcl 9.0.4 `init.tcl` and `tcltest`, then pin strict-profile prefix output
/// with the same setup as upstream io-75.9.  The upstream io-75.9 body uses a
/// bidirectional streaming channel, which this focused output change does not
/// add, so its output half is retained here and the file prefix is inspected
/// from Rust after tcltest closes it.
#[test]
fn upstream_channel_output_cases_use_real_tcltest() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(source_tree) = locate_source_tree(&repo_root, TclVersion::V9_0, None)
        .expect("Tcl 9 source tree discovery")
    else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert_eq!(source_tree.patchlevel, "9.0.4", "real-library oracle pin");

    let io_source =
        fs::read_to_string(source_tree.tests_dir().join("io.test")).expect("read pinned io.test");
    let io_39_14 = upstream_test_definition(&io_source, "test io-39.14 {", "test io-39.15 {")
        .expect("extract io-39.14");
    let io_39_15 = upstream_test_definition(&io_source, "test io-39.15 {", "test io-39.16 {")
        .expect("extract io-39.15");
    let fixture = FixtureDir::new();
    let path1 = fixture.0.join("io-39.bin");
    let path2 = fixture.0.join("io-75.bin");
    let bytes = Rc::new(RefCell::new(Vec::new()));
    let mut vm = configure_vm(
        Vm::with_output(Box::new(Capture(Rc::clone(&bytes)))),
        &source_tree.library_dir(),
    );
    let init = vm.init_library();
    assert!(
        init.code.is_ok(),
        "real Tcl 9.0.4 init.tcl failed: {}",
        init.result.to_str()
    );
    let script = format!(
        "package require tcltest\n\
         namespace import -force ::tcltest::*\n\
         set path(test1) {}\n\
         set path(test2) {}\n\
         {io_39_14}\n\
         {io_39_15}\n\
         test io-75.9-native {{strict output conversion keeps its valid prefix}} -setup {{\n\
             set f [open $path(test2) w]\n\
             fconfigure $f -encoding iso8859-1 -profile strict\n\
         }} -body {{\n\
             set code [catch {{puts -nonewline $f \"A\\u2022\"}} msg opts]\n\
             close $f\n\
             list $code [string match {{error writing \"*\": invalid or incomplete multibyte or wide character}} $msg] [dict get $opts -errorcode]\n\
         }} -result [list 1 1 {{POSIX EILSEQ {{invalid or incomplete multibyte or wide character}}}}]\n\
         ::tcltest::cleanupTests\n",
        tcl_syntax::list::list_element(&path1.to_string_lossy()),
        tcl_syntax::list::list_element(&path2.to_string_lossy()),
    );
    let completion = vm
        .eval_source(&script)
        .expect("compile upstream channel cases");
    assert!(
        completion.code.is_ok(),
        "channel tcltest execution failed: {}",
        completion.result.to_str()
    );
    assert_eq!(
        fs::read(path2).expect("read strict output prefix"),
        b"A",
        "io-75.9 strict conversion must retain the valid byte prefix"
    );
    let summary = String::from_utf8(bytes.borrow().clone()).expect("tcltest output is UTF-8");
    assert!(
        summary.contains("Total\t3\tPassed\t3\tSkipped\t0\tFailed\t0"),
        "{summary}"
    );
}

/// The first upstream `set` definition reaches `cleanupTests` through the
/// real init/require path and emits the summary that xtask parses.
#[test]
fn upstream_set_stem_emits_a_parseable_summary_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "set.test",
        "test set-1.1 {",
        "test set-1.2 {",
        "tcltest-set-stem",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream set.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t1\tPassed\t1\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream set-1.1 summary: {output:?}"
    );
}

/// Tcl 9.0.4's canonical array-read trace mutation cases run verbatim through
/// the real startup and `tcltest` package. They exercise key snapshotting,
/// element removal, and whole-array destruction during `array get`.
#[test]
fn upstream_array_get_read_trace_definitions_pass_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "trace.test",
        "test trace-1.11 {",
        "# Basic write-tracing",
        "tcltest-array-get-read-traces",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream trace.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t4\tPassed\t4\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream trace-1.11/1.14 summary: {output:?}"
    );
}

/// The four upstream `dict info` definitions are executed verbatim through
/// Tcl 9.0.4's real `tcltest` package. They cover a successful result, both
/// arity errors, and malformed-dictionary validation without restating the
/// upstream bodies in this harness.
#[test]
fn upstream_dict_info_definitions_pass_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "dict.test",
        "test dict-10.1 {",
        "test dict-11.1 {",
        "tcltest-dict-info",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream dict.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t4\tPassed\t4\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream dict-10 summary: {output:?}"
    );
}

/// Tcl 9.0.4's array-search mutation tests require `try` to bind the body's
/// complete error options, including `-errorinfo`.
#[test]
fn upstream_var_search_mutation_handlers_receive_errorinfo() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "var.test",
        "test var-23.10 {",
        "test var-23.12 {",
        "tcltest-var-search-mutation",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream var.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t2\tPassed\t2\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream var-23.10/23.11 summary: {output:?}"
    );
}

/// Tcl 9.0.4's canonical shifted-context cases prove that `UP 1` is stamped
/// where the inner command errors, even when that error is caught before the
/// surrounding `uplevel` invocation returns.
#[test]
fn upstream_error_shifted_context_definitions_pass_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "error.test",
        "test error-4.6 {",
        "test error-5.1 {",
        "tcltest-error-shifted-context",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream error.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t3\tPassed\t3\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream error-4.6/4.7/4.8 summary: {output:?}"
    );
}

#[test]
fn upstream_error_stack_reset_preserves_shifted_context() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "error.test",
        "test error-6.10 {",
        "test error-7.1 {",
        "tcltest-error-stack-reset",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream error.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t1\tPassed\t1\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream error-6.10 summary: {output:?}"
    );
}

#[test]
fn upstream_invalid_error_stack_preserves_shifted_context() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "result.test",
        "test result-6.4 {",
        "# cleanup",
        "tcltest-result-error-stack",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(ok, "focused upstream result.test failed: {error}\n{output}");
    assert!(
        output.contains("Total\t2\tPassed\t2\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream result-6.4/6.5 summary: {output:?}"
    );
}

/// Tcl's own active-frame namespace deletion block exercises immediate and
/// deferred command/variable teardown, including re-entrant delete traces.
#[test]
fn upstream_namespace_active_deletion_definitions_pass_after_real_startup() {
    let Some((ok, error, output)) = run_upstream_definitions(
        "namespace.test",
        "test namespace-7.1 {",
        "test namespace-7.7 {",
        "tcltest-namespace-active-delete",
    ) else {
        eprintln!("skipping: no Tcl 9.0.4 source tree available");
        return;
    };
    assert!(
        ok,
        "focused upstream namespace.test failed: {error}\n{output}"
    );
    assert!(
        output.contains("Total\t6\tPassed\t6\tSkipped\t0\tFailed\t0"),
        "missing parseable upstream namespace-7.1..7.6 summary: {output:?}"
    );
}

// Compile the real example entry into this existing product-test target.
#[path = "../examples/run_test.rs"]
mod test_runner;

#[test]
fn runner_filters_reach_real_child_library() {
    const CHILD_CASE: &str = "TCL_RUN_TEST_REGRESSION_CASE";
    if let Ok(case) = std::env::var(CHILD_CASE) {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let match_filter = "keep* {a b} {x;y} {$money}";
        let skip_filter = "keep-skip {x;y}";
        let (file, options, expected_status) = match case.as_str() {
            "exact" => ("run_test_child_argv.test", vec!["-match", "package-1.*"], 0),
            "none" => ("run_test_filters.test", vec![], 0),
            "match" => ("run_test_filters.test", vec!["-match", match_filter], 0),
            "both" => (
                "run_test_filters.test",
                vec!["-match", match_filter, "-skip", skip_filter],
                0,
            ),
            "reverse" => (
                "run_test_filters.test",
                vec!["-skip", skip_filter, "-match", match_filter],
                0,
            ),
            "long" => (
                "run_test_filters.test",
                vec!["--match", match_filter, "--skip", skip_filter],
                0,
            ),
            "missing" => ("run_test_filters.test", vec!["--match"], 2),
            "duplicate" => (
                "run_test_filters.test",
                vec!["--match", match_filter, "--match", match_filter],
                2,
            ),
            other => panic!("unknown runner child case {other}"),
        };
        let fixture = fixtures.join(file);
        assert!(
            fixture.is_file(),
            "missing runner fixture: {}",
            fixture.display()
        );
        let mut arguments = vec![fixture.to_string_lossy().into_owned()];
        arguments.extend(options.into_iter().map(str::to_owned));
        assert_eq!(
            test_runner::run_with_args(arguments),
            expected_status,
            "{case}"
        );
        return;
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source_tree = locate_source_tree(&root, TclVersion::V9_0, None)
        .expect("discover pinned Tcl source tree")
        .expect("the runner product regression requires the pinned Tcl 9 source tree");
    let executable = std::env::current_exe().expect("current product-test executable");
    for case in [
        "exact",
        "none",
        "match",
        "both",
        "reverse",
        "long",
        "missing",
        "duplicate",
    ] {
        let output = std::process::Command::new(&executable)
            .args([
                "--exact",
                "runner_filters_reach_real_child_library",
                "--nocapture",
            ])
            .env(CHILD_CASE, case)
            .env("TCL_LIBRARY", source_tree.library_dir())
            .env_remove("TCL_BACKEND_CONSTRAINTS")
            .env_remove("TCL_TEST_VERBOSE")
            .env_remove("TCLTEST_OPTIONS")
            .output()
            .expect("run isolated runner regression");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{case}: {stdout}\n{stderr}");
        match case {
            "exact" => assert!(stdout.contains("run_test child argv OK"), "{stdout}"),
            "missing" => assert!(stderr.contains("requires a value"), "{stderr}"),
            "duplicate" => assert!(stderr.contains("may be supplied only once"), "{stderr}"),
            _ => assert!(stdout.contains("run_test filters OK"), "{stdout}"),
        }
    }
}
