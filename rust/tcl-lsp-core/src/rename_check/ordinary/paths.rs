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

//! A procedure whose name is the computed end of a path: `app::$name`.

use super::commands::importing_namespaces;
use super::{VARIABLE_ROLES, holder};
use crate::rename_check::leftovers::{Place, Scan, Verdict};
use crate::rename_check::program::{Kind, Statement};
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::TokenType;
use tcl_registry::ArgRole;
use tcl_syntax::naming::{key_tail, qualify};

/// What a word adds to the path of a command.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::rename_check) enum PathEnd {
    /// It is the path, and its last part is a value: `app::$name`.
    Value,
    /// Its command puts the last part behind it: `app::%s`, `::`.
    Open,
    /// It stands in a lambda or a text that can run later, with any value.
    Later,
}

impl Scan<'_, '_> {
    /// The verdict on a bare name that finds another command, or none, where it
    /// stands.
    pub(super) fn verdict_on_the_end_of_a_path(&self, place: &Place<'_>) -> Verdict {
        let is_bare = !self.path_of(place).1.contains("::");
        if is_bare
            && !self.is_replaced_by_its_value(place)
            && matches!(self.text_verdict(place), Verdict::Text | Verdict::Used(_))
        {
            Verdict::TextForAPath
        } else {
            Verdict::Harmless
        }
    }

    /// Whether the word at `index` is a path, or the front of one, that can lead
    /// to the renamed procedure.
    pub(in crate::rename_check) fn path_end(
        &self,
        statement: &Statement,
        index: usize,
    ) -> Option<PathEnd> {
        let Kind::Procedure(command) = &self.program.target.kind else {
            return None;
        };
        let word = Self::word(statement, index);
        if !word.contains("::")
            || statement.definition.is_some()
            || self.has_role(statement, index, &VARIABLE_ROLES)
            || self.has_role(statement, index, &[ArgRole::NamespaceName, ArgRole::Name])
        {
            return None;
        }
        let is_later = statement.command.argv.get(index)?.kind == TokenType::Str
            && (!self.runs(statement, index)
                || self.has_role(statement, index, &[ArgRole::LambdaLiteral]));
        word.match_indices("::").find_map(|(at, _)| {
            let (before, after) = (&word[..at], &word[at + 2..]);
            let end = match after.chars().next() {
                Some('$' | '[') if is_later => PathEnd::Later,
                Some('$' | '[') => PathEnd::Value,
                Some('%') | None => PathEnd::Open,
                _ => return None,
            };
            // `::` alone joins two parts.
            let joins = word.len() == 2;
            (joins || self.may_hold_the_command(before, command)).then_some(end)
        })
    }

    /// Whether the text in front of the last `::` of a path can name a
    /// namespace with the command.
    fn may_hold_the_command(&self, before: &str, command: &str) -> bool {
        if before.ends_with([']', '}', ')']) {
            return true;
        }
        let is_end = |c: char| c.is_whitespace() || matches!(c, '"' | '{' | ';' | '[');
        let path = before.rsplit(is_end).next().unwrap_or(before);
        let namespace = key_tail(path);
        if namespace.is_empty() {
            return holder(command) == "::";
        }
        is_dynamic_word(namespace)
            || namespace.contains('%')
            || namespace == key_tail(holder(command))
            || importing_namespaces(self.program, command)
                .iter()
                .any(|importing| key_tail(&qualify("::", importing)) == namespace)
    }
}
