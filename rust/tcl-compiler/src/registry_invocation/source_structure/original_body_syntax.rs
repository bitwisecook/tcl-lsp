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

//! Original body compiler syntax, independently closed in its source worlds.

use super::{OriginalExpressionSyntaxGapCompaction, OriginalRegistrySource, OriginalRegistryWords};
use crate::analyser::AnalysisResult;
use crate::command_binding::ir::{CommandTokens, Script};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use std::sync::Arc;
use tcl_lexer::SourceImage;
use tcl_model::input::ResolvedAnalysisInput;

/// Authentic body tokens from one current retained compilation request. Compiler
/// visitation alone supplies no runtime lookup, entered frame or edit grant.
/// Syntax queries close every original compiler world independently. The
/// Native handler envelope remains a separate query purpose.
pub struct OriginalBodySyntaxInventory {
    image: SourceImage,
    input: ResolvedAnalysisInput,
    realm: Arc<crate::realm::CommandBindingRealm>,
    request: crate::compilation_unit::OriginalOptimiserSourceOrigin,
    retained: Arc<crate::command_binding::RetainedSourceModuleBindings>,
    commands: Vec<CommandTokens>,
    source_commands: Vec<CommandTokens>,
}

fn nested_syntax_trace_enabled() -> bool {
    static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if !(cfg!(debug_assertions) || matches!(option_env!("TCL_LSP_TRACE_COARSE_SOURCE"), Some("1")))
        || tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_BODY_SYNTAX").is_none()
    {
        return false;
    }
    ROWS.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |rows| (rows < 256).then_some(rows + 1),
    )
    .is_ok()
}

fn trace_nested_syntax_option<T>(stage: &str, offset: Option<u32>, value: Option<T>) -> Option<T> {
    if nested_syntax_trace_enabled() {
        eprintln!(
            "ORIGINAL_BODY_SYNTAX_NESTED_GATE stage={stage} offset={offset:?} present={}",
            value.is_some()
        );
    }
    value
}

fn trace_nested_syntax_flag(stage: &str, offset: Option<u32>, value: bool) -> bool {
    if nested_syntax_trace_enabled() {
        eprintln!("ORIGINAL_BODY_SYNTAX_NESTED_GATE stage={stage} offset={offset:?} value={value}");
    }
    value
}

fn trace_body_syntax_option<T>(
    stage: &str,
    offset: Option<u32>,
    alternative: Option<usize>,
    value: Option<T>,
) -> Option<T> {
    if (cfg!(debug_assertions) || matches!(option_env!("TCL_LSP_TRACE_COARSE_SOURCE"), Some("1")))
        && tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_BODY_SYNTAX").is_some()
    {
        eprintln!(
            "ORIGINAL_BODY_SYNTAX_QUERY stage={stage} offset={offset:?} alternative={alternative:?} present={}",
            value.is_some()
        );
    }
    value
}

fn trace_body_syntax_flag(
    stage: &str,
    offset: Option<u32>,
    alternative: Option<usize>,
    value: bool,
) -> bool {
    if (cfg!(debug_assertions) || matches!(option_env!("TCL_LSP_TRACE_COARSE_SOURCE"), Some("1")))
        && tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_BODY_SYNTAX").is_some()
    {
        eprintln!(
            "ORIGINAL_BODY_SYNTAX_QUERY stage={stage} offset={offset:?} alternative={alternative:?} value={value}"
        );
    }
    value
}

impl OriginalBodySyntaxInventory {
    /// Capture actual original/installed body lowerings from the retained CU.
    /// No fragment analysis, body preview or reconstructed execution entry is
    /// substituted when its current source/compiler request is unavailable.
    #[must_use]
    pub fn capture(source: &str, analysis: &AnalysisResult) -> Option<Self> {
        let input = trace_body_syntax_option(
            "capture.input",
            None,
            None,
            analysis.resolved_input.as_ref(),
        )?;
        let image = SourceImage::document(source);
        let realm = Arc::clone(trace_body_syntax_option(
            "capture.realm",
            None,
            None,
            analysis.retained_command_realm_arc(),
        )?);
        let registry =
            trace_body_syntax_option("capture.registry", None, None, analysis.resolved_registry())?;
        let request = trace_body_syntax_option(
            "capture.request",
            None,
            None,
            analysis.original_optimiser_request_owner(source, registry),
        )?
        .clone();
        let unit = trace_body_syntax_option(
            "capture.unit",
            None,
            None,
            analysis.original_optimiser_source_unit(source, registry, None),
        )?;
        let module = &unit.ir_module;
        let retained = trace_body_syntax_option(
            "capture.retained",
            None,
            None,
            module.facts.retained_source_bindings.as_ref(),
        )?;
        if !analysis.matches_original_source_image(&image, input.lexer_config())
            || !retained.matches_module(module, registry)
            || module.source != source
            || module.source_metadata_input.as_ref() != Some(input)
        {
            return None;
        }
        let mut inventory = Self {
            image,
            input: input.clone(),
            realm,
            request,
            retained: Arc::clone(retained),
            commands: Vec::new(),
            source_commands: Vec::new(),
        };
        let mut bodies = std::collections::BTreeSet::new();
        for (id, procedure) in module
            .original_source_procedure_bodies()
            .chain(module.body_lowerings())
        {
            #[cfg(debug_assertions)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_BODY_SYNTAX").is_some() {
                eprintln!(
                    "ORIGINAL_BODY_SYNTAX_CANDIDATE duplicate={} original_summary={} installed_summary={} statements={}",
                    bodies.contains(id),
                    retained.matches_original_procedure_summary(*id, procedure),
                    retained.matches_installed_procedure_summary(*id, procedure),
                    procedure.body.statements.len(),
                );
            }
            if !bodies.insert(*id)
                || !(retained.matches_original_procedure_summary(*id, procedure)
                    || retained.matches_installed_procedure_summary(*id, procedure))
            {
                continue;
            }
            #[cfg(debug_assertions)]
            retained.trace_original_body_compiler_census(*id, procedure.span, input, registry);
            let mut scripts = vec![&procedure.body];
            while let Some(script) = scripts.pop() {
                if inventory.commands.len() > 65_536 {
                    return None;
                }
                inventory.retain_script(script, retained, registry);
                if inventory.commands.len() + inventory.source_commands.len() > 65_536 {
                    return None;
                }
                for statement in &script.statements {
                    scripts.extend(statement.child_scripts());
                }
            }
        }
        Some(inventory)
    }

    fn retain_script(
        &mut self,
        script: &Script,
        retained: &crate::command_binding::RetainedSourceModuleBindings,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let sites = script
            .command_binding_sites
            .iter()
            .filter_map(|site| site.source_tokens.as_deref());
        let statements = script
            .statements
            .iter()
            .filter_map(|statement| script.retained_source_tokens_for_statement(statement));
        for tokens in sites.chain(statements) {
            self.retain_nested_source_commands(tokens, retained, registry);
            let Some(binding) = tokens.source_binding() else {
                continue;
            };
            #[cfg(debug_assertions)]
            binding.trace_original_body_syntax(
                tokens,
                &self.input,
                registry,
                retained.owns_original_analysis_attachment(tokens),
            );
            #[cfg(debug_assertions)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_BODY_SYNTAX").is_some() {
                eprintln!(
                    "ORIGINAL_BODY_SYNTAX_NESTED_CARRIERS parent_offset={:?} nested_offsets={:?}",
                    tokens
                        .words()
                        .first()
                        .map(|word| word.source().span.start()),
                    tokens
                        .nested_bindings()
                        .iter()
                        .map(|(offset, _)| *offset)
                        .collect::<Vec<_>>(),
                );
            }
            let native = binding
                .original_compiler_argument_syntax(tokens, &self.input, registry)
                .is_some_and(|syntax| {
                    retained.owns_original_analysis_attachment(tokens)
                        && syntax.image() == &self.image
                        && syntax.config() == self.input.lexer_config()
                        && tokens.facts.evaluated_body.is_none()
                        && binding.original_registry_syntax_is_closed(tokens, registry)
                });
            let source = !native
                && retained
                    .original_compiler_syntax_alternatives(tokens, &self.input, registry)
                    .is_some_and(|syntax| {
                        syntax.iter().all(|syntax| {
                            syntax.image() == &self.image
                                && syntax.config() == self.input.lexer_config()
                        })
                    });
            if (native || source) && !self.commands.contains(tokens) {
                self.commands.push(tokens.clone());
            }
        }
    }

    // Nested substitutions can lower into value expressions instead of Script
    // statements. Reborrow their actual retained vector proofs; source text is
    // never used to discover or authorise a compiler command. This intake is
    // source-only: words() and its Native admission inventory remain unchanged.
    fn retain_nested_source_commands(
        &mut self,
        parent: &CommandTokens,
        retained: &crate::command_binding::RetainedSourceModuleBindings,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        if !trace_nested_syntax_flag(
            "parent_owner",
            parent
                .words()
                .first()
                .map(|word| word.source().span.start()),
            retained.owns_original_analysis_attachment(parent),
        ) {
            return;
        }
        for (offset, proof) in parent.nested_bindings() {
            if self.commands.len() + self.source_commands.len() > 65_536 {
                return;
            }
            let Some((_, mut tokens)) = trace_nested_syntax_option(
                "recorded",
                Some(*offset),
                proof.original_recorded_command(),
            ) else {
                continue;
            };
            if trace_nested_syntax_flag(
                "head_offset_mismatch",
                Some(*offset),
                tokens
                    .words()
                    .first()
                    .map(|word| word.source().span.start())
                    != Some(*offset),
            ) {
                continue;
            }
            tokens.facts.source_binding = Some(proof.clone());
            // Every direct and parent-authenticated compiler visit must still
            // have the original complete vector, input, registry and owner.
            let closed = retained
                .original_compiler_syntax_alternatives(&tokens, &self.input, registry)
                .is_some_and(|syntax| {
                    syntax.iter().all(|syntax| {
                        syntax.image() == &self.image
                            && syntax.config() == self.input.lexer_config()
                    })
                });
            if trace_nested_syntax_flag("closed", Some(*offset), closed)
                && !self.source_commands.contains(&tokens)
            {
                self.source_commands.push(tokens);
            }
        }
    }

    pub(crate) fn matches_analysis(&self, source: &str, analysis: &AnalysisResult) -> bool {
        let Some(registry) = analysis.resolved_registry() else {
            return false;
        };
        analysis
            .original_optimiser_request_owner(source, registry)
            .is_some_and(|current| self.request.same_request_allocation(current))
            && source.as_bytes() == self.image.bytes()
            && analysis.resolved_input.as_ref() == Some(&self.input)
            && analysis.matches_original_source_image(&self.image, self.input.lexer_config())
            && analysis
                .retained_command_realm_arc()
                .is_some_and(|current| Arc::ptr_eq(current, &self.realm))
    }

    fn tokens(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<&CommandTokens> {
        let offset = segment.argv.first().map(|word| word.span.start());
        trace_body_syntax_flag(
            "tokens.current_analysis",
            offset,
            None,
            self.matches_analysis(source, analysis),
        )
        .then_some(())?;
        let parsed = CommandTokens::from_segmented(
            &self.image.source_map(),
            self.input.lexer_config(),
            segment,
        );
        let mut matching = self.commands.iter().filter(|tokens| {
            tokens.words() == parsed.words()
                && tokens.argv == parsed.argv
                && tokens.argv_texts == parsed.argv_texts
                && tokens.original_words_match_argv_text()
        });
        let first = trace_body_syntax_option("tokens.match", offset, None, matching.next())?;
        trace_body_syntax_flag(
            "tokens.unanimous_match",
            offset,
            None,
            matching.all(|other| other == first),
        )
        .then_some(first)
    }

    fn source_tokens(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<&CommandTokens> {
        self.matches_analysis(source, analysis).then_some(())?;
        let parsed = CommandTokens::from_segmented(
            &self.image.source_map(),
            self.input.lexer_config(),
            segment,
        );
        let same_geometry = |tokens: &CommandTokens| {
            tokens.words() == parsed.words()
                && tokens.argv == parsed.argv
                && tokens.argv_texts == parsed.argv_texts
                && tokens.original_words_match_argv_text()
        };
        // A present original carrier remains terminal, including ambiguity or
        // later authority refusal. Nested intake fills only absent geometry.
        if self.commands.iter().any(same_geometry) {
            return self.tokens(source, analysis, segment);
        }
        let mut matching = self
            .source_commands
            .iter()
            .filter(|tokens| same_geometry(tokens));
        let first = matching.next()?;
        matching.all(|other| other == first).then_some(first)
    }

    /// Selected words from this actual body token vector. This remains separate
    /// from conditional source schemas and supplies no fresh frame or handler.
    #[must_use]
    pub fn words(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<OriginalRegistryWords> {
        let tokens = self.tokens(source, analysis, segment)?;
        if tokens.facts.evaluated_body.is_some() {
            return None;
        }
        let registry = analysis.resolved_registry()?;
        let binding = tokens.source_binding()?;
        let syntax = binding.original_compiler_argument_syntax(tokens, &self.input, registry)?;
        if syntax.image() != &self.image || syntax.config() != self.input.lexer_config() {
            return None;
        }
        binding
            .original_registry_syntax_is_closed(tokens, registry)
            .then_some(())?;
        let assistance = crate::registry_invocation::original_registry_invocation_assistance(
            registry, None, tokens,
        )?;
        let words = super::selected_registry_words_from_tokens(
            &self.image,
            self.input.lexer_config(),
            tokens,
            segment,
            registry,
            &assistance,
        )?;
        (matches!(words.source(), OriginalRegistrySource::Selected)
            && words.operands_preserve_source_lookup())
        .then_some(words)
    }

    /// Script grammar under every actual original compiler snapshot. This
    /// supplies syntax compaction only, never a runtime body or completion.
    #[must_use]
    pub fn script_bodies(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<Vec<crate::registry_invocation::OriginalSourceScriptBody>> {
        self.source_syntax_words(source, analysis, segment)?
            .source_script_bodies_for_syntax_coverage(self.input.borrowed_context_registry())
    }

    /// Original substitutions inside a compiler-owned Expr operand. These
    /// regions retain only syntax correspondence, never Native call, frame or
    /// completion permission; every retained compiler alternative must agree.
    #[must_use]
    pub fn expression_script_bodies(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<Vec<crate::registry_invocation::OriginalSourceScriptBody>> {
        self.source_syntax_words(source, analysis, segment)?
            .source_expression_script_bodies(&self.input)
    }

    /// Exact Expr-role operands under the same source-only compiler proof.
    /// A bare operand receipt does not authorise an arbitrary replacement.
    #[must_use]
    pub fn expression_operands(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<Vec<(usize, tcl_lexer::NativeWord)>> {
        let words = self.source_syntax_words(source, analysis, segment)?;
        words
            .roles()?
            .iter()
            .filter_map(|&(argument, role)| {
                (role == tcl_registry::ArgRole::Expr).then_some(argument)
            })
            .map(|argument| Some((argument, words.original_argument_word(argument)?.clone())))
            .collect()
    }

    fn source_syntax_words(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
    ) -> Option<OriginalRegistryWords> {
        let offset = segment.argv.first().map(|word| word.span.start());
        let tokens = trace_body_syntax_option(
            "source_syntax.tokens",
            offset,
            None,
            self.source_tokens(source, analysis, segment),
        )?;
        let context = self.input.borrowed_context_registry();
        let registry = context.commands();
        let alternatives = trace_body_syntax_option(
            "source_syntax.alternatives",
            offset,
            None,
            self.retained.original_compiler_syntax_alternatives(
                tokens,
                &self.input,
                registry.facts(),
            ),
        )?;
        let mut unanimous = None;
        for (ordinal, syntax) in alternatives.into_iter().enumerate() {
            let metadata = syntax.metadata();
            let advice = trace_body_syntax_option(
                "source_syntax.advice",
                offset,
                Some(ordinal),
                syntax.source_lookup_advice(tokens),
            )?;
            if !trace_body_syntax_flag(
                "source_syntax.closed",
                offset,
                Some(ordinal),
                advice.closed_authored_simulation_source_lookup(tokens, metadata, registry.facts()),
            ) {
                return None;
            }
            let selected = trace_body_syntax_option(
                "source_syntax.layout",
                offset,
                Some(ordinal),
                super::super::resolve_original_declared_layout(
                    registry.facts(),
                    metadata,
                    tokens,
                    &advice,
                ),
            )?;
            let candidate = trace_body_syntax_option(
                "source_syntax.words",
                offset,
                Some(ordinal),
                compiler_source_words(
                    &self.image,
                    &self.input,
                    tokens,
                    segment,
                    &syntax,
                    &selected,
                ),
            )?;
            if let Some(prior) = &unanimous {
                if trace_body_syntax_flag(
                    "source_syntax.disagreement",
                    offset,
                    Some(ordinal),
                    prior != &candidate || !same_source_descriptor(prior, &candidate, context),
                ) {
                    return None;
                }
            } else {
                unanimous = Some(candidate);
            }
        }
        trace_body_syntax_option("source_syntax.unanimous", offset, None, unanimous)
    }

    /// Same configured token-gap proof through the unchanged Native syntax
    /// owner, using the actual body tokens rather than a whole-realm restamp.
    #[must_use]
    pub fn expression_gaps(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
        argument: usize,
        candidate: &str,
    ) -> Option<OriginalExpressionSyntaxGapCompaction> {
        let words = self.words(source, analysis, segment)?;
        words
            .roles()?
            .contains(&(argument, tcl_registry::ArgRole::Expr))
            .then_some(())?;
        let context = self.input.context_registry();
        words.with_source_schema(&context, |_| ())?;
        let original = words.original_argument_word(argument)?.clone();
        let tokens = self.tokens(source, analysis, segment)?;
        let gaps = tokens.source_binding()?.original_expression_syntax_gaps(
            tokens,
            context.commands().facts(),
            &self.input,
            &original,
            candidate,
        )?;
        Some(OriginalExpressionSyntaxGapCompaction {
            original,
            gaps,
            registry: context.commands().facts().snapshot().semantic_key(),
        })
    }

    /// Same configured token-gap verifier after independently closed source
    /// compiler syntax, without borrowing a Native handler envelope.
    #[must_use]
    pub fn source_expression_gaps(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        segment: &tcl_source::segment::SegmentedCommand,
        argument: usize,
        candidate: &str,
    ) -> Option<OriginalExpressionSyntaxGapCompaction> {
        let words = self.source_syntax_words(source, analysis, segment)?;
        words
            .roles()?
            .contains(&(argument, tcl_registry::ArgRole::Expr))
            .then_some(())?;
        let original = words.original_argument_word(argument)?.clone();
        let context = self.input.context_registry();
        let gaps = crate::command_binding::configured_expression_syntax_gaps(
            &original,
            &self.input,
            candidate,
        )?;
        Some(OriginalExpressionSyntaxGapCompaction {
            original,
            gaps,
            registry: context.commands().facts().snapshot().semantic_key(),
        })
    }
}

fn compiler_source_words(
    image: &SourceImage,
    input: &ResolvedAnalysisInput,
    tokens: &CommandTokens,
    segment: &tcl_source::segment::SegmentedCommand,
    syntax: &crate::command_binding::OriginalCompilerArgumentSyntax<'_>,
    selected: &super::super::ResolvedStatementInvocation,
) -> Option<OriginalRegistryWords> {
    use crate::registry_invocation::InvocationWordOrigin;
    let config = input.lexer_config();
    if syntax.image() != image
        || syntax.config() != config
        || selected.effective.words.len() != tokens.words().len()
        || selected.effective.words.get(1..) != tokens.words().get(1..)
        || selected.effective.origins.len() != tokens.words().len()
        || selected.effective.origins.first() != Some(&InvocationWordOrigin::ResolvedHead)
        || selected
            .effective
            .origins
            .iter()
            .enumerate()
            .skip(1)
            .any(|(at, origin)| *origin != InvocationWordOrigin::Written(at))
        || selected.facts.arity_accepts_frozen_arguments() != Some(true)
    {
        return None;
    }
    let dialect = syntax.source_dialect()?;
    let native = super::super::original_native_compiler_words(
        image,
        tokens.words(),
        syntax.site().offset,
        config,
    )?;
    if native.iter().any(|word| word.group().expand) {
        return None;
    }
    let arguments = super::original_source_argument_words(
        tokens,
        &selected.effective,
        &native,
        dialect.native_source_string_protocol()?,
    )?;
    let operands = super::effective_operand_sources(
        segment,
        tokens,
        &selected.effective,
        &arguments,
        Some(&native),
    )?;
    let context = input.borrowed_context_registry();
    let roles = selected.with_metadata_schema(
        context.commands().facts(),
        syntax.metadata(),
        syntax.realm(),
        |schema| {
            let (roles, complete) = schema.authored_source_argument_roles();
            super::conditional_roles(&roles, schema.semantics.argument_offset, complete)
        },
    )?;
    let words = OriginalRegistryWords {
        command: selected.facts.canonical_command.clone(),
        dialect: Some(dialect),
        arguments,
        operands,
        origins: selected.effective.origins.clone(),
        head: Some(super::OriginalOperandSource {
            span: native.first()?.span(),
            input: None,
            word: native.first().cloned(),
        }),
        roles: Some(roles),
        source: OriginalRegistrySource::ConditionalNativeSource(Arc::new(
            super::OriginalNativeSourceApplicability {
                unknown_residual: true,
                may_be_absent: true,
                source_advice: None,
            },
        )),
        captured_values: None,
        operands_preserve_source_lookup: false,
        image: image.clone(),
        config,
        registry: context.commands().facts().snapshot().semantic_key(),
        context: Some(context.context().clone()),
        definition_parent: None,
    };
    let same = selected.with_metadata_schema(
        context.commands().facts(),
        syntax.metadata(),
        syntax.realm(),
        |original| {
            words.with_source_schema(context, |current| same_source_schema(original, current))
        },
    )?;
    same.then_some(words)
}

fn same_source_descriptor(
    left: &OriginalRegistryWords,
    right: &OriginalRegistryWords,
    context: &tcl_registry::model::ContextRegistry,
) -> bool {
    left.with_source_schema(context, |left| {
        right.with_source_schema(context, |right| same_source_schema(left, right))
    }) == Some(Some(true))
}

fn same_source_schema(
    left: &tcl_registry::ResolvedInvocation<'_, '_>,
    right: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> bool {
    let a = left.authored_source_descriptors();
    let b = right.authored_source_descriptors();
    std::ptr::eq(a.command, b.command)
        && match (a.subcommand, b.subcommand) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            _ => false,
        }
        && left.semantics.argument_offset == right.semantics.argument_offset
        && left.authored_source_argument_roles() == right.authored_source_argument_roles()
        && match (
            left.authored_source_definition_body_grammar(),
            right.authored_source_definition_body_grammar(),
        ) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            _ => false,
        }
}
