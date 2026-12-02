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

//! Roles agreed by closed operand possibilities, without execution authority.

use super::CommandRegistry;
use crate::{
    ArgRole, InvocationArguments, InvocationWord, RoleOperandAlternatives, RoleOperandValues,
};
use std::collections::BTreeSet;

const MAX_ROLE_CASES: usize = 64;
const MAX_OPERAND_VALUES: usize = 8;
const MAX_OPERAND_BYTES: usize = 8192;

impl CommandRegistry {
    /// Project roles only when all closed, bounded operand cases agree.
    /// Unknown words keep their actual shape; this query cannot establish a
    /// singleton value, native object, handler, body or executable operation.
    #[must_use]
    pub fn arg_role_assignments_consensus(
        &self,
        name: &str,
        arguments: InvocationArguments<'_>,
        alternatives: &[RoleOperandAlternatives<'_>],
        wanted: &[ArgRole],
    ) -> Option<Vec<(usize, ArgRole)>> {
        let count = arguments.exact_argv_len()?;
        if count != arguments.len() {
            return None;
        }
        let mut words = (0..count)
            .map(|index| arguments.get(index))
            .collect::<Option<Vec<_>>>()?;
        let mut selected = BTreeSet::new();
        let mut varying = Vec::new();
        let mut cases = 1usize;
        for operand in alternatives {
            if operand.argument >= count || !selected.insert(operand.argument) {
                return None;
            }
            let RoleOperandValues::Closed(values) = operand.values else {
                return None;
            };
            let values = values.iter().map(String::as_str).collect::<BTreeSet<_>>();
            if values.is_empty()
                || values.len() > MAX_OPERAND_VALUES
                || values
                    .iter()
                    .try_fold(0usize, |sum, value| sum.checked_add(value.len()))?
                    > MAX_OPERAND_BYTES
                || arguments
                    .literal_at(operand.argument)
                    .is_some_and(|literal| values.iter().any(|&value| value != literal))
            {
                return None;
            }
            cases = cases.checked_mul(values.len())?;
            if cases > MAX_ROLE_CASES {
                return None;
            }
            let values = values.into_iter().collect::<Vec<_>>();
            if let [value] = values.as_slice() {
                words[operand.argument] = InvocationWord::Literal(value);
            } else {
                varying.push((operand.argument, values));
            }
        }
        let mut agreed = None;
        visit_cases(
            self,
            name,
            arguments,
            wanted,
            &varying,
            &mut words,
            &mut agreed,
        )?;
        agreed
    }
}

fn visit_cases<'a>(
    registry: &CommandRegistry,
    name: &str,
    original: InvocationArguments<'a>,
    wanted: &[ArgRole],
    varying: &[(usize, Vec<&'a str>)],
    words: &mut [InvocationWord<'a>],
    agreed: &mut Option<Vec<(usize, ArgRole)>>,
) -> Option<()> {
    if let Some(((index, values), remaining)) = varying.split_first() {
        for value in values {
            words[*index] = InvocationWord::Literal(value);
            visit_cases(registry, name, original, wanted, remaining, words, agreed)?;
        }
        return Some(());
    }
    let arguments = InvocationArguments::structured(words);
    let arguments = original
        .dialect()
        .map_or(arguments, |dialect| arguments.with_dialect(dialect));
    let roles = registry.arg_role_assignments_words(name, arguments, wanted)?;
    if let Some(previous) = agreed {
        if *previous != roles {
            return None;
        }
    } else {
        *agreed = Some(roles);
    }
    Some(())
}
