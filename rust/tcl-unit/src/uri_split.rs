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

//! IRULE3103 — suggest `*::path` / `*::query` over `*::uri`.
//!
//! Detects patterns where a developer uses a `*::uri` getter and then
//! decomposes the result manually, when a purpose-built `*::path` or
//! `*::query` command would be clearer, cheaper, and eligible for the
//! `-normalized` flag.
//!
//! Detected patterns (all at the IR / CFG / SCCP level):
//!
//! * `split $uri "?"` / `split $uri "&"`
//! * `[HTTP::uri] starts_with "/path"` (path-like operand, no `?`/`&`)
//! * `[HTTP::uri] ends_with ".html"` (path-like suffix)
//! * `[HTTP::uri] contains "&key="` (query-like operand)
//! * `[HTTP::uri] matches_glob "/api/*"` (path-like pattern)
//! * `[HTTP::uri] matches_glob "*&key=*"` (query-like pattern)
//! * `string match "/api/*" $uri`
//! * `string first "?" $uri`
//! * `URI::query [HTTP::uri]`, and `URI::query [HTTP::path]` with or without
//!   a parameter name
//! * `regexp {^/api/} [HTTP::uri]` and `regexp {^key=} [HTTP::uri]`
//! * a pattern switch whose arms all match one URI component
//!
//! Each call is known by the direct route the registry resolves it to, never
//! by its spelling.
//! The pass also generalises to **any** `*::uri` command that has
//! sibling `*::path` and/or `*::query` commands in the registry.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use tcl_analysis::value_shapes::command_substitution_tokens;
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::{CommandTokens, Statement, SwitchMode};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::{EffectiveCommandWords, EffectiveInvocationWord};
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_cmd_core::regex::RegexFlags;
use tcl_core_types::DiagCode;
use tcl_dialect::model::InvocationRealm;
use tcl_expr::ast::ExprNode;
use tcl_lexer::{LexerConfig, Span};
use tcl_lowering::ssa::{
    Phi, SsaBlock, SsaFunction, SsaSourceView, SsaStatement, ValueKey, word_effects_host,
};
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::hover::OptionValue;
use tcl_registry::patterns::PatternType;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::value_transfer::{EvalRoute, NativeEvalId};
use tcl_registry::{ArgRole, InvocationWord, InvocationWords, ResolvedInvocation};
use tcl_source::words::{WordExpr, WordPart};
use tcl_values::lattice::LatticeValue;

use crate::compilation_unit::{CompilationUnit, ExistencePoint, FunctionUnit};
use crate::taint::{TaintWarning, is_irules_dialect};

mod decoded_paths;
mod expressions;
mod hostnames;
mod messages;
mod path_queries;
mod patterns;

pub use decoded_paths::find_decoded_path_comparisons;
use expressions::expression_findings;
pub use hostnames::{HostPattern, HostTarget, HostValue, find_host_patterns};
use messages::Use;
use path_queries::{
    Evidence, Incoming, Marker, is_scalar_store, is_unmoved, nested_path_queries,
    parses_completely, path_query, wrapped_saved_paths,
};
use patterns::{Component, classify_anchored_regex, classify_glob, is_path_like};

/// Maximum depth for backward SSA tracing (prevents infinite loops on
/// pathological phi chains).
const MAX_TRACE_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(12);

/// Definitions one trace may read. The depth alone does not bound a chain of
/// joins.
const MAX_TRACE_STEPS: u32 = 1024;

/// Characters that indicate a query-string delimiter when literal.
const QUERY_CHARS: &[char] = &['?', '&'];

const NORMALISED_OPTION: &str = "-normalized";

// URI family discovery

/// Map `uri_cmd → (path_cmd?, query_cmd?)` derived from the registry.
pub type UriFamilies = HashMap<String, (Option<String>, Option<String>)>;

/// Build the [`UriFamilies`] map from a command registry.
///
/// Scans the command registry for `*::uri` commands that have a
/// sibling `*::path` and/or `*::query` registered for the iRules
/// dialect.
/// Descriptor labels follow the shared written-tail convention; their exact
/// prefix bytes form sibling labels. This catalogue selects no runtime command.
#[must_use]
pub fn uri_families(registry: FactView<'_>) -> UriFamilies {
    let mut all_names: HashSet<String> = HashSet::new();
    let irules = tcl_registry::model::ingress::irules_context();
    for name in registry.command_names() {
        if let Some(spec) = registry.get(name)
            && irules.context().spec_available(spec)
        {
            all_names.insert(name.to_owned());
        }
    }

    let mut families: UriFamilies = HashMap::new();
    for uri in &all_names {
        let tail = tcl_syntax::naming::written_command_tail(uri.as_bytes());
        if tail != b"uri" || tail.len() == uri.len() {
            continue;
        }
        let prefix = &uri[..uri.len() - tail.len()];
        let path_cmd = format!("{prefix}path");
        let query_cmd = format!("{prefix}query");
        let path = all_names.contains(&path_cmd).then_some(path_cmd);
        let query = all_names.contains(&query_cmd).then_some(query_cmd);
        if path.is_some() || query.is_some() {
            families.insert(uri.clone(), (path, query));
        }
    }
    families
}

/// The getter a value came from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct UriGetter {
    command: String,
    normalised: bool,
    /// The value was read earlier and kept in a variable.
    saved: bool,
    is_path: bool,
}

impl UriGetter {
    fn saved(self) -> Self {
        Self {
            saved: true,
            ..self
        }
    }

    fn sibling_command<'a>(
        &self,
        families: &'a UriFamilies,
        component: Component,
    ) -> Option<&'a str> {
        let (path, query) = families.get(&self.command)?;
        match component {
            Component::Path => path.as_deref(),
            Component::Query => query.as_deref(),
        }
    }
}

/// Which getters a trace looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// A `*::uri` getter.
    Uri,
    /// `HTTP::path`, with proof that nothing else can change the value.
    Path,
}

/// One use of a getter's value. A missing span means the whole statement or
/// condition.
struct Finding {
    getter: UriGetter,
    usage: Use,
    span: Option<Span>,
}

impl Finding {
    fn warning(&self, families: &UriFamilies, fallback: Span) -> TaintWarning {
        TaintWarning {
            source_sink: None,
            span: self.span.unwrap_or(fallback),
            variable: String::new(),
            sink_command: self.usage.label().to_owned(),
            code: DiagCode::Irule3103,
            message: messages::describe(families, &self.getter, &self.usage),
            replacement: None,
            fixes: Vec::new(),
        }
    }
}

/// Bundle of references threaded through the statement and expression
/// readers for one function.
#[derive(Clone, Copy)]
struct TraceCtx<'a> {
    cfg: &'a CfgFunction,
    /// The registry each call's decomposition is resolved through.
    registry: FactView<'a>,
    ssa: &'a SsaFunction,
    evidence: &'a Evidence<'a>,
    point: Option<(BlockId, usize)>,
    expression_base: Option<u32>,
    /// The expression is a braced source word, so operand offsets are source
    /// offsets.
    exact_operands: bool,
    families: &'a UriFamilies,
    def_sites: &'a HashMap<ValueKey, (BlockId, usize)>,
    phi_index: &'a HashMap<ValueKey, Phi>,
    /// The document's own lexing configuration, resolved from the
    /// dialect profile at the entry point and used for every re-read of
    /// command-substitution text below.
    config: LexerConfig,
    /// The text of an SSA value the lattice proves constant, whatever the
    /// constant's kind: how a computed operand reads.
    constants: &'a dyn Fn(ValueKey) -> Option<String>,
    /// The BIG-IP release that the rule is checked for.
    bigip_version: Option<&'a str>,
}

impl<'a> TraceCtx<'a> {
    fn metadata(self) -> Option<tcl_binding::native::InvocationMetadataSelection<'a>> {
        if self
            .cfg
            .facts
            .metadata_context
            .source_analysis_input()
            .is_some_and(|input| input.lexer_config().normalized() != self.config.normalized())
        {
            return None;
        }
        self.cfg
            .facts
            .metadata_context
            .metadata_context(self.registry)
    }

    fn tokens(self) -> Option<&'a CommandTokens> {
        let (block, index) = self.point?;
        self.cfg.source_tokens_at(block, index)
    }

    fn source_view(self) -> Option<SsaSourceView<'a>> {
        let (block, index) = self.point?;
        Some(if index == usize::MAX {
            SsaSourceView::at_terminator(self.ssa, block)
        } else {
            SsaSourceView::at_statement(self.ssa, block, index)
        })
    }

    /// The source text at a span of this function.
    fn source(self, span: Span) -> Option<&'a str> {
        self.evidence
            .cu
            .source
            .get(self.evidence.fu.abs_span(span).as_range())
    }

    /// An expression operand's `end` is its last byte.
    fn operand_span(self, start: u32, end: u32) -> Option<Span> {
        let base = self.expression_base.filter(|_| self.exact_operands)?;
        Some(Span::new(
            base.checked_add(start)?,
            base.checked_add(end)?.checked_add(1)?,
        ))
    }

    /// Read operands of the expression at `base`, inside `owner`.
    fn expression(self, base: Option<u32>, owner: Span) -> Self {
        let exact_operands = base.is_some_and(|base| {
            owner.start() < base
                && base < owner.end()
                && self.source(Span::new(base - 1, base)) == Some("{")
        });
        Self {
            expression_base: base,
            exact_operands,
            ..self
        }
    }

    /// The operators of an expression held as text.
    fn parse_expression(self, text: &str) -> Option<ExprNode> {
        let facts = &self.cfg.facts.metadata_context;
        let parsed = if let Some(input) = facts.source_analysis_input() {
            self.metadata()?;
            let mut parser =
                tcl_syntax::expr::parser::ExprParseContext::for_profile(input.unit_profile());
            parser.lexer_grammar = self.config.grammar_over(parser.lexer_grammar);
            tcl_syntax::expr::parser::parse_expr_with_syntax_context(text, &parser)
        } else if facts.is_standalone() {
            tcl_expr::expr::parser::parse_expr(text, Some("f5-irules"))
        } else {
            return None;
        };
        (!matches!(parsed, ExprNode::Raw { .. })).then_some(parsed)
    }

    fn expression_command(self, text: &str, start: u32, end: u32) -> Option<CommandTokens> {
        let base = self.expression_base?;
        let span = Span::new(
            base.checked_add(start)?,
            base.checked_add(end)?.checked_add(1)?,
        );
        self.nested_command(&WordExpr::CommandSubstitution {
            spelling: text.to_owned(),
            source: tcl_source::words::SourceSite::source(span),
        })
    }

    /// The one command of a command substitution word.
    fn nested_command(self, word: &WordExpr) -> Option<CommandTokens> {
        let mut commands = command_substitution_tokens(word, self.tokens(), self.config)?;
        (commands.len() == 1).then(|| commands.remove(0))
    }

    fn call(self, tokens: &CommandTokens) -> Option<DiagnosticCall> {
        DiagnosticCall::of(tokens, self)
    }

    fn normal_value(self, statement: &Statement) -> Option<WordExpr> {
        let (block, index) = self.point?;
        let tokens = statement.tokens()?;
        let Some(invocation) =
            tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
                self.registry,
                self.metadata()?.context(),
                tokens,
            )
        else {
            // A handler store lowers to an assignment of its last word.
            return (matches!(statement, Statement::AssignValue { .. })
                && tokens.words().len() == 3
                && tcl_binding::registry_invocation::hosted_source_taint_invocation(
                    self.registry,
                    tokens,
                )
                .is_some())
            .then(|| tokens.words().last().cloned())
            .flatten();
        };
        let state = self
            .ssa
            .point_contexts
            .as_ref()?
            .before_statement(block, index);
        invocation.stored_value_word(state, self.registry).cloned()
    }

    /// The text of a word that needs no command.
    fn operand_text(self, word: &WordExpr) -> Option<String> {
        let (text, braced) = match word {
            WordExpr::Literal { text, .. } => (text, false),
            WordExpr::BracedLiteral { text, .. } => (text, true),
            WordExpr::Template {
                parts,
                rejected: None,
                ..
            } => match parts.as_slice() {
                [WordPart::Text { text, .. }] => (text, false),
                _ => return None,
            },
            WordExpr::Variable { .. } => {
                let read = self.source_view()?.read_word(word)?;
                return self.constant_text((read.symbol, read.version?));
            }
            _ => return None,
        };
        tcl_lowering::word_values::recorded_word_value(text, braced, &self.config)
            .map(std::borrow::Cow::into_owned)
    }

    /// The text every definition of a variable stores. A hosted handler proves
    /// no store complete, so its constants come from the words written there.
    fn constant_text(self, key: ValueKey) -> Option<String> {
        if let Some(text) = (self.constants)(key) {
            return Some(text);
        }
        let leaf =
            |ctx: TraceCtx<'_>, _: &Statement, word: Option<&WordExpr>| ctx.operand_text(word?);
        let steps = Cell::new(MAX_TRACE_STEPS);
        trace(key, self, Origin::Uri, &leaf, 0, &steps)
    }

    /// The getter whose value `word` holds.
    fn getter(self, word: &WordExpr, origin: Origin) -> Option<UriGetter> {
        if word.sole_variable_substitution().is_some() {
            let read = self.source_view()?.read_word(word)?;
            return trace_getter((read.symbol, read.version?), self, origin).map(UriGetter::saved);
        }
        self.call_getter(&self.call(&self.nested_command(word)?)?, origin)
    }

    fn call_getter(self, call: &DiagnosticCall, origin: Origin) -> Option<UriGetter> {
        let is_getter = match origin {
            Origin::Uri => self.families.contains_key(&call.command),
            Origin::Path => self
                .families
                .get("HTTP::uri")
                .is_some_and(|(path, _)| path.as_ref() == Some(&call.command)),
        };
        let normalised = match call.arguments.as_slice() {
            [] => false,
            [option] if option == NORMALISED_OPTION && self.has_normalised_form(&call.command) => {
                true
            }
            _ => return None,
        };
        is_getter.then(|| UriGetter {
            command: call.command.clone(),
            normalised,
            saved: false,
            is_path: origin == Origin::Path,
        })
    }

    fn has_normalised_form(self, command: &str) -> bool {
        self.registry.get(command).is_some_and(|spec| {
            spec.options.iter().any(|option| {
                option.name == NORMALISED_OPTION
                    && option.lifecycle.available_at(self.bigip_version)
            })
        })
    }
}

/// The unanimous advisory words of one call. Closed registry alternatives
/// supply them independently of compiler opcode permission; document shadows
/// and residual targets abstain.
struct DiagnosticCall {
    command: String,
    /// Written argument spellings.
    arguments: Vec<String>,
    words: Vec<WordExpr>,
    /// The arguments as the registry reads them.
    values: Vec<EffectiveInvocationWord>,
    dialect: Option<tcl_native_model::InvocationDialect>,
    realm: Option<InvocationRealm>,
    /// The direct route the registry resolves the words to.
    route: Option<NativeEvalId>,
}

impl DiagnosticCall {
    fn of(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> Option<Self> {
        let mut call = Self::from_source(tokens, ctx).or_else(|| Self::from_host(tokens, ctx))?;
        call.route = call
            .resolve(ctx, |resolved| {
                match resolved.semantics.value.semantics()?.route() {
                    EvalRoute::Direct { id } => Some(id),
                    _ => None,
                }
            })
            .flatten();
        Some(call)
    }

    fn new(
        tokens: &CommandTokens,
        command: &str,
        arguments: Vec<String>,
        effective: &EffectiveCommandWords,
        (dialect, realm): (
            Option<tcl_native_model::InvocationDialect>,
            Option<InvocationRealm>,
        ),
        ctx: TraceCtx<'_>,
    ) -> Option<Self> {
        let words = effective.words.get(1..)?.to_vec();
        let mut values = tcl_binding::registry_invocation::frozen_argument_words(tokens, effective);
        for (value, word) in values.iter_mut().zip(&words) {
            if matches!(value, EffectiveInvocationWord::Dynamic)
                && let Some(text) = ctx.operand_text(word)
            {
                *value = EffectiveInvocationWord::Literal(text);
            }
        }
        Some(Self {
            command: command.to_owned(),
            arguments,
            words,
            values,
            dialect,
            realm,
            route: None,
        })
    }

    /// A handler statement has no source binding. Its guarded hosted row names
    /// the command for this advice, and the handler runs it in the interpreter.
    fn from_host(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> Option<Self> {
        ctx.metadata()?;
        let hosted =
            tcl_binding::registry_invocation::hosted_source_taint_invocation(ctx.registry, tokens)?;
        let arguments = hosted
            .effective
            .argument_spellings(tokens.argv_texts.get(1..)?)?;
        Self::new(
            tokens,
            hosted.metadata.shape().command(),
            arguments,
            &hosted.effective,
            (None, Some(InvocationRealm::InterpreterRuntime)),
            ctx,
        )
    }

    fn from_source(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> Option<Self> {
        use tcl_binding::registry_invocation::InvocationWordOrigin;
        let metadata = ctx.metadata()?.context();
        let standalone = ctx.cfg.facts.metadata_context.is_standalone();
        let binding = tokens.source_binding();
        if !standalone
            && binding?
                .original_lexer_config_for_tokens(tokens)?
                .normalized()
                != ctx.config.normalized()
        {
            return None;
        }
        let assistance =
            tcl_binding::registry_invocation::registry_invocation_assistance_with_metadata_context(
                ctx.registry,
                metadata,
                tokens,
            )?;
        let shape = assistance.unanimous_command_words()?;
        let effective = shape.effective();
        let arguments = effective
            .origins
            .iter()
            .skip(1)
            .map(|origin| match origin {
                InvocationWordOrigin::Written(index) => tokens.argv_texts.get(*index).cloned(),
                InvocationWordOrigin::BindingPrefix(index) => effective
                    .binding_prefix
                    .get(*index)
                    .and_then(|word| word.as_registry_word().literal())
                    .map(str::to_owned),
                InvocationWordOrigin::ResolvedHead
                | InvocationWordOrigin::ExpandedElement { .. } => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let realm = binding
            .and_then(tcl_binding::command_binding::SourceInvocationBinding::invocation_realm)
            .or_else(|| (standalone && binding.is_some()).then_some(InvocationRealm::RuleLoader));
        let dialect = binding.and_then(|binding| binding.variable_context.invocation_dialect);
        Self::new(
            tokens,
            shape.command(),
            arguments,
            effective,
            (dialect, realm),
            ctx,
        )
    }

    /// Read the registry's resolution of these words.
    fn resolve<R>(
        &self,
        ctx: TraceCtx<'_>,
        read: impl FnOnce(&ResolvedInvocation<'_, '_>) -> R,
    ) -> Option<R> {
        let metadata = ctx.metadata()?.context();
        let values: Vec<_> = self
            .values
            .iter()
            .map(EffectiveInvocationWord::as_registry_word)
            .collect();
        let mut words =
            InvocationWords::structured(InvocationWord::Literal(&self.command), &values);
        if let Some(dialect) = self.dialect {
            words = words.with_dialect(dialect);
        }
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                ctx.registry,
                metadata.map(tcl_binding::registry_invocation::InvocationMetadataContext::context),
                words,
                self.realm?,
            );
        resolution.resolved().as_ref().map(read)
    }

    /// The pattern's component and the subject's index, for a match that
    /// starts at the subject's first character.
    fn anchored_match(&self, ctx: TraceCtx<'_>) -> Option<(Component, usize)> {
        let (index, flags) = self.pattern_from_start(ctx)?;
        if self.words.len() != index + 2 {
            return None;
        }
        let text = self.values[index].as_registry_word().literal()?;
        Some((classify_anchored_regex(text, flags)?, index + 1))
    }

    /// The pattern's index and flags, for a match that starts at the subject's
    /// first character and reports whether the pattern matched.
    fn pattern_from_start(&self, ctx: TraceCtx<'_>) -> Option<(usize, RegexFlags)> {
        self.resolve(ctx, |resolved| {
            let effects = resolved.option_effects();
            if !effects.complete
                || effects.reserved_trailing_words() == Some(1)
                || effects.suppresses(ArgRole::VarWrite)
            {
                return None;
            }
            let pattern = resolved
                .pattern_args()
                .into_iter()
                .find(|operand| operand.kind == PatternType::Regex)?;
            let index = usize::from(pattern.index);
            if self.words.len() < index + 2 {
                return None;
            }
            // An option that takes a value can move the start of the search.
            let mut flags = RegexFlags::default();
            for option in &self.values[..index] {
                let name = option.as_registry_word().literal()?;
                let options = resolved.semantics.options;
                let is_flag =
                    options.base.iter().chain(options.form).any(|option| {
                        option.name == name && matches!(option.value, OptionValue::Flag)
                    });
                if !is_flag {
                    return None;
                }
                flags.apply_compile_option(name);
            }
            Some((index, flags))
        })
        .flatten()
    }
}

fn literal(word: &WordExpr) -> Option<&str> {
    match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => Some(text),
        _ => None,
    }
}

/// Map `(var_name, version) → (block_id, statement_index)`.
fn build_def_site_map(ssa: &SsaFunction) -> HashMap<ValueKey, (BlockId, usize)> {
    let mut result: HashMap<ValueKey, (BlockId, usize)> = HashMap::new();
    for (bn, ssa_block) in &ssa.blocks {
        for (idx, s) in ssa_block.statements.iter().enumerate() {
            for (&var, &ver) in &s.defs {
                result.insert((var, ver), (*bn, idx));
            }
        }
    }
    result
}

/// Every join's phis, with only the values that arrive along executable edges.
fn build_phi_index(fu: &FunctionUnit) -> HashMap<ValueKey, Phi> {
    let mut index: HashMap<ValueKey, Phi> = HashMap::new();
    for (&block, contents) in &fu.ssa.blocks {
        for phi in &contents.phis {
            let mut phi = phi.clone();
            phi.incoming
                .retain(|&from, _| fu.sccp.executable_edges.contains(&(from, block)));
            index.insert((phi.name, phi.version), phi);
        }
    }
    index
}

/// Walk backward from an SSA value to the getter it holds unchanged. Every
/// path into a join must agree.
fn trace_getter(key: ValueKey, ctx: TraceCtx<'_>, origin: Origin) -> Option<UriGetter> {
    let leaf = |ctx: TraceCtx<'_>, statement: &Statement, word: Option<&WordExpr>| match word {
        Some(word) => ctx.getter(word, origin),
        None => ctx.call_getter(&ctx.call(statement.tokens()?)?, origin),
    };
    let steps = Cell::new(MAX_TRACE_STEPS);
    trace(key, ctx, origin, &leaf, 0, &steps)
}

/// Reads the value of one definition.
type Leaf<'a, T> = &'a dyn Fn(TraceCtx<'_>, &Statement, Option<&WordExpr>) -> Option<T>;

/// Follow copies and joins back from `key` to the one value `leaf` reads in the
/// word each definition stored, or in a statement that stored no written word.
fn trace<T: PartialEq>(
    key: ValueKey,
    ctx: TraceCtx<'_>,
    origin: Origin,
    leaf: Leaf<'_, T>,
    depth: u32,
    steps: &Cell<u32>,
) -> Option<T> {
    // Version 0 is the value on entry: a parameter, a caller's value or none.
    if MAX_TRACE_DEPTH.exceeded(depth) || steps.get() == 0 || key.1 == 0 {
        return None;
    }
    steps.set(steps.get() - 1);
    let Some(&(block, index)) = ctx.def_sites.get(&key) else {
        let phi = ctx.phi_index.get(&key)?;
        let mut incoming = phi
            .incoming
            .values()
            .map(|&version| trace((key.0, version), ctx, origin, leaf, depth + 1, steps));
        let first = incoming.next()??;
        return incoming
            .all(|other| other.as_ref() == Some(&first))
            .then_some(first);
    };
    let statement = ctx.cfg.blocks.get(&block)?.statements.get(index)?;
    let ctx = TraceCtx {
        point: Some((block, index)),
        ..ctx
    };
    if origin == Origin::Path && !stores_only(key, block, index, statement, ctx) {
        return None;
    }
    let word = ctx.normal_value(statement).or_else(|| {
        // `stores_only` has read the statement as `set name value`.
        (origin == Origin::Path).then(|| statement.tokens()?.words().last().cloned())?
    });
    let copied = word
        .as_ref()
        .filter(|word| word.sole_variable_substitution().is_some());
    let Some(copied) = copied else {
        return leaf(ctx, statement, word.as_ref());
    };
    let read = ctx.source_view()?.read_word(copied)?;
    trace(
        (read.symbol, read.version?),
        ctx,
        origin,
        leaf,
        depth + 1,
        steps,
    )
}

/// Whether the statement at a definition only writes this private scalar, and
/// reads at most the one it copies.
fn stores_only(
    (symbol, version): ValueKey,
    block: BlockId,
    index: usize,
    statement: &Statement,
    ctx: TraceCtx<'_>,
) -> bool {
    let Some(definition) = ctx
        .ssa
        .blocks
        .get(&block)
        .and_then(|block| block.statements.get(index))
    else {
        return false;
    };
    matches!(statement, Statement::AssignValue { .. })
        && definition.may_defs.is_empty()
        && definition.defs.len() == 1
        && definition.defs.get(&symbol) == Some(&version)
        && definition.uses.len() <= 1
        && definition.quoted_uses.is_empty()
        && definition.name_only_uses.is_empty()
        && ctx.evidence.is_private(ctx.ssa.var_name(symbol), ctx)
        && statement
            .tokens()
            .is_some_and(|tokens| is_scalar_store(tokens, ctx))
}

/// How a call takes its subject apart, and which word that is.
fn call_use(call: &DiagnosticCall, ctx: TraceCtx<'_>) -> Option<(Use, usize)> {
    let operand = |index: usize| ctx.operand_text(call.words.get(index)?);
    // value-transfer-ok: irreducible — what an evaluator tells about a URI's parts.
    match call.route? {
        NativeEvalId::ListSplit => {
            let separators = operand(1)?;
            if !separators.contains(QUERY_CHARS) {
                return None;
            }
            Some((Use::Split(separators), 0))
        }
        NativeEvalId::StringFirst => {
            let needle = operand(1)?;
            if !needle.contains(QUERY_CHARS) {
                return None;
            }
            Some((Use::Search(needle), 2))
        }
        NativeEvalId::StringMatch => {
            let nocase = call.arguments.get(1).is_some_and(|word| word == "-nocase");
            let pattern = 1 + usize::from(nocase);
            let component = classify_glob(&operand(pattern)?)?;
            Some((
                Use::Match("string match".to_owned(), component),
                pattern + 1,
            ))
        }
        NativeEvalId::UriQuery if call.words.len() == 1 => {
            Some((Use::WholeQuery(call.command.clone()), 0))
        }
        NativeEvalId::RegexpMatch => {
            let (component, subject) = call.anchored_match(ctx)?;
            Some((Use::Match(call.command.clone(), component), subject))
        }
        _ => None,
    }
}

/// The URI a call takes apart, how, and the subject's span.
fn decomposed_call(
    tokens: &CommandTokens,
    call: &DiagnosticCall,
    ctx: TraceCtx<'_>,
) -> Option<(UriGetter, Use, Span)> {
    let (usage, subject) = call_use(call, ctx)?;
    let word = call.words.get(subject)?;
    let getter = ctx.getter(word, Origin::Uri)?;
    match &usage {
        Use::WholeQuery(_) => {
            is_request_uri(&getter, ctx).then_some(())?;
            getter.sibling_command(ctx.families, Component::Query)?;
            let head = tokens.words().first()?.source().span;
            return Some((getter, usage, head));
        }
        // value-transfer-ok: irreducible — a captured part needs its own getter.
        Use::Match(_, component) if call.route == Some(NativeEvalId::RegexpMatch) => {
            is_request_uri(&getter, ctx).then_some(())?;
            getter.sibling_command(ctx.families, *component)?;
        }
        _ => {}
    }
    Some((getter, usage, word.written_span()))
}

/// Whether the getter reads the HTTP request target.
fn is_request_uri(getter: &UriGetter, ctx: TraceCtx<'_>) -> bool {
    ctx.registry.get(&getter.command).is_some_and(|spec| {
        spec.side_effects
            .lower_bound()
            .iter()
            .any(|effect| effect.target == SideEffectTarget::HttpUri)
    })
}

/// A pattern switch on the URI whose arms all match one component.
fn switch_finding(statement: &Statement, ctx: TraceCtx<'_>) -> Option<Finding> {
    let Statement::Switch {
        subject_braced: false,
        subject_span,
        arms,
        mode,
        nocase,
        patterns_braced,
        ..
    } = statement
    else {
        return None;
    };
    let tokens = ctx.tokens()?;
    let subject = tokens
        .words()
        .iter()
        .find(|word| word.source().span.start() == subject_span.start())?;
    let getter = ctx.getter(subject, Origin::Uri)?;
    let flags = RegexFlags {
        nocase: *nocase,
        ..RegexFlags::default()
    };
    let mut components = arms.iter().map(|arm| {
        let pattern = if *patterns_braced {
            Cow::Borrowed(arm.pattern.as_str())
        } else {
            tcl_lowering::word_values::recorded_word_value(
                &arm.pattern,
                arm.pattern_braced,
                &ctx.config,
            )?
        };
        match mode {
            SwitchMode::Regexp => classify_anchored_regex(&pattern, flags),
            SwitchMode::Glob => classify_glob(&pattern),
            SwitchMode::Exact => is_path_like(&pattern).then_some(Component::Path),
        }
    });
    let component = components.next()??;
    if components.any(|other| other != Some(component)) {
        return None;
    }
    getter.sibling_command(ctx.families, component)?;
    Some(Finding {
        getter,
        usage: Use::Match(ctx.call(tokens)?.command, component),
        span: Some(subject.written_span()),
    })
}

/// The command a statement's value comes from: its own, or the one whose
/// result it stores.
fn value_command(statement: &Statement, ctx: TraceCtx<'_>) -> Option<CommandTokens> {
    match ctx.normal_value(statement) {
        Some(word) => ctx.nested_command(&word),
        None => statement.tokens().cloned(),
    }
}

/// Findings in the words of one statement.
fn statement_findings(
    statement: &Statement,
    versions: &SsaStatement,
    ctx: TraceCtx<'_>,
    out: &mut Vec<Finding>,
) {
    if let Some(finding) = switch_finding(statement, ctx) {
        out.push(finding);
        return;
    }
    let Some(tokens) = value_command(statement, ctx) else {
        return;
    };
    let is_store = matches!(statement, Statement::AssignValue { .. });
    let runs_only_this = matches!(statement, Statement::Call { .. })
        || statement
            .tokens()
            .is_some_and(|tokens| is_store && is_scalar_store(tokens, ctx));
    let reads = (runs_only_this && versions.may_defs.is_empty()).then_some(&versions.uses);
    let mut nested = Vec::new();
    nested_path_queries(&tokens, ctx, 0, &mut nested);
    if let Some(reads) = reads.filter(|reads| !reads.is_empty()) {
        nested.extend(wrapped_saved_paths(&tokens, ctx, reads));
    }
    if statement
        .tokens()
        .is_some_and(|tokens| parses_completely(statement, tokens, ctx))
    {
        out.extend(nested);
    }
    let Some(call) = ctx.call(&tokens) else {
        return;
    };
    // One read leaves no other operand that could change the value first.
    if let Some(finding) = path_query(&call, ctx, reads.filter(|reads| reads.len() == 1)) {
        out.push(finding);
        return;
    }
    if let Some((getter, usage, subject)) = decomposed_call(&tokens, &call, ctx) {
        let is_component = matches!(
            call.route,
            Some(NativeEvalId::UriQuery | NativeEvalId::RegexpMatch)
        );
        out.push(Finding {
            getter,
            usage,
            span: is_component.then_some(subject),
        });
    }
}

/// The expression `set name [expr {…}]` stores, with its offset. A handler
/// keeps the call as the stored word, since it proves no command's identity.
fn stored_expression<'s>(
    statement: &'s Statement,
    ctx: TraceCtx<'_>,
) -> Option<(Cow<'s, ExprNode>, Option<u32>, String)> {
    match statement {
        Statement::AssignExpr {
            expr,
            expr_base,
            command_binding,
            ..
        } => Some((
            Cow::Borrowed(expr),
            *expr_base,
            command_binding.as_ref()?.name.clone(),
        )),
        Statement::AssignValue { .. } => {
            let command = value_command(statement, ctx)?;
            let [head, WordExpr::BracedLiteral { text, source }] = command.words() else {
                return None;
            };
            let call = ctx.call(&command)?;
            let is_expression = call.resolve(ctx, |resolved| resolved.semantics.lowering_hook)
                == Some(Some(LoweringHookId::Expr));
            is_expression.then_some((
                Cow::Owned(ctx.parse_expression(text)?),
                source.span.start().checked_add(1),
                literal(head)?.to_owned(),
            ))
        }
        _ => None,
    }
}

/// `set name [expr {…}]` reads its operands before the store.
fn assigned_expression(
    statement: &Statement,
    versions: &SsaStatement,
    incoming: Incoming<'_>,
    ctx: TraceCtx<'_>,
) -> Vec<Finding> {
    let Some((expr, base, command)) = stored_expression(statement, ctx) else {
        return Vec::new();
    };
    let ctx = ctx.expression(base, statement.span());
    let is_plain_store = versions.may_defs.is_empty()
        && is_unmoved(ctx.evidence.cu, &command)
        && ctx
            .tokens()
            .is_some_and(|tokens| is_scalar_store(tokens, ctx));
    let incoming = is_plain_store.then_some(incoming);
    expression_findings(&expr, incoming.map(|_| &versions.uses), incoming, ctx)
}

/// The state before the statement at `index`, whose word effects a marker
/// ahead of it can hold.
fn before_statement(block: BlockId, contents: &SsaBlock, index: usize) -> Incoming<'_> {
    let point = ExistencePoint::Before(block, index);
    let marker = index
        .checked_sub(1)
        .filter(|&marker| word_effects_host(&contents.statements, marker) == Some(index));
    Incoming {
        point,
        effects: marker.map(|index| Marker {
            block,
            contents,
            index,
        }),
    }
}

/// Find IRULE3103 warnings: patterns where `*::uri` should be `*::path`
/// or `*::query`.
///
/// Dialect-gated: returns an empty vector unless `dialect` is
/// `"f5-irules"` / `"irules"`. Also no-ops when the registry has no
/// `*::uri` family (i.e. no `HTTP::path` / `HTTP::query` siblings).
#[must_use]
pub fn find_uri_split_suggestions(
    fu: &FunctionUnit,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<TaintWarning> {
    with_trace_context(fu, cu, registry, dialect, split_warnings).unwrap_or_default()
}

/// Run `read` over one function of an iRule, when the registry has the
/// `HTTP::uri` family.
fn with_trace_context<T>(
    fu: &FunctionUnit,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    read: impl FnOnce(TraceCtx<'_>) -> T,
) -> Option<T> {
    if !is_irules_dialect(dialect) {
        return None;
    }
    let families = uri_families(registry);
    if families.is_empty() {
        return None;
    }
    let (cfg, ssa) = (&fu.cfg, &fu.ssa);
    let evidence = Evidence::new(fu, cu);
    let def_sites = build_def_site_map(ssa);
    let phi_index = build_phi_index(fu);
    let constant = |key: ValueKey| match fu.sccp.values.get(&key)? {
        LatticeValue::Const(value) => tcl_analysis::value_transfer::const_text(value),
        _ => None,
    };
    Some(read(TraceCtx {
        cfg,
        registry,
        ssa,
        evidence: &evidence,
        point: None,
        expression_base: None,
        exact_operands: false,
        families: &families,
        def_sites: &def_sites,
        phi_index: &phi_index,
        config: cfg
            .facts
            .metadata_context
            .source_analysis_input()
            .map_or_else(
                || LexerConfig::for_profile(dialect),
                tcl_model::input::ResolvedAnalysisInput::lexer_config,
            ),
        constants: &constant,
        bigip_version: cu
            .ir_module
            .facts
            .retained_source_bindings
            .as_deref()
            .and_then(|bindings| bindings.analyser_source_settings())
            .and_then(|settings| settings.library_versions.bigip_version.as_deref()),
    }))
}

fn split_warnings(ctx: TraceCtx<'_>) -> Vec<TaintWarning> {
    let (cfg, ssa, families) = (ctx.cfg, ctx.ssa, ctx.families);
    let mut warnings: Vec<TaintWarning> = Vec::new();
    for block_id in &ctx.evidence.fu.sccp.executable_blocks {
        let (Some(block), Some(contents)) = (cfg.blocks.get(block_id), ssa.blocks.get(block_id))
        else {
            continue;
        };
        for (index, (statement, versions)) in block
            .statements
            .iter()
            .zip(&contents.statements)
            .enumerate()
        {
            let ctx = TraceCtx {
                point: Some((*block_id, index)),
                ..ctx
            };
            let mut found = Vec::new();
            statement_findings(statement, versions, ctx, &mut found);
            let incoming = before_statement(*block_id, contents, index);
            found.extend(assigned_expression(statement, versions, incoming, ctx));
            let span = statement.span();
            warnings.extend(found.iter().map(|found| found.warning(families, span)));
        }
        if let Some(Terminator::Branch {
            condition,
            span: Some(span),
            condition_base,
            ..
        }) = &block.terminator
        {
            let ctx = TraceCtx {
                point: Some((*block_id, usize::MAX)),
                ..ctx
            }
            .expression(*condition_base, *span);
            let incoming = cfg.condition_owners.get(span).and_then(|owner| {
                Incoming::before_condition(*block_id, contents, *span, owner.command)
            });
            let found =
                expression_findings(condition, Some(&contents.exit_versions), incoming, ctx);
            warnings.extend(found.iter().map(|found| found.warning(families, *span)));
        }
    }

    let mut seen: HashSet<(Span, String, String)> = HashSet::new();
    warnings.retain(|warning| {
        seen.insert((
            warning.span,
            warning.sink_command.clone(),
            warning.message.clone(),
        ))
    });
    warnings
}
