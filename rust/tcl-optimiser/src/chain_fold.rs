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
//! The actual function metadata and typed selected operation own the source
//! recipe. A grouped rewrite requires every command of the chain, and the
//! setter it writes, to keep the binding and the traces the module gave it.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;
use tcl_registry::facts::FactView;

use tcl_lexer::LexerConfig;

use tcl_binding::command_binding::ir::{CommandTokens, Script, Statement};
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_lowering::var_observability::analyse_var_observability_with_metadata_context;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

use super::helpers::literals::render_static_string_word_in;
use super::helpers::spans::{original_statement_rewrite_span, statement_delete_rewrite_range};
use super::{Optimisation, PassContext};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;

/// Run the chain-fold pass over the whole compilation unit.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    // A dynamic variable-trace target (`trace add variable $n …`) means
    // *every* name is potentially traced, so no intermediate write is
    // provably unobserved anywhere in the module.
    if cu.ir_module.has_dynamic_variable_trace || cu.ir_module.has_dynamic_trace {
        return;
    }
    let mut cross = ctx.cross_event_vars.clone();
    // The whole-module trace fact stores the canonical (`::`-stripped)
    // spelling, so it also protects a chain whose target is spelled
    // unqualified while the trace names `::var` — the same
    // fact SCCP and O102 already consult.
    cross.extend(cu.ir_module.traced_variables.iter().cloned());
    let Some(registry) = ctx.registry else {
        return;
    };
    if ctx.source != cu.source
        || ctx.retained_metadata_context().is_none()
        || ctx.ir_module.is_none_or(|module| {
            module.source != cu.ir_module.source
                || module.source_metadata_input != cu.ir_module.source_metadata_input
                || module.lexer_config != cu.ir_module.lexer_config
        })
    {
        return;
    }
    fold_function(
        ctx,
        &cu.top_level,
        &cu.ir_module.top_level,
        &cross,
        registry,
        &cu.command_mutations,
    );
    for (qname, procedure) in &cu.ir_module.procedures {
        let Some(function) = cu.procedures.get(qname) else {
            continue;
        };
        fold_function(
            ctx,
            function,
            &procedure.body,
            &cross,
            registry,
            &cu.command_mutations,
        );
    }
}

/// A function's SSA statements by span, with where each sits, over its
/// shared lattice, so a `$var` value word resolves to the constant the
/// lattice proves at that statement.
#[derive(Default)]
struct FunctionLattice<'a> {
    unit: Option<&'a FunctionUnit>,
    statements: HashMap<(u32, u32), Option<LocatedStatement>>,
}

/// One SSA statement and its place in the function: its block and its
/// index there.
#[derive(Clone, Copy)]
struct LocatedStatement {
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
}

impl<'a> FunctionLattice<'a> {
    fn of(unit: &'a FunctionUnit) -> Self {
        // A synthetic call the CFG builder emitted beside a host statement
        // shares the host's span; the host is the statement the chain reads.
        let mut statements = HashMap::new();
        for (&block, ssa_block) in &unit.ssa.blocks {
            for (index, statement) in ssa_block.statements.iter().enumerate() {
                if statement
                    .statement
                    .tokens()
                    .is_some_and(|tokens| tokens.synthetic.is_some())
                {
                    continue;
                }
                if unit.cfg.source_tokens_at(block, index).is_none() {
                    continue;
                }
                let span = unit.abs_span(statement.statement.span());
                statements
                    .entry((span.start(), span.end()))
                    .and_modify(|candidate| *candidate = None)
                    .or_insert(Some(LocatedStatement { block, index }));
            }
        }
        Self {
            unit: Some(unit),
            statements,
        }
    }

    /// The constant `name` holds at the statement spanning `span`, when
    /// the lattice proves one.
    fn constant_at(
        &self,
        span: tcl_lexer::Span,
        word: &tcl_source::words::WordExpr,
        mutations: &tcl_binding::command_binding::ModuleCommandMutations,
    ) -> Option<String> {
        let unit = self.unit?;
        let located = self.statements.get(&(span.start(), span.end()))?.as_ref()?;
        let tcl_source::words::WordExpr::Variable { spelling, source } = word else {
            return None;
        };
        let read =
            tcl_lowering::ssa::SsaSourceView::at_statement(&unit.ssa, located.block, located.index)
                .read_reference(source, spelling)?;
        let key = (read.symbol, read.version?);
        if !unit.sccp.materialises(key) {
            return None;
        }
        let tcl_values::lattice::LatticeValue::Const(value) = unit.sccp.values.get(&key)? else {
            return None;
        };
        super::helpers::literals::format_constant_with_policy(
            value,
            tcl_values::expr::FoldPolicy::for_profile(
                tcl_values::expr::leading_zero_is_octal(
                    unit.source_metadata_input()?.unit_profile(),
                ),
                Some(unit.source_metadata_input()?.unit_profile()),
            )
            .with_precision_unwritten(!mutations.may_set_precision()),
        )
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
        let located = self.statements.get(&(span.start(), span.end()))?.as_ref()?;
        let symbol = unit.ssa.var_symbol_at(located.block, located.index, name)?;
        unit.sccp
            .existence_before(located.block, located.index, symbol)
    }
}

/// One function's actual command generation and complete source grammar.
#[derive(Clone, Copy)]
struct ChainSourceContext<'a> {
    registry: FactView<'a>,
    metadata: InvocationMetadataContext<'a>,
    config: LexerConfig,
    mutations: &'a tcl_binding::command_binding::ModuleCommandMutations,
    lattice: &'a FunctionLattice<'a>,
    /// Commands the module puts an execution trace on.
    traced_commands: &'a std::collections::BTreeSet<String>,
}

fn fold_function(
    ctx: &mut PassContext<'_>,
    function: &FunctionUnit,
    script: &Script,
    cross_event: &HashSet<String>,
    registry: FactView<'_>,
    mutations: &tcl_binding::command_binding::ModuleCommandMutations,
) {
    if function.dynamic_barrier_blocks_value_motion() {
        return;
    }
    let Some(module) = ctx.ir_module else {
        return;
    };
    let Some(metadata) = function.invocation_metadata_context_for_module(registry, module) else {
        return;
    };
    let mut protected =
        analyse_var_observability_with_metadata_context(&function.cfg, registry, Some(metadata))
            .escaping_var_names();
    protected.extend(cross_event.iter().cloned());
    let lattice = FunctionLattice::of(function);
    let semantics = ChainSourceContext {
        registry,
        metadata,
        config: function.source_lexer_config(),
        mutations,
        lattice: &lattice,
        traced_commands: &module.traced_commands,
    };
    fold_script(ctx, script, &protected, semantics, 0);
}

/// Fold chains in `script`, then recurse into control-flow bodies (a
/// chain never crosses a control-flow boundary, so each body is folded
/// independently). `depth` is the nesting level of `script` — see
/// [`tcl_source::limits::MAX_OPTIMISER_WALK_DEPTH`].
fn fold_script(
    ctx: &mut PassContext<'_>,
    script: &Script,
    protected: &HashSet<String>,
    semantics: ChainSourceContext<'_>,
    depth: u32,
) {
    if tcl_source::limits::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return;
    }
    let stmts = &script.statements;
    let writes = ScriptWrites::new(script, protected, semantics);
    let mut i = 0;
    while i < stmts.len() {
        if let Some(consumed) = try_fold_chain_at(ctx, script, i, &writes, semantics) {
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
                    fold_script(ctx, &c.body, protected, semantics, depth + 1);
                }
                if let Some(b) = else_body {
                    fold_script(ctx, b, protected, semantics, depth + 1);
                }
            }
            Statement::For {
                init, next, body, ..
            } => {
                fold_script(ctx, init, protected, semantics, depth + 1);
                fold_script(ctx, next, protected, semantics, depth + 1);
                fold_script(ctx, body, protected, semantics, depth + 1);
            }
            Statement::While { body, .. }
            | Statement::Catch { body, .. }
            | Statement::Foreach { body, .. } => {
                fold_script(ctx, body, protected, semantics, depth + 1);
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                fold_script(ctx, body, protected, semantics, depth + 1);
                for h in handlers {
                    fold_script(ctx, &h.body, protected, semantics, depth + 1);
                }
                if let Some(fb) = finally_body {
                    fold_script(ctx, fb, protected, semantics, depth + 1);
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                for a in arms {
                    if let Some(b) = &a.body {
                        fold_script(ctx, b, protected, semantics, depth + 1);
                    }
                }
                if let Some(b) = default_body {
                    fold_script(ctx, b, protected, semantics, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// The static writes of one script, each classified once however many chains
/// scan past it.
struct ScriptWrites<'a> {
    script: &'a Script,
    protected: &'a HashSet<String>,
    semantics: ChainSourceContext<'a>,
    writes: Vec<OnceCell<Option<ScriptWrite>>>,
}

struct ScriptWrite {
    write: Write,
    protected: bool,
}

impl<'a> ScriptWrites<'a> {
    fn new(
        script: &'a Script,
        protected: &'a HashSet<String>,
        semantics: ChainSourceContext<'a>,
    ) -> Self {
        Self {
            script,
            protected,
            semantics,
            writes: script.statements.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    fn at(&self, index: usize) -> Option<&ScriptWrite> {
        self.writes[index]
            .get_or_init(|| {
                let statement = &self.script.statements[index];
                let tokens = self
                    .script
                    .retained_source_tokens_for_statement(statement)?;
                let write = classify_write(tokens, self.semantics, statement.span())?;
                let protected = chain_target_is_protected(self.protected, write_var(&write));
                Some(ScriptWrite { write, protected })
            })
            .as_ref()
    }
}

/// Static source operands of one selected variable operation.
enum Write {
    Set {
        var: String,
        value: String,
        setter: String,
    },
    Append {
        var: String,
        pieces: Vec<String>,
    },
    Lappend {
        var: String,
        elements: Vec<String>,
    },
}

fn write_var(write: &Write) -> &str {
    match write {
        Write::Set { var, .. } | Write::Append { var, .. } | Write::Lappend { var, .. } => var,
    }
}

#[derive(Clone, Copy)]
enum WriteKind {
    Set,
    Append,
    Lappend,
}

struct WriteLayout {
    kind: WriteKind,
    variable: usize,
    values: std::ops::Range<usize>,
}

/// The selected schema owns effective ordinals, including compound selectors
/// and captured alias operands. This layout is not an erasure or cell proof.
fn source_write_layout(
    invocation: &tcl_binding::registry_invocation::ResolvedStatementInvocation,
    semantics: ChainSourceContext<'_>,
    realm: tcl_dialect::model::InvocationRealm,
) -> Option<WriteLayout> {
    use tcl_registry::SemanticOperationId::StructuredLowering;
    use tcl_registry::hooks::LoweringHookId;

    invocation.with_metadata_schema(semantics.registry, semantics.metadata, realm, |schema| {
        match invocation.facts.operation {
            StructuredLowering(LoweringHookId::Set) => {
                let assignments = schema.authored_source_assignment_arguments()?;
                let [(variable, Some(value))] = assignments.as_slice() else {
                    return None;
                };
                // The emitted setter has no compound-prefix recipe. A source
                // assignment layout cannot invent that independent edit input.
                if *variable != 0 || *value != 1 || invocation.arguments.len() != 2 {
                    return None;
                }
                Some(WriteLayout {
                    kind: WriteKind::Set,
                    variable: *variable,
                    values: *value..value.checked_add(1)?,
                })
            }
            StructuredLowering(LoweringHookId::AppendOrLappend) => {
                let (kind, layout) = schema.authored_source_append_arguments().map_or_else(
                    || {
                        schema
                            .authored_source_list_append_arguments()
                            .map(|layout| (WriteKind::Lappend, layout))
                    },
                    |layout| Some((WriteKind::Append, layout)),
                )?;
                (!layout.values.is_empty()).then_some(WriteLayout {
                    kind,
                    variable: layout.variable,
                    values: layout.values,
                })
            }
            _ => None,
        }
    })
}

/// Typed source recipe only. Frozen values of substitutions cannot stand in
/// for static operands because removing a read could remove an observer.
fn classify_write(
    tokens: &CommandTokens,
    semantics: ChainSourceContext<'_>,
    span: tcl_lexer::Span,
) -> Option<Write> {
    let binding = tokens.source_binding()?;
    if binding
        .original_lexer_config_for_tokens(tokens)?
        .normalized()
        != semantics.config.normalized()
    {
        return None;
    }
    let purpose = binding.original_invocation_source_purpose(
        tokens,
        semantics.metadata,
        semantics.registry,
    )?;
    let invocation = if purpose == tcl_binding::native::OriginalInvocationSourcePurpose::Logical {
        tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
            semantics.registry,
            semantics.metadata,
            tokens,
        )?
    } else {
        tcl_binding::registry_invocation::resolved_handler_invocation_with_metadata_context(
            semantics.registry,
            Some(semantics.metadata),
            tokens,
        )?
    };
    if !invocation.facts.arg_roles_complete
        || invocation.facts.arity_accepts_frozen_arguments() != Some(true)
    {
        return None;
    }
    if purpose != tcl_binding::native::OriginalInvocationSourcePurpose::Logical
        && tcl_binding::registry_invocation::source_fold_has_execution_trace(
            semantics.registry,
            semantics.metadata,
            tokens,
            invocation.facts.descriptor_key(),
            semantics.traced_commands,
        )
    {
        return None;
    }
    let layout = source_write_layout(&invocation, semantics, binding.invocation_realm()?)?;
    let rules = tcl_syntax::word_rules::WordValueRules::from_config(&semantics.config);
    let var =
        invocation
            .effective
            .argument_literal(layout.variable, semantics.config.escapes, rules)?;
    // Complete array operands need their own index/cell proof. A malformed
    // final parenthesis is an unchanged scalar, including any literal '$'.
    if tcl_syntax::naming::split_element_ref(&var).is_some() {
        return None;
    }
    let values = layout
        .values
        .map(|index| {
            invocation
                .effective
                .argument_literal(index, semantics.config.escapes, rules)
                .or_else(|| {
                    (purpose == tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
                        .then_some(())?;
                    semantics.lattice.constant_at(
                        span,
                        invocation.effective.words.get(index + 1)?,
                        semantics.mutations,
                    )
                })
        })
        .collect::<Option<Vec<_>>>()?;
    match layout.kind {
        WriteKind::Set => Some(Write::Set {
            var,
            value: values.into_iter().next()?,
            setter: invocation.facts.canonical_command.clone(),
        }),
        WriteKind::Append => Some(Write::Append {
            var,
            pieces: values,
        }),
        WriteKind::Lappend => Some(Write::Lappend {
            var,
            elements: values,
        }),
    }
}

fn replacement_setter(semantics: ChainSourceContext<'_>) -> Option<String> {
    semantics
        .registry
        .command_names_for_semantic_operation(
            tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Set,
            ),
        )
        .find(|name| {
            semantics.mutations.trusts(name)
                && !tcl_binding::command_binding::trace_registrations::command_may_be_traced(
                    semantics.traced_commands,
                    false,
                    name,
                )
                && semantics
                    .metadata
                    .context()
                    .resolve_spec(semantics.registry, name)
                    .is_some()
        })
        .map(str::to_owned)
}

struct InitialChainValue {
    variable: String,
    value: String,
    elements: Option<Vec<String>>,
    setter: String,
}

fn initial_chain_value(
    write: &Write,
    semantics: ChainSourceContext<'_>,
    span: tcl_lexer::Span,
) -> Option<InitialChainValue> {
    let absent = !matches!(write, Write::Set { .. })
        && semantics
            .lattice
            .existence_at_statement(span, write_var(write))
            == Some(tcl_registry::value_transfer::Existence::Unbound);
    let (var, chain_value, elements, setter) = match write {
        Write::Set { var, value, setter } => (var, value.clone(), None, setter.clone()),
        Write::Append { var, pieces } if absent => {
            (var, pieces.concat(), None, replacement_setter(semantics)?)
        }
        Write::Lappend { var, elements } if absent => (
            var,
            String::new(),
            Some(elements.clone()),
            replacement_setter(semantics)?,
        ),
        Write::Append { .. } | Write::Lappend { .. } => return None,
    };
    Some(InitialChainValue {
        variable: var.clone(),
        value: chain_value,
        elements,
        setter,
    })
}

/// Attempt to fold a write-chain starting at `script.statements[start]`. Returns the
/// number of statements consumed (the run length) when a fold fires, else
/// `None`.
fn try_fold_chain_at(
    ctx: &mut PassContext<'_>,
    script: &Script,
    start: usize,
    script_writes: &ScriptWrites<'_>,
    semantics: ChainSourceContext<'_>,
) -> Option<usize> {
    let stmts = &script.statements;
    let first = script_writes.at(start)?;
    let InitialChainValue {
        variable: var,
        value: mut chain_value,
        mut elements,
        setter,
    } = initial_chain_value(&first.write, semantics, stmts[start].span())?;
    if !semantics.mutations.trusts(&setter) {
        return None;
    }
    let mut writes = vec![start];

    let mut j = start + 1;
    while j < stmts.len() {
        let Some(next) = script_writes.at(j) else {
            break;
        };
        match &next.write {
            Write::Append { var: v, pieces } if *v == var && elements.is_none() => {
                for p in pieces {
                    chain_value.push_str(p);
                }
                writes.push(j);
            }
            Write::Lappend {
                var: v,
                elements: els,
            } if *v == var => {
                if elements.is_none() {
                    // First lappend after the set — reinterpret the current
                    // string value as a list (bail if it is not one).
                    let rules =
                        tcl_syntax::word_rules::WordValueRules::from_config(&semantics.config);
                    let Ok(base) = rules.split_list(&chain_value) else {
                        break;
                    };
                    elements = Some(base.into_iter().map(std::borrow::Cow::into_owned).collect());
                }
                if let Some(list) = elements.as_mut() {
                    list.extend(els.iter().cloned());
                }
                writes.push(j);
            }
            // A separate unobserved literal write stays in place. An
            // escaped/traced interleaved target can observe the accumulator
            // through its callback, so it ends this source chain.
            other if write_var(other) != var && !next.protected => {}
            _ => break,
        }
        j += 1;
    }

    // The whole-module traced-variable fact is stored `::`-stripped (see
    // `populate_variable_trace_facts`), so a `::`-qualified chain target is
    // checked under that canonical spelling too.
    if writes.len() < 2 || first.protected {
        return None;
    }
    let var_word = tcl_syntax::word_rules::lexical_unicode_source_word(&var, semantics.config)?;

    let (code, fold_msg, dead_msg, rendered) = render_chain_value(
        elements.as_deref(),
        &chain_value,
        semantics.config,
        ctx.dialect,
    )?;

    let source = ctx.source;
    let extents = writes
        .iter()
        .map(|index| original_statement_rewrite_span(ctx, stmts[*index].span()))
        .collect::<Option<Vec<_>>>()?;
    let group = ctx.alloc_group();

    let last_span = *extents.last()?;
    let mut fold = Optimisation::new(
        code,
        fold_msg,
        last_span,
        format!("{setter} {var_word} {rendered}"),
    );
    fold.group = Some(group);
    ctx.report(fold);

    for (&w, full) in writes[..writes.len() - 1]
        .iter()
        .zip(extents.iter().copied())
    {
        let next_start = stmts.get(w + 1).map(|s| s.span().start() as usize);
        let del_span = statement_delete_rewrite_range(source, full, next_start);
        let mut del = Optimisation::new(code, dead_msg, del_span, "");
        del.group = Some(group);
        ctx.report(del);
    }

    Some(writes.len())
}

fn chain_target_is_protected(protected: &HashSet<String>, var: &str) -> bool {
    tcl_binding::command_binding::trace_registrations::name_may_be_observed(
        protected,
        var,
        false,
        tcl_binding::command_binding::trace_registrations::ObservationPolicy::MixedSource,
    )
}

fn render_chain_value(
    elements: Option<&[String]>,
    value: &str,
    config: LexerConfig,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<(DiagCode, &'static str, &'static str, String)> {
    Some(if let Some(els) = elements {
        (
            DiagCode::O130,
            "Fold write-only list build chain",
            "Remove dead intermediate list write",
            render_list_word(els, dialect)?,
        )
    } else {
        (
            DiagCode::O104,
            "Fold write-only string build chain",
            "Remove dead intermediate string write",
            render_static_string_word_in(value, config)?,
        )
    })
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
