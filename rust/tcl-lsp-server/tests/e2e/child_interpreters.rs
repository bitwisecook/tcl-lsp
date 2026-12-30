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
//! A child interpreter has commands of its own: a call in its script reaches
//! what that interpreter defines or is given, checked in tclsh 8.6 and 9.0.

use serde_json::json;

use crate::common::{Lsp, unique_uri};

/// The line that go to definition gives for the call at `^`.
fn declared_at(dialect: &str, marked: &str) -> Option<u64> {
    let at = marked.find('^').expect("cursor");
    let line = marked[..at].matches('\n').count();
    let column = at - marked[..at].rfind('\n').map_or(0, |end| end + 1);
    let mut lsp = Lsp::with_config(json!({ "dialect": dialect }));
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &marked.replace('^', ""));
    let found = lsp.definition(
        &uri,
        u32::try_from(line).unwrap(),
        u32::try_from(column).unwrap(),
    );
    found[0]["range"]["start"]["line"].as_u64()
}

#[test]
fn a_call_reaches_the_procedure_of_its_own_interpreter() {
    let first = "interp create a\ninterp create b\ninterp eval a {proc helper {} {return a}}\n";
    for own in [
        "interp eval b {\n    proc helper {} {return b}\n    ^helper\n}\n",
        "b eval {\n    proc helper {} {return b}\n    ^helper\n}\n",
    ] {
        for dialect in ["tcl8.6", "tcl9.0", "tcl"] {
            let program = format!("{first}{own}");
            assert_eq!(declared_at(dialect, &program), Some(4), "{dialect}: {own}");
        }
    }
}

#[test]
fn a_call_never_reaches_another_interpreter() {
    let program = "interp create a\nproc helper {} {}\na eval {^helper}\n";
    assert_eq!(declared_at("tcl8.6", program), None);
}

#[test]
fn an_alias_in_a_child_reaches_the_command_of_its_parent() {
    let program = "proc helper {} {return 1}\ninterp create a\ninterp alias a greet {} ::helper\n";
    for call in ["interp eval a {^greet}\n", "a eval {^greet}\n"] {
        let program = format!("{program}{call}");
        assert_eq!(declared_at("tcl8.6", &program), Some(0), "{call}");
    }
}
