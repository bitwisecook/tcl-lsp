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

//! Original expression identifiers and their distinct function lookup purpose.

use super::declaration_layout::{DeclarationLayoutObservation, original_declaration_layouts};
use super::ir::CommandTokens;
use super::{Arc, SourceCommandBindings, SourceCommandReference, SourceInvocationBinding};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_names::command::CommandAllocationSite;
use tcl_registry::mathfunc::NativeMathFunctionDispatch;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OriginalMathFunctionWordKey {
    site: CommandAllocationSite,
    written: usize,
    registry: tcl_registry::RegistrySemanticKey,
    config: LexerConfig,
}

/// Region-independent math-function occurrences of each original word, for
/// one immutable realm's bindings. A copy starts empty.
#[derive(Debug, Default)]
pub(crate) struct OriginalMathFunctionWordMemo(
    std::sync::Mutex<
        std::collections::HashMap<
            OriginalMathFunctionWordKey,
            Arc<[OriginalMathFunctionOccurrence]>,
        >,
    >,
);

impl Clone for OriginalMathFunctionWordMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl OriginalMathFunctionWordMemo {
    pub(crate) fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    fn get(
        &self,
        key: &OriginalMathFunctionWordKey,
    ) -> Option<Arc<[OriginalMathFunctionOccurrence]>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    fn insert(
        &self,
        key: OriginalMathFunctionWordKey,
        value: Arc<[OriginalMathFunctionOccurrence]>,
    ) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, value);
    }
}

/// Readonly function identifier issued by the checked original expression.
/// This is neither a command-head word nor an expression evaluation, normal
/// result, function registration or native compiler capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalMathFunctionOccurrence {
    source: Arc<tcl_names::origin::SourceOriginId>,
    config: LexerConfig,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    registry: tcl_registry::RegistrySemanticKey,
    expression: super::SourceConditionalExpressionEvaluation,
    ordinal: usize,
    span: Span,
    function: String,
    arity: usize,
    dispatch: NativeMathFunctionDispatch,
    reference: Option<SourceCommandReference>,
    registry_identity: Option<String>,
    original_lookup: Option<OriginalMathFunctionLookup>,
    fixed_lookup: Option<OriginalFixedMathFunctionLookup>,
}

/// Readonly lookup of a checked expression identifier in its original source
/// table. It retains no command-head word, actual function token, Normal result
/// or native body/compiler permission.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalMathFunctionLookup {
    name: tcl_registry::mathfunc::NativeExpressionFunctionCommandName,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    observations: Vec<(
        Arc<super::SourceLookupSnapshot>,
        tcl_names::namespace::SourceNamespaceKey,
    )>,
}

/// A fixed-table identifier retains its separate original snapshot purpose.
/// The counted ASCII name is owned by the checked original expression; no
/// implicit command name, mutable command-slot reference or runtime token exists.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalFixedMathFunctionLookup {
    function: tcl_core_types::NameBytes,
    dialect: tcl_native_model::InvocationDialect,
    observations: Vec<Arc<super::SourceLookupSnapshot>>,
}

impl OriginalFixedMathFunctionLookup {
    fn diagnostic_presence(&self) -> super::SourceCommandSlotPresence {
        use super::SourceCommandSlotPresence as Presence;
        use tcl_runtime_api::native_compilation::NativeMathFunctionResolution as Resolution;
        let Ok(function) = std::str::from_utf8(self.function.as_bytes()) else {
            return Presence::unavailable();
        };
        let mut unanimous = None;
        for snapshot in &self.observations {
            let state = &snapshot.state;
            let current = if let Some(entry) = &state.baseline.native_entry {
                // A supplied actual entry is terminal. Its missing or unknown
                // table cannot borrow the separately authored fresh roster.
                match entry
                    .math_functions
                    .as_ref()
                    .map(|table| table.lookup(function))
                {
                    Some(Resolution::Present(_)) => Presence::present(),
                    Some(Resolution::Absent) => Presence::absent(),
                    Some(Resolution::Unknown) | None => Presence::unavailable(),
                }
            } else {
                tcl_registry::mathfunc::fresh_fixed_function_presence(self.dialect, function)
                    .map_or(Presence::unavailable(), |present| {
                        if present {
                            Presence::present()
                        } else {
                            Presence::absent()
                        }
                    })
            };
            if unanimous.is_some_and(|previous| previous != current) {
                return Presence::unavailable();
            }
            unanimous = Some(current);
        }
        unanimous.unwrap_or(Presence::unavailable())
    }
}

impl OriginalMathFunctionLookup {
    fn diagnostic_presence(&self) -> super::SourceCommandSlotPresence {
        let mut unanimous = None;
        for (snapshot, namespace) in &self.observations {
            let current = snapshot.state.original_function_diagnostic_presence(
                namespace,
                &self.name,
                self.policy,
            );
            if unanimous.is_some_and(|previous| previous != current) {
                return super::SourceCommandSlotPresence::unavailable();
            }
            unanimous = Some(current);
        }
        unanimous.unwrap_or(super::SourceCommandSlotPresence::unavailable())
    }
}

impl OriginalMathFunctionOccurrence {
    /// Exact source instance and input channel retaining this expression.
    #[must_use]
    pub fn source_image(&self) -> &SourceImage {
        self.source.source_image()
    }

    /// Complete lexer configuration retained with the original expression.
    #[must_use]
    pub const fn lexer_config(&self) -> LexerConfig {
        self.config
    }

    /// Independently selected original naming policy, including its authority.
    #[must_use]
    pub const fn name_policy(&self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.policy
    }

    /// Original expression namespace identity; no current lookup is implied.
    #[must_use]
    pub fn namespace(&self) -> &tcl_names::namespace::SourceNamespaceKey {
        self.expression.namespace_context()
    }

    /// Conditional original expression frame, without entered-frame authority.
    #[must_use]
    pub fn frame(&self) -> &tcl_names::variable::VariableExecutionFrame {
        self.expression.frame()
    }

    /// Full independently selected expression parser context.
    #[must_use]
    pub fn expression_context(&self) -> &tcl_syntax::expr::parser::ExprParseContext {
        self.expression.parse_context()
    }

    /// Exact identifier extent in the original expression's source instance.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }

    /// Checked function ordinal within its own complete expression tree.
    #[must_use]
    pub const fn ordinal(&self) -> usize {
        self.ordinal
    }

    /// Original identifier bytes. The current projection admits ASCII native
    /// identifiers only; it never reencodes a display string as a native name.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.function.as_bytes()
    }

    /// Parser-retained presentation of the admitted original identifier.
    #[must_use]
    pub fn function(&self) -> &str {
        &self.function
    }

    /// Checked argument topology, independently of target arity or completion.
    #[must_use]
    pub const fn argument_count(&self) -> usize {
        self.arity
    }

    /// Independently selected fixed registration or Tcl command-table purpose.
    #[must_use]
    pub const fn dispatch(&self) -> NativeMathFunctionDispatch {
        self.dispatch
    }

    /// Unanimous command-slot navigation after independently closed operand
    /// effects. Fixed-table functions never acquire a command reference.
    #[must_use]
    pub const fn command_reference(&self) -> Option<&SourceCommandReference> {
        self.reference.as_ref()
    }

    /// Original source lookup advice after independently closed literal operands.
    /// Actual reached observations remain the diagnostic owner's first choice;
    /// this conditional value cannot supply runtime dispatch or a command word.
    pub fn diagnostic_presence(&self) -> super::SourceCommandSlotPresence {
        match self.dispatch {
            NativeMathFunctionDispatch::CommandTable => self.original_lookup.as_ref().map_or(
                super::SourceCommandSlotPresence::unavailable(),
                OriginalMathFunctionLookup::diagnostic_presence,
            ),
            NativeMathFunctionDispatch::FixedTable => self.fixed_lookup.as_ref().map_or(
                super::SourceCommandSlotPresence::unavailable(),
                OriginalFixedMathFunctionLookup::diagnostic_presence,
            ),
        }
    }

    /// Checked native function-name value retaining its original expression.
    /// This cannot be consumed as a written head or actual runtime operand.
    #[must_use]
    pub fn original_function_command_name(
        &self,
    ) -> Option<&tcl_registry::mathfunc::NativeExpressionFunctionCommandName> {
        Some(&self.original_lookup.as_ref()?.name)
    }

    /// Selected builtin metadata identity. For fixed tables this is either the
    /// authentic native row or the separately retained fresh authored roster.
    /// It supplies no result, numeric coercion or physical function token.
    #[must_use]
    pub fn registry_identity(&self) -> Option<&str> {
        self.registry_identity.as_deref()
    }

    /// Metadata for this independently selected function identity in its exact
    /// retained Registry. This does not reselect a target from the function's
    /// display or the consumer's profile.
    #[must_use]
    pub fn selected_registry_spec<'a>(
        &self,
        registry: tcl_registry::facts::FactView<'a>,
    ) -> Option<&'a tcl_registry::CommandSpec> {
        (self.registry == registry.snapshot().semantic_key()).then_some(())?;
        registry.selected_math_function_spec(self.registry_identity()?, self.dispatch)
    }

    /// Full original source, lexer and Registry correspondence. Equal display,
    /// offsets or grammar compatibility cannot reuse a function occurrence.
    #[must_use]
    pub fn matches_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        self.source.source_image() == image
            && self.config == config
            && self.registry == registry.snapshot().semantic_key()
            && self.expression.source().origin == self.source
    }
}

impl SourceCommandBindings {
    /// Checked original math identifiers in a source region. Complete retained
    /// expression/word owners select syntax; reached lookup or closed original
    /// argument effects separately select navigation. No new script is walked.
    #[must_use]
    pub fn original_math_functions_in_source(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        image: &SourceImage,
        config: LexerConfig,
        region: Span,
    ) -> Vec<OriginalMathFunctionOccurrence> {
        self.original_math_functions_in_source_with(registry, image, config, region, None)
    }

    /// [`Self::original_math_functions_in_source`], reusing each word's
    /// region-independent occurrences from `memo`.
    pub(crate) fn original_math_functions_in_source_with(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        image: &SourceImage,
        config: LexerConfig,
        region: Span,
        memo: Option<&OriginalMathFunctionWordMemo>,
    ) -> Vec<OriginalMathFunctionOccurrence> {
        if !self.matches_original_source_image(image, config) {
            return Vec::new();
        }
        let mut occurrences: Vec<OriginalMathFunctionOccurrence> = Vec::new();
        for (site, retained) in &self.declaration_layouts {
            // The cheapest test first: most commands end before the region.
            if site.offset >= region.end()
                || retained.iter().all(|row| {
                    row.words
                        .last()
                        .is_none_or(|word| word.source().span.end() <= region.start())
                })
                || site.source.source_image() != image
            {
                continue;
            }
            let Some(rows) = original_declaration_layouts(retained) else {
                continue;
            };
            let rows: Vec<_> = rows.collect();
            let Some(first) = rows.first() else {
                continue;
            };
            if first
                .words
                .last()
                .is_none_or(|word| word.source().span.end() <= region.start())
            {
                continue;
            }
            if rows.iter().any(|row| {
                row.config != config
                    || row.snapshot.state.baseline.registry_snapshot.as_ref()
                        != Some(&registry.snapshot().semantic_key())
            }) {
                continue;
            }
            // Keep the first stamp result, including a failed reconstruction.
            let mut stamped_tokens = None;
            for (written, word) in first.words.iter().enumerate().skip(1) {
                if word.source().span.end() <= region.start()
                    || word.source().span.start() >= region.end()
                {
                    continue;
                }
                let key = OriginalMathFunctionWordKey {
                    site: site.clone(),
                    written,
                    registry: registry.snapshot().semantic_key(),
                    config,
                };
                let word_occurrences = if let Some(cached) = memo.and_then(|memo| memo.get(&key)) {
                    cached
                } else {
                    let tokens = stamped_tokens.get_or_insert_with(|| {
                        let mut tokens =
                            super::declaration_preview::declaration_tokens(site, first)?;
                        self.stamp_original_tokens(&mut tokens);
                        Some(tokens)
                    });
                    let computed: Arc<[OriginalMathFunctionOccurrence]> = tokens
                        .as_ref()
                        .map_or_else(Vec::new, |tokens| {
                            self.original_word_function_occurrences(
                                registry, site, tokens, &rows, written, config,
                            )
                        })
                        .into();
                    if let Some(memo) = memo {
                        memo.insert(key, Arc::clone(&computed));
                    }
                    computed
                };
                for occurrence in word_occurrences.iter().filter(|occurrence| {
                    occurrence.span.end() > region.start() && occurrence.span.start() < region.end()
                }) {
                    let occurrence = occurrence.clone();
                    if let Some(previous) = occurrences
                        .iter_mut()
                        .find(|previous| previous.span == occurrence.span)
                    {
                        if previous != &occurrence {
                            previous.reference = None;
                            previous.registry_identity = None;
                            previous.original_lookup = None;
                            previous.fixed_lookup = None;
                        }
                    } else {
                        occurrences.push(occurrence);
                    }
                }
            }
        }
        occurrences.sort_by_key(|occurrence| (occurrence.span.start(), occurrence.span.end()));
        occurrences
    }

    /// Every occurrence the original word `written` of `site` issues, before
    /// any region selection.
    fn original_word_function_occurrences(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        site: &CommandAllocationSite,
        tokens: &CommandTokens,
        rows: &[&DeclarationLayoutObservation],
        written: usize,
        config: LexerConfig,
    ) -> Vec<OriginalMathFunctionOccurrence> {
        let Some(expression) = tokens.source_binding().and_then(|binding| {
            binding.conditional_expression_evaluation_for_original_word(registry, tokens, written)
        }) else {
            return Vec::new();
        };
        if expression.source().origin != site.source {
            return Vec::new();
        }
        self.original_expression_function_occurrences(
            registry,
            site,
            &expression,
            rows,
            Span::new(0, u32::MAX),
            config,
        )
    }

    fn original_expression_function_occurrences(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        site: &CommandAllocationSite,
        expression: &super::SourceConditionalExpressionEvaluation,
        rows: &[&DeclarationLayoutObservation],
        region: Span,
        config: LexerConfig,
    ) -> Vec<OriginalMathFunctionOccurrence> {
        let image = site.source.source_image();
        let mut occurrences = Vec::new();
        for (ordinal, (function, start, arity)) in
            expression.tree().function_calls().into_iter().enumerate()
        {
            let Some(start) = expression.source().base().checked_add(start) else {
                continue;
            };
            let Some(end) = u32::try_from(function.len())
                .ok()
                .and_then(|length| start.checked_add(length))
            else {
                continue;
            };
            if end <= region.start()
                || start >= region.end()
                || !function.is_ascii()
                || image.bytes().get(Span::new(start, end).as_range()) != Some(function.as_bytes())
            {
                continue;
            }
            let Some(dialect) = selected_function_dialect(expression, rows) else {
                continue;
            };
            let Some(policy) = selected_function_name_policy(rows, dialect) else {
                continue;
            };
            let Some(dispatch) = tcl_registry::mathfunc::native_function_dispatch(dialect) else {
                continue;
            };
            let function_site = CommandAllocationSite {
                source: Arc::clone(&site.source),
                offset: start,
            };
            let (reference, registry_identity) = match dispatch {
                NativeMathFunctionDispatch::FixedTable => (
                    None,
                    fixed_metadata(self, &function_site, function, dialect, rows),
                ),
                NativeMathFunctionDispatch::CommandTable => {
                    command_metadata(self, &function_site, function, ordinal, expression, rows)
                }
            };
            let original_lookup =
                original_function_lookup(self, &function_site, ordinal, expression, rows, dialect);
            let fixed_lookup = original_fixed_function_lookup(
                self,
                &function_site,
                function,
                ordinal,
                expression,
                rows,
                dialect,
            );
            let occurrence = OriginalMathFunctionOccurrence {
                source: Arc::clone(&site.source),
                config,
                policy,
                registry: registry.snapshot().semantic_key(),
                expression: expression.clone(),
                ordinal,
                span: Span::new(start, end),
                function: function.to_owned(),
                arity,
                dispatch,
                reference,
                registry_identity,
                original_lookup,
                fixed_lookup,
            };
            occurrences.push(occurrence);
        }
        occurrences
    }
}

fn selected_function_name_policy(
    rows: &[&DeclarationLayoutObservation],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<tcl_syntax::naming::NamePolicyProtocol> {
    let policy = rows
        .first()?
        .snapshot
        .state
        .baseline
        .execution_name_policy?
        .native_recipe()?;
    if dialect.native_name_protocol()? != policy.recipe() {
        return None;
    }
    rows.iter()
        .all(|row| {
            row.snapshot
                .state
                .baseline
                .execution_name_policy
                .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
                == Some(policy)
        })
        .then_some(policy)
}

fn selected_function_dialect(
    expression: &super::SourceConditionalExpressionEvaluation,
    rows: &[&DeclarationLayoutObservation],
) -> Option<tcl_native_model::InvocationDialect> {
    let first = rows.first()?;
    let dialect = first.snapshot.state.baseline.dialect?;
    for row in rows {
        let current = row.snapshot.state.baseline.dialect?;
        if !current.has_same_execution_policy(dialect)
            || row.namespace != *expression.namespace_context()
            || row.snapshot.state.variable_frame != *expression.frame()
        {
            return None;
        }
        if let Some(entry) = &row.snapshot.state.baseline.native_entry
            && tcl_registry::native_expression_program::compilation_expression_function_dispatch(
                entry,
            ) != tcl_registry::mathfunc::native_function_dispatch(dialect)
        {
            return None;
        }
    }
    (dialect.expression_parse_context(None).native_syntax
        == expression.parse_context().native_syntax)
        .then_some(dialect)
}

fn fixed_metadata(
    bindings: &SourceCommandBindings,
    site: &CommandAllocationSite,
    function: &str,
    dialect: tcl_native_model::InvocationDialect,
    rows: &[&DeclarationLayoutObservation],
) -> Option<String> {
    use tcl_runtime_api::native_compilation::NativeMathFunctionResolution;
    if let Some(observations) = bindings.implicit_fixed_math_invocations.get(&(
        Arc::clone(&site.source),
        site.offset,
        function.to_owned(),
    )) {
        let mut actual = observations
            .iter()
            .filter(|observation| !observation.declaration_preview);
        if let Some(first) = actual.next() {
            if !actual.all(|other| other == first) {
                return None;
            }
            if let Some(proof) = &first.prerequisite {
                let NativeMathFunctionResolution::Present(row) = proof.table.lookup(function)
                else {
                    return None;
                };
                return row.registry_identity.clone();
            }
        }
    }
    rows.iter()
        .all(|row| {
            row.snapshot.state.baseline.native_entry.is_none()
                && !row.snapshot.state.baseline.unknown_entry
                && !row.snapshot.state.has_opaque_domain()
        })
        .then_some(())?;
    (tcl_registry::mathfunc::fresh_fixed_function_presence(dialect, function) == Some(true))
        .then(|| function.to_owned())
}

fn command_metadata(
    bindings: &SourceCommandBindings,
    site: &CommandAllocationSite,
    function: &str,
    ordinal: usize,
    expression: &super::SourceConditionalExpressionEvaluation,
    rows: &[&DeclarationLayoutObservation],
) -> (Option<SourceCommandReference>, Option<String>) {
    let qualified = tcl_registry::mathfunc::qualified_name(function);
    let relative = tcl_syntax::naming::unroot_rooted_key(&qualified)
        .expect("qualified math-function reporting key has one root marker")
        .to_owned();
    if bindings.implicit_math_invocations.contains_key(&(
        Arc::clone(&site.source),
        site.offset,
        function.to_owned(),
    )) {
        let binding = bindings.implicit_math_invocation_at(&site.source, site.offset, function);
        if binding.runtime_reachability() != super::SourceRuntimeReachability::Conditional {
            return binding_metadata(&binding, &relative);
        }
    }
    let tcl_expr::ast::ExprNode::Call {
        args: arguments, ..
    } = expression.tree()
    else {
        return (None, None);
    };
    if ordinal != 0 {
        return (None, None);
    }
    let mut unanimous = None;
    for row in rows {
        if row.snapshot.state.has_opaque_domain()
            || row.snapshot.state.source_step_observed()
            || !row
                .snapshot
                .state
                .ordinary_literal_pool
                .as_ref()
                .is_some_and(super::literal_object_pool::SourceOrdinaryLiteralPool::effects_current)
            || !arguments.iter().all(|argument| {
                constant_argument(argument, expression.parse_context().lexer_grammar.numbers)
            })
        {
            return (None, None);
        }
        let binding = super::source_binding(&row.snapshot.state, &relative, &row.namespace);
        let current = binding_metadata(&binding, &relative);
        if unanimous
            .as_ref()
            .is_some_and(|previous| previous != &current)
        {
            return (None, None);
        }
        unanimous = Some(current);
    }
    unanimous.unwrap_or((None, None))
}

fn original_fixed_function_lookup(
    bindings: &SourceCommandBindings,
    site: &CommandAllocationSite,
    function: &str,
    ordinal: usize,
    expression: &super::SourceConditionalExpressionEvaluation,
    rows: &[&DeclarationLayoutObservation],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<OriginalFixedMathFunctionLookup> {
    // naming.expression.original-fixed-function-source-presence
    // docs/design/analysis/name-resolution-proofs/original-fixed-function-source-presence.md
    if tcl_registry::mathfunc::native_function_dispatch(dialect)
        != Some(NativeMathFunctionDispatch::FixedTable)
        || ordinal != 0
        || !expression.semantic_lookup_closed()
    {
        return None;
    }
    let policy = selected_function_name_policy(rows, dialect)?;
    let tcl_expr::ast::ExprNode::Call {
        function: original_function,
        args,
        ..
    } = expression.tree()
    else {
        return None;
    };
    if original_function != function
        || !function.is_ascii()
        || !args.iter().all(|argument| {
            constant_argument(argument, expression.parse_context().lexer_grammar.numbers)
        })
    {
        return None;
    }
    let mut observations = Vec::new();
    for row in rows {
        if row.snapshot.state.baseline.unknown_entry
            || !original_fixed_function_snapshot_is_closed(&row.snapshot, policy)
        {
            return None;
        }
        observations.push(Arc::clone(&row.snapshot));
    }
    if observations.is_empty() {
        return None;
    }
    let lookup = OriginalFixedMathFunctionLookup {
        function: tcl_core_types::NameBytes::from(function.as_bytes()),
        dialect,
        observations,
    };
    if let Some(reached) = bindings.fixed_math_diagnostic_presence.get(&(
        Arc::clone(&site.source),
        site.offset,
        function.to_owned(),
    )) && (*reached == super::SourceCommandSlotPresence::unavailable()
        || *reached != lookup.diagnostic_presence())
    {
        return None;
    }
    Some(lookup)
}

fn original_function_lookup(
    bindings: &SourceCommandBindings,
    site: &CommandAllocationSite,
    ordinal: usize,
    expression: &super::SourceConditionalExpressionEvaluation,
    rows: &[&DeclarationLayoutObservation],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<OriginalMathFunctionLookup> {
    let policy = selected_function_name_policy(rows, dialect)?;
    let source = expression.source().try_text().ok()?;
    let checked = tcl_registry::conditional_expression::ConditionalExpressionEvaluation::prepare(
        source,
        expression.parse_context(),
    )?;
    if checked.tree() != expression.tree() {
        return None;
    }
    let name = checked.original_function_command_name(source, ordinal, dialect)?;
    let tcl_expr::ast::ExprNode::Call { args, .. } = expression.tree() else {
        return None;
    };
    if ordinal != 0
        || !args
            .iter()
            .all(|arg| constant_argument(arg, expression.parse_context().lexer_grammar.numbers))
    {
        return None;
    }
    // Reached observations own the post-operand point. Retain that exact
    // snapshot for a proved lookup; an actual unknown cannot borrow the
    // independently closed declaration preview.
    if let Some(reached) = bindings.implicit_math_invocations.get(&(
        Arc::clone(&site.source),
        site.offset,
        std::str::from_utf8(name.function_bytes()).ok()?.to_owned(),
    )) && reached.iter().any(|binding| {
        binding.runtime_reachability() != super::SourceRuntimeReachability::Conditional
    }) {
        let mut observations = Vec::new();
        for binding in reached.iter().filter(|binding| {
            binding.runtime_reachability() != super::SourceRuntimeReachability::Conditional
        }) {
            // An implicit function has no original command-head word. Join
            // its retained lookup spelling to this checked name producer and
            // query the actual snapshot through the function-name purpose.
            if binding.lookup_word.as_deref().map(str::as_bytes) != Some(name.command_bytes()) {
                return None;
            }
            let snapshot = binding.lookup_state.as_ref()?;
            if !original_function_snapshot_is_closed(snapshot, policy)
                || snapshot.state.original_function_diagnostic_presence(
                    &binding.lookup_namespace_key,
                    &name,
                    policy,
                ) == super::SourceCommandSlotPresence::unavailable()
            {
                return None;
            }
            observations.push((Arc::clone(snapshot), binding.lookup_namespace_key.clone()));
        }
        return (!observations.is_empty()).then_some(OriginalMathFunctionLookup {
            name,
            policy,
            observations,
        });
    }
    let mut observations = Vec::new();
    for row in rows {
        if !original_function_snapshot_is_closed(&row.snapshot, policy) {
            return None;
        }
        observations.push((Arc::clone(&row.snapshot), row.namespace.clone()));
    }
    (!observations.is_empty()).then_some(OriginalMathFunctionLookup {
        name,
        policy,
        observations,
    })
}

fn original_function_snapshot_has_quiet_context(
    snapshot: &super::SourceLookupSnapshot,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> bool {
    let state = &snapshot.state;
    state
        .baseline
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
        == Some(policy)
        && !state.has_opaque_domain()
        && !state.source_step_observed()
        && state.command_observers.is_quiet()
        && super::original_compiler_effects::lookup_has_no_callbacks(state)
}

fn original_function_snapshot_is_closed(
    snapshot: &super::SourceLookupSnapshot,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> bool {
    original_function_snapshot_has_quiet_context(snapshot, policy)
        && snapshot
            .state
            .ordinary_literal_pool
            .as_ref()
            .is_some_and(super::literal_object_pool::SourceOrdinaryLiteralPool::effects_current)
}

fn original_fixed_function_snapshot_is_closed(
    snapshot: &super::SourceLookupSnapshot,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> bool {
    // The checked fixed-table identifier reads original parser text. Jim's
    // text provenance grants neither C pooled objects nor commandName effects.
    original_function_snapshot_has_quiet_context(snapshot, policy)
        && snapshot.state.ordinary_literal_pool.as_ref().is_some_and(
            super::literal_object_pool::SourceOrdinaryLiteralPool::text_effects_current,
        )
}

fn binding_metadata(
    binding: &SourceInvocationBinding,
    relative: &str,
) -> (Option<SourceCommandReference>, Option<String>) {
    let Some(state) = binding
        .lookup_state
        .as_ref()
        .map(|snapshot| &snapshot.state)
    else {
        return (None, None);
    };
    if state.has_opaque_domain() || state.source_step_observed() {
        return (None, None);
    }
    let Some(target) = binding.proved_target() else {
        return (None, None);
    };
    if state.source_execution_observed(target.identity.as_ref()) {
        return (None, None);
    }
    let reference = binding.command_reference(relative);
    let registry =
        (target.registry_backed && target.prepended.is_empty()).then(|| target.command.clone());
    (reference, registry)
}

fn constant_argument(tree: &tcl_expr::ast::ExprNode, syntax: tcl_dialect::NumberSyntax) -> bool {
    use tcl_expr::ast::ExprNode;
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        match node {
            ExprNode::Literal { text, .. } => {
                if tcl_syntax::number::parse_whole_with(
                    text,
                    tcl_syntax::number::ParseFlags::for_syntax(syntax),
                )
                .is_none()
                {
                    return false;
                }
            }
            ExprNode::Unary { operand, .. } => pending.push(operand),
            ExprNode::Binary { left, right, .. } => {
                pending.push(left);
                pending.push(right);
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
                ..
            } => {
                pending.extend([
                    condition.as_ref(),
                    true_branch.as_ref(),
                    false_branch.as_ref(),
                ]);
            }
            _ => return false,
        }
    }
    true
}
