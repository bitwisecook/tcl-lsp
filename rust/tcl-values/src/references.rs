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
//! Lexical variable references: the cell a statically spelled `$…` / `${…}`
//! word or a variable reference names, as a name and an optional literal
//! element key. These are syntax projections only; they supply no frame,
//! physical cell, successful read or observer closure.

use tcl_registry::value_transfer::DeclineReason;
use tcl_source::words::{Provenance, SourceSite};

/// One Tcl variable cell addressed by name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CellPlace {
    /// A whole variable name, resolved by the selected native lookup policy.
    Named {
        /// The exact variable name.
        name: String,
    },
    /// One element of an array with a literal key.
    Element {
        /// The array name.
        name: String,
        /// The literal element key.
        key: String,
    },
}

impl CellPlace {
    /// The base variable name the place belongs to.
    #[must_use]
    pub fn base(&self) -> &str {
        match self {
            Self::Named { name } | Self::Element { name, .. } => name,
        }
    }

    /// The name as Tcl spells it (`a` or `a(k)`).
    #[must_use]
    pub fn spelling(&self) -> String {
        match self {
            Self::Named { name } => name.clone(),
            Self::Element { name, key } => format!("{name}({key})"),
        }
    }
}

/// Why a variable word could not be resolved to a cell statically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum VariableWordDecline {
    /// The word is not one whole static reference, or its element key
    /// substitutes.
    Dynamic,
    /// Original spelling, source extent or provenance does not attest the read.
    Ambiguous,
}

/// True when `text` carries a substitution a static reading cannot resolve.
#[must_use]
pub fn has_substitution(text: &str) -> bool {
    text.bytes().any(|byte| matches!(byte, b'$' | b'[' | b'\\'))
}

/// Validate the whole original reference with the selected native word grammar.
/// A compatibility spelling or trailing word component cannot supply its syntax.
fn variable_reference(
    spelling: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<tcl_lexer::word_parts::RawVarRef<'_>> {
    tcl_lexer::word_parts::whole_var_ref(spelling.as_bytes(), config).ok()?
}

/// The exact name input of one whole reference, before physical native lookup.
#[must_use]
pub fn whole_reference(spelling: &str, config: tcl_lexer::LexerConfig) -> Option<&str> {
    let reference = variable_reference(spelling, config)?;
    if reference.index.is_some() {
        spelling.get(1..)
    } else {
        std::str::from_utf8(reference.name).ok()
    }
}

/// The cell a `$…` / `${…}` variable **word** reads.
///
/// Bare indices retain their substitution grammar; braced names use literal
/// element keys. Both literal spellings select the same symbolic element, so
/// native shadows cannot keep two incompatible aliases for that lookup.
/// This is a syntax projection, not a physical-cell or successful-read proof.
#[doc(hidden)]
pub fn variable_word_place(
    spelling: &str,
    source: &SourceSite,
    config: tcl_lexer::LexerConfig,
) -> Result<CellPlace, VariableWordDecline> {
    let reference = variable_reference(spelling, config).ok_or(VariableWordDecline::Dynamic)?;
    if source.provenance != Provenance::Source
        || reference.source_span(spelling.as_bytes(), 0, source.span.start()) != Some(source.span)
    {
        return Err(VariableWordDecline::Ambiguous);
    }
    variable_reference_place(spelling, config)
}

/// Symbolic lookup syntax shared by original word and expression operands.
/// This accepts no physical identity, successful-read or execution proof.
#[doc(hidden)]
pub fn variable_reference_place(
    spelling: &str,
    config: tcl_lexer::LexerConfig,
) -> Result<CellPlace, VariableWordDecline> {
    let reference = variable_reference(spelling, config).ok_or(VariableWordDecline::Dynamic)?;
    let name = std::str::from_utf8(reference.name).map_err(|_| VariableWordDecline::Dynamic)?;
    if let Some(index) = reference.index {
        let key = std::str::from_utf8(index).map_err(|_| VariableWordDecline::Dynamic)?;
        if has_substitution(key) {
            return Err(VariableWordDecline::Dynamic);
        }
        return Ok(CellPlace::Element {
            name: name.to_owned(),
            key: key.to_owned(),
        });
    }
    Ok(tcl_syntax::naming::split_element_ref(name).map_or_else(
        || CellPlace::Named {
            name: name.to_owned(),
        },
        |(base, key)| CellPlace::Element {
            name: base.to_owned(),
            key: key.to_owned(),
        },
    ))
}

/// A variable reference's element-qualified name: the base, or `base(key)`
/// for a constant key; a key that substitutes is a computed name. The one
/// assembly for a substituted word's reads and an expression's quoted
/// operand.
///
/// # Errors
///
/// [`DeclineReason::NotText`] when the name or key is not UTF-8, and
/// [`DeclineReason::DynamicName`] when the key substitutes.
pub fn variable_name(
    reference: &tcl_lexer::word_parts::VarRef<'_>,
) -> Result<String, DeclineReason> {
    use tcl_lexer::word_parts::WordPart as Part;
    let name = std::str::from_utf8(reference.name).map_err(|_| DeclineReason::NotText)?;
    let Some(index) = &reference.index else {
        return Ok(name.to_owned());
    };
    let mut key = Vec::new();
    for piece in index {
        let Part::Text(run) = piece else {
            return Err(DeclineReason::DynamicName);
        };
        key.extend_from_slice(run);
    }
    let key = String::from_utf8(key).map_err(|_| DeclineReason::NotText)?;
    Ok(format!("{name}({key})"))
}
