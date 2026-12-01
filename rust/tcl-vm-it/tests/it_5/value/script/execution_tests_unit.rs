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

//! Original Script argv and in-use windows without observer native pins.

use tcl_runtime_api::Code;

#[test]
fn deferred_original_jim_eval_and_uplevel_keep_their_worker_produced_script() {
    crate::install_surfaces();
    // naming.source.jim-original-deferred-script-ownership
    // docs/design/analysis/name-resolution-proofs/jim-original-deferred-script-ownership.md
    // Original source reaches both actual deferred workers; these are software controls.
    let profile = tcl_registry::model::ingress::resolve_known_environment("jim")
        .unwrap()
        .unit_profile();
    for (source, expected) in [
        ("eval set marker EVAL; set marker", b"EVAL".as_slice()),
        (
            "proc caller {} {uplevel 1 set marker UPLEVEL}; caller; set marker",
            b"UPLEVEL".as_slice(),
        ),
    ] {
        let mut vm = crate::fixture::core(profile);
        let completion = vm.try_eval_source(source).unwrap();
        assert_eq!(completion.code, Code::Ok, "{source}");
        assert_eq!(
            vm.native_name_operand_bytes(&completion.result)
                .unwrap()
                .as_ref(),
            expected,
            "{source}"
        );
    }
}
