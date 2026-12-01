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

//! Literal bodies held in locals: propagation into `eval` and `uplevel`, retention and invalidation.

use super::*;

#[test]
fn local_body_literal_retention_requires_actual_assignment_and_decodes_the_written_key() {
    let config = tcl_lexer::LexerConfig::default();
    let source = r"set b\x6fdy {return original}";
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let seg = &commands[0];
    let assignment = Statement::AssignConst {
        span: seg.span,
        name: seg.args()[0].clone(),
        name_braced: false,
        value: seg.args()[1].clone(),
        value_span: None,
    };
    assert_eq!(
        assigned_local_body_literal(seg, &assignment, config),
        Some(("body".to_owned(), "return original".to_owned()))
    );
    let opaque = Statement::Barrier {
        span: seg.span,
        reason: "opaque invocation".to_owned(),
        command: "set".to_owned(),
        canonical_command: None,
        args: seg.args().to_vec(),
        tokens: None,
    };
    assert_eq!(assigned_local_body_literal(seg, &opaque, config), None);
}

#[test]
fn local_body_literal_invalidation_distinguishes_literal_sigils_and_decodes_write_keys() {
    let config = tcl_lexer::LexerConfig::default();
    let mut scope = HashMap::from([("body".to_owned(), "return original".to_owned())]);
    let write = |name: &str, name_braced: bool| Statement::AssignConst {
        span: tcl_lexer::Span::new(0, 0),
        name: name.to_owned(),
        name_braced,
        value: "replacement".to_owned(),
        value_span: None,
    };
    invalidate_const_map_for(&write("$body", true), &mut scope, config);
    assert!(scope.contains_key("body"));
    invalidate_const_map_for(&write("::body", true), &mut scope, config);
    assert!(scope.contains_key("body"));
    invalidate_const_map_for(&write(r"b\x6fdy", false), &mut scope, config);
    assert!(scope.is_empty());
    scope.insert("body".to_owned(), "return original".to_owned());
    invalidate_const_map_for(&write("body(index)", true), &mut scope, config);
    assert!(scope.is_empty());
    scope.insert("body".to_owned(), "return original".to_owned());
    invalidate_const_map_for(&write("$computed", false), &mut scope, config);
    assert!(scope.is_empty());
}
