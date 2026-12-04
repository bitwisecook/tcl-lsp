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

//! Literal argument data from its actual retained whole source word.

use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir::Module;
use crate::command_binding::ir::Script;
use crate::command_binding::ir::Statement;
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;

/// Read one unchanged literal argument under its original Module and grammar.
/// This carries syntax data only, independently of target selection, Native
/// entry, variable lookup, physical storage and Normal completion.
#[doc(hidden)]
#[must_use]
pub fn original_literal_argument_data_for_module(
    registry: FactView<'_>,
    module: &Module,
    tokens: &CommandTokens,
    argument: usize,
) -> Option<String> {
    original_source_argument_for_module(registry, module, tokens, argument)?.literal_data()
}

/// One immutable original argument selected under its Module or Script owner.
/// The view carries source syntax and literal data, without read or execution authority.
#[doc(hidden)]
pub struct OriginalSourceArgument<'a> {
    word: &'a WordExpr,
    native: tcl_lexer::NativeWord,
    config: tcl_lexer::LexerConfig,
}

impl<'a> OriginalSourceArgument<'a> {
    #[must_use]
    pub fn word(&self) -> &'a WordExpr {
        self.word
    }

    #[must_use]
    pub fn literal_data(&self) -> Option<String> {
        literal_word_data(&self.native)
    }

    /// Whether this selected original operand contains a command/expression
    /// substitution or an unavailable executable component.
    pub(crate) fn runs_commands(&self) -> bool {
        self.native.executable_parts().all_parts().any(|part| {
            matches!(
                part.part,
                tcl_lexer::ExecutablePart::Command { .. }
                    | tcl_lexer::ExecutablePart::Expression { .. }
                    | tcl_lexer::ExecutablePart::ParseError(_)
            )
        })
    }

    /// Exact name syntax of a whole scalar substitution, without a cell or read proof.
    #[must_use]
    pub fn scalar_reference_name(&self) -> Option<&str> {
        let (reference, _) = self.word.sole_variable_substitution()?;
        tcl_syntax::naming::whole_scalar_variable_reference_name(reference, self.config)
    }
}

#[doc(hidden)]
#[must_use]
pub fn original_source_argument_for_module<'a>(
    registry: FactView<'_>,
    module: &Module,
    tokens: &'a CommandTokens,
    argument: usize,
) -> Option<OriginalSourceArgument<'a>> {
    let retained = module.facts.retained_source_bindings.as_deref()?;
    retained.positioned_for_module(module, registry)?;
    retained
        .owns_original_analysis_attachment(tokens)
        .then_some(())?;
    original_source_argument(tokens, argument)
}

/// Reborrow one lowered operand from its unchanged actual Script and source
/// instance. This supplies immutable syntax only; caller state, reads, Native
/// entry and successful evaluation remain independent.
#[doc(hidden)]
#[must_use]
pub fn original_source_argument_for_script<'a>(
    script: &'a Script,
    statement: &'a Statement,
    argument: usize,
    expected: &str,
) -> Option<OriginalSourceArgument<'a>> {
    let tokens = script.retained_source_tokens_for_statement(statement)?;
    let executed = script.executed_source.as_deref()?;
    let binding = tokens.source_binding()?;
    let site = binding.invocation_site()?;
    let (command, _) = binding.original_recorded_command()?;
    if site.source != executed.origin || command.span != statement.span() {
        return None;
    }
    let start = usize::try_from(executed.base()).ok()?;
    let end = start.checked_add(executed.text.bytes().len())?;
    if executed.origin.source_image().bytes().get(start..end) != Some(executed.text.bytes())
        || usize::try_from(command.span.start()).ok()? < start
        || usize::try_from(command.span.end()).ok()? > end
        || tokens.argv_texts.get(argument.checked_add(1)?)?.as_str() != expected
    {
        return None;
    }
    original_source_argument(tokens, argument)
}

/// Reborrow one exact original operand word selected by its retained argument
/// ordinal and expected lowered compatibility shape. The returned effect fact
/// is lexical only and never grants a dispatch or evaluation result.
#[doc(hidden)]
#[must_use]
pub fn original_argument_command_effect(
    tokens: &CommandTokens,
    argument: usize,
    expected_text: &str,
    expected_braced: bool,
) -> Option<bool> {
    let source = original_source_argument(tokens, argument)?;
    let word = source.word();
    if word.legacy_text() != expected_text
        || (matches!(word, WordExpr::BracedLiteral { .. }) != expected_braced)
    {
        return None;
    }
    Some(source.runs_commands())
}

fn original_source_argument(
    tokens: &CommandTokens,
    argument: usize,
) -> Option<OriginalSourceArgument<'_>> {
    let (config, words) = original_command_words(tokens)?;
    let index = argument.checked_add(1)?;
    Some(OriginalSourceArgument {
        word: tokens.words().get(index)?,
        native: words.get(index)?.clone(),
        config,
    })
}

/// Literal data under the exact original whole source vector and grammar.
/// This immutable syntax projection carries no current Module or execution proof.
#[doc(hidden)]
#[must_use]
pub fn original_literal_argument_data(tokens: &CommandTokens, argument: usize) -> Option<String> {
    let (_, words) = original_command_words(tokens)?;
    let word = words.get(argument.checked_add(1)?)?;
    literal_word_data(word)
}

fn literal_word_data(word: &tcl_lexer::NativeWord) -> Option<String> {
    let value = String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
        word,
    )?)
    .ok()?;
    (!value.contains('\0')).then_some(value)
}

/// Original word grammar and any independently retained native/authored name
/// recipe. The immutable source vector supplies no executed variable lookup.
fn original_variable_reference_syntax(
    tokens: &CommandTokens,
) -> Option<(
    tcl_lexer::LexerConfig,
    Option<tcl_syntax::naming::NamePolicyProtocol>,
)> {
    let (config, _) = original_command_words(tokens)?;
    let policy = tokens
        .source_binding()?
        .original_variable_reference_policy(tokens);
    Some((config, policy))
}

/// Reborrow only the selected original expression operand whose complete AST
/// and source base remain attached to this command or its genuine child.
#[doc(hidden)]
#[must_use]
pub fn original_lowered_expression_syntax(
    expression: &tcl_expr::ast::ExprNode,
    expression_base: Option<u32>,
    tokens: &CommandTokens,
) -> Option<(
    tcl_lexer::LexerConfig,
    Option<tcl_syntax::naming::NamePolicyProtocol>,
)> {
    let base = expression_base?;
    let (config, _) = original_command_words(tokens)?;
    let binding = tokens.source_binding()?;
    let registry = binding.retained_registry_for_tokens(tokens)?;
    let matches = |tokens: &CommandTokens| {
        let operand = super::original_expression_operand_advice(registry, tokens)?;
        (operand.expression_base == base && &operand.expression == expression).then_some(())?;
        original_variable_reference_syntax(tokens)
    };
    if let Some(syntax) = matches(tokens) {
        return Some(syntax);
    }
    // A structured command's condition (`if`, `while`, `for`) is one selected
    // expression slot among its written words; that slot owns the AST.
    let mut slots = (1..tokens.words().len()).filter_map(|written| {
        let operand =
            super::original_expression_operand_advice_for_word(registry, tokens, written)?;
        (operand.expression_base == base && &operand.expression == expression).then_some(())
    });
    if slots.next().is_some() && slots.next().is_none() {
        return original_variable_reference_syntax(tokens);
    }
    let metadata = binding
        .original_source_metadata_for_advice(tokens, registry)
        .ok()??;
    let mut matches = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens, config, registry, metadata,
    )?
    .into_iter()
    .filter_map(|call| matches(call.tokens.as_ref()?));
    let syntax = matches.next()?;
    matches.next().is_none().then_some(syntax)
}

/// Complete unchanged source words under their actual Module attachment.
/// These lexical operands grant no evaluation, lookup, frame or read authority.
#[doc(hidden)]
#[must_use]
pub fn original_command_words_for_module(
    registry: FactView<'_>,
    module: &Module,
    tokens: &CommandTokens,
) -> Option<(tcl_lexer::LexerConfig, Vec<tcl_lexer::NativeWord>)> {
    let retained = module.facts.retained_source_bindings.as_deref()?;
    retained.positioned_for_module(module, registry)?;
    retained
        .owns_original_analysis_attachment(tokens)
        .then_some(())?;
    let binding = tokens.source_binding()?;
    if binding.has_original_source_layout_owner() {
        return original_command_words(tokens);
    }
    if binding.has_original_native_source_command() {
        let input = module.source_metadata_input.as_ref()?;
        let offset = binding.original_native_source_syntax_offset(tokens, input, registry)?;
        let words = super::original_native_compiler_words(
            &module.source,
            tokens.words(),
            offset,
            input.lexer_config(),
        )?;
        return Some((input.lexer_config(), words));
    }
    if binding.has_original_logical_source_name_role_owner() {
        let input = binding.original_logical_source_input_for_name_roles(tokens, registry)?;
        (module.source_metadata_input.as_ref() == Some(input)).then_some(())?;
        let selected = binding.original_logical_source_words(tokens, input, registry)?;
        let super::source_structure::OriginalRegistrySource::SourceTransitions(advice) =
            selected.source()
        else {
            return None;
        };
        return Some((input.lexer_config(), advice.original_words().to_vec()));
    }
    if let Some(scope) =
        binding.original_authored_source_body_scope_for_name_roles(tokens, registry)
    {
        scope.matches_module(module).then_some(())?;
        let words = scope.original_words(tokens, registry)?;
        return Some((words.first()?.config(), words));
    }
    original_command_words(tokens)
}

fn original_command_words(
    tokens: &CommandTokens,
) -> Option<(tcl_lexer::LexerConfig, Vec<tcl_lexer::NativeWord>)> {
    if tokens.synthetic.is_some() || !tokens.original_words_match_argv_text() {
        return None;
    }
    let binding = tokens.source_binding()?;
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    let site = binding.invocation_site()?;
    let words = super::original_native_compiler_words(
        site.source.source_image(),
        tokens.words(),
        site.offset,
        config,
    )?;
    Some((config, words))
}
