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

//! Words of a `TclOO` definition that Tcl refuses whatever the class holds:
//! names that a `variable` or `property` cannot take, unknown property options
//! and kinds, and a class written twice in one relation (#3619). Tcl stops the
//! definition there, so each becomes a [`DefinitionAbortKind::RefusedWord`].
//! The messages are Tcl's own (tclsh 8.6.18, 9.0.4).

use tcl_dialect::model::{SpecSurface, SurfaceQuery, surface_admits};
use tcl_lexer::{Span, Token};
use tcl_registry::commands::tcl::{
    TclOoPropertyOption, resolve_tcloo_property_kind, resolve_tcloo_property_option,
};
use tcl_registry::definer::{MemberSpec, RelationSlot, SlotOp};

use super::diagnostics::helpers::has_substitution;
use super::oo::MemberLanding;
use super::types::{ClassDef, DefinitionAbort, DefinitionAbortKind, MemberSide};

/// Record the first refused word of one definition statement.
pub(super) fn note_refused_words(
    (member, landing, side): (&MemberSpec, MemberLanding, MemberSide),
    (words, tokens): (&[String], &[Token]),
    class_def: &mut ClassDef,
    dialect: Option<SurfaceQuery<'_>>,
) {
    // W002 already reports a member that this release does not have.
    if member
        .surface
        .is_some_and(|surface| !surface_admits(surface, dialect.as_ref()))
    {
        return;
    }
    if let Some((span, message)) = unknown_operation(member, words, tokens, dialect) {
        class_def.definition_aborts.push(DefinitionAbort {
            kind: DefinitionAbortKind::UnknownSlotOperation,
            member: message,
            span,
        });
        return;
    }
    let refused = match landing {
        MemberLanding::State(_) if member.all_args_var => refused_variable(member, words, tokens),
        MemberLanding::Accessors => refused_property_word(words, tokens),
        MemberLanding::Relation(slot) => {
            repeated_class((member, slot, side), (words, tokens), class_def, dialect)
        }
        _ => None,
    };
    if let Some((span, message)) = refused {
        class_def.definition_aborts.push(DefinitionAbort {
            kind: DefinitionAbortKind::RefusedWord,
            member: message,
            span,
        });
    }
}

/// A leading `-word` of a slot call that is no operation of this release.
fn unknown_operation(
    member: &MemberSpec,
    words: &[String],
    tokens: &[Token],
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<(Span, String)> {
    member.slot?;
    let (word, token) = words.first().zip(tokens.first())?;
    let is_unknown = word.starts_with('-')
        && !has_substitution(word, token)
        && !SlotOp::is_available(word, dialect.as_ref());
    is_unknown.then(|| (token.span, format!("unknown method \"{word}\"")))
}

/// The words that a slot member takes as values, with their tokens; `None`
/// for an operation word that this model does not know.
fn slot_values<'a>(
    member: &MemberSpec,
    words: &'a [String],
    tokens: &'a [Token],
) -> Option<impl Iterator<Item = (&'a String, &'a Token)>> {
    let values = match member.slot {
        Some(slot) => slot.split_call(words)?.1.len(),
        None => words.len(),
    };
    let skipped = words.len() - values;
    Some(words.iter().zip(tokens).skip(skipped))
}

fn refused_variable(
    member: &MemberSpec,
    words: &[String],
    tokens: &[Token],
) -> Option<(Span, String)> {
    slot_values(member, words, tokens)?
        .filter(|(name, token)| !has_substitution(name, token))
        .find_map(|(name, token)| {
            let reason = if name.contains("::") {
                "must not contain namespace separators"
            } else if name.contains('(') && name.ends_with(')') {
                "must not refer to an array element"
            } else {
                return None;
            };
            let message = format!("invalid declared variable name \"{name}\": {reason}");
            Some((token.span, message))
        })
}

fn refused_property_word(words: &[String], tokens: &[Token]) -> Option<(Span, String)> {
    let text = |message: Vec<u8>| String::from_utf8_lossy(&message).into_owned();
    let mut at = 0;
    while let (Some(word), Some(token)) = (words.get(at), tokens.get(at)) {
        // A computed word may be a name or an option, so nothing after it is
        // certain.
        if has_substitution(word, token) {
            return None;
        }
        // An option belongs to the name before it.
        if at == 0 || !word.starts_with('-') {
            if let Some(reason) = refused_property_name(word) {
                let message = format!("bad property name \"{word}\": {reason}");
                return Some((token.span, message));
            }
            at += 1;
            continue;
        }
        let option = match resolve_tcloo_property_option(word.as_bytes()) {
            Ok(option) => option,
            Err(message) => return Some((token.span, text(message))),
        };
        let Some((value, value_token)) = words.get(at + 1).zip(tokens.get(at + 1)) else {
            let message = match option {
                TclOoPropertyOption::Kind => "missing kind value to go with -kind option",
                TclOoPropertyOption::Get => "missing body to go with -get option",
                TclOoPropertyOption::Set => "missing body to go with -set option",
            };
            return Some((token.span, message.to_owned()));
        };
        if option == TclOoPropertyOption::Kind
            && !has_substitution(value, value_token)
            && let Err(message) = resolve_tcloo_property_kind(value.as_bytes())
        {
            return Some((value_token.span, text(message)));
        }
        at += 2;
    }
    None
}

fn refused_property_name(name: &str) -> Option<&'static str> {
    if name.starts_with('-') {
        Some("must not begin with -")
    } else if name.contains("::") {
        Some("must not contain namespace separators")
    } else if name.contains(['(', ')']) {
        Some("must not contain parentheses")
    } else {
        None
    }
}

/// A class that a relation would hold twice.
fn repeated_class(
    (member, slot, side): (&MemberSpec, RelationSlot, MemberSide),
    (words, tokens): (&[String], &[Token]),
    class_def: &ClassDef,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<(Span, String)> {
    let (held, relation) = match slot {
        RelationSlot::Superclass if side == MemberSide::Instance => {
            (&class_def.superclasses, "superclass")
        }
        // Tcl 8.6 takes a class mixed in twice.
        RelationSlot::Mixin if surface_admits(SpecSurface::TCL90_PLUS, dialect.as_ref()) => {
            let held = match side {
                MemberSide::Instance => &class_def.mixins,
                MemberSide::ClassObject => &class_def.class_object_relations,
            };
            (held, "mixin")
        }
        _ => return None,
    };
    let mut after = held.clone();
    member.slot?.apply(&mut after, words);
    slot_values(member, words, tokens)?
        .filter(|(name, token)| !has_substitution(name, token))
        .filter(|(name, _)| after.iter().filter(|class| class == name).count() > 1)
        .last()
        .map(|(_, token)| {
            let message = format!("class should only be a direct {relation} once");
            (token.span, message)
        })
}
