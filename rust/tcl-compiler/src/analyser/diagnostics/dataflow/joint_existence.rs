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

//! Two variables of which one exists only with the other (#3814).

use rustc_hash::FxHashMap;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{CommandRegistry, Traits};

use super::super::helpers::may_be_linked;
use super::read_verdict::{Read, ReadFrame};
use crate::cfg::BlockId;
use crate::compilation_unit::{ExistencePoint, FunctionUnit};
use crate::ir::Statement;
use crate::naming::split_element_ref;
use crate::ssa::{SsaStatement, Symbol};
use crate::unseen_effects::FunctionCode;

/// Which of two variables exist: the set of the cases that may hold, a bit
/// for each. The guard's variable is the low bit of a case, and the one that
/// is read the high bit.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Cases(u8);

impl Cases {
    const NONE: Self = Self(0);
    const NEITHER: Self = Self(1);
    const ANY: Self = Self(0b1111);
    const GUARD: u8 = 1;
    const READ: u8 = 2;

    const fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The cases after something leaves `variable` bound or unbound, or
    /// either.
    fn after(self, variable: u8, fact: Existence) -> Self {
        let mut cases = Self::NONE;
        for case in (0..4).filter(|case| self.0 & 1 << case != 0) {
            if fact != Existence::Unbound {
                cases.0 |= 1 << (case | variable);
            }
            if !matches!(fact, Existence::Bound(_)) {
                cases.0 |= 1 << (case & !variable);
            }
        }
        cases
    }

    /// The cases in which `variable` exists.
    fn with(self, variable: u8) -> Self {
        let held = (0..4).filter(|case| case & variable != 0);
        Self(self.0 & held.fold(0, |mask, case| mask | 1 << case))
    }
}

/// Whether the variable of `read` exists there, as following it together with
/// one that an `info exists` guard tests shows.
pub(super) fn exists_beside_a_guarded_name(
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    read: &Read<'_>,
    code: &FunctionCode<'_>,
) -> bool {
    // `frame.supp` and the rest say what else may write a name.
    let is_own = |name: &str| {
        split_element_ref(name).is_none()
            && !frame.params.contains(name)
            && !frame.scope_aliases.contains(name)
            && !may_be_linked(fu, name, code.registry)
            && !frame.extra_known_defined.contains(name)
            && !frame.supp.suppresses(name)
            && !(frame.unseen).may_supply_by_name(name, (read.block, read.index), code)
    };
    frame.in_procedure
        && is_own(read.name)
        && !fu.ssa.blocks.values().any(|block| {
            let mut statements = block.statements.iter();
            statements.any(|statement| may_unset_unseen(fu, statement, read.name, code.registry))
        })
        && (fu.sccp.existence_guards.iter()).any(|(guard, _, _)| {
            guard != read.name && is_own(guard) && exists_with(fu, guard, read)
        })
}

/// Whether `statement` unsets a name it computes, or has a script that spells
/// `name` and whose effect on it is not known.
fn may_unset_unseen(
    fu: &FunctionUnit,
    statement: &SsaStatement,
    name: &str,
    registry: &CommandRegistry,
) -> bool {
    let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = &statement.statement
    else {
        return false;
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let head = statement.statement.canonical_command_or_source();
    let traits = registry.invocation_traits(head, &words, registry.own_surface_query());
    let computed = |word: &&str| word.contains(['$', '[']);
    let spells = |word: &&str| {
        let mut names = word.split(|c: char| !c.is_alphanumeric() && c != '_');
        word.contains(char::is_whitespace) && names.any(|part| part == name)
    };
    let writes = |symbol: &Symbol| fu.ssa.var_name(*symbol) == name;
    (traits.contains(Traits::DESTROYS_VARIABLE) && words.iter().any(computed))
        || (words.iter().any(spells) && !statement.defs.keys().any(writes))
}

/// Whether the variable of `read` exists in each case that may hold there.
fn exists_with(fu: &FunctionUnit, guard: &str, read: &Read<'_>) -> bool {
    let after = |cases: Cases, statement: &SsaStatement| {
        statement
            .defs
            .iter()
            .fold(cases, |cases, (&symbol, &version)| {
                let variable = match fu.ssa.var_name(symbol) {
                    name if name == guard => Cases::GUARD,
                    name if name == read.name => Cases::READ,
                    _ => return cases,
                };
                let fact = match fu.existence(symbol, ExistencePoint::Version(version)) {
                    FactView::Domain(DomainFact::Existence(fact)) => fact,
                    _ => Existence::MayBound,
                };
                cases.after(variable, fact)
            })
    };
    // What a failing or jumping command leaves is not followed.
    let enters = |from: BlockId, to: BlockId| {
        let edge = (from, to);
        let guards = &fu.sccp.existence_guards;
        move |cases: Cases| {
            if fu.cfg.exception_edges.contains(&edge) {
                Cases::ANY
            } else if (guards.iter()).any(|(name, test, at)| name == guard && (*test, *at) == edge)
            {
                cases.with(Cases::GUARD)
            } else {
                cases
            }
        }
    };
    let mut entries = FxHashMap::from_iter([(fu.cfg.entry, Cases::NEITHER)]);
    let mut pending = vec![fu.cfg.entry];
    while let Some(id) = pending.pop() {
        let Some(block) = fu.ssa.blocks.get(&id) else {
            return false;
        };
        let cases = block.statements.iter().fold(entries[&id], after);
        for next in fu.cfg.block_successors(id) {
            let known = entries.entry(next).or_insert(Cases::NONE);
            let joined = known.join(enters(id, next)(cases));
            if joined != *known {
                *known = joined;
                pending.push(next);
            }
        }
    }
    let (Some(&entry), Some(block)) = (entries.get(&read.block), fu.ssa.blocks.get(&read.block))
    else {
        return false;
    };
    let before = usize::try_from(read.index).unwrap_or(block.statements.len());
    let cases = (block.statements.iter().take(before)).fold(entry, after);
    // No case: what set the guard's variable was not seen.
    cases != Cases::NONE && cases == cases.with(Cases::READ)
}
