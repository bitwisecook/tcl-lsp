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

//! Cross-version `info` surface vectors for the bytecode VM.
//!
//! The selected runtime release controls both its reported version and which
//! math-function builtins may appear in `info functions` / `info commands`.
//! Every vector is run against the VM and, when available, its matching C Tcl
//! release, so this command-table view cannot drift from the registry surface.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_dialect::TclVersion;

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn vm_output(src: &str, version: TclVersion) -> String {
    let profile = tcl_registry::model::ingress::resolve_environment(version.dialect_profile_name())
        .analyser_profile();
    let capture = Capture::default();
    let mut vm = tcl_vm::test_support::native_vm_for_profile(profile, Box::new(capture.clone()));
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let _ = vm.try_eval_source(src).expect("original source provider");
    String::from_utf8_lossy(&capture.0.borrow())
        .trim()
        .to_owned()
}

fn tclsh_output(bin_env: &str, names: &[&str], src: &str) -> Option<String> {
    let release = std::iter::once(bin_env)
        .chain(names.iter().copied())
        .find_map(oracle_release)
        .unwrap_or_else(|| panic!("no Tcl release named by {bin_env} / {names:?}"));
    shared_tclsh_output(release, src)
}

/// The release a `TCLSH86` variable or `tclsh8.6` binary name stands for.
fn oracle_release(name: &str) -> Option<tcl_dialect::TclVersion> {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    tcl_dialect::TclVersion::ALL
        .into_iter()
        .find(|version| version.version_string().replace('.', "") == digits)
}

/// `src` under the shared oracle locator: a missing interpreter is reported,
/// or fails the test when `TCL_LSP_REQUIRE_TCLSH` requires the release.
fn shared_tclsh_output(release: tcl_dialect::TclVersion, src: &str) -> Option<String> {
    let tclsh = tcl_test_support::witness_tclsh(release)?;
    let outcome =
        tcl_test_support::run_script(&tclsh.path, src.as_bytes()).expect("the oracle runs");
    Some(String::from_utf8_lossy(&outcome.stdout).trim().to_owned())
}

const SCRIPT: &str = "puts [info tclversion]\n\
    puts [list [info functions sin] [info commands ::tcl::mathfunc::sin] \\
    [info functions isfinite] [info commands ::tcl::mathfunc::isfinite]]\n";

struct Vector {
    version: TclVersion,
    expected: &'static str,
    env: &'static str,
    tclsh: &'static [&'static str],
}

const VECTORS: &[Vector] = &[
    Vector {
        version: TclVersion::V8_4,
        expected: "8.4\nsin {} {} {}",
        env: "TCL_LSP_TCLSH84",
        tclsh: &["tclsh8.4"],
    },
    Vector {
        version: TclVersion::V8_5,
        expected: "8.5\nsin ::tcl::mathfunc::sin {} {}",
        env: "TCL_LSP_TCLSH85",
        tclsh: &["tclsh8.5"],
    },
    Vector {
        version: TclVersion::V8_6,
        expected: "8.6\nsin ::tcl::mathfunc::sin {} {}",
        env: "TCL_LSP_TCLSH86",
        tclsh: &["tclsh8.6"],
    },
    Vector {
        version: TclVersion::V9_0,
        expected: "9.0\nsin ::tcl::mathfunc::sin isfinite ::tcl::mathfunc::isfinite",
        env: "TCL_LSP_TCLSH90",
        tclsh: &["tclsh9.0"],
    },
    Vector {
        version: TclVersion::V9_1,
        expected: "9.1\nsin ::tcl::mathfunc::sin isfinite ::tcl::mathfunc::isfinite",
        env: "TCL_LSP_TCLSH91",
        tclsh: &["tclsh9.1"],
    },
];

#[test]
fn selected_runtime_surface_matches_the_cross_version_vectors() {
    crate::install_surfaces();
    for vector in VECTORS {
        assert_eq!(
            vm_output(SCRIPT, vector.version),
            vector.expected,
            "{:?}",
            vector.version
        );
    }
}

#[test]
fn vectors_match_real_tclsh_when_available() {
    crate::install_surfaces();
    let mut ran = 0;
    for vector in VECTORS {
        if let Some(actual) = tclsh_output(vector.env, vector.tclsh, SCRIPT) {
            assert_eq!(actual, vector.expected, "{:?}", vector.version);
            ran += 1;
        }
    }
    if ran == 0 {
        eprintln!("skipping: no versioned tclsh binaries found");
    }
}

const TCL_OO_86_SCRIPT: &str = "oo::class create C {}\n\
    set o [C new]\n\
    puts [info object cl $o]\n\
    catch {info object creationid $o} message\n\
    puts $message\n\
    catch {info object properties $o} message\n\
    puts $message\n\
    catch {info class definitionnamespace C} message\n\
    puts $message\n\
    catch {info object bogus $o} message\n\
    puts $message\n";

const TCL_OO_90_SCRIPT: &str = "oo::class create C {}\n\
    set o [C new]\n\
    puts [info object cl $o]\n\
    puts [string is integer -strict [info object creationid $o]]\n\
    puts [info object properties $o]\n\
    catch {info object bogus $o} message\n\
    puts $message\n\
    catch {info class def C nope} message\n\
    puts $message\n";

#[test]
fn tcloo_info_ensembles_follow_the_selected_release() {
    crate::install_surfaces();
    // Exact oracle output from /home/jimd/src/tcl9.0.4 and tclsh 8.6.17.
    assert_eq!(
        vm_output(TCL_OO_86_SCRIPT, TclVersion::V8_6),
        "::C\n\
unknown or ambiguous subcommand \"creationid\": must be call, class, definition, filters, forward, isa, methods, methodtype, mixins, namespace, variables, or vars\n\
unknown or ambiguous subcommand \"properties\": must be call, class, definition, filters, forward, isa, methods, methodtype, mixins, namespace, variables, or vars\n\
unknown or ambiguous subcommand \"definitionnamespace\": must be call, constructor, definition, destructor, filters, forward, instances, methods, methodtype, mixins, subclasses, superclasses, or variables\n\
unknown or ambiguous subcommand \"bogus\": must be call, class, definition, filters, forward, isa, methods, methodtype, mixins, namespace, variables, or vars"
    );
    assert_eq!(
        vm_output(TCL_OO_90_SCRIPT, TclVersion::V9_0),
        "::C\n1\n\n\
unknown or ambiguous subcommand \"bogus\": must be call, class, creationid, definition, filters, forward, isa, methods, methodtype, mixins, namespace, properties, variables, or vars\n\
unknown or ambiguous subcommand \"def\": must be call, constructor, definition, definitionnamespace, destructor, filters, forward, instances, methods, methodtype, mixins, properties, subclasses, superclasses, or variables"
    );
}

#[test]
fn tcloo_info_vectors_match_real_tclsh_when_available() {
    crate::install_surfaces();
    for (env, names, script, expected) in [
        (
            "TCL_LSP_TCLSH86",
            &["tclsh8.6"][..],
            TCL_OO_86_SCRIPT,
            vm_output(TCL_OO_86_SCRIPT, TclVersion::V8_6),
        ),
        (
            "TCL_LSP_TCLSH90",
            &["tclsh9.0"][..],
            TCL_OO_90_SCRIPT,
            vm_output(TCL_OO_90_SCRIPT, TclVersion::V9_0),
        ),
    ] {
        if let Some(actual) = tclsh_output(env, names, script) {
            assert_eq!(actual, expected);
        }
    }
}

/// `tcl::unsupported::representation` (format-20.1's probe) with addresses
/// and counts masked, as tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 print
/// it. A constant `dict create` stays a dict through `format %s`; a double's
/// internal rep is its `%g` from 9.0 and its bits before.
const REPRESENTATION_SCRIPT: &str = r"if {[catch {tcl::unsupported::representation x} m]} {
    puts $m
} else {
    proc rep {v} {
        set d [tcl::unsupported::representation $v]
        regsub -all {0x[0-9a-f]+|\(nil\)} [regsub {refcount of [0-9]+} $d {refcount of N}] P
    }
    set x [dict create a b c d]
    format %s $x
    puts [string match {value is a dict *} [tcl::unsupported::representation $x]]
    puts [rep [expr {1.5 * 2}]]
    puts [rep [list a b]]
    set i 42
    incr i
    puts [rep $i]
    puts [rep abcdefghijklmnopq]
    catch {tcl::unsupported::representation} m
    puts $m
    catch {::tcl::unsupported::representation a b} m
    puts $m
}
";

const REPRESENTATION_ABSENT: &str = r#"invalid command name "tcl::unsupported::representation""#;
const REPRESENTATION_86: &str = r#"1
value is a double with a refcount of N, object pointer at P, internal representation P:P, no string representation
value is a list with a refcount of N, object pointer at P, internal representation P:P, no string representation
value is a int with a refcount of N, object pointer at P, internal representation P:P, no string representation
value is a pure string with a refcount of N, object pointer at P, string representation "abcdefghijklm..."
wrong # args: should be "tcl::unsupported::representation value"
wrong # args: should be "::tcl::unsupported::representation value""#;
const REPRESENTATION_90: &str = r#"1
value is a double with a refcount of N, object pointer at P, internal representation 3, no string representation
value is a list with a refcount of N, object pointer at P, internal representation P:P, no string representation
value is a int with a refcount of N, object pointer at P, internal representation P:P, no string representation
value is a pure string with a refcount of N, object pointer at P, string representation "abcdefghijklm..."
wrong # args: should be "tcl::unsupported::representation value"
wrong # args: should be "::tcl::unsupported::representation value""#;

fn representation_vectors() -> [(TclVersion, &'static str, &'static str, &'static str); 5] {
    [
        (
            TclVersion::V8_4,
            REPRESENTATION_ABSENT,
            "TCL_LSP_TCLSH84",
            "tclsh8.4",
        ),
        (
            TclVersion::V8_5,
            REPRESENTATION_ABSENT,
            "TCL_LSP_TCLSH85",
            "tclsh8.5",
        ),
        (
            TclVersion::V8_6,
            REPRESENTATION_86,
            "TCL_LSP_TCLSH86",
            "tclsh8.6",
        ),
        (
            TclVersion::V9_0,
            REPRESENTATION_90,
            "TCL_LSP_TCLSH90",
            "tclsh9.0",
        ),
        (
            TclVersion::V9_1,
            REPRESENTATION_90,
            "TCL_LSP_TCLSH91",
            "tclsh9.1",
        ),
    ]
}

#[test]
fn representation_reports_the_value_as_each_release_does() {
    crate::install_surfaces();
    for (version, expected, _, _) in representation_vectors() {
        assert_eq!(
            vm_output(REPRESENTATION_SCRIPT, version),
            expected,
            "{version:?}"
        );
    }
}

#[test]
fn representation_vectors_match_real_tclsh_when_available() {
    crate::install_surfaces();
    let mut ran = 0;
    for (version, expected, env, tclsh) in representation_vectors() {
        if let Some(actual) = tclsh_output(env, &[tclsh], REPRESENTATION_SCRIPT) {
            assert_eq!(actual, expected, "{version:?}");
            ran += 1;
        }
    }
    if ran == 0 {
        eprintln!("skipping: no versioned tclsh binaries found");
    }
}
