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

//! Shared constant command-substitution fold engine.
//!
//! Answers one question for three different consumers: *does this
//! `[cmd args…]` command substitution evaluate to a compile-time constant?*
//! Everything command-specific comes from registry data — the registry-owned
//! direct route the call resolves to, run over its literal words
//! ([`tcl_registry::value_transfer::evaluate_literal`]), which is the
//! implementation the lattice runs for the same call; for a command that
//! declares no route, the [`tcl_registry::CommandSpec::const_fold`] /
//! [`tcl_registry::SubCommand::const_fold`] callbacks (pure functions of the
//! constant argument words); and the
//! [`tcl_registry::CommandSpec::oo_context_facts`] table (a keyword whose
//! value the enclosing `TclOO` method frame fixes, like `[self class]`).
//! No command name is matched here.
//!
//! The three consumers, each with its own view of "what is a constant
//! variable" and "which commands still have their original semantics":
//!
//! * the **optimiser propagation pass** (`optimiser/propagation.rs`, the
//!   O129 rewrite) — original retained execution targets and effective argv
//!   through [`ConstSubstCtx::fold_retained_call_with_metadata_context`];
//! * **SCCP lattice evaluation itself** (`tcl_analysis::sccp`) —
//!   constants resolved per SSA use version, so a folded value re-enters the
//!   lattice and multi-statement chains
//!   (`set base [self class]; set ns [namespace qualifiers $base]`) fold to
//!   fixpoint under SCCP's ordinary monotone iteration;
//! * the **analyser** — original source words and components with current
//!   scalar declaration/value provenance through
//!   [`ConstSubstCtx::fold_original_source_substitution`].
//!
//! Soundness stance: **abstain-toward-no-fold**. Every gate that cannot be
//! answered (a renamed / aliased / shadowed head, a non-literal word, an
//! expansion, an unresolvable variable, a class-side method frame) declines
//! the fold; a wrong constant is a miscompile, a missed one only a lost
//! optimisation. Literal escape decoding is delegated to `tcl-lexer` under
//! the selected profile rather than reimplemented here.

use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_dialect::TclVersion;
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::{
    Budget, CompletionOutcome, EvalAnswer, EvalRoute, EvaluatorOwner, ExactValue,
    ExactValueOrUnavailable, LiteralInputs, RepresentationEvidence, ResolvedSemantics,
    resolve_semantics,
};
use tcl_registry::{CommandSpec, SubCommand, TclType};
use tcl_runtime_api::CommandBindingIdentity;

/// Nesting bound for recursive folds of nested command substitutions
/// (`[llength [list a [list b c]]]`). Each level consumes one bracketed
/// interior of strictly smaller text, so recursion is structurally bounded
/// anyway; the explicit cap is the belt-and-braces termination bound for
/// adversarial inputs.
const MAX_CONST_SUBST_DEPTH: u32 = 16;

/// Everything the fold engine needs to answer a fold soundly, supplied by
/// the consumer.
pub struct ConstSubstCtx<'a> {
    /// Command / subcommand specs — the fold callbacks live here.
    pub registry: FactView<'a>,
    /// Rooted constructed namespace in which every command head in the
    /// substitution resolves.
    pub resolution_namespace: &'a str,
    /// Exact original lookup context for executable fold dependencies.
    /// Source-only assistance supplies `None` and grants no native identity.
    pub namespace_context: Option<tcl_runtime_api::CompiledNamespaceContext>,
    /// Resolved Tcl release forwarded to versioned folds
    /// (`const_fold_versioned`); `None` when the consumer has no release fact.
    pub version: Option<TclVersion>,
    /// The fully-qualified class defining the enclosing `TclOO` method
    /// implementation, when the consumer *proved* the frame (instance-side
    /// method of a statically-named, never-renamed class). Enables the
    /// registry [`tcl_registry::OoContextFact`] folds (`[self class]`).
    /// `None` abstains from every frame-fact fold.
    pub defining_class: Option<&'a str>,
    /// Trust check: `true` when `name` still denotes its original command
    /// at every point this fold's result could be observed — i.e. the name
    /// was never `rename`d, `interp alias`ed, or shadowed by a user proc
    /// anywhere in the module. Consumers back this with a whole-module,
    /// flow-insensitive scan ([`tcl_binding::command_binding::ModuleCommandMutations`]);
    /// a flow-sensitive "no rename seen so far" answer is NOT sound here
    /// (a rename buried in a proc body can fire before a later call runs).
    pub trusts: &'a dyn Fn(&str) -> bool,
    /// Constant lookup for a `$var` word inside the substitution: the
    /// variable's proven compile-time value, or `None` to abstain. The
    /// engine queries the exact scalar name selected from the original reference.
    pub lookup_var: &'a dyn Fn(&str) -> Option<String>,
    /// The declared script encoding of the document, for a fold whose
    /// metadata context retains no source input (`tclLsp.sourceEncoding`).
    /// A retained input's own declaration takes precedence.
    pub script_encoding: tcl_cmd_core::encoding::ScriptEncoding,
}

/// A registry-resolved constant command substitution.
///
/// Besides the raw folded value, code generators need the exact live command
/// identities whose semantics the fold consumed. Nested folds contribute
/// their identities too: folding `[llength [list a b]]` depends on both
/// commands, not only the outer one. The return type is the registry's answer
/// for the outer invocation and lets bytecode consumers preserve typed literal
/// setup such as `VERIFY_DICT` without recognising a command name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConstSubst<Value = String> {
    /// Raw result value, before any caller-specific word quoting.
    pub value: Value,
    /// The invocations the fold consumed: each one's exact source spelling →
    /// registry implementation dependency, and its shape.
    pub invocations: Vec<FoldedInvocation>,
    /// The spec-pack facts the fold rests on: one rung-1 claim for each
    /// folding spec a pack supplied ([`tcl_binding::site_claims::pack_facts_claim`]),
    /// nested folds included.
    pub site_claims: Vec<tcl_runtime_api::SiteClaim>,
    /// Registry-declared return type of the outer invocation.
    pub return_type: Option<TclType>,
    /// Registry inline code-generation hook of the outer invocation, which
    /// says how the release's own compiler pushes it (`list` of literal words
    /// is a list literal).
    pub inline_codegen_hook: Option<tcl_registry::hooks::InlineCodegenHookId>,
}

/// A resolved substitution with its result's exact text and evidence.
pub type ResolvedExactConstSubst = ResolvedConstSubst<ExactValue<String>>;

impl ResolvedExactConstSubst {
    fn into_text(self) -> ResolvedConstSubst {
        ResolvedConstSubst {
            value: self.value.bytes,
            invocations: self.invocations,
            site_claims: self.site_claims,
            return_type: self.return_type,
            inline_codegen_hook: self.inline_codegen_hook,
        }
    }
}

/// One command invocation a constant fold consumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedInvocation {
    /// Exact source spelling → registry implementation dependency.
    pub binding: CommandBindingIdentity,
    /// The invocation's literal words after the command.
    pub shape: tcl_registry::release_compilation::InvocationShape,
}

/// Whether a folded constant `value`, pushed as the literal it is spelt, can
/// read apart from the result it stands for when a script evaluation reads it:
/// a list result runs as one command without being compiled, where the literal
/// is compiled, and a release that compiles a literal index apart (8.6's
/// `TclIndexEncode`) reads such a word of it otherwise.
#[must_use]
pub fn folded_literal_reads_apart(value: &str, release: TclVersion) -> bool {
    // dialect-drift-ok: a C Tcl release's folded result, which that release
    // reads under C's strict list grammar
    tcl_native_model::InvocationDialect::for_version(release)
        .read_list(value)
        .is_ok_and(|words| {
            words
                .iter()
                .any(|word| tcl_cmd_core::index::encodes_apart(word, release))
        })
}

struct OriginalConstSubstSource<'a> {
    image: &'a tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    variable: &'a dyn Fn(
        &tcl_lexer::ExecutablePartArena,
        &tcl_lexer::SpannedExecutablePart,
    ) -> Option<String>,
}

/// One checked original fold whose selected implementation has not run.
/// It carries the same canonical facts, retained argv and execution policy
/// the ordinary fold would pass; evaluating it is the holder's decision and
/// grants no execution or Native authority. Only this crate's selection
/// constructs one.
#[derive(Debug, Clone)]
pub struct SelectedConstFold {
    facts: Box<tcl_registry::InvocationFacts>,
    values: Vec<String>,
    dialect: tcl_native_model::InvocationDialect,
    script_encoding: tcl_cmd_core::encoding::ScriptEncoding,
}

impl SelectedConstFold {
    /// Canonical facts of the selected invocation.
    #[must_use]
    pub fn facts(&self) -> &tcl_registry::InvocationFacts {
        &self.facts
    }

    /// Complete retained argv values, the command word(s) included.
    #[must_use]
    pub fn values(&self) -> &[String] {
        &self.values
    }

    /// Actual execution policy selected at invocation ingress.
    #[must_use]
    pub fn dialect(&self) -> tcl_native_model::InvocationDialect {
        self.dialect
    }

    /// The implementation's arguments: the retained argv after the command
    /// (and subcommand) words.
    #[must_use]
    pub fn arguments(&self) -> Option<Vec<&str>> {
        Some(
            self.values
                .get(self.facts.argument_offset..)?
                .iter()
                .map(String::as_str)
                .collect(),
        )
    }

    fn run_with(&self, spec: &CommandSpec) -> Option<String> {
        let arguments = self.arguments()?;

        tcl_registry::value_transfer::with_declared_script_encoding(self.script_encoding, || {
            if spec.subcommands.is_empty() {
                spec.run_const_fold_in(&arguments, self.dialect)
            } else {
                spec.subcommand(self.facts.subcommand.canonical_name()?)?
                    .run_const_fold_in(&arguments, self.dialect)
            }
        })
    }
}

enum RetainedFold<'r> {
    Answered(String),
    Selected {
        spec: &'r CommandSpec,
        request: SelectedConstFold,
    },
}

static EMPTY_TRACE_INVENTORY: std::collections::BTreeSet<String> =
    std::collections::BTreeSet::new();

/// The lifted command substitutions a fold may reuse, with the traced
/// commands that make a retained result unsafe to reuse.
#[derive(Clone, Copy)]
pub struct RetainedCalls<'a> {
    sites: &'a [tcl_binding::word_subst::LiftedCall],
    traced_commands: &'a std::collections::BTreeSet<String>,
    has_dynamic_trace: bool,
}

impl<'a> RetainedCalls<'a> {
    /// Retained calls with no traced command.
    #[must_use]
    pub fn new(sites: &'a [tcl_binding::word_subst::LiftedCall]) -> Self {
        Self {
            sites,
            traced_commands: &EMPTY_TRACE_INVENTORY,
            has_dynamic_trace: false,
        }
    }

    /// The same calls under the traced commands and dynamic-trace flag given.
    #[must_use]
    pub fn with_traces(
        self,
        commands: &'a std::collections::BTreeSet<String>,
        has_dynamic_trace: bool,
    ) -> Self {
        Self {
            traced_commands: commands,
            has_dynamic_trace,
            ..self
        }
    }

    /// The calls under `module`'s traced commands.
    #[must_use]
    pub fn in_module(
        sites: &'a [tcl_binding::word_subst::LiftedCall],
        module: &'a tcl_binding::command_binding::ir::Module,
    ) -> Self {
        Self::new(sites).with_traces(&module.traced_commands, module.has_dynamic_trace)
    }
}

impl<'a> ConstSubstCtx<'a> {
    /// Fold one original substitution using its retained execution identity and
    /// effective argv. Every nested result comes from the same complete source
    /// inventory; textual command trust is not used by this entry point.
    #[must_use]
    pub fn fold_retained_call_with_metadata_context(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<String> {
        self.fold_retained_at_depth(call, calls, 0, context)
    }

    /// Select the same original substitution's fold without running the
    /// selected outer implementation; nested argument folds still run here.
    /// A frame-fact answer is not a request and selects nothing.
    #[must_use]
    pub fn select_retained_call_with_metadata_context(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<SelectedConstFold> {
        match self.select_retained_at_depth(call, calls, 0, context)? {
            RetainedFold::Answered(_) => None,
            RetainedFold::Selected { request, .. } => Some(request),
        }
    }

    fn fold_retained_at_depth(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        depth: u32,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<String> {
        match self.select_retained_at_depth(call, calls, depth, context)? {
            RetainedFold::Answered(value) => Some(value),
            RetainedFold::Selected { spec, request } => request.run_with(spec),
        }
    }

    fn select_retained_at_depth(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        depth: u32,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<RetainedFold<'a>> {
        if depth > MAX_CONST_SUBST_DEPTH {
            return None;
        }
        let tokens = call.tokens.as_ref()?;
        let binding = tokens.source_binding()?;
        let target = binding.proved_execution_target();
        target.filter(|target| target.registry_backed)?;
        let invocation =
            tcl_binding::registry_invocation::resolved_handler_invocation_with_metadata_context(
                self.registry,
                Some(context),
                tokens,
            )?;

        if calls.has_dynamic_trace
            || tcl_binding::registry_invocation::source_fold_has_execution_trace(
                self.registry,
                context,
                tokens,
                invocation.facts.descriptor_key(),
                calls.traced_commands,
            )
        {
            return None;
        }
        let dialect = invocation.dialect?;
        // A fold hook supplies the contract for the call it replaces;
        // absent effect metadata stays conservative for other calls.
        if invocation.facts.effects.requires_world_barrier()
            && invocation.with_metadata_schema(
                self.registry,
                context,
                binding.invocation_realm()?,
                |schema| Some(schema.semantics.world_effects.is_declared()),
            )?
        {
            return None;
        }
        if invocation.facts.operation
            == tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Expr,
            )
        {
            return None;
        }
        let args = self.retained_arguments_at_depth(call, calls, depth, context)?;
        let arg_refs = args.iter().map(String::as_str).collect::<Vec<_>>();
        let spec = self.registry.get_for_surface(
            &invocation.facts.canonical_command,
            Some(context.context().authoring_query()),
        )?;
        if let Some(class) = self.defining_class
            && let Some(value) = oo_context_fact_fold(spec, &args, class)
        {
            return Some(RetainedFold::Answered(value));
        }
        arg_refs.get(invocation.facts.argument_offset..)?;
        Some(RetainedFold::Selected {
            spec,
            request: SelectedConstFold {
                facts: invocation.facts,
                values: args,
                dialect,
                script_encoding: context.source_analysis_input().map_or(
                    self.script_encoding,
                    tcl_model::input::ResolvedAnalysisInput::script_encoding,
                ),
            },
        })
    }

    /// Original argument values whose evaluation has independently closed
    /// effects. Known child contents do not erase its actual invocation.
    #[must_use]
    pub fn retained_arguments_with_metadata_context(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<Vec<String>> {
        self.retained_arguments_at_depth(call, calls, 0, context)
    }

    /// Closed values from genuine whole original argv, without a fabricated
    /// command-substitution occurrence or a projected word range.
    #[must_use]
    pub fn retained_token_arguments_with_metadata_context(
        &self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        calls: RetainedCalls<'_>,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<Vec<String>> {
        self.retained_token_arguments_at_depth(tokens, calls, 0, context)
    }

    fn retained_arguments_at_depth(
        &self,
        call: &tcl_binding::word_subst::LiftedCall,
        calls: RetainedCalls<'_>,
        depth: u32,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<Vec<String>> {
        self.retained_token_arguments_at_depth(call.tokens.as_ref()?, calls, depth, context)
    }

    /// Observe the existing variable-word refusal without additional queries.
    fn retained_argument_variable_access_closed(
        &self,
        access: &tcl_binding::command_binding::SourceVariableAccess,
    ) -> bool {
        let alternatives = access.context_alternatives().len();
        if alternatives == 0 {
            return false;
        }
        let residual = access.context_residual();
        if residual != tcl_binding::command_binding::SourceVariableReadResidual::Closed {
            return false;
        }
        access.context_alternatives().iter().all(|context| {
            let place = access.place_in_context(context, self.registry);
            let produces = self.retained_argument_read_produces_value(context, &place);
            if !produces {
                return false;
            }
            context.contents_native_string_access_closed_at(&place, self.registry)
        })
    }
    /// A read every alternative of which reaches one bound variable holding a
    /// value, whose contents the source walk did not itself record. Only a
    /// caller's lattice can supply that value.
    fn retained_argument_variable_bound_without_contents(
        &self,
        access: &tcl_binding::command_binding::SourceVariableAccess,
    ) -> bool {
        !access.context_alternatives().is_empty()
            && access.context_residual()
                == tcl_binding::command_binding::SourceVariableReadResidual::Closed
            && access.context_alternatives().iter().all(|context| {
                context.binding_identity == tcl_binding::var_resolve::BindingIdentity::Bound
                    && self.retained_argument_read_produces_value(
                        context,
                        &access.place_in_context(context, self.registry),
                    )
            })
    }

    fn retained_argument_read_produces_value(
        &self,
        context: &tcl_binding::var_resolve::ResolveContext,
        place: &tcl_names::place::Place,
    ) -> bool {
        context.read_produces_value(place, self.registry)
            && !(place.is_global()
                && context.invocation_dialect.is_some_and(|dialect| {
                    tcl_binding::var_resolve::cell_key(place).is_native_error_storage(dialect)
                }))
    }

    fn retained_token_arguments_at_depth(
        &self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        calls: RetainedCalls<'_>,
        depth: u32,
        context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<Vec<String>> {
        if !context.matches_registry(self.registry) {
            return None;
        }
        let binding = tokens.source_binding()?;
        let target = binding.proved_execution_target()?;
        let dialect = binding.variable_context.invocation_dialect?;
        let effective =
            tcl_binding::registry_invocation::effective_words_for_target(tokens, target)?;
        effective
            .words
            .iter()
            .skip(1)
            .enumerate()
            .map(|(index, word)| {
                if matches!(
                    effective.origins.get(index + 1),
                    Some(tcl_binding::registry_invocation::InvocationWordOrigin::BindingPrefix(_))
                ) && !binding.object_callback_effects_closed()
                {
                    return None;
                }
                let value = || {
                    if let Some(tcl_binding::registry_invocation::InvocationWordOrigin::Written(
                        written,
                    )) = effective.origins.get(index + 1)
                        && let Some(value) = written
                            .checked_sub(1)
                            .and_then(|argument| binding.evaluated_written_argument_value(argument))
                    {
                        return Some(value.to_owned());
                    }
                    tcl_binding::registry_invocation::effective_invocation_word(
                        word,
                        dialect.lexer_grammar.escapes,
                        dialect.word_values,
                    )
                    .literal_bytes()
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    .map(str::to_owned)
                };
                match word {
                    tcl_source::words::WordExpr::Literal { .. }
                    | tcl_source::words::WordExpr::BracedLiteral { .. } => value(),
                    tcl_source::words::WordExpr::Template { parts, .. }
                        if parts.iter().all(|part| {
                            matches!(part, tcl_source::words::WordPart::Text { .. })
                        }) =>
                    {
                        value()
                    }
                    tcl_source::words::WordExpr::Variable { spelling, source } => {
                        let access = tokens.variable_access_at(source, spelling)?;
                        if self.retained_argument_variable_access_closed(access) {
                            return value();
                        }
                        // The source walk records only the values it evaluated
                        // itself. A bound read of a value only the caller's
                        // lattice holds (a folded builtin's result) asks it.
                        if !self.retained_argument_variable_bound_without_contents(access) {
                            return None;
                        }
                        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
                        let name = tcl_syntax::naming::whole_scalar_variable_reference_name(
                            spelling, config,
                        )?;
                        (self.lookup_var)(name)
                    }
                    tcl_source::words::WordExpr::CommandSubstitution { source, .. } => {
                        let mut selected = calls
                            .sites
                            .iter()
                            .filter(|child| child.span.start() == source.span.start());
                        let child = selected.next()?;
                        if selected.next().is_some() {
                            return None;
                        }
                        self.fold_retained_at_depth(child, calls, depth + 1, context)
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Fold the command-substitution interior `inner` (text between `[` and
    /// `]`) to its constant result, or `None` to abstain. The result is the
    /// **raw** value (no re-quoting) — callers that splice it into a word
    /// position re-render it themselves.
    #[must_use]
    pub fn fold_cmd_subst(&self, inner: &str) -> Option<String> {
        self.fold_cmd_subst_resolved_exact(inner)
            .map(|fold| fold.value.bytes)
    }

    /// Fold `inner` into raw text with the registry command identities it assumes.
    #[must_use]
    pub fn fold_cmd_subst_resolved(&self, inner: &str) -> Option<ResolvedConstSubst> {
        self.fold_cmd_subst_resolved_exact(inner)
            .map(ResolvedExactConstSubst::into_text)
    }

    /// Fold `inner` with its exact result evidence and registry command
    /// identities. The consumer still selects its own literal recipe.
    #[must_use]
    pub fn fold_cmd_subst_resolved_exact(&self, inner: &str) -> Option<ResolvedExactConstSubst> {
        self.fold_at_depth(inner, 0, None, None)
    }

    /// Fold under the actual retained invocation axes, independently of the
    /// catalogue profile. This does not prove that the reached command is stock;
    /// the caller's binding trust contract remains required.
    #[must_use]
    pub fn fold_cmd_subst_in(
        &self,
        inner: &str,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<String> {
        self.fold_at_depth(inner, 0, Some(dialect), None)
            .map(|fold| fold.value.bytes)
    }

    /// Fold an authentic original command-substitution operand with typed variable sources.
    /// Complete image/configuration and component spans survive nested folds;
    /// the caller independently establishes command trust and value provenance.
    #[must_use]
    pub fn fold_original_source_substitution(
        &self,
        operand: &tcl_lexer::NativeWord,
        variable: &dyn Fn(
            &tcl_lexer::ExecutablePartArena,
            &tcl_lexer::SpannedExecutablePart,
        ) -> Option<String>,
    ) -> Option<String> {
        let parts = operand.executable_parts();
        let [component] = parts.list(parts.root()) else {
            return None;
        };
        let tcl_lexer::ExecutablePart::Command { body } = component.part else {
            return None;
        };
        let source = OriginalConstSubstSource {
            image: operand.image(),
            config: operand.config(),
            variable,
        };
        let inner = source.image.try_text().ok()?.get(body.as_range())?;
        self.fold_at_depth(inner, 0, None, Some((&source, body)))
            .map(|fold| fold.value.bytes)
    }

    fn original_literal_words_at_depth(
        &self,
        source: &OriginalConstSubstSource<'_>,
        span: tcl_lexer::Span,
        depth: u32,
        dialect: Option<tcl_native_model::InvocationDialect>,
    ) -> Option<(
        Vec<String>,
        Vec<FoldedInvocation>,
        Vec<tcl_runtime_api::SiteClaim>,
    )> {
        let plan =
            tcl_lexer::native_script_words_in(source.image.clone(), span, source.config).ok()?;
        let [command] = plan.commands.as_slice() else {
            return None;
        };
        if plan.fatal_tail.is_some() {
            return None;
        }
        let mut words = Vec::new();
        let mut invocations = Vec::new();
        let mut site_claims = Vec::new();
        for word in &command.words {
            let parts = word.executable_parts();
            if let [component] = parts.list(parts.root())
                && let tcl_lexer::ExecutablePart::Command { body } = component.part
            {
                let inner = source.image.try_text().ok()?.get(body.as_range())?;
                let folded = self.fold_at_depth(inner, depth + 1, dialect, Some((source, body)))?;
                words.push(folded.value.bytes);
                invocations.extend(folded.invocations);
                site_claims.extend(folded.site_claims);
            } else {
                let value = tcl_syntax::word_rules::original_word_unicode_value_with_variables(
                    word,
                    |arena, component| (source.variable)(arena, component).map(String::into_bytes),
                )?;
                words.push(String::from_utf8(value).ok()?);
            }
        }
        Some((words, invocations, site_claims))
    }

    fn fold_at_depth(
        &self,
        inner: &str,
        depth: u32,
        dialect: Option<tcl_native_model::InvocationDialect>,
        source: Option<(&OriginalConstSubstSource<'_>, tcl_lexer::Span)>,
    ) -> Option<ResolvedExactConstSubst> {
        if depth > MAX_CONST_SUBST_DEPTH {
            return None;
        }
        let (words, mut invocations, mut site_claims) =
            self.literal_words_at_depth(inner, depth, dialect, source)?;
        let (head, rest) = words.split_first()?;
        if !(self.trusts)(head) {
            return None;
        }
        let arg_refs: Vec<&str> = rest.iter().map(String::as_str).collect();
        let query = match dialect {
            Some(dialect) => Some(dialect.authoring_query()?),
            None => self.registry.own_surface_query(),
        };
        let resolved = self.registry.resolve_call(head, &arg_refs, query)?;
        let spec = resolved.spec;
        // A keyword whose value the enclosing `TclOO` method frame fixes
        // (`[self class]`) answers from the frame rather than from its
        // arguments — it has no `const_fold`, because the value is not a
        // function of the args. Only reachable when the consumer proved a
        // frame; `None` everywhere else.
        if let Some(class) = self.defining_class
            && let Some(folded) = oo_context_fact_fold(spec, rest, class)
        {
            invocations.push(FoldedInvocation {
                binding: CommandBindingIdentity::in_rooted_namespace(
                    self.resolution_namespace,
                    head,
                    spec.name,
                )
                .with_namespace_context(self.namespace_context.clone()),
                shape: tcl_registry::release_compilation::InvocationShape::of(
                    dialect
                        .map_or(self.version, |dialect| dialect.tcl_version)
                        .unwrap_or(TclVersion::V9_0),
                    rest,
                    |_| true,
                ),
            });
            site_claims.extend(tcl_binding::site_claims::pack_facts_claim(
                self.registry,
                spec,
            ));
            return Some(ResolvedConstSubst {
                value: ExactValue::utf8(folded),
                invocations,
                site_claims,
                return_type: spec.return_type_for_call(&arg_refs),
                inline_codegen_hook: resolved.inline_codegen_hook,
            });
        }
        let version = dialect.map_or(self.version, |dialect| dialect.tcl_version);
        let folded = if spec.subcommands.is_empty() {
            match registry_route(spec, None) {
                Some(route) => route_literal(route, spec.name, None, &arg_refs, version)?,
                None => match dialect {
                    Some(dialect) => spec.run_const_fold_in(&arg_refs, dialect),
                    None => spec.run_const_fold(&arg_refs, version),
                }
                .map(ExactValue::utf8)?,
            }
        } else {
            // Subcommand-dispatched builtin (`string`, `namespace`, …): the
            // fold lives on the matching subcommand and sees the args after
            // it.
            let (_, sub_rest) = rest.split_first()?;
            let arg_refs: Vec<&str> = sub_rest.iter().map(String::as_str).collect();
            let subcommand = resolved.sub?;
            match registry_route(spec, Some(subcommand)) {
                Some(route) => {
                    route_literal(route, spec.name, Some(subcommand.name), &arg_refs, version)?
                }
                None => match dialect {
                    Some(dialect) => subcommand.run_const_fold_in(&arg_refs, dialect),
                    None => subcommand.run_const_fold(&arg_refs, version),
                }
                .map(ExactValue::utf8)?,
            }
        };
        invocations.push(FoldedInvocation {
            binding: CommandBindingIdentity::in_rooted_namespace(
                self.resolution_namespace,
                head,
                spec.name,
            )
            .with_namespace_context(self.namespace_context.clone()),
            shape: tcl_registry::release_compilation::InvocationShape::of(
                version.unwrap_or(TclVersion::V9_0),
                rest,
                |_| true,
            ),
        });
        // A pack-supplied spec answered at compile time: the constant rests
        // on that pack's facts, so the site claims them (rung 1).
        site_claims.extend(tcl_binding::site_claims::pack_facts_claim(
            self.registry,
            spec,
        ));
        Some(ResolvedConstSubst {
            value: folded,
            invocations,
            site_claims,
            return_type: spec.return_type_for_call(&arg_refs),
            inline_codegen_hook: resolved.inline_codegen_hook,
        })
    }

    /// Re-lex a command-substitution interior into its literal words.
    /// Returns `None` (bail — do not fold) if any word is not a single clean
    /// literal token: a multi-token word (`foo$bar`), a `{*}` expansion, or a
    /// `$var` that [`Self::lookup_var`](ConstSubstCtx::lookup_var) cannot
    /// resolve. Bare and quoted literal escapes are decoded through the
    /// release-aware lexer owner; a braced literal (`{a b}`, `{a$b}`) yields
    /// its interior text with only Tcl's permitted backslash-newline collapse.
    /// A nested `[cmd …]` substitution is folded recursively:
    /// `[llength [list a b c]]` folds its inner `[list a b c]` to `a b c`
    /// first, so `llength` then sees a constant argument and folds to `3`.
    /// A nested sub that doesn't fold to a constant bails the whole fold.
    #[must_use]
    pub fn literal_words(&self, inner: &str) -> Option<Vec<String>> {
        self.literal_words_at_depth(inner, 0, None, None)
            .map(|(words, _, _)| words)
    }

    fn literal_words_at_depth(
        &self,
        inner: &str,
        depth: u32,
        dialect: Option<tcl_native_model::InvocationDialect>,
        source: Option<(&OriginalConstSubstSource<'_>, tcl_lexer::Span)>,
    ) -> Option<(
        Vec<String>,
        Vec<FoldedInvocation>,
        Vec<tcl_runtime_api::SiteClaim>,
    )> {
        use tcl_lexer::{Lexer, LexerConfig, SourceMap, TokenType};
        if let Some((source, span)) = source {
            return self.original_literal_words_at_depth(source, span, depth, dialect);
        }

        // Re-split the substitution under the selected registry profile, so
        // release and dialect word grammar cannot drift from command lookup.
        let config = dialect.map_or_else(
            || LexerConfig::for_profile(self.registry.profile()),
            |dialect| LexerConfig::from_grammar(dialect.lexer_grammar),
        );
        if !tcl_source::segment::has_exactly_one_command_with_config(inner, config) {
            return None;
        }
        let sm = SourceMap::new(inner);
        let tokens = Lexer::with_config(inner, config).tokenise_all().ok()?;
        let mut words: Vec<String> = Vec::new();
        let mut invocations = Vec::new();
        let mut site_claims = Vec::new();
        let mut prev_is_sep = true;
        for tok in &tokens {
            match tok.kind {
                TokenType::Sep | TokenType::Eol | TokenType::Eof | TokenType::Comment => {
                    prev_is_sep = true;
                }
                TokenType::Esc => {
                    if !prev_is_sep {
                        return None; // multi-token word — not a clean literal
                    }
                    let text = sm.token_text(*tok);
                    let bytes =
                        tcl_lexer::backslash_subst_bytes_in(text.as_bytes(), config.escapes);
                    words.push(std::str::from_utf8(&bytes).ok()?.to_owned());
                    prev_is_sep = false;
                }
                TokenType::Str => {
                    if !prev_is_sep {
                        return None; // multi-token word — not a clean literal
                    }
                    let text = sm.token_text(*tok);
                    words.push(
                        crate::word_values::literal_token_value(text, tok.kind, &config)?
                            .into_owned(),
                    );
                    prev_is_sep = false;
                }
                TokenType::Var => {
                    // Resolve a single-token `$var` word to its constant
                    // value (kept as ONE argument so a multi-word value
                    // isn't re-split). A composite word (`foo$bar`), an
                    // array element (`$a(1)` — never a scalar constant), or
                    // a non-constant var bails.
                    if !prev_is_sep {
                        return None;
                    }
                    let reference = sm.text(tcl_lexer::word_span_at(inner, tok.span));
                    let name = tcl_syntax::naming::whole_scalar_variable_reference_name(
                        reference, config,
                    )?;
                    let value = (self.lookup_var)(name)?;
                    words.push(value);
                    prev_is_sep = false;
                }
                TokenType::ExprSugar => {
                    // `JimTcl` `$(…)` expression substitution: the value is
                    // whatever the expression evaluates to at run time, so
                    // there is no literal to fold. Bail conservatively, as
                    // for any other non-constant substitution.
                    return None;
                }
                TokenType::Cmd => {
                    // Nested command substitution: fold it recursively.
                    // Only a const-foldable nested builtin (`[list a b c]`
                    // → `a b c`) yields a literal word the outer fold can
                    // use; anything else bails.
                    if !prev_is_sep {
                        return None;
                    }
                    // A `Cmd` token's text is already the bracket
                    // *interior* (`list a b c`, not `[list a b c]`), so
                    // fold it directly.
                    let nested = sm.token_text(*tok);
                    let folded = self.fold_at_depth(nested, depth + 1, dialect, None)?;
                    words.push(folded.value.bytes);
                    invocations.extend(folded.invocations);
                    site_claims.extend(folded.site_claims);
                    prev_is_sep = false;
                }
                // `{*}$x`-style expansion is substitution-bearing → bail.
                TokenType::Expand => return None,
            }
        }
        Some((words, invocations, site_claims))
    }
}

/// The registry-owned direct route `spec` (or its subcommand `sub`) declares,
/// when it declares one: the evaluator the lattice runs for the same call,
/// whose answer — a decline included — stands for the fold, so no second
/// implementation answers beside it.
fn registry_route(spec: &CommandSpec, sub: Option<&SubCommand>) -> Option<ResolvedSemantics> {
    let resolved = resolve_semantics(spec, sub, None);
    match resolved.route()? {
        EvalRoute::Direct { id } if id.owner() == EvaluatorOwner::Registry => Some(resolved),
        _ => None,
    }
}

/// What `route` answers for `command ?sub? args…` over literal words under
/// `version` — with none, the answer every release gives — as a literal the
/// engine may write back into a script: an exact result of a call that
/// completes normally with no store, never a byte array, which has no lossless spelling in a script, and never text
/// beyond ASCII, which 8.x reads in the system encoding.
fn route_literal(
    route: ResolvedSemantics,
    command: &str,
    sub: Option<&str>,
    args: &[&str],
    version: Option<TclVersion>,
) -> Option<ExactValue<String>> {
    let profile = version.and_then(|v| tcl_dialect::DialectProfile::find(v.dialect_profile_name()));
    let inputs = LiteralInputs::new(command, sub, args, profile);
    let EvalAnswer::Evaluated(outcome) = route
        .semantics()?
        .evaluate(&inputs, &mut Budget::evaluation())
    else {
        return None;
    };
    if outcome.completion != CompletionOutcome::Normal
        || outcome.has_stores()
        || outcome.types.result == Some(TclType::ByteArray)
    {
        return None;
    }
    let ExactValueOrUnavailable::Exact(value) = outcome.result else {
        return None;
    };
    if value.representation == RepresentationEvidence::Constructed(TclType::ByteArray)
        || !value.bytes.is_ascii()
    {
        return None;
    }
    value.into_text_value().ok()
}

/// Answer a command substitution from the enclosing method frame, when the
/// registry declares that this command's invoked keyword *is* a frame fact.
///
/// Entirely registry-driven: the word is looked up in the spec's
/// [`CommandSpec::oo_context_facts`] table, so no command or subcommand name
/// appears here. A call carrying anything other than exactly the one keyword
/// word declines — a bare `[self]` (equivalent to `self object`, the
/// receiving instance) has no entry, and neither does any word the table
/// omits.
#[must_use]
pub fn oo_context_fact_fold(spec: &CommandSpec, args: &[String], class: &str) -> Option<String> {
    if spec.oo_context_facts.is_empty() {
        return None;
    }
    let [word] = args else {
        return None;
    };
    let fact = spec
        .oo_context_facts
        .iter()
        .find(|(w, _)| *w == word.as_str())
        .map(|(_, f)| *f)?;
    match fact {
        tcl_registry::OoContextFact::DefiningClass => Some(class.to_owned()),
    }
}

/// Cheap pre-gate: could a fold of the substitution interior `inner` even
/// consult a registry fold? True when the (static, literal) head word
/// resolves to a spec that carries a `const_fold` / versioned fold or a
/// registry-owned direct route, a subcommand with either, or an
/// [`tcl_registry::OoContextFact`] table.
/// Consumers whose trust check is expensive to build (the analyser's lazy
/// whole-module mutation scan) call this first, so that check is only
/// materialised for a substitution that could actually fold.
#[must_use]
pub fn head_may_fold(registry: FactView<'_>, inner: &str) -> bool {
    let trimmed = inner.trim_start();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let head = &trimmed[..end];
    if head.is_empty() || head.contains(['$', '[', '\\', '"', '{', '(', '}', ']']) {
        return false;
    }
    let Some(spec) = registry.get(head) else {
        return false;
    };
    spec.const_fold.is_some()
        || spec.const_fold_versioned.is_some()
        || !spec.oo_context_facts.is_empty()
        || registry_route(spec, None).is_some()
        || spec.subcommands.iter().any(|sc| {
            sc.const_fold.is_some()
                || sc.const_fold_versioned.is_some()
                || registry_route(spec, Some(sc)).is_some()
        })
}

/// Whether `body` textually contains any `[cmd …]` opener whose head could
/// fold ([`head_may_fold`]) — the cheap pre-filter the analyser's per-item
/// path uses to decide which deferred proc/method bodies need the
/// whole-file command-trust snapshot attached to their memo key.
/// Deliberately the same predicate the fold itself gates on, so a
/// body this scan clears can never attempt a fold.
#[must_use]
pub fn body_has_fold_candidate(body: &str, registry: FactView<'_>) -> bool {
    let mut rest = body;
    while let Some(i) = rest.find('[') {
        let tail = &rest[i + 1..];
        // The head word ends at whitespace OR the closing bracket (`[list]`
        // has no interior whitespace at all).
        let end = tail
            .find(|c: char| c.is_whitespace() || c == ']')
            .unwrap_or(tail.len());
        if head_may_fold(registry, &tail[..end]) {
            return true;
        }
        rest = tail;
    }
    false
}
