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

//! Grammar follows the head's effective command identity: qualified names, aliases, renames and rebinding.

use super::*;

#[test]
fn loop_var_binding_uses_tcl_list_grammar_and_abstains_when_dynamic() {
    use tcl_source::segment::segment_commands;

    let names = |src: &str| {
        let command = segment_commands(src)
            .into_iter()
            .next()
            .expect("one command");
        static_loop_var_names(
            src,
            &command,
            1,
            tcl_syntax::word_rules::WordValueRules::default(),
        )
    };

    assert_eq!(
        names("foreach {a b} $coll {}\n"),
        Some(vec![String::from("a"), String::from("b")])
    );
    assert_eq!(
        names("foreach \"a b\" $coll {}\n"),
        Some(vec![String::from("a"), String::from("b")])
    );
    assert_eq!(
        names("foreach a\\ b $coll {}\n"),
        Some(vec![String::from("a b")])
    );
    assert_eq!(names("foreach {} $coll {}\n"), Some(Vec::new()));
    assert_eq!(names("foreach $vars $coll {}\n"), None);
    assert_eq!(names("foreach [makeVars] $coll {}\n"), None);
    assert_eq!(names("foreach {a b $coll {}\n"), None);
}
