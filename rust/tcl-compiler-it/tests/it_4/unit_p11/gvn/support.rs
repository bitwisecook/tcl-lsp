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

//! The helpers `tcl-compiler/src/gvn/tests.rs` shared with its test modules.

use std::collections::HashMap as Map;
use tcl_compiler::command_binding::cfg::{BlockId, Function};
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::ssa::{SsaBlock, SsaFunction, SsaStatement};
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

/// The catalogue a document under `environment` is analysed against: the
/// shipped registry projected for that release's analyser profile.
pub(super) fn release_registry(environment: &str) -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment(environment).analyser_profile(),
    )
}

/// A bare SSA shell (no blocks) for tests that only need the variable
/// interner to resolve canonicalisation names.
pub(super) fn bare_ssa() -> SsaFunction {
    SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()])
}

/// The [`BlockId`] a block name was interned to in `cfg`.
pub(super) fn id_of(cfg: &Function, name: &str) -> BlockId {
    cfg.block_id(name).expect("interned")
}

pub(super) fn llength_call() -> Statement {
    llength_call_at(0, 0)
}

pub(super) fn llength_call_at(start: u32, end: u32) -> Statement {
    Statement::Call {
        span: Span::new(start, end),
        command: "llength".into(),
        canonical_command: None,
        args: vec!["$x".into()],
        defs: Vec::new(),
        reads: Vec::new(),
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    }
}

pub(super) fn ssa_stmt_for(
    ssa: &mut SsaFunction,
    stmt: Statement,
    uses_x_ver: Option<u32>,
) -> SsaStatement {
    let mut uses = Map::new();
    if let Some(v) = uses_x_ver {
        uses.insert(ssa.intern_var("x"), v);
    }
    SsaStatement {
        statement: stmt,
        uses,
        defs: Map::new(),
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    }
}

pub(super) fn empty_ssa_block(name: &str) -> SsaBlock {
    SsaBlock {
        name: name.into(),
        phis: Vec::new(),
        statements: Vec::new(),
        entry_versions: Map::new(),
        exit_versions: Map::new(),
    }
}

/// Every block of a hand-built CFG, as the executable set. These tests
/// exercise the loop / availability machinery on CFGs with no SCCP run,
/// so they hand it the whole CFG, stating the premise at the call site
/// instead of deriving it inside the pass.
pub(super) fn all_blocks(cfg: &Function) -> std::collections::HashSet<BlockId> {
    cfg.blocks.keys().copied().collect()
}
