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

//! A path passed to a query extractor.
//!
//! `HTTP::path` never holds the query, so `URI::query [HTTP::path]` reads
//! nothing. A saved path needs more evidence than a direct getter: the value
//! must reach the read unchanged, which a command run earlier in the same
//! statement or expression could prevent.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use tcl_binding::command_binding::cfg::{BlockId, Terminator};
use tcl_binding::command_binding::ir::{
    CommandTokens, Procedure, ProcedureBodyKind, Statement, SyntheticMarker,
};
use tcl_binding::dynamic_names::{DynamicNameBarrier, statement_barrier, terminator_barrier};
use tcl_binding::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, evaluated_command_substitutions,
    expression_command_substitutions,
};
use tcl_expr::ast::ExprNode;
use tcl_lexer::Span;
use tcl_lowering::ssa::{SsaBlock, SsaStatement, Symbol, Version};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView as Fact, NativeEvalId};
use tcl_registry::{ByteArrayEffect, IntrinsicId, SemanticOperationId};
use tcl_source::words::WordExpr;
use tcl_syntax::naming::{is_absolute, key_segments};
use tcl_values::expr::{FoldPolicy, ReachedOperands, walk_reached_operands};

use super::messages::Use;
use super::{DiagnosticCall, Finding, Origin, TraceCtx, literal, trace_getter};
use crate::compilation_unit::{CompilationUnit, ExistencePoint, FunctionUnit};

/// Nested command substitutions read below one statement or operand.
const MAX_DEPTH: u32 = 8;

/// What the whole module proves about one function's names.
pub(super) struct Evidence<'a> {
    pub(super) fu: &'a FunctionUnit,
    pub(super) cu: &'a CompilationUnit,
    /// The path and query commands keep their registry meaning.
    pub(super) commands_unmoved: bool,
    observed: OnceCell<Option<HashSet<String>>>,
}

impl<'a> Evidence<'a> {
    pub(super) fn new(fu: &'a FunctionUnit, cu: &'a CompilationUnit) -> Self {
        let commands = ["HTTP::path", "HTTP::uri", "HTTP::query", "URI::query"];
        Self {
            fu,
            cu,
            commands_unmoved: commands.iter().all(|command| is_unmoved(cu, command)),
            observed: OnceCell::new(),
        }
    }

    fn procedure(&self) -> Option<&'a Procedure> {
        self.cu.original_procedure_for_body(self.fu.body_id?)
    }

    /// A procedure starts with only its parameters bound. A handler can
    /// inherit connection variables.
    fn starts_unbound(&self) -> bool {
        self.procedure().is_some_and(|procedure| {
            matches!(
                procedure.body_kind,
                ProcedureBodyKind::Named | ProcedureBodyKind::OriginalDeclaration
            )
        })
    }

    fn is_parameter(&self, name: &str) -> bool {
        self.procedure()
            .is_some_and(|procedure| procedure.params.iter().any(|param| param == name))
    }

    /// Names the function computes, read from the text of its commands. The
    /// caller proves separately that those commands keep their meaning, which
    /// an event body cannot prove for every command it runs.
    fn computed_names(&self, ctx: TraceCtx<'_>) -> DynamicNameBarrier {
        let callees = if self.calls_only_commands(ctx) {
            DynamicNameBarrier::default()
        } else {
            self.fu.cfg.facts.caller_frame_barrier_in(|_| true)
        };
        callees.union(written_barrier(self.fu, ctx))
    }

    /// Whether every call names a command of the registry that keeps its
    /// meaning, so no procedure can reach this frame.
    fn calls_only_commands(&self, ctx: TraceCtx<'_>) -> bool {
        let is_command = |head: &str| ctx.registry.get(head).is_some() && is_unmoved(self.cu, head);
        let nested = |substitutions: &EvaluatedCommandSubstitutions| {
            !substitutions.opaque
                && substitutions.all_commands().all(|words| {
                    words
                        .first()
                        .and_then(CommandWord::literal)
                        .is_some_and(is_command)
                })
        };
        self.fu.cfg.blocks.values().all(|block| {
            block.statements.iter().all(|statement| {
                let head = match statement {
                    Statement::Call { command, .. } | Statement::Barrier { command, .. }
                        if statement.synthetic_marker().is_none() =>
                    {
                        Some(command.as_str())
                    }
                    _ => None,
                };
                head.is_none_or(is_command)
                    && nested(&evaluated_command_substitutions(statement, ctx.registry))
            }) && match &block.terminator {
                Some(Terminator::Branch { condition, .. }) => nested(
                    &expression_command_substitutions(condition, ctx.registry, None),
                ),
                _ => true,
            }
        })
    }

    /// The names another frame or a trace can reach, or `None` when any name
    /// may be.
    fn observed_names(&self, ctx: TraceCtx<'_>) -> Option<&HashSet<String>> {
        self.observed
            .get_or_init(|| {
                let module = &self.cu.ir_module;
                if !self.computed_names(ctx).is_clear()
                    || self.fu.cfg.has_opaque_native_accesses()
                    || module.has_dynamic_variable_trace
                    || self.cu.command_mutations.changes_command_resolution()
                    || self
                        .fu
                        .cfg
                        .blocks
                        .values()
                        .flat_map(|block| &block.statements)
                        .any(tcl_lowering::ssa::is_unseen_call_marker)
                {
                    return None;
                }
                let context = self.fu.invocation_metadata_context(ctx.registry)?;
                let mut names = tcl_lowering::var_observability::
                    analyse_var_observability_with_metadata_context(
                        &self.fu.cfg,
                        ctx.registry,
                        Some(context),
                    )
                    .escaping_var_names();
                names.extend(
                    tcl_analysis::scope_aliases::scan_scope_aliases_with_metadata_context(
                        &self.fu.cfg,
                        ctx.registry,
                        Some(context),
                    ),
                );
                names.extend(module.traced_variables.iter().cloned());
                Some(names)
            })
            .as_ref()
    }

    pub(super) fn is_private(&self, name: &str, ctx: TraceCtx<'_>) -> bool {
        !name.contains([':', '('])
            && self
                .observed_names(ctx)
                .is_some_and(|names| !names.contains(name))
    }

    /// Whether nothing is known to reach `name` from outside its frame. For
    /// advice that needs no proof.
    pub(super) fn is_plain_local(&self, name: &str, ctx: TraceCtx<'_>) -> bool {
        !name.contains([':', '('])
            && self
                .observed_names(ctx)
                .is_none_or(|names| !names.contains(name))
    }
}

/// Names and scripts the commands written in `fu` compute.
pub(super) fn written_barrier(fu: &FunctionUnit, ctx: TraceCtx<'_>) -> DynamicNameBarrier {
    let declared = &fu.cfg.declared_frame_effects;
    let none = DynamicNameBarrier::default();
    fu.cfg.blocks.values().fold(none, |names, block| {
        let names = block.statements.iter().fold(names, |names, statement| {
            names.union(statement_barrier(
                statement,
                ctx.registry,
                declared,
                ctx.config,
            ))
        });
        match &block.terminator {
            Some(terminator) => names.union(terminator_barrier(
                terminator,
                ctx.registry,
                declared,
                ctx.config,
            )),
            None => names,
        }
    })
}

/// Whether `command` keeps its registry meaning in every body. A relative name
/// can also resolve in an enclosing namespace.
pub(super) fn is_unmoved(cu: &CompilationUnit, command: &str) -> bool {
    let written = key_segments(command);
    cu.command_mutations
        .observed_binding_is_the_builtin(command)
        && (is_absolute(command)
            || !cu
                .ir_module
                .procedures
                .values()
                .any(|procedure| key_segments(&procedure.qualified_name).ends_with(&written)))
}

pub(super) fn scalar_name<'w>(word: &'w WordExpr, ctx: TraceCtx<'_>) -> Option<&'w str> {
    let WordExpr::Variable { spelling, .. } = word else {
        return None;
    };
    tcl_analysis::value_shapes::whole_word_scalar_var_name(spelling, ctx.config)
}

/// The one variable `name` can be in this frame. A condition does not always
/// record the names it reads, but a private name means the same everywhere.
pub(super) fn private_symbol(name: &str, ctx: TraceCtx<'_>) -> Option<Symbol> {
    let is_private = ctx.evidence.is_private(name, ctx);
    is_private.then(|| named_symbol(name, ctx))?
}

/// The only variable of this frame with this name.
pub(super) fn named_symbol(name: &str, ctx: TraceCtx<'_>) -> Option<Symbol> {
    let mut named = ctx
        .ssa
        .variable_symbols()
        .filter(|&symbol| ctx.ssa.var_name(symbol) == name);
    named.next().filter(|_| named.next().is_none())
}

/// `[URI::query $saved ?parameter?]` or `[URI::query [HTTP::path] ?parameter?]`.
pub(super) fn path_query(
    call: &DiagnosticCall,
    ctx: TraceCtx<'_>,
    reads: Option<&HashMap<Symbol, Version>>,
) -> Option<Finding> {
    if !ctx.evidence.commands_unmoved || call.route != Some(NativeEvalId::UriQuery) {
        return None;
    }
    let (subject, usage) = match call.words.as_slice() {
        [subject] => (subject, Use::WholeQuery(call.command.clone())),
        [subject, _] => (subject, Use::Parameter(call.command.clone())),
        _ => return None,
    };
    let getter = match subject {
        WordExpr::CommandSubstitution { .. } => ctx.getter(subject, Origin::Path)?,
        WordExpr::Variable { .. } if call.words[1..].iter().all(|word| literal(word).is_some()) => {
            let read = ctx.source_view()?.read_word(subject);
            let symbol = read
                .map(|read| read.symbol)
                .or_else(|| private_symbol(scalar_name(subject, ctx)?, ctx))?;
            let version = *reads?.get(&symbol)?;
            trace_getter((symbol, version), ctx, Origin::Path)?.saved()
        }
        _ => return None,
    };
    Some(Finding {
        getter,
        usage,
        span: Some(subject.written_span()),
    })
}

/// A direct path getter in a query call whose other words are literal.
fn inline_path_query(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> Option<Finding> {
    let call = ctx.call(tokens)?;
    let literal_tail = call.words.get(1..)?.iter().all(|word| {
        matches!(
            word,
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
        )
    });
    if !literal_tail || !matches!(call.words.first()?, WordExpr::CommandSubstitution { .. }) {
        return None;
    }
    path_query(&call, ctx, None)
}

/// Path queries written in command substitutions below `tokens`, itself
/// excluded.
pub(super) fn nested_path_queries(
    tokens: &CommandTokens,
    ctx: TraceCtx<'_>,
    depth: u32,
    out: &mut Vec<Finding>,
) {
    let Some((WordExpr::Literal { .. }, arguments)) = tokens.words().split_first() else {
        return;
    };
    let may_not_run = |word: &WordExpr| {
        matches!(
            word,
            WordExpr::Expand { .. }
                | WordExpr::Opaque { .. }
                | WordExpr::Template {
                    rejected: Some(_),
                    ..
                }
        )
    };
    if depth >= MAX_DEPTH || !ctx.evidence.commands_unmoved || arguments.iter().any(may_not_run) {
        return;
    }
    for word in arguments {
        if let Some(child) = ctx.nested_command(word) {
            out.extend(inline_path_query(&child, ctx));
            nested_path_queries(&child, ctx, depth + 1, out);
        }
    }
}

/// Reads every operand must pass for a saved value to be the one read.
struct ReadOnly<'a, 'r> {
    ctx: TraceCtx<'a>,
    reads: &'r HashMap<Symbol, Version>,
    /// Set when the caller tracks which inline queries are reached.
    inline: Option<HashSet<Span>>,
    saved: Vec<Finding>,
}

impl ReadOnly<'_, '_> {
    /// `Some` proves the command writes nothing, traced to a saved path or not.
    fn query(&mut self, tokens: &CommandTokens, depth: u32) -> Option<()> {
        let call = self.ctx.call(tokens)?;
        if call.route != Some(NativeEvalId::UriQuery) {
            return self.wrapper(tokens, &call, depth);
        }
        if let Some(inline) = &mut self.inline
            && let Some(span) = inline_path_query(tokens, self.ctx).and_then(|found| found.span)
        {
            inline.insert(span);
            return Some(());
        }
        let (subject, parameters) = call.words.split_first()?;
        let name = scalar_name(subject, self.ctx)?;
        if parameters.len() > 1
            || parameters.iter().any(|word| literal(word).is_none())
            || !self.ctx.evidence.is_private(name, self.ctx)
        {
            return None;
        }
        self.saved
            .extend(path_query(&call, self.ctx, Some(self.reads)));
        Some(())
    }

    /// A list or string command that accepts any value, with at most one
    /// evaluated argument, so nothing can fail before the nested read.
    fn wrapper(&mut self, tokens: &CommandTokens, call: &DiagnosticCall, depth: u32) -> Option<()> {
        let head = literal(tokens.words().first()?)?;
        if depth >= MAX_DEPTH || !is_unmoved(self.ctx.evidence.cu, head) {
            return None;
        }
        let accepts_any_value = call.resolve(self.ctx, |resolved| {
            let semantics = &resolved.semantics;
            call.route == Some(NativeEvalId::ListOfArgs)
                || (call.words.len()
                    == semantics.argument_offset + usize::from(semantics.arity.min)
                    && (semantics.byte_array_effect == ByteArrayEffect::CaseFolds
                        || matches!(
                            semantics.operation,
                            SemanticOperationId::Intrinsic(
                                IntrinsicId::StringEqual | IntrinsicId::StringCompare
                            )
                        )))
        })?;
        if !accepts_any_value {
            return None;
        }
        let mut evaluated = None;
        for word in &call.words {
            match word {
                WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => {}
                WordExpr::CommandSubstitution { .. } if evaluated.is_none() => {
                    evaluated = Some(self.ctx.nested_command(word)?);
                }
                _ => return None,
            }
        }
        evaluated.map_or(Some(()), |child| self.query(&child, depth + 1))
    }
}

/// Saved paths read by a query inside a read-only string or list command.
pub(super) fn wrapped_saved_paths(
    tokens: &CommandTokens,
    ctx: TraceCtx<'_>,
    reads: &HashMap<Symbol, Version>,
) -> Vec<Finding> {
    let mut reader = ReadOnly {
        ctx,
        reads,
        inline: None,
        saved: Vec::new(),
    };
    if let Some(call) = ctx.call(tokens) {
        let _ = reader.wrapper(tokens, &call, 0);
    }
    reader.saved
}

/// Where a condition's incoming variable state stands: at a point, or before
/// the marker that records what its own substitutions write.
#[derive(Clone, Copy)]
pub(super) struct Incoming<'a> {
    pub(super) point: ExistencePoint,
    pub(super) effects: Option<Marker<'a>>,
}

/// The marker at `index`, and the block that holds it.
#[derive(Clone, Copy)]
pub(super) struct Marker<'a> {
    pub(super) block: BlockId,
    pub(super) contents: &'a SsaBlock,
    pub(super) index: usize,
}

impl Marker<'_> {
    fn statement(&self) -> &SsaStatement {
        &self.contents.statements[self.index]
    }

    fn version_before(&self, symbol: Symbol) -> Option<Version> {
        let mut earlier = self.contents.statements[..self.index].iter().rev();
        self.statement()
            .uses
            .get(&symbol)
            .or_else(|| earlier.find_map(|stmt| stmt.defs.get(&symbol)))
            .or_else(|| self.contents.entry_versions.get(&symbol))
            .copied()
    }
}

impl<'a> Incoming<'a> {
    pub(super) const fn at(point: ExistencePoint) -> Self {
        Self {
            point,
            effects: None,
        }
    }

    /// The state before the condition of the command at `owner`.
    pub(super) fn before_condition(
        block: BlockId,
        contents: &'a SsaBlock,
        condition: Span,
        owner: Span,
    ) -> Option<Self> {
        let point = ExistencePoint::Exit(block);
        // A script at the global frame reaches none of this frame's names.
        let is_elsewhere = |stmt: &SsaStatement| {
            stmt.statement.synthetic_marker() == Some(SyntheticMarker::GlobalFrameScript)
        };
        let mut markers = contents.statements.iter().enumerate().filter(|(_, stmt)| {
            [condition, owner].contains(&stmt.statement.span())
                && stmt.statement.synthetic_marker().is_some()
                && !is_elsewhere(stmt)
        });
        let Some((index, marker)) = markers.next() else {
            return Some(Self::at(point));
        };
        (marker.statement.synthetic_marker() == Some(SyntheticMarker::Condition)
            && contents.statements[index + 1..].iter().all(is_elsewhere))
        .then_some(Self {
            point,
            effects: Some(Marker {
                block,
                contents,
                index,
            }),
        })
    }

    fn existence_point(self, symbol: Symbol) -> ExistencePoint {
        match self.effects {
            Some(marker) if marker.statement().defs.contains_key(&symbol) => {
                ExistencePoint::Before(marker.block, marker.index)
            }
            _ => self.point,
        }
    }

    pub(super) fn reads(self, versions: &HashMap<Symbol, Version>) -> HashMap<Symbol, Version> {
        let mut versions = versions.clone();
        if let Some(marker) = self.effects {
            for &symbol in marker.statement().defs.keys() {
                match marker.version_before(symbol) {
                    Some(version) => versions.insert(symbol, version),
                    None => versions.remove(&symbol),
                };
            }
        }
        versions
    }
}

/// What an expression whose reached operands write nothing reads.
#[derive(Default)]
pub(super) struct OrderedReads {
    pub(super) saved: Vec<Finding>,
    /// The inline queries reached before a read that must fail, when one is.
    pub(super) reachable: Option<HashSet<Span>>,
}

struct Operands<'a, 'r> {
    reader: ReadOnly<'a, 'r>,
    incoming: Option<Incoming<'a>>,
    is_read_only: bool,
    reads_unbound: bool,
}

impl ReachedOperands for Operands<'_, '_> {
    fn reached(&mut self, node: &ExprNode) -> bool {
        if !self.is_read_only {
            return false;
        }
        let ctx = self.reader.ctx;
        self.is_read_only = match node {
            ExprNode::Literal { .. } | ExprNode::Binary { .. } => true,
            ExprNode::String { text, .. } => tcl_expr::ast::fixed_string_operand(text).is_some(),
            ExprNode::Var { text, .. } => {
                let name = tcl_analysis::value_shapes::whole_word_scalar_var_name(text, ctx.config)
                    .filter(|name| ctx.evidence.is_private(name, ctx));
                let unbound = name.is_some_and(|name| self.is_unbound(name));
                self.reads_unbound |= unbound;
                if unbound {
                    return true;
                }
                name.is_some()
            }
            ExprNode::Command { text, start, end } => ctx
                .expression_command(text, *start, *end)
                .filter(|_| tcl_lexer::first_parse_cut(text, ctx.config).is_none())
                .and_then(|tokens| self.reader.query(&tokens, 0))
                .is_some(),
            _ => false,
        };
        false
    }
}

impl Operands<'_, '_> {
    fn is_unbound(&self, name: &str) -> bool {
        let ctx = self.reader.ctx;
        let Some(incoming) = self.incoming else {
            return false;
        };
        let Some(symbol) = private_symbol(name, ctx) else {
            // A private name with no variable at all is never assigned.
            let is_assigned = ctx.ssa.var_names().iter().any(|var| var == name);
            return !is_assigned && !ctx.evidence.is_parameter(name);
        };
        let fact = ctx
            .evidence
            .fu
            .existence(symbol, incoming.existence_point(symbol));
        if matches!(
            fact,
            Fact::Domain(DomainFact::Existence(Existence::Unbound))
        ) {
            return true;
        }
        // A script at the global frame leaves every name in doubt after it,
        // but it cannot bind a private one. Version 0 has no assignment.
        let unassigned = match self.reader.reads.get(&symbol) {
            Some(&version) => version == 0,
            None => incoming
                .effects
                .is_none_or(|marker| !marker.statement().defs.contains_key(&symbol)),
        };
        unassigned && !ctx.evidence.is_parameter(name)
    }
}

/// Read `expr` in evaluation order. `incoming` is the state it starts from,
/// for a frame whose unbound names are known.
pub(super) fn ordered_reads(
    expr: &ExprNode,
    versions: &HashMap<Symbol, Version>,
    incoming: Option<Incoming<'_>>,
    ctx: TraceCtx<'_>,
) -> OrderedReads {
    if !ctx.exact_operands
        || !ctx.evidence.commands_unmoved
        || !tcl_binding::word_subst::expr_has_command_subst(expr)
        || !uses_only_operators(expr, 0)
    {
        return OrderedReads::default();
    }
    let reads = incoming.map_or_else(|| versions.clone(), |incoming| incoming.reads(versions));
    let incoming = incoming.filter(|_| ctx.evidence.starts_unbound());
    let mut operands = Operands {
        reader: ReadOnly {
            ctx,
            reads: &reads,
            inline: incoming.map(|_| HashSet::new()),
            saved: Vec::new(),
        },
        incoming,
        is_read_only: true,
        reads_unbound: false,
    };
    walk_reached_operands(expr, FoldPolicy::from_registry(ctx.registry), &mut operands);
    if !operands.is_read_only {
        return OrderedReads::default();
    }
    OrderedReads {
        saved: operands.reader.saved,
        reachable: operands.reader.inline.filter(|_| operands.reads_unbound),
    }
}

/// A math function can run a procedure, and an unparsed expression anything.
pub(super) fn uses_only_operators(node: &ExprNode, depth: u32) -> bool {
    if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return false;
    }
    let nested = |node| uses_only_operators(node, depth + 1);
    match node {
        ExprNode::Binary { left, right, .. } => nested(left) && nested(right),
        ExprNode::Unary { operand, .. } => nested(operand),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => nested(condition) && nested(true_branch) && nested(false_branch),
        ExprNode::Call { .. } | ExprNode::Raw { .. } | ExprNode::CompiledWord { .. } => false,
        _ => true,
    }
}

/// Whether `tokens` is `set name value` with an unmoved `set` and a literal
/// scalar name.
pub(super) fn is_scalar_store(tokens: &CommandTokens, ctx: TraceCtx<'_>) -> bool {
    let [
        WordExpr::Literal { text: head, .. },
        WordExpr::Literal { text: name, .. },
        _,
    ] = tokens.words()
    else {
        return false;
    };
    !name.contains([':', '('])
        && is_unmoved(ctx.evidence.cu, head)
        && ctx
            .call(tokens)
            .and_then(|call| call.resolve(ctx, |resolved| resolved.semantics.lowering_hook))
            == Some(Some(LoweringHookId::Set))
}

/// Whether Tcl parses the whole statement, which it does before running any
/// substitution in it.
pub(super) fn parses_completely(
    statement: &Statement,
    tokens: &CommandTokens,
    ctx: TraceCtx<'_>,
) -> bool {
    let span = statement.span();
    let end = tokens
        .words()
        .last()
        .map_or(span.end(), |word| span.end().max(word.written_span().end()));
    ctx.source(Span::new(span.start(), end))
        .is_some_and(|text| tcl_lexer::first_parse_cut(text, ctx.config).is_none())
}
