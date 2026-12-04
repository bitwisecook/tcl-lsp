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

//! Source selection across independent class member tables.

/// Which of a class's independent member tables a name resolves to —
/// methods, classmethods, and properties never share one table, so a name
/// collision between them (rare, but real) needs an explicit tag alongside
/// its span; see [`resolve_member_span`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MemberSel {
    /// Instance method.
    Method,
    /// Class-object method.
    ClassMethod,
    /// Class property.
    Property,
}

/// Resolve which member of `class_def` named `word` a cursor at
/// `cursor_offset` refers to.
///
/// Methods, classmethods, and properties are independent tables, so a name
/// shared by more than one (rare, but real — `TclOO` never merges them)
/// disambiguates by which declaration's own span the cursor sits on;
/// otherwise falls back to the methods → classmethods → properties priority
/// order (the cursor sits on a call site, not any declaration, or there is
/// no collision at all).  `None` when `word` matches nothing in `class_def`.
#[must_use]
pub fn resolve_member_span(
    class_def: &tcl_compiler::analyser::types::ClassDef,
    word: &str,
    cursor_offset: u32,
) -> Option<(MemberSel, tcl_lexer::Span)> {
    let candidates: Vec<(MemberSel, tcl_lexer::Span)> = [
        class_def
            .methods
            .get(word)
            .map(|m| (MemberSel::Method, m.name_span)),
        class_def
            .class_methods
            .get(word)
            .map(|m| (MemberSel::ClassMethod, m.name_span)),
        class_def
            .properties
            .get(word)
            .map(|p| (MemberSel::Property, p.name_span)),
    ]
    .into_iter()
    .flatten()
    .collect();
    candidates
        .iter()
        .find(|(_, span)| span.start() <= cursor_offset && cursor_offset <= span.end())
        .or_else(|| candidates.first())
        .copied()
}
