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
//! A list element's backslash escapes follow the runtime's build: stock 8.4
//! reads every hex digit after `\x`, F5's 8.4.6 two (#3480, #3497).

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_vm::Vm;

fn element(environment: &str) -> String {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).analyser_profile();
    let mut vm = Vm::new();
    vm.set_dialect_profile(profile);
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let completion = vm
        .eval_source(r"lindex {a\x20b c} 0")
        .expect("the script compiles");
    completion.result.to_str().to_string()
}

#[test]
fn hex_escapes_in_a_list_element_follow_the_build() {
    assert_eq!(element("tcl8.4"), "a\u{b}");
    assert_eq!(element("tcl8.6"), "a b");
    assert_eq!(element("f5-irules"), "a b");
    assert_eq!(element("tcl8.4"), "a\u{b}");
}
