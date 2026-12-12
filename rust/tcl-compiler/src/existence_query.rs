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

/// How a spelled variable name names an array element (S14): the one
/// classifier for literal and computed element keys, shared by existence
/// queries, read recording, W210 and the one-word getter's lowering.
///
/// The eventual owner is an `ElementKey` in `tcl_syntax::naming`; until it
/// moves, every compiler consumer reads keys through [`element_key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ElementKey<'a> {
    /// `base(key)` with nothing substituted in either half: the one element
    /// the spelling names, of any array, qualified or not (`::env(HOME)`).
    Literal {
        /// The array, as spelled.
        array: &'a str,
        /// The key, as spelled.
        key: &'a str,
    },
    /// `base(key)` whose key substitutes under a literal array name.
    /// Reading it may observe any element of that array.
    Computed {
        /// The array, as spelled.
        array: &'a str,
    },
}

impl<'a> ElementKey<'a> {
    /// The array the element belongs to.
    #[must_use]
    pub(crate) const fn array(self) -> &'a str {
        match self {
            Self::Literal { array, .. } | Self::Computed { array } => array,
        }
    }

    /// The array of a computed key, which the spelling reads as a whole;
    /// `None` for a literal element, which names itself.
    #[must_use]
    pub(crate) const fn computed_array(self) -> Option<&'a str> {
        match self {
            Self::Computed { array } => Some(array),
            Self::Literal { .. } => None,
        }
    }
}

/// [`ElementKey`] of a spelled name, or `None` for a name that is no element
/// or whose array a substitution leaves open.
///
/// A computed key decides its array only under a bareword base: a base
/// holding a substitution (`a$i($k)`, `${a}($k)`), a namespace separator or
/// any other character decides nothing, since `::env($k)` and `ns::a($k)`
/// name arrays populated outside the function's view (tclsh 8.4–9.1:
/// `proc p {k} {info exists ::env($k)}` is 1 for a variable the process
/// environment set, and `info exists ns::a($k)` for an element a namespace
/// script set). Nor does the zero-length array name `(k)` that
/// `TclObjLookupVarEx` admits.
#[must_use]
pub(crate) fn element_key(spelt: &str) -> Option<ElementKey<'_>> {
    source_element_key(spelt).filter(|key| match key {
        ElementKey::Literal { .. } => true,
        ElementKey::Computed { array } => array
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
    })
}

/// Classify a name word whose spelling still contains its substitutions.
/// A literal array prefix is enough to record liveness for a computed key.
pub(crate) fn source_element_key(spelt: &str) -> Option<ElementKey<'_>> {
    let (array, key) = crate::naming::split_element_ref(spelt)?;
    let substitutes = |part: &str| part.contains(['$', '[', '\\']);
    if array.is_empty() || substitutes(array) {
        return None;
    }
    if substitutes(key) {
        Some(ElementKey::Computed { array })
    } else {
        Some(ElementKey::Literal { array, key })
    }
}

#[cfg(test)]
mod tests {
    use super::{ElementKey, ExistenceKind, element_key, in_text};

    #[test]
    fn a_computed_key_leaves_a_bareword_array_fixed() {
        for (text, array) in [
            ("Params($k)", "Params"),
            ("a_1([key $k])", "a_1"),
            ("a(${k},$k)", "a"),
            ("a(\\x)", "a"),
        ] {
            assert_eq!(
                element_key(text),
                Some(ElementKey::Computed { array }),
                "{text}"
            );
        }
        for text in [
            "::env($k)",
            "ns::a($k)",
            "${a}($k)",
            "a$i($k)",
            "($k)",
            "(k)",
            "a($k",
            "$a",
            "a",
            "a b($k)",
        ] {
            assert_eq!(element_key(text), None, "{text}");
        }
    }

    #[test]
    fn a_literal_key_names_one_element_of_any_array() {
        for (text, array, key) in [("a(j)", "a", "j"), ("::env(HOME)", "::env", "HOME")] {
            assert_eq!(
                element_key(text),
                Some(ElementKey::Literal { array, key }),
                "{text}"
            );
        }
    }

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
