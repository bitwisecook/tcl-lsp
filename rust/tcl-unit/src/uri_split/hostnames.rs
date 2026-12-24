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
//! Regular expressions that match a host value, for W316.
//!
//! A pattern's form alone rarely shows that it means a hostname, so the subject
//! has to be proven to hold one: a getter's result, case folded or trimmed, or
//! a variable that every path gives such a value.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use tcl_binding::command_binding::cfg::{BlockId, Terminator};
use tcl_binding::command_binding::ir::{CommandTokens, Statement};
use tcl_cmd_core::regex::RegexFlags;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_lexer::Span;
use tcl_lowering::ssa::{SsaBlock, Symbol, ValueKey, Version};
use tcl_registry::Traits;
use tcl_registry::byte_array_effect::ByteArrayEffect;
use tcl_registry::f5::IruleModule;
use tcl_registry::f5::dns_name::{DnsNameGetterValidity, dns_name_getter};
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::irules_response::reads_request_host;
use tcl_registry::value_transfer::NativeEvalId;
use tcl_source::words::WordExpr;
use tcl_values::expr::{FoldPolicy, ReachedOperands, walk_reached_operands};

use super::path_queries::{Incoming, is_unmoved, named_symbol, scalar_name, uses_only_operators};
use super::{
    DiagnosticCall, MAX_TRACE_STEPS, Origin, TraceCtx, literal, trace, value_command,
    with_trace_context,
};
use crate::compilation_unit::{CompilationUnit, FunctionUnit};

/// Case folding and trimming commands read around one getter.
const MAX_TRANSFORMS: u32 = 8;

/// The event whose `Host` value came from the client.
const REQUEST_EVENT: &str = "HTTP_REQUEST";

/// What a trace needs for an authority and for a host. Advice about a host does
/// not need proof that nothing else writes the variable.
const ORIGINS: [Origin; 2] = [Origin::Path, Origin::Uri];

/// What a matched value is known to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostValue {
    /// A hostname or address.
    Host,
    /// A raw `Host` header value, which can hold a port and a bracketed IPv6
    /// address.
    Authority,
}

/// A pattern matched against a host value.
#[derive(Clone, Copy)]
pub struct HostPattern {
    /// The written pattern with its delimiters, in the document.
    pub span: Span,
    /// The match's options.
    pub flags: RegexFlags,
    /// The subject.
    pub subject: HostValue,
}

/// The BIG-IP the iRule runs on, as far as the caller knows it.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostTarget<'a> {
    /// The release.
    pub release: Option<&'a str>,
    /// The module that owns the rule.
    pub module: Option<IruleModule>,
}

/// The literal patterns that `fu` matches against a proven host value.
#[must_use]
pub fn find_host_patterns(
    fu: &FunctionUnit,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    target: HostTarget<'_>,
) -> Vec<HostPattern> {
    let event = fu
        .body_id
        .and_then(|id| cu.ir_module.irules_event_bodies.get(&id))
        .map(|body| body.event());
    with_trace_context(fu, cu, registry, dialect, |ctx| {
        let mut finder = Finder {
            ctx,
            event,
            target,
            out: Vec::new(),
        };
        finder.function();
        finder.out
    })
    .unwrap_or_default()
}

/// Which definitions a trace may follow.
#[derive(Clone, Copy)]
struct Search<'a> {
    event: Option<&'a str>,
    target: HostTarget<'a>,
    want: HostValue,
    origin: Origin,
}

impl Search<'_> {
    /// Whether `word` holds the wanted value.
    fn word(self, word: &WordExpr, ctx: TraceCtx<'_>, steps: &Cell<u32>, depth: u32) -> bool {
        if word.sole_variable_substitution().is_some() {
            return ctx
                .source_view()
                .and_then(|view| view.read_word(word))
                .and_then(|read| Some((read.symbol, read.version?)))
                .is_some_and(|key| self.variable(key, ctx, steps, depth));
        }
        ctx.nested_command(word)
            .is_some_and(|tokens| self.command(&tokens, ctx, steps, depth))
    }

    fn variable(self, key: ValueKey, ctx: TraceCtx<'_>, steps: &Cell<u32>, depth: u32) -> bool {
        let leaf = |ctx: TraceCtx<'_>, _: &Statement, word: Option<&WordExpr>| {
            self.word(word?, ctx, steps, depth + 1).then_some(())
        };
        depth <= MAX_TRANSFORMS && trace(key, ctx, self.origin, &leaf, 0, steps).is_some()
    }

    fn command(
        self,
        tokens: &CommandTokens,
        ctx: TraceCtx<'_>,
        steps: &Cell<u32>,
        depth: u32,
    ) -> bool {
        if depth > MAX_TRANSFORMS {
            return false;
        }
        if self.is_dns_name(tokens, ctx) {
            return true;
        }
        let Some(call) = ctx
            .call(tokens)
            .filter(|call| is_unmoved(ctx.evidence.cu, &call.command))
        else {
            return false;
        };
        match transformed_operand(&call, ctx) {
            Some(operand) => self.word(operand, ctx, steps, depth + 1),
            None => self.getter(&call, ctx),
        }
    }

    fn getter(self, call: &DiagnosticCall, ctx: TraceCtx<'_>) -> bool {
        let args: Vec<_> = call
            .values
            .iter()
            .map(|value| value.as_registry_word().literal())
            .collect();
        let is_authority = ctx
            .registry
            .get(&call.command)
            .is_some_and(|spec| reads_request_host(spec, &args));
        if self.want == HostValue::Authority {
            return is_authority && self.event == Some(REQUEST_EVENT);
        }
        // value-transfer-ok: irreducible: which evaluator returns a host.
        let is_uri_host = call.route == Some(NativeEvalId::UriHost) && call.words.len() == 1;
        is_authority || is_uri_host
    }

    /// Read from the written words, because the registry does not describe
    /// `DNS::rrname`.
    fn is_dns_name(self, tokens: &CommandTokens, ctx: TraceCtx<'_>) -> bool {
        let Some(words) = tokens
            .words()
            .iter()
            .map(literal)
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let Some((command, args)) = words.split_first() else {
            return false;
        };
        let HostTarget { release, module } = self.target;
        self.want == HostValue::Host
            && is_unmoved(ctx.evidence.cu, command)
            && dns_name_getter(command, args, release, module, self.event)
                == DnsNameGetterValidity::Valid
    }
}

/// The operand of a one-operand case folding or default trimming command, which
/// keeps every separator of a host value.
fn transformed_operand<'c>(call: &'c DiagnosticCall, ctx: TraceCtx<'_>) -> Option<&'c WordExpr> {
    let [_, operand] = call.words.as_slice() else {
        return None;
    };
    let operation = call.values.first()?.as_registry_word().literal()?;
    let subcommand = ctx
        .registry
        .get(&call.command)?
        .resolve_subcommand(operation)?;
    let keeps_separators = subcommand.byte_array_effect == ByteArrayEffect::CaseFolds
        || subcommand.traits.contains(Traits::DEFAULT_WHITESPACE_TRIM);
    keeps_separators.then_some(operand)
}

/// The variable at the end of a word's transforms.
fn transformed_variable(word: &WordExpr, ctx: TraceCtx<'_>) -> Option<Symbol> {
    let mut word = word.clone();
    for _ in 0..=MAX_TRANSFORMS {
        if let Some(name) = scalar_name(&word, ctx) {
            return ctx
                .evidence
                .is_plain_local(name, ctx)
                .then(|| named_symbol(name, ctx))?;
        }
        let call = ctx.call(&ctx.nested_command(&word)?)?;
        if !is_unmoved(ctx.evidence.cu, &call.command) {
            return None;
        }
        word = transformed_operand(&call, ctx)?.clone();
    }
    None
}

/// A `regexp` call that reports whether a written pattern matched.
struct Match {
    pattern: Span,
    flags: RegexFlags,
    subject: WordExpr,
    captures: Vec<WordExpr>,
}

struct Finder<'a> {
    ctx: TraceCtx<'a>,
    event: Option<&'a str>,
    target: HostTarget<'a>,
    out: Vec<HostPattern>,
}

impl<'a> Finder<'a> {
    fn function(&mut self) {
        let ctx = self.ctx;
        for &block in &ctx.evidence.fu.sccp.executable_blocks {
            let (Some(code), Some(contents)) =
                (ctx.cfg.blocks.get(&block), ctx.ssa.blocks.get(&block))
            else {
                continue;
            };
            for (index, statement) in code.statements.iter().enumerate() {
                self.ctx.point = Some((block, index));
                self.statement(statement);
            }
            self.ctx.point = Some((block, usize::MAX));
            self.condition(code.terminator.as_ref(), block, contents);
            self.ctx = ctx;
        }
    }

    /// The strongest value `holds` proves.
    fn strongest(
        &self,
        origins: [Origin; 2],
        holds: impl Fn(Search<'_>, &Cell<u32>) -> bool,
    ) -> Option<HostValue> {
        [HostValue::Authority, HostValue::Host]
            .into_iter()
            .zip(origins)
            .find(|&(want, origin)| {
                let search = Search {
                    event: self.event,
                    target: self.target,
                    want,
                    origin,
                };
                holds(search, &Cell::new(MAX_TRACE_STEPS))
            })
            .map(|(want, _)| want)
    }

    fn record(&mut self, pattern: Span, flags: RegexFlags, subject: Option<HostValue>) {
        self.out.extend(subject.map(|subject| HostPattern {
            span: self.ctx.evidence.fu.abs_span(pattern),
            flags,
            subject,
        }));
    }

    fn statement(&mut self, statement: &Statement) {
        let ctx = self.ctx;
        let Some(tokens) = value_command(statement, ctx) else {
            return;
        };
        let Some(found) = regexp_match(&tokens, ctx) else {
            return;
        };
        let subject = self.strongest(ORIGINS, |search, steps| {
            search.word(&found.subject, ctx, steps, 0)
        });
        self.record(found.pattern, found.flags, subject);
    }

    fn condition(
        &mut self,
        terminator: Option<&Terminator>,
        block: BlockId,
        contents: &'a SsaBlock,
    ) {
        let Some(Terminator::Branch {
            condition,
            span: Some(span),
            condition_base,
            ..
        }) = terminator
        else {
            return;
        };
        self.ctx = self.ctx.expression(*condition_base, *span);
        let ctx = self.ctx;
        if !ctx.exact_operands {
            return;
        }
        let reparsed = match condition {
            ExprNode::Raw { text } => ctx.parse_expression(text),
            _ => None,
        };
        let condition = reparsed.as_ref().unwrap_or(condition);
        let mut reads = Reads::new(ctx);
        let policy = FoldPolicy::from_registry(ctx.registry);
        walk_reached_operands(condition, policy, &mut reads);
        for (left, right) in &reads.comparisons {
            self.comparison(left, right, reads.has_commands);
        }
        for found in &reads.direct {
            let subject = self.strongest(ORIGINS, |search, steps| {
                search.word(&found.subject, ctx, steps, 0)
            });
            self.record(found.pattern, found.flags, subject);
        }
        if !reads.is_known || !uses_only_operators(condition, 0) {
            return;
        }
        let incoming =
            ctx.cfg.condition_owners.get(span).and_then(|owner| {
                Incoming::before_condition(block, contents, *span, owner.command)
            });
        let Some(incoming) =
            incoming.filter(|incoming| reads.written.is_empty() || incoming.effects.is_some())
        else {
            return;
        };
        let versions = incoming.reads(&contents.exit_versions);
        for (symbol, found) in &reads.saved {
            self.saved(*symbol, found, &versions);
        }
    }

    fn saved(&mut self, symbol: Symbol, found: &Match, versions: &HashMap<Symbol, Version>) {
        let ctx = self.ctx;
        let subject = versions.get(&symbol).and_then(|&version| {
            self.strongest(ORIGINS, |search, steps| {
                search.variable((symbol, version), ctx, steps, 0)
            })
        });
        self.record(found.pattern, found.flags, subject);
    }

    /// `subject matches_regex pattern`. A command in the same condition could
    /// change a variable first.
    fn comparison(&mut self, subject: &ExprNode, pattern: &ExprNode, has_commands: bool) {
        let ctx = self.ctx;
        let ExprNode::String { start, end, .. } = pattern else {
            return;
        };
        let Some(pattern) = ctx.operand_span(*start, *end) else {
            return;
        };
        let subject = match subject {
            ExprNode::Command { text, start, end } => {
                let Some(tokens) = ctx.expression_command(text, *start, *end) else {
                    return;
                };
                self.strongest(ORIGINS, |search, steps| {
                    search.command(&tokens, ctx, steps, 0)
                })
            }
            ExprNode::Var { .. } if !has_commands => {
                let key = ctx
                    .source_view()
                    .and_then(|view| view.read_expression_variable(subject, ctx.expression_base))
                    .and_then(|read| Some((read.symbol, read.version?)));
                let Some(key) = key else { return };
                self.strongest(ORIGINS, |search, steps| search.variable(key, ctx, steps, 0))
            }
            _ => return,
        };
        self.record(pattern, RegexFlags::default(), subject);
    }
}

fn regexp_match(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> Option<Match> {
    let call = ctx.call(tokens)?;
    // value-transfer-ok: irreducible: which evaluator matches a pattern.
    if call.route != Some(NativeEvalId::RegexpMatch) || !is_unmoved(ctx.evidence.cu, &call.command)
    {
        return None;
    }
    let (index, flags) = call.pattern_from_start(ctx)?;
    let pattern = call.words.get(index)?;
    if pattern.sole_variable_substitution().is_some() {
        return None;
    }
    Some(Match {
        pattern: delimited_span(pattern, ctx)?,
        flags,
        subject: call.words.get(index + 1)?.clone(),
        captures: call.words[index + 2..].to_vec(),
    })
}

/// The written word with its delimiters. A word's own span can leave out the
/// closing one.
fn delimited_span(word: &WordExpr, ctx: TraceCtx<'_>) -> Option<Span> {
    let span = word.written_span();
    let written = ctx.source(span)?;
    let with_next = Span::new(span.start(), span.end().checked_add(1)?);
    let is_closed = match written.as_bytes().first()? {
        b'{' => tcl_syntax::word_rules::whole_braced_word(written).is_some(),
        b'"' => written.len() > 1 && written.ends_with('"'),
        _ => true,
    };
    if is_closed {
        return Some(span);
    }
    ctx.source(with_next)
        .is_some_and(|text| text.ends_with(['}', '"']))
        .then_some(with_next)
}

/// What a condition matches, and whether each of its operands is known to write
/// nothing but the names in `written`.
struct Reads<'a> {
    ctx: TraceCtx<'a>,
    comparisons: Vec<(ExprNode, ExprNode)>,
    has_commands: bool,
    /// Matches whose subject no variable supplies.
    direct: Vec<Match>,
    /// Matches of a variable that holds its value from before the condition.
    saved: Vec<(Symbol, Match)>,
    is_known: bool,
    written: HashSet<String>,
    /// The names written on the path to the current operand.
    reaching: HashSet<String>,
    ternaries: Vec<Arms>,
}

struct Arms {
    incoming: HashSet<String>,
    /// What the true arm leaves written, when it returns.
    true_arm: Option<HashSet<String>>,
}

impl<'a> Reads<'a> {
    fn new(ctx: TraceCtx<'a>) -> Self {
        Self {
            ctx,
            comparisons: Vec::new(),
            has_commands: false,
            direct: Vec::new(),
            saved: Vec::new(),
            is_known: true,
            written: HashSet::new(),
            reaching: HashSet::new(),
            ternaries: Vec::new(),
        }
    }

    fn write(&mut self, word: &WordExpr) -> Option<()> {
        let name = literal(word).filter(|name| {
            name.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                && self.ctx.evidence.is_plain_local(name, self.ctx)
        })?;
        self.reaching.insert(name.to_owned());
        self.written.insert(name.to_owned());
        Some(())
    }

    /// Read a match or a literal store. `None` when the command may do more.
    fn command(&mut self, tokens: &CommandTokens) -> Option<()> {
        let ctx = self.ctx;
        if let Some(found) = regexp_match(tokens, ctx) {
            // The subject is read before a match variable is written.
            let symbol = transformed_variable(&found.subject, ctx);
            let is_unwritten =
                symbol.is_some_and(|symbol| !self.reaching.contains(ctx.ssa.var_name(symbol)));
            let is_known = symbol.is_some() || reads_no_variable(&found.subject);
            for capture in &found.captures {
                self.write(capture)?;
            }
            match symbol {
                Some(symbol) if is_unwritten => self.saved.push((symbol, found)),
                Some(_) => {}
                None => self.direct.push(found),
            }
            return is_known.then_some(());
        }
        let call = ctx.call(tokens)?;
        let is_store = is_unmoved(ctx.evidence.cu, &call.command)
            && call.resolve(ctx, |resolved| resolved.semantics.lowering_hook)
                == Some(Some(LoweringHookId::Set));
        match call.words.as_slice() {
            [name, value] if is_store && literal(value).is_some() => self.write(name),
            _ => None,
        }
    }
}

fn reads_no_variable(word: &WordExpr) -> bool {
    matches!(word, WordExpr::CommandSubstitution { spelling, .. } if !spelling.contains('$'))
}

impl ReachedOperands for Reads<'_> {
    fn reached(&mut self, node: &ExprNode) -> bool {
        let ctx = self.ctx;
        let is_known = match node {
            ExprNode::Binary { op, left, right } => {
                if *op == BinOp::MatchesRegex {
                    self.comparisons
                        .push((left.as_ref().clone(), right.as_ref().clone()));
                }
                true
            }
            ExprNode::Command { text, start, end } => {
                self.has_commands = true;
                ctx.expression_command(text, *start, *end)
                    .and_then(|tokens| self.command(&tokens))
                    .is_some()
            }
            ExprNode::Literal { .. } => true,
            ExprNode::Var { text, .. } => {
                tcl_analysis::value_shapes::whole_word_scalar_var_name(text, ctx.config)
                    .is_some_and(|name| ctx.evidence.is_plain_local(name, ctx))
            }
            ExprNode::String { text, .. } => tcl_expr::ast::fixed_string_operand(text).is_some(),
            _ => false,
        };
        self.is_known &= is_known;
        false
    }

    fn fork(&mut self) {
        self.ternaries.push(Arms {
            incoming: self.reaching.clone(),
            true_arm: None,
        });
    }

    fn alternate(&mut self, completes: bool) {
        if let Some(arms) = self.ternaries.last_mut() {
            let written = std::mem::replace(&mut self.reaching, arms.incoming.clone());
            arms.true_arm = completes.then_some(written);
        }
    }

    fn merge(&mut self, completes: bool) {
        let Some(arms) = self.ternaries.pop() else {
            return;
        };
        if completes {
            self.reaching.extend(arms.true_arm.into_iter().flatten());
        } else {
            // Another operand can still run after both arms fail, by a path
            // that skips them.
            self.reaching = arms.true_arm.unwrap_or(arms.incoming);
        }
    }
}
