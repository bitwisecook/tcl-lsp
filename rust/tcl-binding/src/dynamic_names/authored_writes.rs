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

//! Computed-name writes read as the source spells them, for advice only.

use super::{
    Commands, DynamicNameBarrier, statement_barrier_for_cfg, statement_barrier_with_commands,
    terminator_barrier_for_cfg, terminator_barrier_with_commands,
};
use crate::command_binding::cfg::Function as CfgFunction;
use crate::command_binding::ir::Statement;
use tcl_lexer::LexerConfig;
use tcl_registry::ArgRole;
use tcl_registry::facts::FactView;

/// Where a function writes names the program computes, for advice about a
/// read. No transform may rely on it: a command whose identity the source walk
/// lost is read as it is spelled, where [`dynamic_name_barrier_in`] takes it to
/// do anything.
#[derive(Debug, Clone, Default)]
pub struct AuthoredNameWrites {
    /// A write no block owns.
    unplaced: bool,
    /// Each write's block, and where the text of its statement ends.
    sites: Vec<(crate::command_binding::cfg::BlockId, u32)>,
}

impl AuthoredNameWrites {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.unplaced && self.sites.is_empty()
    }

    /// Whether some write may run before the read at offset `at` of `block`.
    /// The words of the writing statement itself are read before it writes.
    #[must_use]
    pub fn may_precede(
        &self,
        cfg: &CfgFunction,
        block: crate::command_binding::cfg::BlockId,
        at: u32,
    ) -> bool {
        self.unplaced
            || self.sites.iter().any(|&(site, end)| {
                if site == block {
                    end <= at
                } else {
                    reaches(cfg, site, block)
                }
            })
    }
}

pub(super) fn reaches(
    cfg: &CfgFunction,
    from: crate::command_binding::cfg::BlockId,
    to: crate::command_binding::cfg::BlockId,
) -> bool {
    let mut seen = std::collections::HashSet::from([from]);
    let mut work = vec![from];
    while let Some(block) = work.pop() {
        if block == to {
            return true;
        }
        work.extend(
            cfg.block_successors(block)
                .into_iter()
                .filter(|next| seen.insert(*next)),
        );
    }
    false
}

/// [`AuthoredNameWrites`] over the blocks `executable` admits.
#[must_use]
pub fn authored_name_writes_in(
    cfg: &CfgFunction,
    registry: FactView<'_>,
    config: LexerConfig,
    executable: impl Fn(&crate::command_binding::cfg::BlockId) -> bool,
) -> AuthoredNameWrites {
    let spelled = Commands::spelled(registry, &cfg.declared_frame_effects);
    let writes = |proved: DynamicNameBarrier, authored: &dyn Fn() -> DynamicNameBarrier| {
        proved.writes && (proved != DynamicNameBarrier::OPAQUE_SCRIPT || authored().writes)
    };
    let mut sites: Vec<_> = cfg
        .facts
        .authored_frame_writes
        .iter()
        .copied()
        .filter(|(block, _)| executable(block))
        .collect();
    for (id, block) in cfg.blocks.iter().filter(|(id, _)| executable(id)) {
        for (index, stmt) in block.statements.iter().enumerate() {
            if writes(
                statement_barrier_for_cfg(stmt, (cfg, *id, index), registry, config),
                &|| statement_barrier_with_commands(stmt, None, spelled, config),
            ) {
                sites.push((*id, stmt.span().end()));
            }
        }
        if block.terminator.as_ref().is_some_and(|terminator| {
            writes(
                terminator_barrier_for_cfg(terminator, cfg, registry, config),
                &|| terminator_barrier_with_commands(terminator, spelled, config),
            )
        }) {
            sites.push((*id, u32::MAX));
        }
    }
    AuthoredNameWrites {
        unplaced: cfg.facts.authored_frame_writes_unplaced,
        sites,
    }
}

/// Whether every command `stmt` runs by substituting, as its words spell
/// them, is one the registry ships. [`authored_name_writes_in`] then reads
/// what they compute, where no retained lookup covers them.
#[must_use]
pub fn substitutes_only_shipped_commands(
    stmt: &Statement,
    registry: FactView<'_>,
    config: LexerConfig,
) -> bool {
    stmt.tokens().is_some_and(|tokens| {
        tokens.argv_texts.iter().all(|word| {
            substituted_commands_all(word, config, 0, &|head, _| {
                registry
                    .get(tcl_syntax::naming::without_leading_colons(head))
                    .is_some()
            })
        })
    })
}

/// Whether no command `text` substitutes, as it is spelled, may set or remove
/// a variable of the frame it runs in.
pub(super) fn sets_no_variable(text: &str, registry: FactView<'_>) -> bool {
    substituted_commands_all(text, super::lexer_config_for(registry), 0, &|head, args| {
        let roles = [
            ArgRole::VarWrite,
            ArgRole::Body,
            ArgRole::Expr,
            ArgRole::CommandPrefix,
        ];
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        !head.contains(['$', '['])
            && registry
                .get_for_surface(head, registry.own_surface_query())
                .is_none_or(|spec| spec.frame_effect.is_none())
            && roles
                .iter()
                .all(|&role| registry.arg_indices_for_role(head, &args, role).is_empty())
    })
}

/// Whether `accepts` holds for the head and arguments of every command `word`
/// substitutes, at any depth.
fn substituted_commands_all(
    word: &str,
    config: LexerConfig,
    depth: u32,
    accepts: &dyn Fn(&str, &[String]) -> bool,
) -> bool {
    if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return false;
    }
    crate::var_refs::command_subst_texts_with_config(word, config)
        .iter()
        .flat_map(|script| {
            tcl_source::segment::segment_commands_with_offset_and_config(script, 0, config)
        })
        .all(|command| {
            command
                .texts
                .split_first()
                .is_none_or(|(head, args)| accepts(head, args))
                && command
                    .texts
                    .iter()
                    .all(|word| substituted_commands_all(word, config, depth + 1, accepts))
        })
}
