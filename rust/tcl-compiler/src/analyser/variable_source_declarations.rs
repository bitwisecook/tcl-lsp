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

//! Checked source-symbol joins for actual analyser variable declarations.

use super::{AnalysisResult, Scope};
use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_binding::signature_scan::variable_symbol::{
    OriginalVariableAliasTemplate, SignatureSourceVariableOccurrence, SignatureSourceVariableSymbol,
};
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::scope::VarDef;

enum DeclarationSource<'a> {
    Occurrence(&'a SignatureSourceVariableOccurrence),
    ConditionalAlias(Box<OriginalVariableAliasTemplate>),
}

/// A genuine current variable declaration joined to its original source symbol.
/// Conditional alias relationships retain their independent applicability and
/// binding obligations; this projection supplies no physical cell or edit grant.
pub struct OriginalVariableSourceDeclaration<'a> {
    span: Span,
    source: DeclarationSource<'a>,
}

impl OriginalVariableSourceDeclaration<'_> {
    /// Exact nonempty declaration extent of the actual owned variable record.
    #[must_use]
    pub const fn declaration_span(&self) -> Span {
        self.span
    }

    /// Typed original naming geometry, independently of a current target cell.
    #[must_use]
    pub fn symbol(&self) -> &SignatureSourceVariableSymbol {
        match &self.source {
            DeclarationSource::Occurrence(occurrence) => occurrence.symbol(),
            DeclarationSource::ConditionalAlias(alias) => alias.target_symbol(),
        }
    }

    /// Actual declaration input, never reconstructed from its reporting label.
    #[must_use]
    pub fn original_name_input(&self) -> &SignatureSourceNameInput {
        match &self.source {
            DeclarationSource::Occurrence(occurrence) => occurrence.original_name_input(),
            DeclarationSource::ConditionalAlias(alias) => alias.original_name_input(),
        }
    }

    /// Independently retained declaration occurrence, when present.
    /// Source coverage and edit permissions remain separate caller obligations.
    #[must_use]
    pub fn original_occurrence(&self) -> Option<&SignatureSourceVariableOccurrence> {
        match &self.source {
            DeclarationSource::Occurrence(occurrence) => Some(occurrence),
            DeclarationSource::ConditionalAlias(_) => None,
        }
    }

    /// Conditional alias owner with its unchanged source-frame/binding obligations.
    /// Its presence cannot establish an editable reference set or successful link.
    #[must_use]
    pub fn alias_template(&self) -> Option<&OriginalVariableAliasTemplate> {
        match &self.source {
            DeclarationSource::Occurrence(_) => None,
            DeclarationSource::ConditionalAlias(alias) => Some(alias),
        }
    }
}

impl AnalysisResult {
    /// Join an actual variable record to unanimous current declaration-source
    /// evidence. Pointer membership and the complete original image/input/config
    /// precede the exact nonempty declaration span; labels and link reports are
    /// never identity inputs. Missing evidence cannot borrow a same-span record.
    #[must_use]
    pub fn original_variable_declaration_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        variable: &VarDef,
    ) -> Option<OriginalVariableSourceDeclaration<'_>> {
        if !self.matches_original_source_image(image, config)
            || variable.definition_span.is_empty()
            || !owns_variable_declaration(&self.global_scope, variable)
        {
            return None;
        }
        let span = variable.definition_span;
        let mut occurrences = self
            .original_variable_symbols
            .iter()
            .filter(|occurrence| occurrence.span() == span && occurrence.is_declaration());
        if let Some(first) = occurrences.next() {
            if occurrences.any(|other| other != first)
                || self.original_variable_symbol_in_source(image, config, span.start())
                    != Some(first)
            {
                return None;
            }
            return Some(OriginalVariableSourceDeclaration {
                span,
                source: DeclarationSource::Occurrence(first),
            });
        }
        if self.original_variable_symbols.iter().any(|occurrence| {
            occurrence.span() == span && occurrence.original_alias_declaration_span() != Some(span)
        }) {
            return None;
        }
        let mut aliases = self
            .original_variable_alias_templates_in_source(image, config)?
            .into_iter()
            .filter(|alias| alias.is_declaration() && alias.declaration_span() == span);
        let first = aliases.next()?;
        if aliases.any(|other| other != first) {
            return None;
        }
        Some(OriginalVariableSourceDeclaration {
            span,
            source: DeclarationSource::ConditionalAlias(Box::new(first)),
        })
    }
}

fn owns_variable_declaration(root: &Scope, variable: &VarDef) -> bool {
    let mut pending = vec![root];
    while let Some(scope) = pending.pop() {
        if let Some((key, _)) = scope
            .variables
            .iter()
            .find(|(_, candidate)| std::ptr::eq(*candidate, variable))
        {
            return scope.original_variable_declaration_spans.get(key)
                == Some(&variable.definition_span);
        }
        pending.extend(&scope.children);
    }
    false
}
