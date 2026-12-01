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

#[test]
fn native_jim_public_source_uses_original_script_without_c_compiler_or_library_grants() {
    crate::install_surfaces();
    // This is an authentic backend entry/availability control. Original110,
    // Native236/245 and other public source comparators retain their own evidence.
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut vm = crate::fixture::core(profile);
    let completion = vm
        .try_eval_source("namespace eval N {}; proc N::p {} {return VALUE}; N::p")
        .unwrap();
    assert_eq!(completion.result.string_bytes().as_ref(), b"VALUE");

    let counted = vm
        .try_eval_source_bytes(b"set {raw\xff} COUNTED; set {raw\xff}")
        .unwrap();
    assert_eq!(counted.result.string_bytes().as_ref(), b"COUNTED");
    assert_eq!(
        vm.get_var_bytes(b"raw\xff")
            .unwrap()
            .string_bytes()
            .as_ref(),
        b"COUNTED"
    );

    let completion = vm
        .try_eval_source_at(
            "info script",
            tcl_runtime_api::script_source_location::ScriptSourceLocation {
                file: "actual-source.tcl".into(),
                line: 17,
            },
        )
        .unwrap();
    // Jim_EvalSource installs Source metadata on the script but leaves
    // interp->currentFilenameObj, which `info script` reports, unchanged.
    assert_eq!(completion.result.string_bytes().as_ref(), b"");

    let unavailable = vm
        .try_eval_source("catch {{dict update} d k v {}} result; set result")
        .unwrap();
    assert_eq!(
        unavailable.result.string_bytes().as_ref(),
        b"invalid command name \"dict update\""
    );

    // Jim parses a whole original Script before executing its first command.
    let _malformed = vm
        .try_eval_source("set must_not_run YES; set missing {")
        .unwrap();
    assert!(vm.get_var_bytes(b"must_not_run").is_none());
}

#[test]
fn original_c_source_still_requires_its_independent_compile_service() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let profile =
            tcl_registry::model::ingress::resolve_environment(version.dialect_profile_name())
                .unit_profile();
        let mut vm = crate::fixture::core(profile);
        assert!(vm.try_eval_source("set must_not_run YES").is_err());
        assert!(vm.get_var_bytes(b"must_not_run").is_none());
    }
}
