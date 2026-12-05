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

//! Shared retained metadata and lexical policy for representation consumers.

use tcl_binding::registry_invocation::{InvocationMetadataContext, NormalRepresentationInvocation};
use tcl_lexer::LexerConfig;
use tcl_registry::facts::FactView;

/// Metadata and lexical policy used by representation analysis.
/// Availability never supplies an executed native handler or a physical cache.
#[derive(Clone, Copy)]
pub struct ShimmerContext<'a> {
    registry: FactView<'a>,
    metadata: Option<InvocationMetadataContext<'a>>,
    config: LexerConfig,
    profile: Option<&'static tcl_dialect::DialectProfile>,
}

impl<'a> ShimmerContext<'a> {
    /// Borrow the function's actual retained input and configuration.
    /// Missing or foreign metadata is terminal; profile labels cannot repair it.
    #[must_use]
    pub fn for_function(
        fu: &'a crate::compilation_unit::FunctionUnit,
        registry: FactView<'a>,
    ) -> Option<Self> {
        let input = fu.source_metadata_input()?;
        let metadata = fu.invocation_metadata_context(registry)?;
        if input.lexer_config().normalized() != fu.source_lexer_config().normalized() {
            return None;
        }
        Some(Self {
            registry,
            metadata: Some(metadata),
            config: fu.source_lexer_config(),
            profile: Some(input.unit_profile()),
        })
    }

    /// Explicit standalone compatibility inputs for a separately supplied SSA.
    /// This does not recover missing metadata on a function or compilation unit.
    #[must_use]
    pub fn standalone(registry: FactView<'a>) -> Self {
        let profile = registry.profile();
        Self {
            registry,
            metadata: profile
                .map(tcl_registry::model::semantic::SemanticContext::for_profile)
                .map(Into::into),
            config: LexerConfig::for_profile(profile),
            profile,
        }
    }

    pub(crate) const fn registry(self) -> FactView<'a> {
        self.registry
    }
    pub(crate) const fn metadata(self) -> Option<InvocationMetadataContext<'a>> {
        self.metadata
    }
    pub(crate) const fn config(self) -> LexerConfig {
        self.config
    }
    pub(crate) fn numbers(self) -> tcl_syntax::number::NumberSyntax {
        tcl_syntax::number::NumberSyntax::of_profile(self.profile)
    }
    pub(crate) fn word_rules(self) -> tcl_syntax::word_rules::WordValueRules {
        tcl_syntax::word_rules::WordValueRules::from_config(&self.config)
    }
    pub(crate) fn expression_parser(self) -> tcl_syntax::expr::parser::ExprParseContext {
        let mut parser = self.profile.map_or_else(
            || tcl_syntax::expr::parser::ExprParseContext {
                // dialect-drift-ok: only the base; `self.config` is overlaid on it below
                lexer_grammar: tcl_dialect::LexerGrammar::default(),
                expr_grammar_base: None,
                f5_word_grammar: None,
                native_syntax: tcl_syntax::expr::parser::NativeExprSyntax::Unknown,
            },
            tcl_syntax::expr::parser::ExprParseContext::for_profile,
        );
        parser.lexer_grammar = self.config.grammar_over(parser.lexer_grammar);
        parser
    }
    pub(crate) fn invocation(
        self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
    ) -> Option<NormalRepresentationInvocation> {
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            self.registry,
            self.metadata,
            tokens,
        )
    }
    pub(crate) fn statement(
        self,
        statement: &tcl_binding::command_binding::ir::Statement,
    ) -> Option<NormalRepresentationInvocation> {
        tcl_binding::registry_invocation::normal_statement_representation_with_metadata_context(
            self.registry,
            self.metadata,
            statement,
        )
    }
    pub(crate) fn expression(
        self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        span: tcl_lexer::Span,
    ) -> Option<tcl_binding::word_subst::LiftedSourceExpression> {
        tcl_binding::word_subst::representation_expression_with_metadata_context(
            tokens,
            self.registry,
            self.metadata,
            self.expression_parser(),
            span,
        )
    }
    pub(crate) fn lifted_expressions(
        self,
        tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    ) -> Vec<tcl_binding::word_subst::LiftedSourceExpression> {
        tcl_binding::word_subst::lifted_representation_expressions_with_metadata_context(
            tokens,
            self.registry,
            self.metadata,
            self.config,
            self.expression_parser(),
        )
    }
}
