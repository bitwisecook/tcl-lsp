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

//! Behaviour tests moved from `tcl-vm`'s `cmd_info::tests`.

use crate::prelude::*;
use tcl_dialect::TclVersion;

#[test]
fn original_info_complete_keeps_string_worker_and_document_source_configuration_separate() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Six original String observation fields under actual fixture ingress;
    // no native header encoding or entered-source equivalence is inferred.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(engine));
        let jim = engine == "jim";
        let modern = matches!(engine, "tcl9.0" | "tcl9.1");
        for (source, expected) in [
            ("set x ${a{}", !modern),
            ("set x {*}{", engine == "tcl8.4"),
            ("set x \\", !jim),
            ("set x \\\n", jim),
            ("set x \"a\"b {", !jim),
            ("# c\\\r\n", true),
        ] {
            let original = Value::string(source);
            let completion = vm
                .try_invoke_command("info", &[Value::string("complete"), original])
                .unwrap();
            assert_eq!(
                completion.code,
                Code::Ok,
                "{engine}/{source:?}: {completion:?}"
            );
            assert_eq!(
                vm.native_string_bytes(&completion.result).unwrap().as_ref(),
                if expected { b"1" } else { b"0" },
                "{engine}/{source:?}"
            );
        }
    }
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    vm.set_dialect_profile(tcl_vm::test_support::profile("tcl8.4"));
    assert_eq!(vm.source_is_complete("set x ${a{}"), Ok(true));
    let completion = vm
        .try_invoke_command(
            "info",
            &[Value::string("complete"), Value::string("set x ${a{}")],
        )
        .unwrap();
    assert_eq!(completion.code, Code::Ok);
    assert_eq!(
        vm.native_string_bytes(&completion.result).unwrap().as_ref(),
        b"0"
    );
    assert_eq!(vm.source_is_complete("# c\\\r\n"), Ok(false));
}

#[test]
fn original_info_functions_follow_selected_native_script_and_helpers() {
    crate::install_surfaces();
    // Native controls: naming.info.functions-native-script
    // docs/design/analysis/name-resolution-proofs/info-functions-native-script.md
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_vm::test_support::profile(engine);
        let mut vm = crate::fixture::core(profile);
        vm.set_compiler(Box::new(
            tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile),
        ));
        let completion = vm
            .eval_source("info functions sin")
            .unwrap_or_else(|error| panic!("{engine}/info functions sin: {error:?}"));
        assert_eq!(completion.code, Code::Ok, "{engine}: {completion:?}");
        assert_eq!(
            vm.native_string_bytes(&completion.result).unwrap().as_ref(),
            b"sin",
            "{engine}"
        );
        let completion = vm.eval_source("namespace eval ::InfoScope085 {namespace eval tcl::mathfunc {proc local085 {} {return LOCAL}}; info functions local085}").unwrap();
        assert_eq!(completion.code, Code::Ok, "{engine}: {completion:?}");
        let expected: &[u8] = if engine == "tcl8.4" { b"" } else { b"local085" };
        assert_eq!(
            vm.native_string_bytes(&completion.result).unwrap().as_ref(),
            expected,
            "{engine}"
        );
        if engine != "tcl8.4" {
            let completion = vm.eval_source("rename ::apply ::SavedInfoApply085; proc ::apply args {error APPLY_HELPER085}; info functions sin").unwrap();
            assert_eq!(completion.code, Code::Error, "{engine}: {completion:?}");
            assert_eq!(
                vm.native_string_bytes(&completion.result).unwrap().as_ref(),
                b"APPLY_HELPER085",
                "{engine}"
            );
        }
    }
}

#[test]
fn original_info_loaded_uses_counted_interpreter_path_elements() {
    crate::install_surfaces();
    // Native controls: naming.info.loaded-original-interpreter-path
    // docs/design/analysis/name-resolution-proofs/info-loaded-original-interpreter-path.md
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_vm::test_support::profile(engine);
        let mut vm = crate::fixture::core(profile);
        vm.set_compiler(Box::new(
            tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile),
        ));
        for source in [
            "info loaded {}",
            "interp create InfoParent085; interp eval InfoParent085 {interp create InfoChild085}; info loaded {InfoParent085 InfoChild085}",
            "set child [binary format H* 496e666f5a65726f30383500ff]; interp create $child; info loaded $child",
        ] {
            let completion = vm.eval_source(source).unwrap();
            assert_eq!(completion.code, Code::Ok, "{engine}: {completion:?}");
            assert_eq!(
                completion.result.resident_string_bytes().unwrap().as_ref(),
                b"",
                "{engine}"
            );
        }
        let completion = vm.eval_source("info loaded MissingInfo085").unwrap();
        assert_eq!(completion.code, Code::Error, "{engine}: {completion:?}");
        assert_eq!(
            completion.result.resident_string_bytes().unwrap().as_ref(),
            b"could not find interpreter \"MissingInfo085\"",
            "{engine}"
        );
    }
}

fn info(vm: &mut Vm, subcommand: &str) -> Completion<Value> {
    crate::fixture::call(vm, "info", &[Value::string(subcommand)])
}

#[test]
fn actual_jim_version_report_does_not_read_tcl_bootstrap_globals() {
    crate::install_surfaces();
    // Source proof: naming.info.version-source-owner
    // docs/design/analysis/name-resolution-proofs/info-version-source-owner.md
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    assert!(vm.get_var("::tcl_patchLevel").is_none());
    for member in ["patchlevel", "version"] {
        let result = vm
            .try_invoke_command("info", &[Value::new_native_string_bytes(member.as_bytes())])
            .unwrap();
        assert_eq!(result.code, Code::Ok, "{result:?}");
        assert_eq!(
            result.result.resident_string_bytes().unwrap().as_ref(),
            b"0.84"
        );
    }
    assert_eq!(
        vm.try_invoke_command(
            "set",
            &[Value::string("::tcl_patchLevel"), Value::string("FOREIGN")]
        )
        .unwrap()
        .code,
        Code::Ok
    );
    assert_eq!(
        vm.try_invoke_command("info", &[Value::string("patchlevel")])
            .unwrap()
            .result
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"0.84"
    );
}

#[test]
fn release_info_reads_the_selected_runtime_globals() {
    crate::install_surfaces();
    for (version, expected_version, expected_patchlevel) in [
        (TclVersion::V8_4, "8.4", "8.4.20"),
        (TclVersion::V8_5, "8.5", "8.5.19"),
        (TclVersion::V8_6, "8.6", "8.6.18"),
        (TclVersion::V9_0, "9.0", "9.0.4"),
        (TclVersion::V9_1, "9.1", "9.1.0"),
    ] {
        let mut vm = tcl_vm::test_support::native_vm();
        vm.set_runtime_version(version);
        // TP: each runtime surface reports its own version table entry.
        assert_eq!(
            info(&mut vm, "tclversion").result.to_str().as_ref(),
            expected_version
        );
        assert_eq!(
            info(&mut vm, "patchlevel").result.to_str().as_ref(),
            expected_patchlevel
        );
    }

    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_runtime_version(TclVersion::V8_6);
    vm.set_var("::tcl_version", Value::string("override"))
        .expect("set release global");
    // FP guard: the command reads Tcl's live global, rather than a second
    // hard-coded release value.
    assert_eq!(
        info(&mut vm, "tclversion").result.to_str().as_ref(),
        "override"
    );
    assert!(vm.unset_var("::tcl_patchLevel"));
    // FN: a missing release global has C Tcl's normal variable error.
    let missing = info(&mut vm, "patchlevel");
    assert!(!missing.code.is_ok());
    assert_eq!(
        missing.result.to_str().as_ref(),
        "can't read \"tcl_patchLevel\": no such variable"
    );
}

#[test]
fn errorstack_surface_follows_the_selected_runtime_release() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.5"));
    assert!(!info(&mut vm, "errorstack").code.is_ok());

    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let result = info(&mut vm, "errorstack");
    assert!(result.code.is_ok());
    assert!(result.result.as_list().expect("TIP 348 list").is_empty());
}

#[test]
fn shared_library_extension_comes_from_the_platform_owner() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    assert_eq!(
        info(&mut vm, "sharedlibextension").result.to_str().as_ref(),
        tcl_platform::bootstrap::SHARED_LIBRARY_EXTENSION
    );
}

#[test]
fn original_info_loaded_empty_result_uses_actual_c_constructor_without_list_cache() {
    crate::install_surfaces();
    // naming.info.loaded-original-interpreter-path
    // docs/design/analysis/name-resolution-proofs/info-loaded-original-interpreter-path.md
    // Software snapshots of actual selected core recipes; no external C header measurement.
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(engine));
        let result = vm
            .try_invoke_command("info", &[Value::string("loaded"), Value::string("")])
            .unwrap();
        assert_eq!(result.code, Code::Ok, "{engine}");
        let original = result.result.native_object_snapshot();
        assert_eq!(original.resident.unwrap().as_ref(), b"", "{engine}");
        assert_eq!(
            original.cache,
            tcl_syntax::native_object::NativeObjectCacheSnapshot::None,
            "{engine}"
        );
    }
}

/// `info functions` and the commands in `tcl::mathfunc`, for `vm`.
fn math_surfaces(vm: &mut Vm) -> (Vec<String>, Vec<String>) {
    let words = |vm: &mut Vm, name: &str, arguments: &[&str]| -> Vec<String> {
        let arguments: Vec<_> = arguments.iter().map(|word| Value::string(*word)).collect();
        let result = crate::fixture::call(vm, name, &arguments);
        assert_eq!(result.code, Code::Ok, "{name}: {:?}", result.result);
        result
            .result
            .as_list()
            .unwrap()
            .iter()
            .map(|word| {
                let word = word.to_str();
                word.rsplit("::").next().unwrap().to_owned()
            })
            .collect()
    };
    (
        words(vm, "info", &["functions"]),
        words(vm, "info", &["commands", "::tcl::mathfunc::*"]),
    )
}

/// `info functions` and `tcl::mathfunc` follow the release: 8.6 has no
/// `isfinite`, 9.0 has it in both, and 8.4 lists `sin` as a function with
/// no `tcl::mathfunc` command.
#[test]
fn math_enumeration_follows_the_registry_selected_surface() {
    crate::install_surfaces();
    let mut old = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl8.6"));
    let (functions, commands) = math_surfaces(&mut old);
    assert!(functions.iter().all(|name| name != "isfinite"));
    assert!(commands.iter().all(|name| name != "isfinite"));
    assert!(functions.iter().any(|name| name == "sin"));

    let mut modern = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
    let (functions, commands) = math_surfaces(&mut modern);
    assert!(functions.iter().any(|name| name == "isfinite"));
    assert!(commands.iter().any(|name| name == "isfinite"));

    let mut fixed = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl8.4"));
    let (functions, commands) = math_surfaces(&mut fixed);
    assert!(functions.iter().any(|name| name == "sin"));
    assert!(commands.iter().all(|name| name != "sin"));
}

struct NoteLoaded;

impl tcl_vm::NativeCommand for NoteLoaded {
    fn invoke(&self, vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        vm.library_loaded("CHILD539", "Child539");
        Completion::new(Code::Ok, Value::empty(), Value::empty())
    }
}

/// `info loaded` lists each interpreter's own libraries; a deleted child's
/// path is an error.
#[test]
fn original_info_loaded_inventory_follows_selected_child_and_refuses_retired_id() {
    crate::install_surfaces();
    let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
    vm.library_loaded("ROOT539", "Root539");
    assert_eq!(
        crate::fixture::eval(&mut vm, "interp create Child539").code,
        Code::Ok
    );
    assert!(vm.register_child_native_command("Child539", "note", Rc::new(NoteLoaded)));
    assert_eq!(
        crate::fixture::eval(&mut vm, "interp eval Child539 note").code,
        Code::Ok
    );
    let loaded = |vm: &mut Vm, path: &str| {
        let result =
            crate::fixture::call(vm, "info", &[Value::string("loaded"), Value::string(path)]);
        (result.code, result.result.to_str().to_string())
    };
    assert_eq!(
        loaded(&mut vm, ""),
        (Code::Ok, "{ROOT539 Root539}".to_owned())
    );
    assert_eq!(
        loaded(&mut vm, "Child539"),
        (Code::Ok, "{CHILD539 Child539}".to_owned())
    );
    assert_eq!(
        crate::fixture::eval(&mut vm, "interp delete Child539").code,
        Code::Ok
    );
    assert_eq!(loaded(&mut vm, "").1, "{ROOT539 Root539}");
    assert_eq!(loaded(&mut vm, "Child539").0, Code::Error);
}

/// Under a 9.0 engine with the 8.4 source profile, `info loaded {}` is an
/// empty result, and the source profile stays 8.4.
#[test]
fn original_info_loaded_keeps_physical_result_owner_separate_from_source_labels() {
    crate::install_surfaces();
    let actual = tcl_vm::test_support::profile("tcl9.0");
    let source = tcl_vm::test_support::profile("tcl8.4");
    let mut vm = crate::fixture::core(actual);
    vm.set_dialect_profile(source);
    let completion = vm
        .try_invoke_command("info", &[Value::string("loaded"), Value::string("")])
        .unwrap();
    assert_eq!(completion.code, Code::Ok);
    assert_eq!(
        completion.result.resident_string_bytes().unwrap().as_ref(),
        b""
    );
    assert_eq!(vm.dialect_profile().cache_key(), source.cache_key());
}
