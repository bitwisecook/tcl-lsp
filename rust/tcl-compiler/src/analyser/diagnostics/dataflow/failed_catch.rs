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

//! What a `catch` in the condition of a branch leaves unset where it caught an
//! error.

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{LexerConfig, SourceMap};
use tcl_registry::completion::{CompletionCode, CompletionCodeDomain};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::value_transfer::Existence;
use tcl_registry::{CommandRegistry, Traits};
use tcl_syntax::expr::ExprNode;
use tcl_syntax::expr::ast::UnaryOp;

use super::super::helpers::UndefIndexMaps;
use crate::certain_writes::{Callees, existence_after, skipped_writes};
use crate::cfg::{BlockId, Terminator};
use crate::compilation_unit::FunctionUnit;
use crate::interprocedural::{CompletionWalk, ModuleProcedures};
use crate::ir::{CommandTokens, SyntheticMarker, WordExpr};
use crate::ir_helpers::{
    WordStep, text_command_substitutions, variable_write_effects_from_commands,
};
use crate::sccp::prior_version;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::{SsaStatement, Symbol, Version};
use crate::unseen_effects::UnseenView;

/// Marks the version a condition defines as the code sees it after its
/// `catch` caught an error.
const FAILED: Version = 1 << 30;

/// The branches taken where a `catch` caught an error.
#[derive(Default)]
pub(in super::super) struct FailedCatches(Vec<Failure>);

impl FailedCatches {
    /// What a read of `version` of `name` in `block` sees, where either answer
    /// of a `catch` may lead to it.
    pub(super) fn version_read_in(
        &self,
        fu: &FunctionUnit,
        name: &str,
        version: Version,
        block: BlockId,
    ) -> Version {
        let mut passed = (self.0.iter())
            .filter(|failure| failure.after.contains(&block) && failure.otherwise.contains(&block));
        fu.ssa
            .var_symbol(name)
            .and_then(|symbol| passed.find_map(|failure| failure.version(fu, symbol, version)))
            .unwrap_or(version)
    }
}

/// A branch taken where a `catch` caught an error.
struct Failure {
    from: BlockId,
    to: BlockId,
    /// The blocks that may run after it, until the condition runs again.
    after: FxHashSet<BlockId>,
    /// Those that may run after a success.
    otherwise: FxHashSet<BlockId>,
    /// Each name the caught script may leave unwritten, with the version the
    /// condition defines and the one it found.
    written: FxHashMap<Symbol, (Version, Version)>,
}

impl Failure {
    fn leaving(
        fu: &FunctionUnit,
        from: BlockId,
        module: Option<&ModuleProcedures<'_>>,
        registry: &CommandRegistry,
    ) -> Option<Self> {
        let (script, to, success) = caught_branch(fu, from, registry)?;
        let block = fu.ssa.blocks.get(&from)?;
        let marker = |statement: &SsaStatement| {
            statement.statement.synthetic_marker() == Some(SyntheticMarker::Condition)
        };
        let index = block.statements.iter().rposition(marker)?;
        let surely_set = surely_set(script, registry);
        let mut written: FxHashMap<_, _> = (block.statements[index].defs.iter())
            .filter(|&(&symbol, _)| !surely_set.contains(fu.ssa.var_name(symbol)))
            .map(|(&symbol, &made)| (symbol, (made, prior_version(block, index, symbol))))
            .collect();
        if written.is_empty() {
            return None;
        }
        let callees = Callees {
            module,
            caller: &fu.cfg,
        };
        let steps = [WordStep::Script {
            text: script.to_owned(),
            may_skip: false,
        }];
        // What a success may leave unwritten too, or a procedure writes, stays
        // as it is.
        let skipped = skipped_writes(&steps, &fu.cfg.rebound_builtins, callees, registry);
        let embedded = text_command_substitutions(&format!("[{script}]"), registry);
        let called: FxHashSet<_> = (embedded.all_commands())
            .flat_map(|words| callees.places(words))
            .collect();
        written.retain(|&symbol, _| {
            let name = fu.ssa.var_name(symbol);
            !skipped.contains_key(name)
                && !called.contains(name)
                && existence_after(script, name, (&fu.cfg, registry)) == Existence::MayBound
        });
        (!written.is_empty()).then(|| Self {
            from,
            to,
            after: blocks_after(fu, from, to),
            otherwise: blocks_after(fu, from, success),
            written,
        })
    }

    /// The version that stands for `version` where the script may not have
    /// written it, if the condition defined that one.
    fn version(&self, fu: &FunctionUnit, symbol: Symbol, version: Version) -> Option<Version> {
        let &(made, _) = self.written.get(&symbol)?;
        (fu.ssa.binding_version(symbol, version) == made).then_some(made | FAILED)
    }
}

/// The names that the `catch` in `script` itself sets, and those that its body
/// sets in a loop, or with `set` before the first command that may fail. A read
/// of a scalar counts as one that works: where it may not, it is reported.
fn surely_set(script: &str, registry: &CommandRegistry) -> FxHashSet<String> {
    let config = LexerConfig::for_profile(registry.profile());
    let commands = |text: &str| {
        let map = SourceMap::new(text);
        segment_commands_with_offset_and_config(text, 0, config)
            .iter()
            .map(|command| CommandTokens::from_segmented(&map, config, command).word_exprs)
            .collect::<Vec<_>>()
    };
    let mut set = FxHashSet::default();
    let catch = commands(script).into_iter().next().unwrap_or_default();
    let Some(WordExpr::BracedLiteral { text: body, .. }) = catch.get(1) else {
        return set;
    };
    set.extend(catch.iter().skip(2).map(WordExpr::legacy_text));
    let completes = |head: &str, arguments: &[&str]| {
        let surface = registry.own_surface_query();
        let call = registry.resolve_invocation(head, arguments, surface);
        call.is_some_and(|call| {
            matches!(
                call.semantics.completion.codes,
                CompletionCodeDomain::Exact(codes) if codes == [CompletionCode::Ok]
            )
        })
    };
    let mut walk = CompletionWalk::new(config, &|_| None, Some(&completes));
    let mut runs_on = true;
    for words in commands(body) {
        let Some(WordExpr::Literal { text: head, .. }) = words.first() else {
            break;
        };
        let spec = registry.get(head);
        if spec.is_some_and(|spec| spec.traits.contains(Traits::HAS_LOOP_BODY)) {
            runs_on = false;
            let body = words.last().map_or_default(WordExpr::legacy_text);
            let body = text_command_substitutions(&format!("[{body}]"), registry);
            set.extend(variable_write_effects_from_commands(body.all_commands(), registry).names);
        } else if let [_, WordExpr::Literal { text: name, .. }, value] = words.as_slice()
            && spec.is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Set))
            && walk.word(value)
        {
            if runs_on {
                set.insert(name.clone());
            }
        } else {
            runs_on &= walk.command(&words);
        }
    }
    set
}

/// The blocks that may run after the edge from `from` to `to`, up to `from`.
fn blocks_after(fu: &FunctionUnit, from: BlockId, to: BlockId) -> FxHashSet<BlockId> {
    let edges = &fu.sccp.executable_edges;
    let mut after = FxHashSet::default();
    let mut pending = vec![(from, to)];
    while let Some((source, block)) = pending.pop() {
        if block != from
            && (edges.is_empty() || edges.contains(&(source, block)))
            && after.insert(block)
            && let Some(body) = fu.cfg.blocks.get(&block)
        {
            pending.extend(body.successors().into_iter().map(|next| (block, next)));
        }
    }
    after
}

/// The command in the brackets of the condition of `block`, where the branch is
/// on the answer of a `catch`, and the blocks it goes to after an error and
/// after a success.
fn caught_branch<'f>(
    fu: &'f FunctionUnit,
    block: BlockId,
    registry: &CommandRegistry,
) -> Option<(&'f str, BlockId, BlockId)> {
    let Terminator::Branch {
        condition,
        true_target,
        false_target,
        ..
    } = fu.cfg.blocks.get(&block)?.terminator.as_ref()?
    else {
        return None;
    };
    let (answer, to, success) = match condition {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => (operand.as_ref(), *false_target, *true_target),
        condition => (condition, *true_target, *false_target),
    };
    let ExprNode::Command { text, .. } = answer else {
        return None;
    };
    let script = text.trim().strip_prefix('[')?.strip_suffix(']')?;
    let head = script.split_whitespace().next()?;
    let catches = registry.get(head)?.lowering_hook == Some(LoweringHookId::Catch);
    (catches && true_target != false_target && !fu.cfg.rebound_builtins.may_be_named_in(script))
        .then_some((script, to, success))
}

/// Give each phi operand that may come from an error caught by
/// `if {[catch {…}]}` a version of its own, which holds the one from before the
/// condition where the script may have stopped ahead of its write (#3673), and
/// return where a read sees such versions.
pub(in super::super) fn mark_failed_catches(
    fu: &FunctionUnit,
    (module, registry): (Option<&ModuleProcedures<'_>>, &CommandRegistry),
    unseen: UnseenView<'_>,
    maps: &mut UndefIndexMaps,
) -> FailedCatches {
    let failures: Vec<_> = (fu.cfg.blocks.keys())
        .filter_map(|&from| Failure::leaving(fu, from, module, registry))
        .collect();
    for failure in &failures {
        for (key, phi) in &mut maps.phi_def {
            let merge = maps.phi_block.get(key);
            for (&pred, incoming) in &mut phi.incoming {
                if (pred == failure.from && merge == Some(&failure.to)
                    || failure.after.contains(&pred))
                    && let Some(unwritten) = failure.version(fu, phi.name, *incoming)
                    && !unseen.ran_before_must(&fu.ssa, pred, -1)
                {
                    *incoming = unwritten;
                }
            }
        }
        for (&symbol, &(made, prior)) in &failure.written {
            let key = (fu.ssa.var_name(symbol).to_owned(), made | FAILED);
            maps.may_defs.insert(key, (failure.from, prior));
        }
    }
    FailedCatches(failures)
}
