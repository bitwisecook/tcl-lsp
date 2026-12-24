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

//! O104 / O130 — write-only build-chain folding.
//!
//! Collapses a run of consecutive static writes to one variable into a
//! single `set`:
//!
//! ```tcl
//! set s ""        ;# →  set s "foobar"
//! append s foo
//! append s bar
//! ```
//! ```tcl
//! set l {}        ;# →  set l {a b c}
//! lappend l a
//! lappend l b c
//! ```
//!
//! `O104` folds string-concat (`append`) chains; `O130` folds list
//! (`lappend`) chains. The fold emits a `set` rewrite over the *last*
//! write and a paired deletion over each earlier one, all sharing one
//! group so they apply atomically.
//!
//! A chain may also anchor at an `append` / `lappend` whose own target the
//! existence rung proves `Unbound` immediately before it: the release
//! rule creates the cell in every release for both
//! commands, so the absent start folds through the value at the last write
//! exactly as an explicit `set var ""` would —
//! `lappend l a; lappend l b` folds to `set l {a b}`.
//!
//! ## Soundness gates
//!
//! - The writes must be **strictly consecutive** — no statement runs
//!   between them, so no intermediate value can be observed (the
//!   `var_observability` flow-sensitive read check is
//!   subsumed: a read between writes would be a non-write statement and
//!   ends the run).
//! - Every value word must be a static literal (`Esc`/`Str` single-token
//!   word), or a `$var` word the function's lattice proves constant at that
//!   statement — the chain then folds through the lattice value (`set s
//!   hello; set p again; append s $p` folds to `helloagain`); a `[cmd]`
//!   operand or an unproven `$var` ends the run.
//! - Which call extends the string and which the list is the registry's
//!   declaration — the resolved cell update — not a command's spelling.
//! - The variable must not **escape** (be aliased via
//!   `global`/`upvar`/`variable` or be under a `trace`) and must not be a
//!   cross-event iRules state variable — folding would drop a trace
//!   callback or a value a later scope / event observes.
//!
//! These gates make the fold conservative (it can miss a chain a
//! flow-sensitive pass would fold) but never unsound.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_lexer::TokenType;
use tcl_registry::native_lowering::CellUpdate;
use tcl_registry::{CommandRegistry, SemanticOperationId, hooks::LoweringHookId};

use super::StoreObservers;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::{Script, Statement};
use crate::naming::normalise_var_name;
use crate::ssa::SsaStatement;

use super::helpers::literals::render_static_string_word;
use super::helpers::spans::{full_rewrite_span, statement_delete_rewrite_range};
use super::propagation::is_value_safe_bare_word;
use super::{Optimisation, PassContext};

/// Run the chain-fold pass over the whole compilation unit.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    // A dynamic variable-trace target (`trace add variable $n …`) means
    // *every* name is potentially traced, so no intermediate write is
    // provably unobserved anywhere in the module.
    if cu.ir_module.has_dynamic_variable_trace {
        return;
    }
    let mut cross = ctx.cross_event_vars.clone();
    // The whole-module trace fact stores the canonical (`::`-stripped)
    // spelling, so it also protects a chain whose target is spelled
    // unqualified while the trace names `::var` — the same
    // fact SCCP and O102 already consult.
    cross.extend(cu.ir_module.traced_variables.iter().cloned());
    // `ctx.registry` is always set by the `optimise*` entry points; a bare
    // hand-built `PassContext` (some pass-level unit tests) leaves it
    // `None`, so fall back to a default-dialect registry rather than
    // panic — `trace`'s `ESTABLISHES_VARIABLE_TRACE` grammar is core Tcl,
    // present in every dialect's registry.
    let registry: &CommandRegistry = ctx
        .registry
        .unwrap_or_else(|| tcl_registry::default_registry());
    // The pass mutates `ctx` as it folds, so the trust fact it reads is the
    // module's, taken once.
    let mutations = ctx.command_mutations.clone();
    let trust = ChainHeadTrust::of(&mutations, registry);
    if !cu.top_level.dynamic_barrier_blocks_value_motion() {
        let observers = StoreObservers::of(&cu.top_level, registry, Some(&ctx.interproc));
        let lattice = FunctionLattice::of(&cu.top_level);
        let chains = Chains {
            registry,
            trust,
            lattice: &lattice,
            protected: &cross,
            observers: Some(&observers),
        };
        fold_script(ctx, &cu.ir_module.top_level, chains, 0);
    }
    for (qname, proc) in &cu.ir_module.procedures {
        let fu = cu.procedures.get(qname);
        // A computed variable name (`set $name …`) can write the accumulator
        // mid-chain under a spelling `classify_write` cannot see, so the
        // whole function abstains.
        if fu.is_some_and(FunctionUnit::dynamic_barrier_blocks_value_motion) {
            continue;
        }
        let observers = fu.map(|fu| StoreObservers::of(fu, registry, Some(&ctx.interproc)));
        let lattice = fu.map_or_default(FunctionLattice::of);
        let chains = Chains {
            registry,
            trust,
            lattice: &lattice,
            protected: &cross,
            observers: observers.as_ref(),
        };
        fold_script(ctx, &proc.body, chains, 0);
    }
}

/// What one function's chains fold under: the registry that says which
/// call is a cell update, the module's trust in each head, the function's
/// lattice for a `$var` value word, the module's variables no chain may
/// touch, and who else observes the function's stores.
#[derive(Clone, Copy)]
struct Chains<'a> {
    registry: &'a CommandRegistry,
    trust: ChainHeadTrust<'a>,
    lattice: &'a FunctionLattice<'a>,
    protected: &'a HashSet<String>,
    observers: Option<&'a StoreObservers<'a>>,
}

impl Chains<'_> {
    /// Whether a store to `var` at `stmt`, other than the chain's last, may
    /// be observed: the module protects the name, another frame or name of
    /// the cell reaches it, or a write trace code the module cannot see added
    /// fires on it.
    fn observed(&self, var: &str, stmt: &Statement) -> bool {
        self.protected.contains(var)
            || self.protected.contains(var.trim_start_matches("::"))
            || self.observers.is_some_and(|observers| {
                observers.names().observes(var)
                    || self.lattice.position(stmt.span()).map_or_else(
                        || observers.unseen_may_run(),
                        |(block, index)| observers.traced_unseen_before(block, index),
                    )
            })
    }
}

/// A function's SSA statements by span, with where each sits, over its
/// shared lattice, so a `$var` value word resolves to the constant the
/// lattice proves at that statement.
#[derive(Default)]
struct FunctionLattice<'a> {
    unit: Option<&'a FunctionUnit>,
    statements: HashMap<(u32, u32), LocatedStatement<'a>>,
}

/// One SSA statement and its place in the function: its block and its
/// index there.
#[derive(Clone, Copy)]
struct LocatedStatement<'a> {
    block: crate::cfg::BlockId,
    index: usize,
    statement: &'a SsaStatement,
}

impl<'a> FunctionLattice<'a> {
    fn of(unit: &'a FunctionUnit) -> Self {
        // A synthetic call the CFG builder emitted beside a host statement
        // shares the host's span; the host is the statement the chain reads.
        let statements = unit
            .ssa
            .blocks
            .iter()
            .flat_map(|(&block, ssa_block)| {
                ssa_block
                    .statements
                    .iter()
                    .enumerate()
                    .map(move |(index, statement)| LocatedStatement {
                        block,
                        index,
                        statement,
                    })
            })
            .filter(|located| {
                !matches!(
                    &located.statement.statement,
                    Statement::Call { tokens: Some(tokens), .. } if tokens.synthetic.is_some()
                )
            })
            .map(|located| {
                let span = located.statement.statement.span();
                ((span.start(), span.end()), located)
            })
            .collect();
        Self {
            unit: Some(unit),
            statements,
        }
    }

    /// The block and index of the statement spanning `span`.
    fn position(&self, span: tcl_lexer::Span) -> Option<(crate::cfg::BlockId, usize)> {
        self.statements
            .get(&(span.start(), span.end()))
            .map(|located| (located.block, located.index))
    }

    /// The constant `name` holds at the statement spanning `span`, when
    /// the lattice proves one.
    fn constant_at(&self, span: tcl_lexer::Span, name: &str) -> Option<String> {
        let unit = self.unit?;
        let stmt = self.statements.get(&(span.start(), span.end()))?.statement;
        // A byte array a route constructed is never written into the folded
        // string ([`crate::sccp::SccpResult::materialises`]).
        let symbol = unit.ssa.var_symbol(name)?;
        let version = *stmt.uses.get(&symbol)?;
        if !unit.sccp.materialises((symbol, version)) {
            return None;
        }
        crate::value_transfer::lattice_const_text(name, &stmt.uses, &unit.sccp.values, &unit.ssa)
    }

    /// The existence fact `name`'s place holds where the statement
    /// spanning `span` reads it — the state its own read-modify-write
    /// observes (`incr` / `append` / `lappend` all read their target's
    /// existence before they write it), after every clobber since the
    /// version's definition (a non-lowered `switch` arm's clobber reaches
    /// the statement, not the version) — or
    /// `None` when the run computed none.
    fn existence_at_statement(
        &self,
        span: tcl_lexer::Span,
        name: &str,
    ) -> Option<tcl_registry::value_transfer::Existence> {
        let unit = self.unit?;
        let located = self.statements.get(&(span.start(), span.end()))?;
        let symbol = unit.ssa.var_symbol(name)?;
        unit.sccp
            .existence_before(located.block, located.index, symbol)
    }
}

/// Fold chains in `script`, then recurse into control-flow bodies (a
/// chain never crosses a control-flow boundary, so each body is folded
/// independently). `depth` is the nesting level of `script` — see
/// [`super::MAX_OPTIMISER_WALK_DEPTH`].
fn fold_script(ctx: &mut PassContext<'_>, script: &Script, chains: Chains<'_>, depth: u32) {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return;
    }
    let stmts = &script.statements;
    let mut i = 0;
    while i < stmts.len() {
        if let Some(consumed) = try_fold_chain_at(ctx, stmts, i, chains) {
            i += consumed;
        } else {
            i += 1;
        }
    }
    for stmt in stmts {
        match stmt {
            Statement::If {
                clauses, else_body, ..
            } => {
                for c in clauses {
                    fold_script(ctx, &c.body, chains, depth + 1);
                }
                if let Some(b) = else_body {
                    fold_script(ctx, b, chains, depth + 1);
                }
            }
            Statement::For {
                init, next, body, ..
            } => {
                fold_script(ctx, init, chains, depth + 1);
                fold_script(ctx, next, chains, depth + 1);
                fold_script(ctx, body, chains, depth + 1);
            }
            Statement::While { body, .. }
            | Statement::Catch { body, .. }
            | Statement::Foreach { body, .. } => fold_script(ctx, body, chains, depth + 1),
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                fold_script(ctx, body, chains, depth + 1);
                for h in handlers {
                    fold_script(ctx, &h.body, chains, depth + 1);
                }
                if let Some(fb) = finally_body {
                    fold_script(ctx, fb, chains, depth + 1);
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                for a in arms {
                    if let Some(b) = &a.body {
                        fold_script(ctx, b, chains, depth + 1);
                    }
                }
                if let Some(b) = default_body {
                    fold_script(ctx, b, chains, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// A single static write to a variable.
enum Write {
    /// `set var <static>` — establishes the chain's initial value.
    Set { var: String, value: String },
    /// `append var <static>…` — string-concat extension.
    Append {
        var: String,
        word: String,
        pieces: Vec<String>,
    },
    /// `lappend var <static>…` — list extension.
    Lappend {
        var: String,
        word: String,
        elements: Vec<String>,
    },
}

/// The (normalised) target variable name of a classified write.
fn write_var(w: &Write) -> &str {
    match w {
        Write::Set { var, .. } | Write::Append { var, .. } | Write::Lappend { var, .. } => var,
    }
}

/// Whether a chain statement's head still denotes its registry builtin,
/// asked of the module's own observed bindings
/// ([`crate::command_binding::ModuleCommandMutations::observed_binding_is_the_builtin`]).
///
/// Each write [`classify_write`] recognises *is* its command's write
/// semantics, so it may only fold while the head still denotes that command.
/// With `proc append {varName args} {return ZZZ}` in scope, `append s foo`
/// calls that proc and never touches `s` — tclsh 8.6.18 / 9.0.4 return the
/// empty string for `set s ""; append s foo; append s bar; return $s`, where
/// the ungated fold answered `foobar`. Same defect family as #2164.
///
/// A call is asked about its own resolved head; a typed assignment keeps no
/// head, so it is asked about every registry spelling of the assignment
/// operation its lowering stands for. No command is named here.
///
/// Keyed on the **named-subject** half of the trust fact, not the whole of
/// [`crate::command_binding::ModuleCommandMutations::trusts`]. The hazard
/// this gate exists for is a shadowing `proc append` (or a rename or alias
/// onto the name), which is exactly what `observed_binding_is_the_builtin`
/// answers. `trusts` additionally folds in the `dynamic` unbounded top,
/// which a single unresolved command head anywhere in the module raises —
/// and that declined a legitimate `append` chain in
/// `samples/optimiser/input.tcl`, which shadows nothing. This pass had **no**
/// trust gate at all before, so under `dynamic` it folded unconditionally;
/// the named half is still strictly tighter than that. And the shared value
/// lattice — which feeds O100's rewrites — already uses the named half, so
/// gating this one harder would leave the two disagreeing about the same
/// question, which is the defect #2164 was about. The residual that leaves
/// under a computed rename is #2168, and it applies to both alike.
#[derive(Clone, Copy)]
struct ChainHeadTrust<'a> {
    mutations: &'a crate::command_binding::ModuleCommandMutations,
    /// Whether every command whose lowering yields a typed assignment still
    /// denotes its builtin.
    typed_assignment: bool,
}

impl<'a> ChainHeadTrust<'a> {
    fn of(
        mutations: &'a crate::command_binding::ModuleCommandMutations,
        registry: &CommandRegistry,
    ) -> Self {
        let typed_assignment = registry
            .command_names_for_semantic_operation(SemanticOperationId::StructuredLowering(
                LoweringHookId::Set,
            ))
            .all(|name| mutations.observed_binding_is_the_builtin(name));
        Self {
            mutations,
            typed_assignment,
        }
    }

    /// Whether the call head `head` still denotes its builtin.
    fn call(self, head: &str) -> bool {
        self.mutations.observed_binding_is_the_builtin(head)
    }
}

/// Classify `stmt` as a static write, or `None` for anything else
/// (dynamic operand, other command, control flow, or a head the module no
/// longer leaves denoting its builtin).
fn classify_write(stmt: &Statement, chains: Chains<'_>) -> Option<Write> {
    match stmt {
        Statement::AssignConst { name, value, .. } if chains.trust.typed_assignment => {
            Some(Write::Set {
                var: normalise_var_name(name).to_owned(),
                value: value.clone(),
            })
        }
        // `set s ""` / `set s foo` lower to `AssignValue`; only a static
        // single-token literal value (no command/var substitution) anchors
        // a foldable chain.
        Statement::AssignValue {
            name,
            value,
            value_needs_backsubst,
            tokens,
            ..
        } if chains.trust.typed_assignment => {
            if *value_needs_backsubst {
                return None;
            }
            let tokens = tokens.as_ref()?;
            let kind = tokens.argv_kinds.get(2)?;
            let single = tokens.single_token_word.get(2).copied()?;
            if !single || !matches!(kind, TokenType::Esc | TokenType::Str) {
                return None;
            }
            Some(Write::Set {
                var: normalise_var_name(name).to_owned(),
                value: value.clone(),
            })
        }
        // Which call extends the string and which the list is the
        // registry's declaration: the resolved cell update, on the chain's
        // shape (the variable first). A `set` anchors a chain only as the
        // typed assignments above.
        Statement::Call {
            span,
            command,
            canonical_command,
            args,
            tokens,
            ..
        } => {
            let tokens = tokens.as_ref()?;
            let head = canonical_command.as_deref().unwrap_or(command);
            if !chains.trust.call(head) {
                return None;
            }
            let (operation, target) =
                crate::value_transfer::resolved_cell_update(chains.registry, head, args)?;
            if target.0 != 0 {
                return None;
            }
            // Value words are argv index `vararg + 1 ..` (argv[0] is the
            // command, argv[1] is the variable).
            let var_word = args.first()?.clone();
            // The name is written again, from its value, and only a braced one
            // keeps the braces of the body around it balanced.
            let braced = tokens.argv_kinds.get(1) == Some(&TokenType::Str);
            if var_word.contains('\\') || (!braced && var_word.contains(['{', '}'])) {
                return None;
            }
            let var = normalise_var_name(&var_word).to_owned();
            let value_words = &args[1..];
            let mut values = Vec::with_capacity(value_words.len());
            for (j, val) in value_words.iter().enumerate() {
                let argv_idx = j + 2; // skip command + variable
                let kind = tokens.argv_kinds.get(argv_idx)?;
                let single = tokens.single_token_word.get(argv_idx).copied()?;
                if single && matches!(kind, TokenType::Esc | TokenType::Str) {
                    // A piece is its value, not its spelling: a bare or
                    // quoted piece that needs backslash substitution ends
                    // the run, as a `set` anchor that needs it does, and a
                    // braced piece's backslash-newlines collapse.
                    if *kind == TokenType::Esc && val.contains('\\') {
                        return None;
                    }
                    values.push(
                        tcl_syntax::word_rules::WordValueRules::of_profile(
                            chains.registry.profile(),
                        )
                        .collapse_braced_word(val)
                        .into_owned(),
                    );
                } else {
                    // A `$var` piece folds through the lattice value the
                    // function proves at this statement; any other word, or
                    // an unproven one, ends the run.
                    let name = crate::static_loops::simple_var_ref_with_config(
                        val,
                        tcl_lexer::LexerConfig::for_profile(chains.registry.profile()),
                    )?;
                    values.push(chains.lattice.constant_at(*span, &name)?);
                }
            }
            if values.is_empty() {
                return None;
            }
            match operation {
                CellUpdate::Append => Some(Write::Append {
                    var,
                    word: var_word,
                    pieces: values,
                }),
                CellUpdate::ListAppend => Some(Write::Lappend {
                    var,
                    word: var_word,
                    elements: values,
                }),
                CellUpdate::Increment => None,
            }
        }
        _ => None,
    }
}

/// The state a write chain starts from at `stmt`: the variable, its string
/// value, and its list elements once a `lappend` has read it as a list. A
/// chain anchors at a literal `set`, or at the absent cell's own first
/// write: the release rule creates the cell in every release for `append`
/// and `lappend` (§ *Existence*'s release table), so a place the existence
/// rung proves `Unbound` immediately before this statement starts the chain
/// exactly as an implicit `set var ""` would (the O104 / O130 row's "an
/// absent-start chain folds through the value at the last write").
fn chain_anchor(
    stmt: &Statement,
    chains: Chains<'_>,
) -> Option<(String, String, Option<Vec<String>>)> {
    let write = classify_write(stmt, chains)?;
    let absent = !matches!(write, Write::Set { .. })
        && chains
            .lattice
            .existence_at_statement(stmt.span(), write_var(&write))
            == Some(tcl_registry::value_transfer::Existence::Unbound);
    match write {
        Write::Set { var, value } => Some((var, value, None)),
        Write::Append { var, pieces, .. } if absent => Some((var, pieces.concat(), None)),
        Write::Lappend { var, elements, .. } if absent => {
            Some((var, String::new(), Some(elements)))
        }
        Write::Append { .. } | Write::Lappend { .. } => None,
    }
}

/// Attempt to fold a write-chain starting at `stmts[start]`. Returns the
/// number of statements consumed (the run length) when a fold fires, else
/// `None`.
fn try_fold_chain_at(
    ctx: &mut PassContext<'_>,
    stmts: &[Statement],
    start: usize,
    chains: Chains<'_>,
) -> Option<usize> {
    let (var, mut chain_value, mut elements) = chain_anchor(&stmts[start], chains)?;
    let mut writes = vec![start];
    let mut last_word: Option<String> = None;

    let mut j = start + 1;
    while j < stmts.len() {
        match classify_write(&stmts[j], chains) {
            Some(Write::Append {
                var: v,
                word,
                pieces,
            }) if v == var && elements.is_none() => {
                for p in pieces {
                    chain_value.push_str(&p);
                }
                last_word = Some(word);
                writes.push(j);
                j += 1;
            }
            Some(Write::Lappend {
                var: v,
                word,
                elements: els,
            }) if v == var => {
                if elements.is_none() {
                    // First lappend after the set — reinterpret the current
                    // string value as a list (bail if it is not one).
                    let rules = tcl_syntax::word_rules::WordValueRules::of_profile(ctx.dialect);
                    let Ok(base) = rules.split_list(&chain_value) else {
                        break;
                    };
                    elements = Some(base.into_iter().map(std::borrow::Cow::into_owned).collect());
                }
                if let Some(list) = elements.as_mut() {
                    list.extend(els);
                }
                last_word = Some(word);
                writes.push(j);
                j += 1;
            }
            // Precise-flow (O104/O130): a *static-literal* write to a
            // **different** variable cannot read or write the accumulator,
            // has no side effect, and is not a barrier (`classify_write`
            // only matches single-token `Esc`/`Str` value words with no
            // substitution), so the chain continues past it — the
            // interleaved statement stays in place and is not folded.
            Some(other) if write_var(&other) != var => {
                j += 1;
            }
            _ => break,
        }
    }

    // The whole-module traced-variable fact is stored `::`-stripped (see
    // `populate_variable_trace_facts`), so a `::`-qualified chain target is
    // checked under that canonical spelling too.
    if writes.len() < 2 || chains.observed(&var, &stmts[start]) {
        return None;
    }
    // `last_word` is always set: a run of ≥2 writes has at least one
    // append/lappend after the anchoring set.
    let var_word = last_word?;

    let (code, fold_msg, dead_msg, rendered) = if let Some(els) = &elements {
        (
            DiagCode::O130,
            "Fold write-only list build chain",
            "Remove dead intermediate list write",
            render_list_word(els, ctx.dialect)?,
        )
    } else {
        (
            DiagCode::O104,
            "Fold write-only string build chain",
            "Remove dead intermediate string write",
            render_static_string_word(&chain_value)?,
        )
    };

    // Braces, not escapes: a later pass finds the variable by the spelling of
    // its name. `classify_write` declines a name that braces cannot hold.
    let target = if is_value_safe_bare_word(&var_word) {
        var_word
    } else {
        format!("{{{var_word}}}")
    };

    let source = ctx.source;
    let group = ctx.alloc_group();

    let last = *writes.last().unwrap();
    let last_span = full_rewrite_span(source, stmts[last].span());
    let mut fold = Optimisation::new(
        code,
        fold_msg,
        last_span,
        format!("set {target} {rendered}"),
    );
    fold.group = Some(group);
    ctx.report(fold);

    for &w in &writes[..writes.len() - 1] {
        let full = full_rewrite_span(source, stmts[w].span());
        let next_start = stmts.get(w + 1).map(|s| s.span().start() as usize);
        let del_span = statement_delete_rewrite_range(source, full, next_start);
        let mut del = Optimisation::new(code, dead_msg, del_span, "");
        del.group = Some(group);
        ctx.report(del);
    }

    Some(writes.len())
}

/// Render `elements` as the single `set` value-word that recreates the
/// list the target builds — join into its canonical list, then quote that
/// as one word — or `None` where the rendering is release-dependent (a
/// first element that starts with `#`, under a profile naming no release).
/// Under 8.4 `lappend l # b` builds `# b`, so the word is `{# b}`; from 8.5
/// it builds `{#} b`.
fn render_list_word(
    elements: &[String],
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<String> {
    let list = tcl_registry::value_transfer::TargetSemantics::of(dialect).render_list(elements)?;
    Some(tcl_syntax::list::list_element(&list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interprocedural::InterproceduralAnalysis;
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn run_pass(source: &str) -> Vec<Optimisation> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// Apply every grouped O104/O130 rewrite to `source` (reverse offset
    /// order so earlier edits don't shift later spans) and return the
    /// rewritten text.
    fn apply(source: &str) -> String {
        let mut opts: Vec<Optimisation> = run_pass(source)
            .into_iter()
            .filter(|o| o.code == DiagCode::O104 || o.code == DiagCode::O130)
            .collect();
        opts.sort_by_key(|o| std::cmp::Reverse(o.span.start()));
        let mut out = source.to_owned();
        for o in opts {
            out.replace_range(
                o.span.start() as usize..o.span.end() as usize,
                &o.replacement,
            );
        }
        out
    }

    /// `fold_script` recurses once per
    /// nested `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch` body,
    /// so it needs a depth cap of its own. Transitively bounded
    /// to `MAX_LOWER_NEST_DEPTH` (256) by the lowering pass today, so this
    /// is defence-in-depth / consistency with every other full-tree walker
    /// in this crate, not a currently-reproducible crash. 1000 levels of
    /// source nesting is comfortably past this new cap; the assertion is
    /// that `run_pass` returns at all, not what it returns. Spawns its own
    /// big-stack thread since the lexer/CST/segmenter stages upstream of
    /// the lowering cap still walk the full un-truncated source nesting
    /// before that cap trims it — same rationale as
    /// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
    #[test]
    fn deeply_nested_if_survives_fold_script() {
        const DEPTH: usize = 1000;
        const STACK_SIZE: usize = 64 * 1024 * 1024;
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("set s \"\"\nappend s foo\nappend s bar\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let _ = run_pass(&src);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn string_chain_folds_to_single_set() {
        let opts = run_pass("set s \"\"\nappend s foo\nappend s bar");
        let fold = opts
            .iter()
            .find(|o| o.code == DiagCode::O104 && o.replacement.starts_with("set"))
            .expect("expected an O104 fold");
        assert_eq!(fold.replacement, "set s foobar");
        // One fold + two deletions, all in one group.
        let o104: Vec<_> = opts.iter().filter(|o| o.code == DiagCode::O104).collect();
        assert_eq!(o104.len(), 3);
        let groups: HashSet<_> = o104.iter().filter_map(|o| o.group).collect();
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn string_chain_rewrite_applies_cleanly() {
        assert_eq!(
            apply("set s \"\"\nappend s foo\nappend s bar"),
            "set s foobar"
        );
        assert_eq!(
            apply("set s start\nappend s _mid\nappend s _end"),
            "set s start_mid_end",
        );
    }

    #[test]
    fn chain_continues_past_interleaved_literal_set() {
        // `set t 1` writes a *different* variable with a static literal, so
        // the build chain folds across it (precise-flow); the interleaved
        // statement stays in place.
        assert_eq!(
            apply("set s \"\"\nset t 1\nappend s foo\nappend s bar"),
            "set t 1\nset s foobar",
        );
    }

    #[test]
    fn chain_breaks_on_interleaved_dynamic_statement() {
        // A `puts $s` reads the accumulator — `classify_write` returns
        // None for it, so the chain must NOT fold across it (only the
        // trailing two appends, which is a fresh sub-chain of length < 2).
        let opts = run_pass("set s \"\"\nputs $s\nappend s foo\nappend s bar");
        let fold = opts
            .iter()
            .find(|o| o.code == DiagCode::O104 && o.replacement.starts_with("set s"));
        // The `set s ""; puts $s` prefix breaks; the two trailing appends
        // have no anchoring `set`, so no fold fires.
        assert!(
            fold.is_none(),
            "must not fold across a reader, got {opts:?}"
        );
    }

    #[test]
    fn list_chain_folds_with_lappend() {
        assert_eq!(
            apply("set l {}\nlappend l a\nlappend l b c"),
            "set l {a b c}"
        );
    }

    #[test]
    fn list_chain_quotes_spacey_elements() {
        // An element containing a space must be re-quoted as a list word.
        assert_eq!(
            apply("set l {}\nlappend l {a b}\nlappend l c"),
            "set l {{a b} c}"
        );
    }

    /// A `$var` piece the lattice proves constant folds through the value
    /// at that statement: the non-consecutive O104 chain, and its
    /// exact-value twin (#2052).
    #[test]
    fn var_piece_proven_by_the_lattice_folds_the_chain() {
        let out = apply("set s hello\nset p again\nappend s $p\nputs $s\n");
        assert_eq!(out, "set p again\nset s helloagain\nputs $s\n");
        let out = apply("set s hello\nset p { again}\nappend s $p\nputs $s\n");
        assert!(
            out.contains("hello again") && !out.contains("append"),
            "the leading space is kept: {out:?}"
        );
        let out = apply("set l {}\nset e {b c}\nlappend l a $e\nputs $l\n");
        assert_eq!(out, "set e {b c}\nset l {a {b c}}\nputs $l\n");
    }

    /// An unproven `$var` piece still ends the run.
    #[test]
    fn unproven_var_piece_ends_the_run() {
        let src = "set s hello\nappend s $p\nappend s x\nputs $s\n";
        let opts = run_pass(src);
        assert!(
            !opts.iter().any(|o| o.code == DiagCode::O104),
            "an unproven `$p` cannot be folded: {opts:?}"
        );
    }

    /// The write chain is classified by the resolved cell update, so the
    /// qualified spelling of the same command extends it too.
    /// [`run_pass`] under the module's own command-trust fact, as the
    /// optimiser entry points install it.
    fn run_pass_under_the_module_trust(source: &str) -> Vec<Optimisation> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.command_mutations.clone_from(&cu.command_mutations);
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// A typed assignment keeps no head of its own, so the chain asks every
    /// registry spelling of the assignment operation: with `proc set` in
    /// scope, `set s foo` never assigns (tclsh 8.4.20 – 9.1b0: the chain's
    /// `puts $s` prints `bar`, where the fold would store `foobar`). A
    /// shadowed call head declines the same way, and the controls fold.
    #[test]
    fn a_shadowed_head_anchors_or_extends_no_chain() {
        let chain = "set s foo\nappend s bar\nputs $s\n";
        let folds = |src: &str| {
            run_pass_under_the_module_trust(src)
                .iter()
                .any(|o| o.code == DiagCode::O104 || o.code == DiagCode::O130)
        };
        assert!(folds(chain), "the unshadowed chain folds");
        assert!(
            !folds(&format!("proc set {{args}} {{return ZZZ}}\n{chain}")),
            "a shadowed `set` anchors no chain"
        );
        assert!(
            !folds(&format!("proc append {{args}} {{return ZZZ}}\n{chain}")),
            "a shadowed `append` extends no chain"
        );
    }

    #[test]
    fn qualified_spelling_of_the_cell_update_extends_the_chain() {
        let out = apply("set s foo\n::append s bar\nputs $s\n");
        assert_eq!(out, "set s foobar\nputs $s\n");
    }

    #[test]
    fn single_write_does_not_fold() {
        let opts = run_pass("set s \"\"\nappend s foo");
        // set + one append = 2 writes → folds (the chain needs >= 2 writes).
        assert!(opts.iter().any(|o| o.code == DiagCode::O104));
        // But a lone set is not a chain.
        let opts = run_pass("set s foo");
        assert!(opts.iter().all(|o| o.code != DiagCode::O104));
    }

    #[test]
    fn dynamic_value_ends_the_run() {
        // `append s $x` is dynamic — the chain stops before it, and the
        // `set; append foo` prefix (2 writes) still folds.
        let opts = run_pass("set s \"\"\nappend s foo\nappend s $x");
        assert!(
            opts.iter()
                .any(|o| o.code == DiagCode::O104 && o.replacement == "set s foo")
        );
    }

    #[test]
    fn intervening_read_ends_the_run_but_folds_prefix() {
        // `puts $s` reads the accumulator, ending the run after `append s
        // foo`. The consecutive prefix still folds to `set s foo` (the same
        // value `puts` observes); the trailing `append s bar` is not folded
        // into it. Matches `finish_chain`-on-read behaviour.
        let opts = run_pass("set s \"\"\nappend s foo\nputs $s\nappend s bar");
        let folds: Vec<&str> = opts
            .iter()
            .filter(|o| o.code == DiagCode::O104 && o.replacement.starts_with("set"))
            .map(|o| o.replacement.as_str())
            .collect();
        assert_eq!(folds, ["set s foo"], "got {opts:?}");
    }

    #[test]
    fn escaping_global_var_not_folded() {
        // `s` is global — every write is visible to other scopes.
        let opts = run_pass("proc ::f {} { global s\nset s \"\"\nappend s foo\nappend s bar }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O104),
            "global var must not fold, got {opts:?}",
        );
    }

    #[test]
    fn cross_event_var_not_folded() {
        let src = "set s \"\"\nappend s foo\nappend s bar";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.cross_event_vars.insert("s".to_owned());
        run(&mut ctx, &cu);
        assert!(ctx.optimisations.iter().all(|o| o.code != DiagCode::O104));
    }

    #[test]
    fn folds_inside_proc_body() {
        assert_eq!(
            apply("proc ::f {} {\n    set s \"\"\n    append s a\n    append s b\n}"),
            "proc ::f {} {\n    set s ab\n}",
        );
    }

    /// A computed variable name between the writes can hit the
    /// accumulator under a spelling `classify_write` cannot see (`f acc`
    /// returns `zzz b` in tclsh; the fold's `a b` would be a miscompile), so
    /// the whole proc abstains from O104 / O130.
    #[test]
    fn dynamic_name_write_blocks_chain_fold() {
        let src = "proc ::f {name} { set acc {}; lappend acc a; set $name zzz; lappend acc b; return $acc }";
        let opts = run_pass(src);
        assert!(
            opts.iter()
                .all(|o| o.code != DiagCode::O130 && o.code != DiagCode::O104),
            "dynamic-name proc must not chain-fold, got {opts:?}",
        );
    }

    /// A write trace observes every intermediate store. The
    /// module fact records the trace target `::acc` canonically as `acc`, so
    /// the unqualified chain over `acc` must be protected too.
    #[test]
    fn traced_variable_blocks_chain_fold() {
        let src = "proc onw {a b c} { puts trace }\ntrace add variable ::acc write ::onw\nset acc {}\nlappend acc a\nlappend acc b";
        let opts = run_pass(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O130),
            "traced accumulator must not chain-fold, got {opts:?}",
        );
    }

    /// A dynamic trace target (`trace add variable $n …`)
    /// makes every name potentially traced, so no chain folds at all.
    #[test]
    fn dynamic_trace_target_blocks_chain_fold() {
        let src = "proc onw {a b c} { puts trace }\ntrace add variable $n write ::onw\nset acc {}\nlappend acc a\nlappend acc b";
        let opts = run_pass(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O130),
            "dynamic trace target must block every chain fold, got {opts:?}",
        );
    }
}
