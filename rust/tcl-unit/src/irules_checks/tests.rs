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

use super::*;

#[test]
fn is_getter_form_recognises_flags_only() {
    assert!(is_getter_form(&[]));
    assert!(is_getter_form(&["-normalized".to_owned()]));
    assert!(!is_getter_form(&["/foo".to_owned()]));
    assert!(!is_getter_form(&[
        "foo".to_owned(),
        "-normalized".to_owned()
    ]));
}

// IRULE5002 / IRULE5004

// IRULE1005 / 1006 / 1007 / 1008

// Side-switch body descent and peer flip.

// IRULE1201 / 1202

// IRULE4004

// IRULE4002

#[test]
fn is_generic_static_name_matches_default_set() {
    let compiled = compile_generic_patterns(None);
    assert!(is_generic_static_name("static::debug", &compiled));
    assert!(is_generic_static_name("static::DEBUG", &compiled));
    assert!(is_generic_static_name("static::max_retries", &compiled));
    assert!(!is_generic_static_name("static::myapp_token", &compiled));
    assert!(!is_generic_static_name("static::debugger", &compiled));
}
