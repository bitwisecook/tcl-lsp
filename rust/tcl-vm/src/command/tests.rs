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

use super::parse_params;

#[test]
fn shared_proc_parameter_parser_adapts_to_vm_values() {
    let (params, has_args) = parse_params("a {b {hello world}} args").unwrap();
    assert!(has_args);
    assert_eq!(params[1].name, "b");
    let default = params[1].default.as_ref().unwrap().to_str();
    assert_eq!(&*default, "hello world");
    assert_eq!(
        parse_params("{{} default}").err().unwrap(),
        "argument with no name"
    );
    assert_eq!(
        parse_params("{ns::name}").err().unwrap(),
        "formal parameter \"ns::name\" is not a simple name"
    );
}
