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

//! Method purity and instance-variable writes of `TclOO` method bodies.

use super::*;

#[test]
fn instance_write_candidates_keep_literal_destinations_and_dynamic_unknowns() {
    let ivars: HashSet<_> = ["", "$field", "field", "${braced}", "$array"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut writes = HashSet::new();
    for name in ["", "$field", "${braced}", "$array(key)"] {
        check_ivar_write(name, &ivars, &mut writes);
    }
    assert_eq!(
        writes,
        HashSet::from_iter(
            ["", "$field", "${braced}", "$array"]
                .into_iter()
                .map(str::to_owned)
        )
    );
    assert!(!writes.contains("field"));
    let dynamic = tcl_binding::command_binding::ir::Script::from_statements(vec![
        tcl_binding::command_binding::ir::Statement::AssignConst {
            span: tcl_lexer::Span::new(0, 0),
            name: "$target".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        },
    ]);
    collect_instance_var_writes(&dynamic, &ivars, &mut writes, 0);
    assert_eq!(writes, ivars);
}
