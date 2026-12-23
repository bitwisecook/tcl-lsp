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

//! Code-sinking optimiser pass — **O125**.
//!
//! Detects `set X V; <decision>` pairs where the following
//! statement is an `if` / `switch`, the variable `X` is read
//! inside at least one decision body, and `X` is not referenced
//! by the decision condition / subject nor by any statement
//! after the decision. The def-use chains must then show no read
//! of the store outside the chosen branches
//! ([`every_read_follows_a_target`]). Emits a grouped pair of
//! `O125` optimisations:
//!
//! 1. A deletion of the original `set` (replacement = empty
//!    string over the `set` statement's whole written span plus
//!    the separator that followed it).
//! 2. An insertion at the target body — the first statement of
//!    the branch that uses the variable — prepending the
//!    original set's source text plus a separator.
//!
//! An IR statement span follows the lexer's inner-end convention,
//! so a statement whose last word is quoted / braced / bracketed
//! stops *on* its closer. Every span this pass replays or
//! rewrites is therefore widened through
//! [`full_rewrite_span`](super::helpers::spans::full_rewrite_span),
//! without which the emitted script does not re-parse.
//!
//! Both emissions share a group id (via
//! [`PassContext::alloc_group`]) so downstream consumers apply
//! them atomically. When the original statement's source text
//! cannot be recovered (e.g. local-offset span inside a
//! re-lowered proc body), the pass falls back to a single
//! hint-only diagnostic pointing at the assignment.
//!
//! Sinkable assignments in this pass are limited to
//! side-effect-free shapes: [`Statement::AssignConst`],
//! [`Statement::AssignValue`] without a command substitution,
//! and [`Statement::AssignExpr`] whose expression has no
//! command substitution.

use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::def_use::{UseKind, UseSite};
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::expr_ast::ExprNode;
use crate::ir::{Script, Statement};
use tcl_core_types::DiagCode;

use super::helpers::expr_simplify::expr_has_command_subst;
use super::helpers::spans::{full_rewrite_span, statement_delete_rewrite_range};
use super::helpers::var_refs::bareword_occurrences;
use super::{Optimisation, PassContext, StoreObservers};

/// Run the code-sinking pass.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    // A computed variable name (`set $name …`) can read or write any
    // variable under a spelling the textual `$var` scans below cannot see,
    // so the whole function abstains from sinking — the same barrier
    // O109 / O126 elimination and SCCP already consult.
    let registry = ctx
        .registry
        .unwrap_or_else(|| tcl_registry::model::ingress::static_context_for("tcl8.6").commands());
    if !cu.top_level.dynamic_barrier_blocks_value_motion() {
        let observers = StoreObservers::of(&cu.top_level, registry, Some(&ctx.interproc));
        sink_in_function(
            ctx,
            &cu.top_level,
            &cu.ir_module.top_level,
            &observers,
            registry,
        );
    }
    for (qname, proc) in &cu.ir_module.procedures {
        let Some(fu) = cu
            .procedures
            .get(qname)
            .filter(|fu| !fu.dynamic_barrier_blocks_value_motion())
        else {
            continue;
        };
        let observers = StoreObservers::of(fu, registry, Some(&ctx.interproc));
        sink_in_function(ctx, fu, &proc.body, &observers, registry);
    }
}

/// Sink the stores of one function body, unless a substitution in it runs a
/// renamed or aliased command. The scans below ask the registry about the
/// written spelling, so they cannot see that `[plus n]` updates `n` after
/// `rename incr plus` (#3230). Nor can they see what an expression built at
/// run time reads: `if $c` where `c` holds `$n == 1` (#3338).
fn sink_in_function(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    body: &Script,
    observers: &StoreObservers<'_>,
    registry: &tcl_registry::CommandRegistry,
) {
    let before = ctx.optimisations.len();
    walk_script(ctx, fu, body, observers, 0);
    if ctx.optimisations.len() > before
        && (substitutes_a_rebound_command(body, &ctx.command_mutations, registry, 0)
            || evaluates_a_built_expression(body, ctx.source, registry, 0))
    {
        ctx.optimisations.truncate(before);
    }
}

/// Whether a substitution anywhere in `script` runs a command the module
/// renamed or aliased to the name it is written with.
fn substitutes_a_rebound_command(
    script: &Script,
    mutations: &crate::command_binding::ModuleCommandMutations,
    registry: &tcl_registry::CommandRegistry,
    depth: u32,
) -> bool {
    use tcl_syntax::naming::{canonical_written_command, key_holder_and_tail};

    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    let rebound = |head: &str| {
        let head = canonical_written_command(head);
        !mutations.observed_proc_binding(&head)
            || (!head.starts_with("::")
                && mutations.rebinds_tail_outside_global(key_holder_and_tail(&head).1))
    };
    script.statements.iter().any(|stmt| {
        crate::ir_helpers::evaluated_command_substitutions(stmt, registry)
            .all_commands()
            .filter_map(|words| words.first()?.literal())
            .any(rebound)
            || crate::ir_helpers::nested_bodies(stmt)
                .into_iter()
                .any(|body| substitutes_a_rebound_command(body, mutations, registry, depth + 1))
    })
}

/// Whether a command in `script` takes an expression that is not one braced
/// word and has a substitution in it. Tcl evaluates what the substitutions
/// leave, which may read or write any variable of the frame.
fn evaluates_a_built_expression(
    script: &Script,
    source: &str,
    registry: &tcl_registry::CommandRegistry,
    depth: u32,
) -> bool {
    use tcl_registry::ArgRole;

    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    let built = |expr: &ExprNode, base: Option<u32>| {
        let braced = base
            .and_then(|start| (start as usize).checked_sub(1))
            .is_some_and(|before| source.as_bytes().get(before) == Some(&b'{'));
        !braced && tcl_syntax::expr::ast::render_expr(expr).contains(['$', '['])
    };
    script.statements.iter().any(|stmt| {
        let own = match stmt {
            Statement::If { clauses, .. } => clauses
                .iter()
                .any(|c| built(&c.condition, c.condition_base)),
            Statement::While {
                condition,
                condition_base,
                ..
            }
            | Statement::For {
                condition,
                condition_base,
                ..
            } => built(condition, *condition_base),
            Statement::AssignExpr {
                expr, expr_base, ..
            }
            | Statement::ExprEval {
                expr, expr_base, ..
            } => built(expr, *expr_base),
            Statement::Call {
                command,
                args,
                tokens,
                ..
            }
            | Statement::Barrier {
                command,
                args,
                tokens,
                ..
            } => {
                let spellings: Vec<&str> = args.iter().map(String::as_str).collect();
                registry
                    .arg_indices_for_role(command, &spellings, ArgRole::Expr)
                    .into_iter()
                    .any(|index| {
                        args.get(index)
                            .is_some_and(|word| word.contains(['$', '[']))
                            && !tokens
                                .as_ref()
                                .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
                    })
            }
            _ => false,
        };
        own || crate::ir_helpers::evaluated_command_substitutions(stmt, registry)
            .all_commands()
            .any(|words| {
                let Some(head) = words.first().and_then(|word| word.literal()) else {
                    return false;
                };
                let spellings: Vec<&str> =
                    words[1..].iter().map(|word| word.text.as_str()).collect();
                registry
                    .arg_indices_for_role(head, &spellings, ArgRole::Expr)
                    .into_iter()
                    .any(|index| words.get(index + 1).is_some_and(|word| word.substituted))
            })
            || crate::ir_helpers::nested_bodies(stmt)
                .into_iter()
                .any(|body| evaluates_a_built_expression(body, source, registry, depth + 1))
    })
}

/// `depth` is the nesting level of `script` — see
/// [`super::MAX_OPTIMISER_WALK_DEPTH`].
fn walk_script(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    script: &Script,
    observers: &StoreObservers<'_>,
    depth: u32,
) {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return;
    }
    let stmts = &script.statements;
    for i in 0..stmts.len().saturating_sub(1) {
        consider_sink_at(ctx, fu, stmts, i, observers, depth);
    }

    // Recurse into nested compound statements.
    for stmt in stmts {
        match stmt {
            Statement::If {
                clauses, else_body, ..
            } => {
                for c in clauses {
                    walk_script(ctx, fu, &c.body, observers, depth + 1);
                }
                if let Some(b) = else_body {
                    walk_script(ctx, fu, b, observers, depth + 1);
                }
            }
            Statement::For {
                init, next, body, ..
            } => {
                walk_script(ctx, fu, init, observers, depth + 1);
                walk_script(ctx, fu, next, observers, depth + 1);
                walk_script(ctx, fu, body, observers, depth + 1);
            }
            Statement::While { body, .. }
            | Statement::Catch { body, .. }
            | Statement::Foreach { body, .. } => walk_script(ctx, fu, body, observers, depth + 1),
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                walk_script(ctx, fu, body, observers, depth + 1);
                for h in handlers {
                    walk_script(ctx, fu, &h.body, observers, depth + 1);
                }
                if let Some(fb) = finally_body {
                    walk_script(ctx, fu, fb, observers, depth + 1);
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                for a in arms {
                    if let Some(b) = &a.body {
                        walk_script(ctx, fu, b, observers, depth + 1);
                    }
                }
                if let Some(b) = default_body {
                    walk_script(ctx, fu, b, observers, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// Evaluate `stmts[i]` as a sink candidate whose decision is `stmts[i + 1]`,
/// emitting the O125 when every gate passes. Extracted from [`walk_script`].
fn consider_sink_at(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    stmts: &[Statement],
    i: usize,
    observers: &StoreObservers<'_>,
    depth: u32,
) {
    let stmt = &stmts[i];
    let Some((var, span)) =
        sinkable_assignment(stmt).filter(|_| !ctx.may_run_another_command(stmt))
    else {
        return;
    };
    // A store another frame, another name of the cell or a callee observes is
    // not moved: on the path that skips the branch it would never happen.
    if observers.names().observes(&var) {
        return;
    }
    // The document's `${…}` close rule and bare-name rule, threaded into every
    // textual use scan below so they agree with the spans the lexer produced.
    let names = VarNames {
        braced: ctx.braced_var(),
        bare: ctx.var_syntax(),
    };
    // A variable that carries state across `when <event>` boundaries
    // (iRules) is observable after this event handler returns, so its
    // definition must not be sunk into a branch that may not run.
    if ctx.cross_event_vars.contains(&var) {
        return;
    }
    // Already-covered guard: a statement an earlier pass already rewrites
    // (e.g. O109 / O126 dead-store elimination, which runs before code
    // sinking) must not also be sunk — the two rewrites would conflict.
    if ctx
        .optimisations
        .iter()
        .any(|o| o.span.start() <= span.start() && o.span.end() >= span.end() && !span.is_empty())
    {
        return;
    }
    let decision = &stmts[i + 1];
    if !is_decision(decision) {
        return;
    }
    if decision_condition_uses_var(decision, &var, names) {
        return;
    }
    if decision_condition_substitution_touches_var(decision, &var, ctx.registry) {
        return;
    }
    if !any_decision_body_uses_var(decision, &var, depth, names) {
        return;
    }
    if stmts[i + 2..]
        .iter()
        .any(|later| statement_uses_var(later, &var, depth, names))
    {
        return;
    }
    let registry = ctx
        .registry
        .unwrap_or_else(|| tcl_registry::model::ingress::static_context_for("tcl8.6").commands());
    // Sinking relocates `stmt` past the decision's condition and past the
    // statements that precede its use inside the target branch. If any of
    // those redefine a variable the assignment's RHS *reads*, the moved
    // computation would observe a different value — a miscompile. The
    // earlier guards only protect the assigned variable itself, not its
    // read-set.
    if sink_rhs_clobbered_by_decision(
        stmt,
        decision,
        names,
        ctx.dialect
            .map_or_else(tcl_dialect::LexerGrammar::default, |p| p.grammar),
        registry,
    ) {
        return;
    }
    let Some(targets) = decision_sink_targets(decision, &var, names, registry) else {
        return;
    };
    // A `Barrier` / `UpFrame` answers "uses every variable", which is the
    // right *blocking* answer for the later-use scan above but must never
    // *enable* a sink: a branch whose first "use" is such a statement has no
    // real sink, and anchoring one there could move the def past an earlier
    // by-name read the textual scan cannot see. Decline instead.
    if targets.is_empty()
        || targets.iter().any(|t| {
            matches!(
                t.anchor,
                Statement::Barrier { .. } | Statement::UpFrame { .. }
            )
        })
    {
        return;
    }
    if !every_read_follows_a_target(fu, stmt.span(), &var, decision, &targets)
        || stmts[i + 1..]
            .iter()
            .any(|s| substitution_reads_outside_targets(s, &var, &targets, 0, registry))
    {
        return;
    }
    // Nor one code the module cannot see may read before the moved store
    // runs, or whose stores a trace such code added prints.
    let target_spans: Vec<_> = targets.iter().map(|t| t.anchor.span()).collect();
    if observers.unseen_observes_move(stmt.span(), &target_spans) {
        return;
    }
    emit_sink(ctx, span, decision.span().start(), &targets, &var);
}

/// Where a sunk store lands: before `anchor`, in a body that ends at
/// `body_end`.
struct SinkTarget<'a> {
    anchor: &'a Statement,
    body_end: u32,
}

impl SinkTarget<'_> {
    fn covers(&self, span: tcl_lexer::Span) -> bool {
        (self.anchor.span().start()..=self.body_end).contains(&span.start())
    }
}

/// Whether every read of the store at `store` sits in a target's body, at or
/// after the statement the store would move to (#3235). The scans above read
/// one script's text; the def-use chains also cover a by-name read in a
/// substitution, another arm, the script around this one and the next
/// iteration of a loop.
///
/// A value reaches further reads through a phi, and through a definition that
/// left the place as it was, which records no use of the version before it.
/// A store to another element renews an array's version without reading it, so
/// an element store counts every read of any part of the array.
///
/// A decision the CFG keeps whole (`switch -glob`) is one use, at its own
/// span. [`substitution_reads_outside_targets`] looks inside it.
fn every_read_follows_a_target(
    fu: &FunctionUnit,
    store: tcl_lexer::Span,
    var: &str,
    decision: &Statement,
    targets: &[SinkTarget<'_>],
) -> bool {
    let Some(definition) = fu
        .ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .find(|s| {
            s.statement.synthetic_marker().is_none() && fu.abs_span(s.statement.span()) == store
        })
    else {
        return false;
    };
    let follows_a_target = |site: &UseSite| {
        use_site(fu, site).is_some_and(|(span, written)| {
            targets.iter().any(|t| t.covers(span)) || (written && span == decision.span())
        })
    };
    let base = array_base(var);
    if base != var {
        return fu
            .def_use
            .chains
            .iter()
            .filter(|((name, _), _)| array_base(name) == base)
            .flat_map(|(_, chain)| &chain.uses)
            .all(|site| site.kind == UseKind::PhiIncoming || follows_a_target(site));
    }
    let mut pending: Vec<_> = definition.defs.iter().map(|(&s, &v)| (s, v)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((symbol, version)) = pending.pop() {
        if !seen.insert((symbol, version)) {
            continue;
        }
        let name = fu.ssa.var_name(symbol);
        for site in fu.def_use.uses_of(name, version) {
            if site.kind == UseKind::PhiIncoming {
                pending.push((symbol, site.phi_version));
            } else if !follows_a_target(site) {
                return false;
            }
        }
        pending.extend(
            fu.sccp
                .preserved
                .iter()
                .filter(|&(key, &prior)| key.0 == symbol && prior == version)
                .map(|(&key, _)| key),
        );
        pending.extend(
            fu.def_use
                .chains
                .keys()
                .filter(|(n, v)| n == name && fu.ssa.binding_version(symbol, *v) == version)
                .map(|&(_, v)| (symbol, v)),
        );
    }
    true
}

/// The source span of a use, where it has one, and whether a written
/// statement makes it rather than a terminator or a synthetic marker.
fn use_site(fu: &FunctionUnit, site: &UseSite) -> Option<(tcl_lexer::Span, bool)> {
    let block = fu.cfg.blocks.get(&fu.cfg.block_id(&site.block)?)?;
    let (span, written) = match usize::try_from(site.statement_index) {
        Ok(index) => {
            let stmt = block.statements.get(index)?;
            (stmt.span(), stmt.synthetic_marker().is_none())
        }
        Err(_) => (block.terminator.as_ref()?.span()?, false),
    };
    Some((fu.abs_span(span), written))
}

/// Whether a command substitution in `stmt`, outside every target, may read
/// `var` by name. The def-use chains record no read inside a nested script
/// (`[uplevel 0 {set n}]`) or inside a decision the CFG keeps whole. A word
/// that could be such a script counts when it mentions the name.
fn substitution_reads_outside_targets(
    stmt: &Statement,
    var: &str,
    targets: &[SinkTarget<'_>],
    depth: u32,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    if targets.iter().any(|t| t.covers(stmt.span())) {
        return false;
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    let writes =
        crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry);
    let reads =
        crate::ir_helpers::variable_read_effects_from_commands(embedded.all_commands(), registry);
    embedded.opaque
        || writes.opaque
        || reads.opaque
        || writes
            .read_names
            .iter()
            .chain(&reads.names)
            .any(|name| array_base(name) == array_base(var))
        || embedded
            .all_commands()
            .flatten()
            .filter_map(crate::ir_helpers::CommandWord::literal)
            .any(|word| {
                word.contains(char::is_whitespace)
                    && bareword_occurrences(word, array_base(var)) > 0
            })
        || crate::ir_helpers::nested_bodies(stmt)
            .into_iter()
            .flat_map(|body| &body.statements)
            .any(|s| substitution_reads_outside_targets(s, var, targets, depth + 1, registry))
}

/// Emit the O125 sink. The assignment is sunk into the **deepest** branch
/// body that uses `var`, in **every** branch that uses it (a decision with
/// the var live in both arms duplicates the def into each). When the
/// original source text can be recovered, emits a grouped delete + one
/// prepend per target; otherwise falls back to a single hint-only
/// diagnostic.
fn emit_sink(
    ctx: &mut PassContext<'_>,
    original_span: tcl_lexer::Span,
    decision_start: u32,
    targets: &[SinkTarget<'_>],
    var: &str,
) {
    // Widen past the inner-end convention so the replayed text and the
    // rewritten extents cover whole written statements: replaying the raw span
    // of `set msg "error"` would emit `set msg "error`, and the closing quote
    // left behind would swallow the rest of the line.
    let original_span = full_rewrite_span(ctx.source, original_span);
    let target_spans: Vec<tcl_lexer::Span> = targets
        .iter()
        .map(|s| full_rewrite_span(ctx.source, s.anchor.span()))
        .collect();

    if let Some(set_text) = extract_source(ctx.source, original_span)
        && !target_spans.is_empty()
        && target_spans
            .iter()
            .all(|s| extract_source(ctx.source, *s).is_some())
    {
        // Take the separator between the assignment and the decision with it,
        // so the surviving text closes up instead of keeping a blank line.
        let delete_span = statement_delete_rewrite_range(
            ctx.source,
            original_span,
            Some(decision_start as usize),
        );
        let group = ctx.alloc_group();
        let mut del = Optimisation::new(
            DiagCode::O125,
            format!("Sink '{var}' into the branch(es) that use it — delete original"),
            delete_span,
            "",
        );
        del.group = Some(group);
        ctx.report(del);

        for span in target_spans {
            let first_text = extract_source(ctx.source, span).unwrap_or_default();
            let mut ins = Optimisation::new(
                DiagCode::O125,
                format!("Sink '{var}' into branch — prepend in target body"),
                span,
                format!("{set_text}; {first_text}"),
            );
            ins.group = Some(group);
            ctx.report(ins);
        }
    } else {
        // Fallback: hint-only.
        let mut opt = Optimisation::new(
            DiagCode::O125,
            format!("Sink '{var}' into the decision block that uses it"),
            original_span,
            "",
        );
        opt.hint_only = true;
        ctx.report(opt);
    }
}

/// Collect the sink-target anchor statements for `decision`: for each
/// branch body that uses `var`, the deepest first-using statement (a
/// single-use branch whose lone consumer is itself a decision descends
/// further). `None` when a body writes `var` before its first use: anchoring
/// there would move the store past that write.
fn decision_sink_targets<'a>(
    decision: &'a Statement,
    var: &str,
    names: VarNames,
    registry: &tcl_registry::CommandRegistry,
) -> Option<Vec<SinkTarget<'a>>> {
    let mut targets = Vec::new();
    for body in decision_branch_bodies(decision) {
        targets.extend(find_deepest_targets(body, var, 0, names, registry)?);
    }
    Some(targets)
}

/// The branch bodies of a decision statement (if clauses + else; switch
/// arms + default).
fn decision_branch_bodies(decision: &Statement) -> Vec<&Script> {
    let mut bodies = Vec::new();
    match decision {
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                bodies.push(&c.body);
            }
            if let Some(b) = else_body {
                bodies.push(b);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    bodies.push(b);
                }
            }
            if let Some(b) = default_body {
                bodies.push(b);
            }
        }
        _ => {}
    }
    bodies
}

/// Deepest sink targets within a single body. When exactly one statement
/// uses `var`, and that statement is itself a decision the var's condition
/// does not read, descend into its branches; otherwise anchor at the first
/// using statement of this body. `None` when a statement before that first
/// use may write `var`, at any depth ([`statement_may_write_var`]):
/// `set a 2; puts $a` reads the later store, and so does
/// `catch {set a 2}; puts $a`, so a sunk store placed at the read would
/// replace it.
///
/// `depth` is this recursion's own nesting level — independent of
/// `walk_script`'s (a decision `walk_script` reached within its cap can
/// still nest arbitrarily deeper below that point); past
/// [`super::MAX_OPTIMISER_WALK_DEPTH`] this stops descending and anchors at
/// the current body's first using statement, same as the `using.len() != 1`
/// case — a shallower-than-ideal sink target, not an unsound one.
fn find_deepest_targets<'a>(
    body: &'a Script,
    var: &str,
    depth: u32,
    names: VarNames,
    registry: &tcl_registry::CommandRegistry,
) -> Option<Vec<SinkTarget<'a>>> {
    let using: Vec<usize> = body
        .statements
        .iter()
        .enumerate()
        .filter(|(_, s)| statement_uses_var(s, var, depth, names))
        .map(|(i, _)| i)
        .collect();
    let Some(&first) = using.first() else {
        return Some(Vec::new());
    };
    if body.statements[..first]
        .iter()
        .any(|s| statement_may_write_var(s, var, depth, registry))
    {
        return None;
    }
    if using.len() == 1
        && !super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth)
        && is_decision(&body.statements[first])
        && let Some(deeper) =
            try_deeper_sink(&body.statements[first], var, depth + 1, names, registry)
        && !deeper.is_empty()
    {
        return Some(deeper);
    }
    Some(vec![SinkTarget {
        anchor: &body.statements[first],
        body_end: body.statements.last()?.span().end(),
    }])
}

/// Descend into a decision's branches for a deeper sink — but only when
/// no condition reads the var's value or writes the var in a substitution
/// (`if {[set x 9] > 5} …`, #3087), either of which would make sinking
/// past it unsound. `None` when a branch writes the var before reading it;
/// the caller then anchors at the decision itself.
fn try_deeper_sink<'a>(
    stmt: &'a Statement,
    var: &str,
    depth: u32,
    names: VarNames,
    registry: &tcl_registry::CommandRegistry,
) -> Option<Vec<SinkTarget<'a>>> {
    if decision_condition_uses_var(stmt, var, names)
        || decision_condition_substitution_touches_var(stmt, var, Some(registry))
    {
        return Some(Vec::new());
    }
    let mut targets = Vec::new();
    for body in decision_branch_bodies(stmt) {
        targets.extend(find_deepest_targets(body, var, depth, names, registry)?);
    }
    Some(targets)
}

/// Whether running `stmt` may write `var` (#2327): at its own level, through
/// a `catch` or `try` result variable, in a command substitution it evaluates
/// (a loop condition's `[incr x]`, a bare `expr {[incr x]}`), or anywhere in
/// a nested body. A write to an element of `var`, an unnameable write, a
/// barrier and a walk past the depth cap all answer `true`.
fn statement_may_write_var(
    stmt: &Statement,
    var: &str,
    depth: u32,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    let base = array_base(var);
    let names = |name: &str| array_base(name) == base;
    let own = match stmt {
        Statement::Barrier { .. } | Statement::UpFrame { .. } => return true,
        Statement::Catch {
            result_var,
            options_var,
            ..
        } => [result_var, options_var]
            .into_iter()
            .flatten()
            .any(|n| names(n)),
        Statement::Try { handlers, .. } => handlers
            .iter()
            .flat_map(|h| [&h.var_name, &h.options_var])
            .flatten()
            .any(|n| names(n)),
        _ => false,
    };
    if own || stmt_defined_vars(stmt).into_iter().any(names) {
        return true;
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    let writes =
        crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry);
    if embedded.opaque || writes.opaque || writes.names.iter().any(|n| names(n)) {
        return true;
    }
    crate::ir_helpers::nested_bodies(stmt)
        .into_iter()
        .any(|body| {
            body.statements
                .iter()
                .any(|s| statement_may_write_var(s, var, depth + 1, registry))
        })
}

/// The array a variable name selects an element of, or the name itself, by
/// the shared resolved-name rule ([`crate::naming::split_element_ref`]).
fn array_base(name: &str) -> &str {
    crate::naming::split_element_ref(name).map_or(name, |(array, _)| array)
}

/// The variables a single statement writes at its own level (not recursing
/// into nested bodies): the assignment / `incr` target, a `Call`'s recorded
/// `defs`, or a `foreach` loop variable.
fn stmt_defined_vars(stmt: &Statement) -> Vec<&str> {
    match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => vec![name.as_str()],
        Statement::Call { defs, .. } => defs.iter().map(String::as_str).collect(),
        Statement::Foreach { iterators, .. } => iterators
            .iter()
            .flat_map(|it| it.vars.iter().map(String::as_str))
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether relocating the sinkable assignment `sink` into `decision` could let
/// a redefinition change the value its RHS reads.
///
/// Sound and conservative: `sinkable_assignment` guarantees the RHS contains no
/// command substitution, so its read-set is exactly its `$var` references. The
/// sink is unsafe when either the decision's condition contains a command
/// substitution that could write a read variable (`[regexp … -> a]`), or any
/// statement in a branch body (at any nesting) redefines a read variable.
fn sink_rhs_clobbered_by_decision(
    sink: &Statement,
    decision: &Statement,
    names: VarNames,
    grammar: tcl_dialect::LexerGrammar,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    if assignment_reads_any_var(sink, grammar) && decision_condition_has_command_subst(decision) {
        return true;
    }
    decision_branch_bodies(decision)
        .iter()
        .any(|body| script_redefines_sink_read(body, sink, 0, names, registry))
}

/// The names `text` spells other than as `$name` or `${name}`, which only
/// read.
fn named_without_dollar(text: &str) -> impl Iterator<Item = &str> {
    let in_name = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    text.split(move |c| !in_name(c)).filter(move |name| {
        let before = &text[..name.as_ptr() as usize - text.as_ptr() as usize];
        !name.is_empty() && !before.ends_with('$') && !before.ends_with("${")
    })
}

/// Whether `sink` reads `name`, or an element of it: `[array set a …]` writes
/// `a` whole, and `set x $a(k)` reads one element.
fn sink_reads_variable(
    sink: &Statement,
    name: &str,
    names: VarNames,
    grammar: tcl_dialect::LexerGrammar,
) -> bool {
    let element = |text: &str| {
        !name.contains('(')
            && (text.contains(&format!("${name}(")) || text.contains(&format!("${{{name}(")))
    };
    statement_uses_var(sink, name, 0, names)
        || match sink {
            Statement::AssignConst { name: target, .. } => element(target),
            Statement::AssignValue {
                name: target,
                value,
                ..
            } => element(target) || element(value),
            Statement::AssignExpr {
                name: target, expr, ..
            } => {
                element(target)
                    || expr
                        .vars_with_grammar(grammar)
                        .iter()
                        .any(|read| array_base(read) == name)
            }
            _ => false,
        }
}

/// Whether the assignment `sink` reads at least one variable in its RHS.
fn assignment_reads_any_var(sink: &Statement, grammar: tcl_dialect::LexerGrammar) -> bool {
    match sink {
        Statement::AssignValue { value, .. } => value.contains('$'),
        Statement::AssignExpr { expr, .. } => !expr.vars_with_grammar(grammar).is_empty(),
        // A constant assignment (and anything else) reads nothing.
        _ => false,
    }
}

/// Whether any `If`/`While`/`For` condition in `decision` contains a command
/// substitution (which may write an output variable we cannot cheaply name).
fn decision_condition_has_command_subst(decision: &Statement) -> bool {
    match decision {
        Statement::If { clauses, .. } => {
            clauses.iter().any(|c| expr_has_command_subst(&c.condition))
        }
        // A switch subject is a value word; a `[cmd]` there would have blocked
        // `sinkable_assignment` upstream only for the assignment, not here, so
        // treat a bracketed subject conservatively.
        Statement::Switch { subject, .. } => subject.contains('['),
        _ => false,
    }
}

/// Whether any statement in `script` (recursively) redefines a variable the
/// `sink` assignment's RHS reads.
fn script_redefines_sink_read(
    script: &Script,
    sink: &Statement,
    depth: u32,
    names: VarNames,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    script
        .statements
        .iter()
        .any(|s| stmt_redefines_sink_read(s, sink, depth, names, registry))
}

/// `depth` is this recursion's own nesting level (independent of
/// `walk_script`'s — see [`find_deepest_targets`]'s doc comment). Past
/// [`super::MAX_OPTIMISER_WALK_DEPTH`], conservatively answers `true`
/// ("might redefine it") — this query gates whether a sink is *safe*
/// (`sink_rhs_clobbered_by_decision`), so an unresolved deep answer must
/// lean toward blocking the sink, never toward permitting one that could be
/// a miscompile.
fn stmt_redefines_sink_read(
    stmt: &Statement,
    sink: &Statement,
    depth: u32,
    names: VarNames,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    let grammar = registry
        .profile()
        .map_or_else(tcl_dialect::LexerGrammar::default, |p| p.grammar);
    let read = |name: &str| sink_reads_variable(sink, name, names, grammar);
    if stmt_defined_vars(stmt).into_iter().any(read) {
        return true;
    }
    // A substitution writes too: `set y [incr c]`, or a nested header's
    // `[set c 9]` (#3087). A word that could be a script it runs
    // (`[eval {set c 9}]`) counts when it names a variable `sink` reads.
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    let writes =
        crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry);
    let reads_a_variable =
        !matches!(sink, Statement::AssignConst { name, .. } if !name.contains('$'));
    if (reads_a_variable && (embedded.opaque || writes.opaque))
        || writes.names.iter().any(|name| read(name))
        || embedded
            .all_commands()
            .flatten()
            .filter_map(crate::ir_helpers::CommandWord::literal)
            .filter(|word| word.contains(char::is_whitespace))
            .flat_map(named_without_dollar)
            .any(read)
    {
        return true;
    }
    // Recurse into nested compound bodies — a redefinition before the use can
    // sit at any nesting level the sink descends into.
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses
                .iter()
                .any(|c| script_redefines_sink_read(&c.body, sink, depth + 1, names, registry))
                || else_body.as_ref().is_some_and(|b| {
                    script_redefines_sink_read(b, sink, depth + 1, names, registry)
                })
        }
        Statement::For {
            init, next, body, ..
        } => {
            script_redefines_sink_read(init, sink, depth + 1, names, registry)
                || script_redefines_sink_read(next, sink, depth + 1, names, registry)
                || script_redefines_sink_read(body, sink, depth + 1, names, registry)
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. }
        | Statement::UpFrame { body, .. }
        | Statement::Block { body, .. } => {
            script_redefines_sink_read(body, sink, depth + 1, names, registry)
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            script_redefines_sink_read(body, sink, depth + 1, names, registry)
                || handlers
                    .iter()
                    .any(|h| script_redefines_sink_read(&h.body, sink, depth + 1, names, registry))
                || finally_body.as_ref().is_some_and(|fb| {
                    script_redefines_sink_read(fb, sink, depth + 1, names, registry)
                })
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter().any(|a| {
                a.body.as_ref().is_some_and(|b| {
                    script_redefines_sink_read(b, sink, depth + 1, names, registry)
                })
            }) || default_body
                .as_ref()
                .is_some_and(|b| script_redefines_sink_read(b, sink, depth + 1, names, registry))
        }
        _ => false,
    }
}

/// Slice `span` out of `source`; returns `None` when the span
/// extends past the source (common for per-procedure IR whose
/// spans are local to a re-lowered body string).
fn extract_source(source: &str, span: tcl_lexer::Span) -> Option<String> {
    let range = span.as_range();
    if range.end > source.len() || range.start > range.end {
        return None;
    }
    Some(source[range].to_owned())
}

/// Return `Some((var_name, stmt_span))` if `stmt` is a
/// side-effect-free assignment whose defined variable is
/// statically known.
fn sinkable_assignment(stmt: &Statement) -> Option<(String, tcl_lexer::Span)> {
    match stmt {
        Statement::AssignConst { span, name, .. } => Some((name.clone(), *span)),
        Statement::AssignValue {
            span, name, value, ..
        } => {
            if value.contains('[') {
                None
            } else {
                Some((name.clone(), *span))
            }
        }
        Statement::AssignExpr {
            span, name, expr, ..
        } => {
            if expr_has_command_subst(expr) {
                None
            } else {
                Some((name.clone(), *span))
            }
        }
        _ => None,
    }
}

fn is_decision(stmt: &Statement) -> bool {
    matches!(stmt, Statement::If { .. } | Statement::Switch { .. })
}

/// Whether a `[…]` in the decision's conditions, or its `switch` subject or
/// patterns, reads or writes `var`.
///
/// [`decision_condition_uses_var`] scans the expression for a `$var`
/// reference, which a command substitution never shows: `if {[incr n]}`
/// both reads and writes `n` without naming it that way. Sinking a store
/// past such a condition moves it after the read — tclsh 9.0.4 prints `6`
/// for `proc p {} {set n 5; if {[incr n]} {puts $n}}`, and sinking `set n 5`
/// into the body made it print `5` (#2132).
///
/// Reads and writes both block the sink: the read must see the store, and a
/// write means the body's read is of the condition's value, which a sunk
/// store would overwrite. "Read" covers both kinds — the implicit read of a
/// read-modify-write target, and an explicit `ArgRole::VarRead` word.
fn decision_condition_substitution_touches_var(
    stmt: &Statement,
    var: &str,
    registry: Option<&tcl_registry::CommandRegistry>,
) -> bool {
    let Some(registry) = registry else {
        // Without a registry no substitution can be resolved, and the
        // textual scan above is all there is. Matches this pass's behaviour
        // in the bare `run_pass` test path.
        return false;
    };
    if !is_decision(stmt) {
        return false;
    }
    // The `if` conditions, or the `switch` subject and unbraced patterns:
    // `switch -- [incr x] {2 {puts $x}}` writes `x` before any arm runs.
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    let writes =
        crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry);
    // A `VarRead`-role word reads its target without writing it at all
    // (`[info exists x]`, `[array size a]`), so it never appears among the
    // write effects. Sinking past it moves the store after the read:
    // `proc p {} {set x 1; if {[info exists x]} {puts $x}}` prints `1` on
    // tclsh 9.0.4, and the sunk form printed nothing, since the guard then
    // tests a variable the sunk store has not created yet.
    let reads =
        crate::ir_helpers::variable_read_effects_from_commands(embedded.all_commands(), registry);
    // An unnameable read (`[info exists $p]`) may be of *this* variable,
    // which is enough to block a sink — unlike the condition's effect
    // summary, where the opaque flag would have claimed a write.
    writes.opaque
        || reads.opaque
        || writes.names.iter().any(|name| name == var)
        || writes.read_names.iter().any(|name| name == var)
        || reads.names.iter().any(|name| name == var)
}

/// Return `true` when the decision's *condition* (or switch
/// subject) textually references `$var`.
fn decision_condition_uses_var(stmt: &Statement, var: &str, names: VarNames) -> bool {
    match stmt {
        Statement::If { clauses, .. } => clauses
            .iter()
            .any(|c| expr_references_var(&c.condition, var)),
        Statement::Switch { subject, .. } => text_references_var(subject, var, names),
        _ => false,
    }
}

fn any_decision_body_uses_var(stmt: &Statement, var: &str, depth: u32, names: VarNames) -> bool {
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses
                .iter()
                .any(|c| script_uses_var(&c.body, var, depth, names))
                || else_body
                    .as_ref()
                    .is_some_and(|b| script_uses_var(b, var, depth, names))
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter().any(|a| {
                a.body
                    .as_ref()
                    .is_some_and(|b| script_uses_var(b, var, depth, names))
            }) || default_body
                .as_ref()
                .is_some_and(|b| script_uses_var(b, var, depth, names))
        }
        _ => false,
    }
}

/// Whether a `Call` statement uses `var`.
///
/// A use spelled as a bare name — `info exists b`, `append b x`,
/// `puts [set b]` — is invisible to the `$`-reference scan. `reads` and `defs`
/// carry the registry's `ArgRole::VarRead` / `VarWrite` positions the lowerer
/// resolved for this command; an argument holding a nested command
/// substitution is not decomposed into statements, so the bareword scan covers
/// its words instead.
fn call_uses_var(stmt: &Statement, var: &str, names: VarNames) -> bool {
    let Statement::Call {
        args,
        reads,
        defs,
        reads_own_defs,
        ..
    } = stmt
    else {
        return false;
    };
    args.iter().any(|a| text_references_var(a, var, names))
        || reads.iter().any(|r| r == var)
        || (*reads_own_defs && defs.iter().any(|d| d == var))
        || args
            .iter()
            .any(|a| a.contains('[') && bareword_occurrences(a, var) > 0)
}

fn script_uses_var(script: &Script, var: &str, depth: u32, names: VarNames) -> bool {
    script
        .statements
        .iter()
        .any(|s| statement_uses_var(s, var, depth, names))
}

/// Inspect an IR statement for a textual `$var` / `${var}` use.
/// Walks `Call` args, `AssignValue` RHS text, `Incr` amount,
/// `ExprEval` / conditions via the parsed AST, and descends into
/// compound-statement bodies.
///
/// `depth` is this recursion's own nesting level (independent of
/// `walk_script`'s — see [`find_deepest_targets`]'s doc comment). Past
/// [`super::MAX_OPTIMISER_WALK_DEPTH`], conservatively answers `true`
/// ("might use it") rather than descending further: every caller of this
/// query uses a `true` answer to *decline* an optimisation (skip a sink, or
/// treat a variable as still-needed), so an unresolved deep answer must
/// lean toward "don't touch it", never toward "safe to rewrite".
fn statement_uses_var(stmt: &Statement, var: &str, depth: u32, names: VarNames) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    match stmt {
        Statement::AssignConst { .. } => false,
        // A barrier is emitted precisely when lowering cannot model a
        // command's effects (a dynamic `eval` body, a computed head, …), and
        // its retained words may reference any variable — including `var`.
        // Answer `true`, matching `propagation`'s `has_intervening_barrier`
        // An `UpFrame` (literal-body `uplevel`/`interp eval`)
        // evaluates in a *different* frame that can reach this one, so it
        // gets the same conservative answer rather than a body recursion.
        Statement::Barrier { .. } | Statement::UpFrame { .. } => true,
        Statement::AssignValue { value, .. } => text_references_var(value, var, names),
        Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => {
            expr_references_var(expr, var)
        }
        // `incr b` reads `b` before writing it, so the name word is a use in
        // its own right, not only the `$`-references in the amount.
        Statement::Incr { name, amount, .. } => {
            name == var
                || amount
                    .as_deref()
                    .is_some_and(|a| text_references_var(a, var, names))
        }
        Statement::Return { value, expr, .. } => {
            value
                .as_deref()
                .is_some_and(|v| text_references_var(v, var, names))
                || expr.as_ref().is_some_and(|e| expr_references_var(e, var))
        }
        Statement::Call { .. } => call_uses_var(stmt, var, names),
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses.iter().any(|c| {
                expr_references_var(&c.condition, var)
                    || script_uses_var(&c.body, var, depth + 1, names)
            }) || else_body
                .as_ref()
                .is_some_and(|b| script_uses_var(b, var, depth + 1, names))
        }
        Statement::For {
            init,
            condition,
            next,
            body,
            ..
        } => {
            script_uses_var(init, var, depth + 1, names)
                || expr_references_var(condition, var)
                || script_uses_var(next, var, depth + 1, names)
                || script_uses_var(body, var, depth + 1, names)
        }
        Statement::While {
            condition, body, ..
        } => expr_references_var(condition, var) || script_uses_var(body, var, depth + 1, names),
        Statement::Foreach {
            iterators, body, ..
        } => {
            iterators
                .iter()
                .any(|it| text_references_var(&it.list_arg, var, names))
                || script_uses_var(body, var, depth + 1, names)
        }
        Statement::Catch { body, .. } | Statement::Block { body, .. } => {
            script_uses_var(body, var, depth + 1, names)
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            script_uses_var(body, var, depth + 1, names)
                || handlers
                    .iter()
                    .any(|h| script_uses_var(&h.body, var, depth + 1, names))
                || finally_body
                    .as_ref()
                    .is_some_and(|fb| script_uses_var(fb, var, depth + 1, names))
        }
        Statement::Switch {
            subject,
            arms,
            default_body,
            ..
        } => {
            text_references_var(subject, var, names)
                || arms.iter().any(|a| {
                    a.body
                        .as_ref()
                        .is_some_and(|b| script_uses_var(b, var, depth + 1, names))
                })
                || default_body
                    .as_ref()
                    .is_some_and(|db| script_uses_var(db, var, depth + 1, names))
        }
    }
}

/// The document's reference rules every textual use scan reads a name by: the
/// `${…}` close rule and the bare `$name` rule (#2996).
#[derive(Clone, Copy)]
struct VarNames {
    braced: tcl_dialect::BracedVarStyle,
    bare: tcl_dialect::VarSyntax,
}

/// Scan a raw Tcl-source word for `$name` / `${name}`
/// references and return `true` when any matches `var`.
///
/// `names` carries the document's `${…}` close rule and bare-name rule,
/// resolved through the shared owners [`tcl_lexer::braced_var_name_end`] and
/// [`tcl_lexer::bare_var_name_end`]. A `false` here *permits* a
/// sink, so a name this scan fails to recognise moves a statement past a real
/// read — a miscompile, not a lost opportunity. A first-`}` walk compares
/// `a{b` against the `a{b}c` the rest of the pipeline uses, so under the
/// default (9.x) rule `set v 1; if {…} {puts ${a{b}c}$v}` sees no use of a
/// variable the branch does read.
fn text_references_var(text: &str, var: &str, names: VarNames) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'$' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'{' {
            // The name starts just past the `${`.
            let start = i + 1;
            let close = match tcl_lexer::braced_var_name_end(bytes, start, names.braced) {
                tcl_lexer::BracedVarEnd::Closed(end) => end,
                // No closer: there is no reference to compare. Resume after the
                // `{` so the remainder of the word is still scanned.
                tcl_lexer::BracedVarEnd::Unterminated => {
                    i = start;
                    continue;
                }
            };
            if let Ok(name) = std::str::from_utf8(&bytes[start..close])
                && name == var
            {
                return true;
            }
            i = close + 1;
            continue;
        }
        let start = i;
        i = tcl_lexer::bare_var_name_end(bytes, i, names.bare);
        if let Ok(name) = std::str::from_utf8(&bytes[start..i])
            && name == var
        {
            return true;
        }
    }
    false
}

fn expr_references_var(node: &ExprNode, var: &str) -> bool {
    // Entry point: the top of a condition expression is nesting depth 0; the
    // recursion cap lives in [`expr_references_var_at`].
    expr_references_var_at(node, var, 0)
}

fn expr_references_var_at(node: &ExprNode, var: &str, depth: u32) -> bool {
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, assume the var *is* referenced —
    // the conservative direction, since callers use this to *suppress* code
    // sinking when the sunk value's variable appears in a guard, so a false
    // `true` only forgoes a sink, never performs an unsound one.
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match node {
        ExprNode::Var { name, .. } => name == var,
        ExprNode::Binary { left, right, .. } => {
            expr_references_var_at(left, var, depth + 1)
                || expr_references_var_at(right, var, depth + 1)
        }
        ExprNode::Unary { operand, .. } => expr_references_var_at(operand, var, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            expr_references_var_at(condition, var, depth + 1)
                || expr_references_var_at(true_branch, var, depth + 1)
                || expr_references_var_at(false_branch, var, depth + 1)
        }
        ExprNode::Call { args, .. } => args
            .iter()
            .any(|a| expr_references_var_at(a, var, depth + 1)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::CommandRegistry;

    use crate::interprocedural::InterproceduralAnalysis;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn run_pass(source: &str) -> Vec<Optimisation> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// `expr_references_var` recurses
    /// once per `ExprNode` level, so it needs a depth cap. A tree
    /// built directly is unbounded (the Pratt parser caps its own output at
    /// 256) and empirically overflowed the native stack (SIGABRT) in the low
    /// thousands of levels on a 2 MiB thread. 3000 is past that crash range
    /// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
    /// at all.
    #[test]
    fn deeply_nested_expr_references_var_survives() {
        let mut node = ExprNode::Var {
            text: "$x".into(),
            name: "x".into(),
            start: 0,
            end: 2,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: crate::expr_ast::UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let _ = expr_references_var(&node, "y");
    }

    #[test]
    fn sinkable_set_before_if_emits_o125() {
        let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts no } }");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O125),
            "expected an O125 diagnostic, got {opts:?}",
        );
    }

    #[test]
    fn sinks_into_both_using_branches() {
        // `$x` is used in *both* the if-body and the else-body, so the def
        // is sunk (duplicated) into each — two grouped inserts + one delete.
        let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts $x } }");
        let inserts = opts
            .iter()
            .filter(|o| o.code == DiagCode::O125 && o.replacement.contains("set x 1"))
            .count();
        assert_eq!(inserts, 2, "expected a sink into each branch, got {opts:?}");
        // Exactly one delete of the original.
        let deletes = opts
            .iter()
            .filter(|o| o.code == DiagCode::O125 && o.replacement.is_empty() && !o.hint_only)
            .count();
        assert_eq!(deletes, 1);
    }

    #[test]
    fn sinks_deeper_into_nested_decision() {
        // `$x` is used only inside a nested `if` within the outer if-body —
        // the def sinks all the way into the inner branch.
        let opts = run_pass(
            "proc ::f {a b} { set x 1; if {$a} { if {$b} { puts $x } } else { puts no } }",
        );
        // The deepest insert target is the inner `puts $x`; the sunk text
        // must be prepended there (its slice contains the inner puts).
        let deep = opts.iter().any(|o| {
            o.code == DiagCode::O125
                && o.replacement.starts_with("set x 1;")
                && o.replacement.contains("puts $x")
        });
        assert!(
            deep,
            "expected a deep sink into the inner branch, got {opts:?}"
        );
    }

    #[test]
    fn already_covered_statement_is_not_sunk() {
        // When an earlier pass already rewrites the `set x 1` statement,
        // code sinking must leave it alone.
        let src = "set x 1\nif {$cond} { puts $x } else { puts no }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        // Simulate an earlier O109 dead-store rewrite covering `set x 1`.
        ctx.report(Optimisation::new(
            DiagCode::O109,
            "dead store",
            tcl_lexer::Span::new(0, 7),
            "",
        ));
        run(&mut ctx, &cu);
        assert!(
            ctx.optimisations.iter().all(|o| o.code != DiagCode::O125),
            "already-covered statement must not be sunk, got {:?}",
            ctx.optimisations,
        );
    }

    #[test]
    fn cross_event_var_is_not_sunk() {
        // `x` carries state across iRules `when` events, so its definition
        // must stay where every later event can observe it — never sunk
        // into a branch that might not run.
        let src = "proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts no } }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.cross_event_vars.insert("x".to_owned());
        run(&mut ctx, &cu);
        assert!(
            ctx.optimisations.iter().all(|o| o.code != DiagCode::O125),
            "cross-event var must not be sunk, got {:?}",
            ctx.optimisations,
        );
    }

    #[test]
    fn top_level_sink_produces_grouped_pair() {
        // At the top level, statement spans are absolute source
        // offsets so the multi-optimisation rewrite can
        // reconstruct the text. Expect two O125 entries sharing
        // one group.
        let opts = run_pass("set x 1\nif {$cond} { puts $x } else { puts no }");
        let o125: Vec<_> = opts.iter().filter(|o| o.code == DiagCode::O125).collect();
        if !o125.is_empty() {
            let groups: std::collections::HashSet<_> =
                o125.iter().filter_map(|o| o.group).collect();
            // Either two grouped entries or one hint.
            if o125.len() >= 2 {
                assert_eq!(groups.len(), 1, "grouped pair expected, got {o125:?}");
            }
        }
    }

    #[test]
    fn assignment_with_cmd_subst_not_sunk() {
        // `set x [foo]` has a command substitution — not
        // side-effect-free; must not emit O125.
        let opts =
            run_pass("proc ::f {flag} { set x [foo]; if {$flag} { puts $x } else { puts no } }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "cmd-subst assignment must not emit O125, got {opts:?}",
        );
    }

    #[test]
    fn later_use_suppresses_sink() {
        let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x }; return $x }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "later use must suppress O125, got {opts:?}",
        );
    }

    /// #3235: the def-use chains record no read in a nested script.
    #[test]
    fn a_later_nested_script_read_suppresses_sink() {
        let source = |later: &str| {
            format!("proc p {{x}} {{set n 41; if {{$x}} {{puts $n}}; set y {later}; puts $y}}")
        };
        for later in ["[eval {set n}]", "[uplevel 0 {set n}]", "[eval \"set n\"]"] {
            assert!(run_pass(&source(later)).is_empty(), "{later}");
        }
        assert!(!run_pass(&source("[eval {set m 1}]")).is_empty());
    }

    #[test]
    fn condition_use_suppresses_sink() {
        // The condition reads `$x`, so sinking is unsound.
        let opts = run_pass("proc ::f {} { set x 1; if {$x > 0} { puts hi } else { puts no } }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "condition use must suppress O125, got {opts:?}",
        );
    }

    #[test]
    fn branch_redefining_rhs_read_suppresses_sink() {
        // The branch body redefines `a`, which the assignment's
        // RHS reads, before the use of `x`. Sinking `set x [expr {$a + 1}]`
        // there would compute it against the modified `a` — must not emit O125.
        let opts = run_pass(
            "proc ::f {a c} { set x [expr {$a + 1}]; if {$c} { set a 0; puts $x } else { puts no } }",
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "sink past a redefinition of an RHS read must be suppressed, got {opts:?}",
        );
    }

    #[test]
    fn branch_not_redefining_rhs_read_still_sinks() {
        // Control: the branch does not touch `a`, so the RHS read is safe and
        // the sink is still emitted.
        let opts = run_pass(
            "proc ::f {a c} { set x [expr {$a + 1}]; if {$c} { puts $x } else { puts no } }",
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O125),
            "a safe sink must still be emitted, got {opts:?}",
        );
    }

    #[test]
    fn condition_command_subst_writing_rhs_read_suppresses_sink() {
        // A condition command substitution may write an output
        // variable the RHS reads; conservatively suppress the sink.
        let opts = run_pass(
            "proc ::f {a s} { set x [expr {$a + 1}]; if {[regexp {b} $s -> a]} { puts $x } else { puts no } }",
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "sink past a condition cmd-subst that may write an RHS read must be suppressed, got {opts:?}",
        );
    }

    /// The branch body's `set $name zzz` can write `flag`
    /// under a spelling the textual `$var` scan cannot see (`f flag 1`
    /// prints `zzz` in tclsh; the sunk `set flag hello` would print
    /// `hello`), so the whole proc abstains from O125.
    #[test]
    fn dynamic_name_write_suppresses_sink() {
        let opts =
            run_pass("proc ::f {name c} { set flag hello; if {$c} { set $name zzz; puts $flag } }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "dynamic-name proc must not sink, got {opts:?}",
        );
    }

    /// A computed command head (`$cmd $x`) lowers to a
    /// `Statement::Barrier` whose retained words reference `$x`, and it
    /// deliberately raises no dynamic-name flag (see
    /// [`crate::dynamic_names`]), so only the later-use scan protects it:
    /// treating the barrier as a use keeps `set x 1` from being sunk into
    /// the branch (with `flag` false, `f 0 puts` would then read an unset
    /// `x`).
    #[test]
    fn barrier_reference_after_decision_suppresses_sink() {
        let src = "proc ::f {flag cmd} {\nset x 1\nif {$flag} { puts $x }\n$cmd $x\n}";
        // The pin must exercise the Barrier arm of `statement_uses_var`, not
        // the dynamic-name whole-function gate — assert the barrier is clear.
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = cu.procedures.get("::f").expect("::f built");
        assert!(
            !fu.dynamic_barrier_blocks_value_motion(),
            "shape must not raise the dynamic-name barrier",
        );
        let opts = run_pass(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O125),
            "must not sink past a barrier that references the var, got {opts:?}",
        );
    }

    /// The textual use scan reads `${…}` through the shared
    /// owner, so a nested-brace name is recognised as a use.
    ///
    /// `false` here *permits* the sink, so a name this scan misses moves the
    /// definition past a real read — a miscompile, not a lost optimisation.
    /// Under the default (9.x) rule `${a{b}c}` names `a{b}c`; under 8.x it
    /// names `a{b` and `c}` is ordinary word text.
    #[test]
    fn text_references_var_follows_the_release_close_rule() {
        use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};
        let rule = |braced| VarNames {
            braced,
            bare: tcl_dialect::VarSyntax::Tcl,
        };
        assert!(text_references_var(
            "puts ${a{b}c}",
            "a{b}c",
            rule(Tcl9Nesting)
        ));
        assert!(!text_references_var(
            "puts ${a{b}c}",
            "a{b",
            rule(Tcl9Nesting)
        ));
        assert!(text_references_var(
            "puts ${a{b}c}",
            "a{b",
            rule(FirstClose)
        ));
        assert!(!text_references_var(
            "puts ${a{b}c}",
            "a{b}c",
            rule(FirstClose)
        ));
        // An unterminated reference names nothing, but must not hide a later
        // ordinary reference in the same word.
        assert!(text_references_var("${a{b $x", "x", rule(Tcl9Nesting)));
    }

    /// A bare `$name` ends where the lexer ends it (#2996): `$a:::b` reads
    /// `a:::b` under every rule, and under 8.4 `$م` followed by `ت` reads
    /// `م` (tclsh 8.4.20), where from 8.5 the `$` is text.
    #[test]
    fn text_references_var_ends_a_bare_name_by_the_release_rule() {
        use tcl_dialect::VarSyntax;
        let rule = |bare| VarNames {
            braced: tcl_dialect::BracedVarStyle::Tcl9Nesting,
            bare,
        };
        for bare in [VarSyntax::Tcl, VarSyntax::Tcl84, VarSyntax::Jim] {
            assert!(text_references_var("puts $a:::b", "a:::b", rule(bare)));
            assert!(!text_references_var("puts $a:::b", "a::", rule(bare)));
        }
        assert!(text_references_var(
            "puts $م\u{62a}",
            "م",
            rule(VarSyntax::Tcl84)
        ));
        assert!(!text_references_var(
            "puts $م\u{62a}",
            "م",
            rule(VarSyntax::Tcl)
        ));
        assert!(text_references_var(
            "puts $café",
            "café",
            rule(VarSyntax::Jim)
        ));
        assert!(!text_references_var(
            "puts $café",
            "café",
            rule(VarSyntax::Tcl)
        ));
    }

    /// The conservative direction directly: a `Barrier` (and
    /// an `UpFrame`) answers "uses every variable", matching
    /// `propagation`'s `has_intervening_barrier`.
    #[test]
    fn barrier_statement_conservatively_uses_every_var() {
        let barrier = Statement::Barrier {
            span: tcl_lexer::Span::new(0, 4),
            reason: "test".to_owned(),
            command: "eval".to_owned(),
            canonical_command: None,
            args: vec!["$s".to_owned()],
            tokens: None,
        };
        assert!(statement_uses_var(
            &barrier,
            "x",
            0,
            VarNames {
                braced: tcl_dialect::BracedVarStyle::default(),
                bare: tcl_dialect::VarSyntax::default(),
            }
        ));
    }

    #[test]
    fn run_passes_dispatches_code_sinking() {
        let cu = CompilationUnit::build_for("set x 1", &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        super::super::run_passes(&mut ctx, &cu, &[super::super::PassId::CodeSinking]);
        // Single `set` with no following decision → no O125.
        assert!(ctx.optimisations.is_empty());
    }
}
