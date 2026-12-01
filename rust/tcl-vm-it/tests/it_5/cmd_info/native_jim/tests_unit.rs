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

//! `cmd_info::native_jim::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

const EXCESS: &[&[u8]] = &[b"__r2286_operand__" as &[u8]; 10];
type InventoryCase = (&'static str, &'static [u8], &'static [&'static [u8]]);
const CASES: &[InventoryCase] = &[
    ("inventory-miss", b"__r2286_absent__", &[]),
    ("inventory-jim-list", b"-commands", &[]),
    (
        "exists-missing",
        b"exists",
        &[b"__r2286_inventory_missing__"],
    ),
    ("exact-alias", b"alias", EXCESS),
    ("exact-aliases", b"aliases", EXCESS),
    ("exact-args", b"args", EXCESS),
    ("exact-body", b"body", EXCESS),
    ("exact-channels", b"channels", EXCESS),
    ("exact-class", b"class", EXCESS),
    ("exact-cmdcount", b"cmdcount", EXCESS),
    ("exact-cmdtype", b"cmdtype", EXCESS),
    ("exact-commands", b"commands", EXCESS),
    ("exact-complete", b"complete", EXCESS),
    ("exact-constant", b"constant", EXCESS),
    ("exact-consts", b"consts", EXCESS),
    ("exact-coroutine", b"coroutine", EXCESS),
    ("exact-default", b"default", EXCESS),
    ("exact-errorstack", b"errorstack", EXCESS),
    ("exact-exists", b"exists", EXCESS),
    ("exact-frame", b"frame", EXCESS),
    ("exact-functions", b"functions", EXCESS),
    ("exact-globals", b"globals", EXCESS),
    ("exact-help", b"help", EXCESS),
    ("exact-hostname", b"hostname", EXCESS),
    ("exact-level", b"level", EXCESS),
    ("exact-library", b"library", EXCESS),
    ("exact-loaded", b"loaded", EXCESS),
    ("exact-locals", b"locals", EXCESS),
    ("exact-nameofexecutable", b"nameofexecutable", EXCESS),
    ("exact-object", b"object", EXCESS),
    ("exact-patchlevel", b"patchlevel", EXCESS),
    ("exact-procs", b"procs", EXCESS),
    ("exact-references", b"references", EXCESS),
    ("exact-returncodes", b"returncodes", EXCESS),
    ("exact-script", b"script", EXCESS),
    ("exact-sharedlibextension", b"sharedlibextension", EXCESS),
    ("exact-source", b"source", EXCESS),
    ("exact-stacktrace", b"stacktrace", EXCESS),
    ("exact-statics", b"statics", EXCESS),
    ("exact-tainted", b"tainted", EXCESS),
    ("exact-tclversion", b"tclversion", EXCESS),
    ("exact-usage", b"usage", EXCESS),
    ("exact-vars", b"vars", EXCESS),
    ("exact-version", b"version", EXCESS),
    ("prefix-co", b"co", EXCESS),
    ("prefix-cor", b"cor", EXCESS),
    ("prefix-cl", b"cl", EXCESS),
    ("prefix-cm", b"cm", EXCESS),
    ("prefix-sta", b"sta", EXCESS),
    ("prefix-vers", b"vers", EXCESS),
    ("prefix-empty", b"", EXCESS),
];

fn native_row(id: &str) -> (bool, Vec<u8>) {
    let path = format!(
        "{}/../tcl-registry/tests/data/native_info_inventory_original/jim/{id}/stdout.tsv",
        env!("CARGO_MANIFEST_DIR")
    );
    let captured = std::fs::read_to_string(path).unwrap();
    let row = captured
        .lines()
        .find(|line| line.starts_with("INFO|"))
        .unwrap();
    let fields: Vec<_> = row.split('|').collect();
    let bytes = fields[3]
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    (fields[1] == "0", bytes)
}

#[test]
fn original_jim_info_parser_reports_match_all_native_info_rows() {
    crate::install_surfaces();
    // Native proof: naming.info.jim-original-selector-table
    // docs/design/analysis/name-resolution-proofs/info-jim-original-selector-table.md
    for &(id, selector, rest) in CASES {
        let mut words = vec![b"info".as_slice(), selector];
        words.extend_from_slice(rest);
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
        let arguments: Vec<_> = words[1..]
            .iter()
            .map(|word| Value::new_native_string_bytes(*word))
            .collect();
        let actual = vm.try_invoke_command("info", &arguments).unwrap();
        let (success, bytes) = native_row(id);
        assert_eq!(
            actual.code,
            if success { Code::Ok } else { Code::Error },
            "{id}: {actual:?}"
        );
        assert_eq!(
            vm.native_name_operand_bytes(&actual.result)
                .unwrap()
                .as_ref(),
            bytes,
            "{id}"
        );
    }
}
