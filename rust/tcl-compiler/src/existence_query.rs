// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook/tcl-lsp>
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

//! Registry-resolved variable-existence query recognition.
//!
//! The parser owns expression structure, while the registry owns which
//! invocation denotes an existence operation. Rooted spellings such as
//! `::info exists name` therefore follow the same resolved invocation as
//! every other compiler consumer.

/// The fact an existence query asks about a variable name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExistenceKind {
    /// The name is bound to either a scalar or an array.
    AnyVariable,
    /// The name is bound specifically to an array.
    Array,
}

/// Recognise one bracketed command substitution as an existence query.
#[must_use]
pub(crate) fn in_text(
    text: &str,
    registry: &tcl_registry::CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, ExistenceKind)> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let commands = crate::segmenter::segment_commands_with_offset_and_config(inner, 0, config);
    let [command] = commands.as_slice() else {
        return None;
    };
    if command.is_partial {
        return None;
    }
    let words: Vec<&str> = command.texts.iter().map(String::as_str).collect();
    let (head, args) = words.split_first()?;
    let [_subcommand, variable] = args else {
        return None;
    };
    let operation = registry
        .resolve_invocation(head, args, registry.own_surface_query())?
        .semantics
        .operation;
    Some(((*variable).to_owned(), kind_of(operation)?))
}

/// The existence query a resolved operation is: `info exists` asks for any
/// binding, `array exists` for an array; any other operation is none.
#[must_use]
pub(crate) const fn kind_of(operation: tcl_registry::SemanticOperationId) -> Option<ExistenceKind> {
    match operation {
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists) => {
            Some(ExistenceKind::AnyVariable)
        }
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ArrayExists) => {
            Some(ExistenceKind::Array)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{ExistenceKind, in_text};

    #[test]
    fn rooted_core_existence_queries_resolve_by_operation() {
        let registry = tcl_registry::CommandRegistry::build_default();
        assert_eq!(
            in_text(
                "[::info exists name]",
                &registry,
                tcl_lexer::LexerConfig::default(),
            ),
            Some(("name".to_owned(), ExistenceKind::AnyVariable))
        );
        assert_eq!(
            in_text(
                "[::array exists name]",
                &registry,
                tcl_lexer::LexerConfig::default(),
            ),
            Some(("name".to_owned(), ExistenceKind::Array))
        );
    }

    #[test]
    fn existence_words_follow_the_exact_document_grammar() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let irules = tcl_lexer::LexerConfig::for_dialect("f5-irules");
        assert_eq!(
            in_text("[info {exists}{name}]", &registry, irules),
            Some(("name".to_owned(), ExistenceKind::AnyVariable)),
        );
        assert_eq!(
            in_text(
                "[info {exists}{name}]",
                &registry,
                tcl_lexer::LexerConfig::default(),
            ),
            None,
        );
        assert_eq!(
            in_text(
                "[info exists {name with spaces}]",
                &registry,
                tcl_lexer::LexerConfig::default(),
            ),
            Some(("name with spaces".to_owned(), ExistenceKind::AnyVariable,)),
        );
    }
}
