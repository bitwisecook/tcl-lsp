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

//! A method that the program deletes or renames itself. The class no longer has
//! it at the end, so the rename finds nothing to change at its name.

use super::leftovers::is_object_word;
use super::program::File;
use super::{Finding, RenamedDocument};

const REMOVED: &str = "this statement deletes or renames the method when the program runs";

/// The name at the position, and the statement that takes it from its class or
/// object.
pub(super) fn find(
    document: &RenamedDocument<'_>,
    (line, character): (u32, u32),
) -> Option<(String, Finding)> {
    let file = File::read(document);
    let offset = file.offset_at(line, character);
    let (statement, word) = file.statement_at(offset)?;
    let command = &statement.command;
    let is_member = match &statement.definition {
        Some(definition) => word > definition.at,
        None => word == 1 && is_object_word(command.argv[0].kind),
    };
    let name = command.texts.get(word).filter(|_| is_member)?;
    let removes = file.statements.iter().find(|statement| {
        statement.definition.as_ref().is_some_and(|definition| {
            let retracts = definition
                .member
                .is_some_and(|member| member.retraction.is_some());
            let names = statement.command.texts.get(definition.at + 1..);
            retracts && names.is_some_and(|names| names.contains(name))
        })
    })?;
    let finding = Finding {
        file: 0,
        span: Some(removes.command.span),
        reason: REMOVED.to_owned(),
    };
    Some((name.clone(), finding))
}
