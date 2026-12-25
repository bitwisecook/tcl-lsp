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

//! Registry-resolved variable-existence query recognition.
//!
//! The parser owns expression structure, while the registry owns which
//! invocation denotes an existence operation. Rooted spellings such as
//! `::info exists name` therefore follow the same resolved invocation as
//! every other compiler consumer.

use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_expr::ast::{ExprNode, UnaryOp};

/// The fact an existence query asks about a variable name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExistenceKind {
    /// The name is bound to either a scalar or an array.
    AnyVariable,
    /// The name is bound specifically to an array.
    Array,
}

/// A registry-resolved command-substitution existence query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistenceQuery {
    /// The queried name, exactly as written.
    pub var: String,
    /// Whether the containing condition negates the query.
    pub negated: bool,
    /// The query's registry-owned semantic distinction.
    pub kind: ExistenceKind,
}

/// An existence consumer's actual CFG availability and original source site.
/// Only explicitly standalone CFGs permit recognition from detached text.
#[derive(Clone, Copy)]
pub struct QueryReading<'a> {
    registry: tcl_registry::facts::FactView<'a>,
    config: tcl_lexer::LexerConfig,
    standalone: bool,
    diagnostic: bool,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'a>>,
    parent: Option<&'a crate::command_binding::ir::CommandTokens>,
    expression_base: Option<u32>,
}

impl<'a> QueryReading<'a> {
    #[must_use]
    pub fn for_cfg(
        cfg: &'a crate::command_binding::cfg::Function,
        registry: tcl_registry::facts::FactView<'a>,
        config: tcl_lexer::LexerConfig,
        parent: Option<&'a crate::command_binding::ir::CommandTokens>,
        expression_base: Option<u32>,
    ) -> Self {
        let owner = &cfg.facts.metadata_context;
        let metadata = owner
            .source_analysis_input()
            .filter(|input| {
                input.lexer_config().nested().normalized() == config.nested().normalized()
            })
            .and_then(|_| {
                owner
                    .metadata_context(registry)
                    .and_then(crate::registry_invocation::InvocationMetadataSelection::context)
            });
        Self {
            registry,
            config,
            standalone: owner.is_standalone(),
            diagnostic: false,
            metadata,
            parent,
            expression_base,
        }
    }

    /// A query spelled in source text no function runs, such as the script a
    /// constraint is registered with. The caller proves the command's head.
    #[must_use]
    pub const fn for_authored_text(
        registry: tcl_registry::facts::FactView<'a>,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        Self {
            registry,
            config,
            standalone: true,
            diagnostic: false,
            metadata: None,
            parent: None,
            expression_base: None,
        }
    }

    #[must_use]
    pub fn in_expr(self, node: &ExprNode) -> Option<ExistenceQuery> {
        self.in_expr_with_context(node).map(|(query, _)| query)
    }

    #[must_use]
    pub fn for_diagnostics(mut self) -> Self {
        self.diagnostic = true;
        self
    }

    #[must_use]
    pub fn in_expr_with_context(
        self,
        node: &ExprNode,
    ) -> Option<(
        ExistenceQuery,
        Option<std::sync::Arc<crate::var_resolve::ResolveContext>>,
    )> {
        if self.standalone {
            return match node {
                ExprNode::Command { text, .. } => self.in_text(text).map(|query| (query, None)),
                _ => None,
            };
        }
        let parent = self.parent?;
        if parent
            .source_binding()?
            .original_lexer_config_for_tokens(parent)?
            .nested()
            .normalized()
            != self.config.nested().normalized()
        {
            return None;
        }
        let read = if self.diagnostic {
            in_expr_for_diagnostics_at_with_metadata_context
        } else {
            in_expr_at_with_metadata_context
        };
        let (query, context) = read(
            node,
            self.expression_base?,
            parent,
            self.registry,
            self.config,
            self.metadata,
        )?;
        Some((query, Some(context)))
    }

    #[must_use]
    pub fn original_unobserved_variable(self, node: &ExprNode) -> bool {
        if !self.diagnostic {
            return true;
        }
        let Some(span) = self
            .expression_base
            .and_then(|base| node.variable_source_span(base, self.config))
        else {
            return false;
        };
        self.parent.is_some_and(|parent| {
            let mut found = false;
            for access in &parent.facts.variable_accesses {
                if access.source.span != span {
                    continue;
                }
                found = true;
                if access.context_alternatives().is_empty()
                    || access.context_residual()
                        != crate::command_binding::SourceVariableReadResidual::Closed
                    || access.context_alternatives().iter().any(|context| {
                        let place = access.place_in_context(context, self.registry);
                        place.dynamic
                            || place.observed
                            || context.implicit_read_changes_value(&place, self.registry)
                    })
                {
                    return false;
                }
            }
            found
        })
    }

    #[must_use]
    pub fn query_changes_no_place(self, node: &ExprNode) -> bool {
        self.in_expr_with_context(node)
            .is_some_and(|(query, context)| {
                if query.var.contains('[') {
                    return false;
                }
                if !self.diagnostic {
                    return true;
                }
                context.is_some_and(|context| {
                    let place = crate::var_resolve::resolve_literal_place(
                        &query.var,
                        &context,
                        false,
                        self.registry,
                    );
                    !place.dynamic
                        && !place.observed
                        && !context.implicit_read_changes_value(&place, self.registry)
                })
            })
    }

    #[must_use]
    pub fn text_changes_no_place(self, text: &str) -> bool {
        !text.contains('[') && (!self.diagnostic || !text.contains('$'))
    }

    /// The unchanged nested command under its own original lookup horizon.
    /// Missing supplied ownership cannot become a standalone source parser.
    #[must_use]
    pub fn original_command(
        self,
        node: &ExprNode,
    ) -> Option<crate::command_binding::ir::CommandTokens> {
        self.metadata?;
        let parent = self.parent?;
        if parent
            .source_binding()?
            .original_lexer_config_for_tokens(parent)?
            .nested()
            .normalized()
            != self.config.nested().normalized()
        {
            return None;
        }
        let ExprNode::Command { text, start, end } = node else {
            return None;
        };
        let base = self.expression_base?;
        let source = tcl_source::words::SourceSite::source(tcl_lexer::Span::new(
            base.checked_add(*start)?,
            base.checked_add(*end)?,
        ));
        let mut nested =
            crate::word_subst::nested_command_words(text, &source, self.config).ok()?;
        nested.inherit_nested_bindings(parent);
        Some(nested)
    }

    #[must_use]
    pub const fn metadata_context(
        self,
    ) -> Option<crate::registry_invocation::InvocationMetadataContext<'a>> {
        self.metadata
    }

    #[must_use]
    pub const fn is_standalone(self) -> bool {
        self.standalone
    }

    pub fn in_tokens(
        self,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> Option<ExistenceQuery> {
        if !self.standalone
            && tokens
                .source_binding()?
                .original_lexer_config_for_tokens(tokens)?
                .nested()
                .normalized()
                != self.config.nested().normalized()
        {
            return None;
        }
        let metadata = if self.standalone {
            self.registry
                .profile()
                .map(tcl_registry::model::semantic::SemanticContext::for_profile)
                .map(Into::into)
        } else {
            Some(self.metadata?)
        };
        in_tokens_inner(tokens, self.registry, metadata).map(|(query, _)| query)
    }

    #[must_use]
    pub fn in_text(self, text: &str) -> Option<ExistenceQuery> {
        if !self.standalone {
            return None;
        }
        let (var, kind) = standalone_in_text(text, self.registry, self.config)?;
        Some(ExistenceQuery {
            var,
            negated: false,
            kind,
        })
    }
}

/// Recognise an existence query at its exact retained nested dispatch point.
/// Explicit unknown or absent implementations never recover facts from spelling.
#[must_use]
pub fn in_expr_at_with_metadata_context(
    node: &ExprNode,
    expression_base: u32,
    parent: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    let metadata = metadata.filter(|context| context.matches_registry(registry))?;
    in_expr_at_inner(
        node,
        expression_base,
        parent,
        registry,
        config,
        Some(metadata),
    )
}

fn in_expr_at_inner(
    node: &ExprNode,
    expression_base: u32,
    parent: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => {
            let (mut query, context) =
                in_expr_at_inner(operand, expression_base, parent, registry, config, metadata)?;
            query.negated = !query.negated;
            Some((query, context))
        }
        ExprNode::Command { text, start, end } => {
            let source = tcl_source::words::SourceSite::source(tcl_lexer::Span::new(
                expression_base.checked_add(*start)?,
                expression_base.checked_add(*end)?,
            ));
            let mut nested = crate::word_subst::nested_command_words(text, &source, config).ok()?;
            nested.inherit_nested_bindings(parent);
            in_tokens_with_metadata_context(&nested, registry, metadata)
        }
        _ => None,
    }
}

/// Registry operation and its selected relative variable-name operand.
/// Name existence contributes a dependency, never a required contents read.
#[must_use]
pub fn operand(facts: &tcl_registry::InvocationFacts) -> Option<(ExistenceKind, usize)> {
    let kind = match facts.operation {
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists) => {
            ExistenceKind::AnyVariable
        }
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ArrayExists) => {
            ExistenceKind::Array
        }
        _ => return None,
    };
    Some((kind, facts.argument_offset))
}

pub(crate) fn in_tokens_with_metadata_context(
    tokens: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    let metadata = metadata.filter(|context| context.matches_registry(registry))?;
    in_tokens_inner(tokens, registry, Some(metadata))
}

fn in_tokens_inner(
    tokens: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    let invocation = crate::registry_invocation::resolved_tokens_invocation_with_metadata_context(
        registry, metadata, tokens,
    )?;
    let (kind, argument) = operand(&invocation.facts)?;
    if invocation.facts.arity_accepts_frozen_arguments() != Some(true) {
        return None;
    }
    Some((
        ExistenceQuery {
            var: invocation.argument_literal(argument)?,
            negated: false,
            kind,
        },
        std::sync::Arc::clone(&tokens.source_binding()?.variable_context),
    ))
}

/// The array of an existence query whose element name is computed
/// (`info exists a($k)`), from the call's written arguments.
#[must_use]
pub fn computed_element_array_with_metadata_context<'a>(
    tokens: &crate::command_binding::ir::CommandTokens,
    args: &'a [String],
    registry: tcl_registry::facts::FactView<'_>,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<&'a str> {
    let metadata = metadata.filter(|context| context.matches_registry(registry))?;
    let invocation = crate::registry_invocation::resolved_tokens_invocation_with_metadata_context(
        registry,
        Some(metadata),
        tokens,
    )?;
    let (_, argument) = operand(&invocation.facts)?;
    if invocation.argument_literal(argument).is_some() {
        return None;
    }
    computed_element_base(args.get(argument)?)
}

#[must_use]
pub fn in_tokens_for_diagnostics_with_metadata_context(
    tokens: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    let metadata = metadata.filter(|context| context.matches_registry(registry))?;
    in_tokens_for_diagnostics_inner(tokens, registry, Some(metadata))
}

fn in_tokens_for_diagnostics_inner(
    tokens: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    if let Some(actual) = in_tokens_inner(tokens, registry, metadata) {
        return Some(actual);
    }
    let binding = tokens.source_binding()?;
    let advice = binding.declaration_operand_layout_advice(tokens)?;
    if !advice.closed_lookup() || advice.has_opaque_handler_alternatives() {
        return None;
    }
    let dialect = advice.dialect();
    let mut agreed = None;
    for target in advice.targets() {
        if !target.registry_backed {
            return None;
        }
        let effective = crate::registry_invocation::effective_words_for_target(tokens, target)?;
        let values =
            crate::registry_invocation::declared_argument_words(tokens, &effective, dialect);
        let mut words = vec![tcl_registry::InvocationWord::Literal(&target.command)];
        words.extend(
            values
                .iter()
                .map(crate::registry_invocation::EffectiveInvocationWord::as_registry_word),
        );
        let crate::registry_invocation::RegistryInvocationResolution::Resolved(facts) =
            crate::registry_invocation::resolve_registry_words_in_realm_with_metadata_context(
                registry,
                metadata,
                &words,
                Some(dialect),
                advice.realm(),
            )
            .ok()?
        else {
            return None;
        };
        let (kind, argument) = operand(&facts)?;
        if facts.arity_accepts_frozen_arguments() != Some(true) {
            return None;
        }
        let var = words.get(argument.checked_add(1)?)?.literal()?.to_owned();
        let query = ExistenceQuery {
            var,
            negated: false,
            kind,
        };
        if agreed.as_ref().is_some_and(|previous| previous != &query) {
            return None;
        }
        agreed = Some(query);
    }
    Some((
        agreed?,
        std::sync::Arc::clone(advice.original_variable_context()),
    ))
}

/// Conditional branch guard advice under actual supplied metadata. Runtime
/// presence and edit queries retain their own original invocation premises.
#[must_use]
pub fn in_expr_for_diagnostics_at_with_metadata_context(
    node: &ExprNode,
    expression_base: u32,
    parent: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    let metadata = metadata.filter(|context| context.matches_registry(registry))?;
    in_expr_for_diagnostics_at_inner(
        node,
        expression_base,
        parent,
        registry,
        config,
        Some(metadata),
    )
}

fn in_expr_for_diagnostics_at_inner(
    node: &ExprNode,
    expression_base: u32,
    parent: &crate::command_binding::ir::CommandTokens,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<(
    ExistenceQuery,
    std::sync::Arc<crate::var_resolve::ResolveContext>,
)> {
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => {
            let (mut query, context) = in_expr_for_diagnostics_at_inner(
                operand,
                expression_base,
                parent,
                registry,
                config,
                metadata,
            )?;
            query.negated = !query.negated;
            Some((query, context))
        }
        ExprNode::Command { text, start, end } => {
            let source = tcl_source::words::SourceSite::source(tcl_lexer::Span::new(
                expression_base.checked_add(*start)?,
                expression_base.checked_add(*end)?,
            ));
            let mut nested = crate::word_subst::nested_command_words(text, &source, config).ok()?;
            nested.inherit_nested_bindings(parent);
            in_tokens_for_diagnostics_inner(&nested, registry, metadata)
        }
        _ => None,
    }
}

/// Recognise source syntax only under an explicitly retained Logical input.
/// There is no positioned Native lookup or contents fact in an expression label.
pub fn in_expr_with_metadata_context(
    node: &ExprNode,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
) -> Option<ExistenceQuery> {
    let metadata = metadata.filter(|context| {
        context.matches_registry(registry) && context.permits_logical_source_names()
    })?;
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => {
            let mut query =
                in_expr_with_metadata_context(operand, registry, config, Some(metadata))?;
            query.negated = !query.negated;
            Some(query)
        }
        ExprNode::Command { text, .. } => {
            let inner = text.strip_prefix('[')?.strip_suffix(']')?;
            let length = u32::try_from(inner.len()).ok()?;
            let plan = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::document(inner),
                tcl_lexer::Span::new(0, length),
                config,
            )
            .ok()?;
            let [command] = plan.commands.as_slice() else {
                return None;
            };
            let values = command
                .words
                .iter()
                .map(tcl_syntax::word_rules::original_static_word_ascii_presentation)
                .collect::<Option<Vec<_>>>()?;
            let text = values
                .iter()
                .map(|value| core::str::from_utf8(value).ok())
                .collect::<Option<Vec<_>>>()?;
            let words = text
                .iter()
                .map(|word| tcl_registry::InvocationWord::Literal(word))
                .collect::<Vec<_>>();
            let crate::registry_invocation::RegistryInvocationResolution::Resolved(facts) =
                crate::registry_invocation::resolve_registry_words_in_realm_with_metadata_context(
                    registry,
                    Some(metadata),
                    &words,
                    None,
                    tcl_dialect::model::InvocationRealm::RuleLoader,
                )
                .ok()?
            else {
                return None;
            };
            let (kind, argument) = operand(&facts)?;
            if facts.arity_accepts_frozen_arguments() != Some(true) {
                return None;
            }
            Some(ExistenceQuery {
                var: words.get(argument.checked_add(1)?)?.literal()?.to_owned(),
                negated: false,
                kind,
            })
        }
        _ => None,
    }
}

/// Detached syntax recognition for an explicitly requested standalone model.
fn standalone_in_text(
    text: &str,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, ExistenceKind)> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(inner, 0, config);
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
pub const fn kind_of(operation: tcl_registry::SemanticOperationId) -> Option<ExistenceKind> {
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

/// The array a computed element name `base(key)` asks about, when its base
/// is a bareword: a substitution in the key leaves the array fixed, so the
/// query reads the array as a literal element name does. A base holding a
/// substitution, a namespace separator or any other character decides
/// nothing (`::env($k)` may be populated outside the function's view), nor
/// does the zero-length array name `(k)` that `TclObjLookupVarEx` admits.
#[must_use]
pub fn computed_element_base(text: &str) -> Option<&str> {
    let (base, _) = tcl_syntax::naming::split_element_ref(text)?;
    if base.is_empty() {
        return None;
    }
    base.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        .then_some(base)
}

#[cfg(test)]
mod tests {
    use super::computed_element_base;

    #[test]
    fn a_computed_key_leaves_a_bareword_array_fixed() {
        assert_eq!(computed_element_base("Params($k)"), Some("Params"));
        assert_eq!(computed_element_base("a_1([key $k])"), Some("a_1"));
        for text in ["::env($k)", "${a}($k)", "($k)", "a($k", "$a", "a b($k)"] {
            assert_eq!(computed_element_base(text), None, "{text}");
        }
    }
}
