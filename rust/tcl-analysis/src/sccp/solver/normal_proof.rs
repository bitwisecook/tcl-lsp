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

//! Which statements and terminators a run that reads how a procedure completes
//! proves complete normally ([`super::super::RunCompletion::unproven`]).

use super::super::SccpResult;
use super::refinements::simple_local_name;
use crate::value_transfer::LatticeDriver;
use std::collections::{HashMap, HashSet};
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::Statement;
use tcl_lowering::ssa::{SsaFunction, SsaStatement, ValueKey};
use tcl_registry::value_transfer::{BindingKind, Existence};
use tcl_values::lattice::LatticeValue;

/// Whether no statement of the function wrote `name` before the statement
/// at `index` of `block`: the version live there is the one it enters with.
fn unwritten_before(
    ssa: &SsaFunction,
    (block, index): (&tcl_lowering::ssa::SsaBlock, usize),
    name: &str,
) -> bool {
    let Some(symbol) = ssa.var_symbol(name) else {
        return true;
    };
    let live = block
        .statements
        .get(..index)
        .unwrap_or_default()
        .iter()
        .rev()
        .find_map(|statement| statement.defs.get(&symbol).copied())
        .or_else(|| block.entry_versions.get(&symbol).copied())
        .unwrap_or(0);
    live == 0
}

/// What [`substituted_reads_bound`] and the statement's own store prove of a
/// statement of a run that reads how the procedure completes, taken before
/// the statement is evaluated.
#[derive(Clone, Copy)]
pub(super) struct NormalProof {
    /// Every variable the statement substitutes is bound as a scalar.
    reads_bound: bool,
    /// The statement is a plain local store that completes once its reads
    /// do ([`local_store_completes`]), or a link of locals that completes
    /// ([`LatticeDriver::link_completes`]).
    stores_locally: bool,
}

impl NormalProof {
    /// What proves the statement at `index` of `block` completes normally,
    /// taken ahead of its evaluation where the run reads how the procedure
    /// completes; `None` elsewhere and for a synthetic marker, which runs
    /// nothing. A barrier other than a `return` is recorded unproven here,
    /// as nothing evaluates it.
    pub(super) fn ahead(
        statement: &SsaStatement,
        (block, id, index): (&tcl_lowering::ssa::SsaBlock, BlockId, usize),
        (values, ssa): (&HashMap<ValueKey, LatticeValue>, &SsaFunction),
        driver: &LatticeDriver<'_>,
    ) -> Option<Self> {
        if !driver.reads_exits() || statement.statement.synthetic_marker().is_some() {
            return None;
        }
        if matches!(
            statement.statement,
            Statement::Barrier { .. } | Statement::UpFrame { .. }
        ) && !statement.statement.is_return_barrier()
        {
            driver.record_unproven((id, index), true);
            return None;
        }
        Some(Self {
            reads_bound: substituted_reads_bound(statement, driver),
            stores_locally: local_store_completes(statement, ssa, driver, true)
                || driver.link_completes(statement, (values, ssa), &|name| {
                    unwritten_before(ssa, (block, index), name)
                }),
        })
    }

    /// Record whether the statement at `index` of `block`, evaluated, is
    /// proved to complete: it `raised`, or its reads are bound and it is a
    /// plain store or link, its evaluation completed normally
    /// ([`LatticeDriver::take_completed_normally`]), or every value it
    /// defines is exact.
    pub(super) fn record(
        self,
        (statement, block, index): (&SsaStatement, BlockId, usize),
        values: &HashMap<ValueKey, LatticeValue>,
        raised: bool,
        driver: &LatticeDriver<'_>,
    ) {
        let completed_normally = driver.take_completed_normally();
        let proved = raised
            || (self.reads_bound
                && (completed_normally
                    || self.stores_locally
                    || defines_exactly(statement, values)));
        driver.record_unproven((block, index), !proved);
    }
}

/// Whether every variable `statement` substitutes — read here and now, not
/// named or carried in a word nothing evaluates in this frame — is bound as a
/// scalar where the statement runs: a read of an unbound place, or of an
/// array, raises. `false` where the run computes no existence.
fn substituted_reads_bound(statement: &SsaStatement, driver: &LatticeDriver<'_>) -> bool {
    statement
        .uses
        .keys()
        .filter(|symbol| {
            !statement.quoted_uses.contains(symbol) && !statement.name_only_uses.contains(symbol)
        })
        .all(|&symbol| driver.existence_now(symbol) == Some(Existence::Bound(BindingKind::Scalar)))
}

/// Whether every value `statement` itself defines is exact in the settled
/// lattice: its evaluation completed normally with each of them, for a
/// raise is recorded as one and a declined evaluation widens.
fn defines_exactly(statement: &SsaStatement, values: &HashMap<ValueKey, LatticeValue>) -> bool {
    let mut own = statement
        .defs
        .iter()
        .filter(|(symbol, _)| !statement.may_defs.contains(symbol))
        .peekable();
    own.peek().is_some()
        && own.all(|(&symbol, &version)| {
            matches!(values.get(&(symbol, version)), Some(LatticeValue::Const(_)))
        })
}

/// Whether `statement` stores into an ordinary local scalar a word whose
/// substitution cannot raise: a literal, or, with `reads`, a whole-word read
/// of a scalar the caller proves bound. Such a store fails only when it
/// addresses an array or a write trace intervenes; the existence rung keeps
/// externally mutable and linked places opaque to this proof.
fn local_store_completes(
    statement: &SsaStatement,
    ssa: &SsaFunction,
    driver: &LatticeDriver<'_>,
    reads: bool,
) -> bool {
    use tcl_source::words::WordExpr;

    let name = match &statement.statement {
        Statement::AssignConst { name, .. } => name,
        Statement::AssignValue {
            name,
            tokens: Some(tokens),
            ..
        } if match tokens.words().get(2) {
            Some(WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }) => true,
            Some(WordExpr::Variable { spelling, .. }) => {
                reads
                    && crate::value_shapes::whole_word_scalar_var_name(
                        spelling,
                        driver.lexer_config(),
                    )
                    .is_some()
            }
            _ => false,
        } =>
        {
            name
        }
        _ => return false,
    };
    if !driver.typed_assignment_trusted()
        || driver.local_may_be_traced(name)
        || !simple_local_name(name)
    {
        return false;
    }
    !driver.existence_is_external(ssa, name)
        && ssa.var_symbol(name).is_some_and(|symbol| {
            matches!(
                driver.existence_now(symbol),
                Some(Existence::Unbound | Existence::Bound(BindingKind::Scalar))
            )
        })
}

/// Drop from the run's unproven statements and terminators each one inside
/// a loop the solver ran to a normal exit: the enumeration evaluated every
/// statement and condition of every pass exactly, and declines where one
/// raises or no route evaluates it.
pub(in super::super) fn proved_by_enumeration(cfg: &CfgFunction, result: &mut SccpResult) {
    let loops: Vec<tcl_lexer::Span> = result
        .loop_enumerations
        .iter()
        .filter(|enumerated| enumerated.completes)
        .map(|enumerated| enumerated.span)
        .collect();
    if loops.is_empty() {
        return;
    }
    result.completion.unproven.retain(|&(block, index)| {
        let span = cfg.blocks.get(&block).and_then(|data| {
            if index == usize::MAX {
                data.terminator.as_ref().and_then(Terminator::span)
            } else {
                data.statements.get(index).map(Statement::span)
            }
        });
        !span.is_some_and(|span| {
            loops
                .iter()
                .any(|outer| outer.start() <= span.start() && span.end() <= outer.end())
        })
    });
}

/// The terminators of the executable blocks a run that reads how the
/// procedure completes did not prove complete normally, as `(block,
/// usize::MAX)` ([`RunCompletion::unproven`]): a branch whose condition the
/// run did not decide or that reads a variable not bound as a scalar where
/// the block leaves (`exits`, the existence rung's facts), and a `return`
/// whose word reads such a variable or substitutes a command.
pub(super) fn unproven_exits(
    (cfg, ssa, config): (&CfgFunction, &SsaFunction, tcl_lexer::LexerConfig),
    (executable_blocks, executable_edges): (&HashSet<BlockId>, &HashSet<(BlockId, BlockId)>),
    exits: &HashMap<BlockId, Vec<Existence>>,
) -> Vec<(BlockId, usize)> {
    let bound = |block: BlockId, name: &str| {
        ssa.var_symbol(name).is_some_and(|symbol| {
            exits
                .get(&block)
                .and_then(|facts| facts.get(symbol.0 as usize))
                == Some(&Existence::Bound(BindingKind::Scalar))
        })
    };
    let grammar = config.grammar_over(tcl_dialect::LexerGrammar::default());
    cfg.blocks
        .iter()
        .filter(|(block, _)| executable_blocks.contains(block))
        .filter(|&(&block, data)| match &data.terminator {
            Some(Terminator::Branch {
                condition,
                true_target,
                false_target,
                ..
            }) => {
                (executable_edges.contains(&(block, *true_target))
                    && executable_edges.contains(&(block, *false_target)))
                    || !tcl_binding::var_refs::vars_in_expr(condition, grammar)
                        .iter()
                        .all(|name| bound(block, name))
            }
            Some(Terminator::Return {
                value: Some(value),
                expr,
                braced: false,
                ..
            }) => match expr {
                Some(expr) => !tcl_binding::var_refs::vars_in_expr(expr, grammar)
                    .iter()
                    .all(|name| bound(block, name)),
                None => {
                    !tcl_binding::var_refs::command_subst_texts_with_config(value, config)
                        .is_empty()
                        || !tcl_binding::var_refs::scan_var_ref_forms_with_config(value, config)
                            .iter()
                            .all(|form| bound(block, form))
                }
            },
            _ => false,
        })
        .map(|(&block, _)| (block, usize::MAX))
        .collect()
}
