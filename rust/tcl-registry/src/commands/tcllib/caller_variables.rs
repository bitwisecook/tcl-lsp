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

//! The variables of the caller that the commands of the package tables read
//! or write.
//!
//! These procedures take the name of a variable and link it with `upvar`, or
//! set it with `uplevel`. A table row holds no roles, so they are listed here
//! and [`mark`] adds them to the specs.

use crate::prelude::*;
use crate::spec::ArgRoleResolver;
use crate::value_transfer::builtins::MayWriteSemantics;
use crate::value_transfer::tcllib::{WRITES_ANY_KIND, WRITES_UNAUTHORED};

/// Where a command takes the names.
enum Names {
    At(&'static [(u8, ArgRole)]),
    /// The words of the call decide.
    By(ArgRoleResolver),
    /// Every word.
    All,
}

/// A command, its variables, the traits of its reads and writes, and what it
/// writes.
type Row = (
    &'static str,
    Names,
    Traits,
    Option<&'static MayWriteSemantics>,
);

const FIRST_WORD: Names = Names::At(&[(0, ArgRole::VarWrite)]);

const EVERY_WORD: &[RepeatedArgLayout] = &[RepeatedArgLayout::every(ArgRole::VarWrite, 0)];

const WRITES: Option<&MayWriteSemantics> = Some(&WRITES_UNAUTHORED);

const ROWS: &[Row] = &[
    (
        "doctools::cvs::scanLog",
        Names::At(&[
            (1, ArgRole::VarWrite),
            (2, ArgRole::VarWrite),
            (3, ArgRole::VarWrite),
        ]),
        Traits::CONDITIONAL_VARIABLE_WRITE,
        Some(&WRITES_ANY_KIND),
    ),
    (
        "doctools::cvs::toChangeLog",
        Names::At(&[
            (0, ArgRole::VarRead),
            (1, ArgRole::VarRead),
            (2, ArgRole::VarRead),
        ]),
        Traits::empty(),
        None,
    ),
    (
        "grammar::peg::interp::parse",
        Names::At(&[(1, ArgRole::VarWrite), (2, ArgRole::VarWrite)]),
        Traits::CONDITIONAL_VARIABLE_WRITE,
        WRITES,
    ),
    (
        "html::extractParam",
        Names::By(extracted_param),
        Traits::CONDITIONAL_VARIABLE_WRITE,
        WRITES,
    ),
    (
        "html::set",
        FIRST_WORD,
        Traits::UNCONDITIONAL_VARIABLE_WRITE,
        WRITES,
    ),
    (
        "html::tableFromArray",
        Names::At(&[(0, ArgRole::VarRead)]),
        Traits::TOLERATES_ABSENT_VAR_READ,
        None,
    ),
    (
        "html::varEmpty",
        Names::At(&[(0, ArgRole::VarRead)]),
        Traits::TOLERATES_ABSENT_VAR_READ,
        None,
    ),
    (
        "log::logarray",
        Names::At(&[(1, ArgRole::VarRead)]),
        Traits::empty(),
        None,
    ),
    (
        "math::bignum::clearbit",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::bignum::setbit",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::dgetrf",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::dger",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::setcol",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::setelem",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::setrow",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::swapcols",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "math::linearalgebra::swaprows",
        FIRST_WORD,
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "ncgi::import",
        Names::By(imported_value),
        Traits::UNCONDITIONAL_VARIABLE_WRITE.union(Traits::TAINT_SOURCE),
        WRITES,
    ),
    (
        "ncgi::importAll",
        Names::All,
        Traits::UNCONDITIONAL_VARIABLE_WRITE.union(Traits::TAINT_SOURCE),
        WRITES,
    ),
    (
        "rest::create_interface",
        Names::At(&[(0, ArgRole::VarRead)]),
        Traits::TOLERATES_ABSENT_VAR_READ,
        None,
    ),
    (
        "rest::substitute",
        Names::At(&[(1, ArgRole::VarWrite)]),
        Traits::READS_BEFORE_WRITE,
        WRITES,
    ),
    (
        "tie::info",
        Names::By(queried_array),
        Traits::TOLERATES_ABSENT_VAR_READ,
        None,
    ),
];

/// `html::extractParam param key ?varName?`: the key names the variable when
/// no other name is given.
fn extracted_param(args: &[&str]) -> Vec<(u8, ArgRole)> {
    second_name(args, 1)
}

/// `ncgi::import cginame ?tclname?`, likewise.
fn imported_value(args: &[&str]) -> Vec<(u8, ArgRole)> {
    second_name(args, 0)
}

/// The word after `first` when there is one that is not empty, else `first`.
fn second_name(args: &[&str], first: u8) -> Vec<(u8, ArgRole)> {
    let given = args
        .get(usize::from(first) + 1)
        .is_some_and(|word| !word.is_empty());
    vec![(first + u8::from(given), ArgRole::VarWrite)]
}

/// `tie::info ties arrayvarname`; the other queries take no array.
fn queried_array(args: &[&str]) -> Vec<(u8, ArgRole)> {
    match args {
        ["ties", _] => vec![(1, ArgRole::VarRead)],
        _ => Vec::new(),
    }
}

/// Add the roles of the listed commands to `specs`.
pub(super) fn mark(specs: &mut [CommandSpec]) {
    for (name, names, traits, writes) in ROWS {
        for spec in specs.iter_mut().filter(|spec| spec.name == *name) {
            match names {
                Names::At(roles) => spec.arg_roles = roles,
                Names::By(resolver) => {
                    spec.arg_role_resolver = Some(*resolver);
                    spec.arg_role_resolver_roles = if writes.is_some() {
                        &[ArgRole::VarWrite]
                    } else {
                        &[ArgRole::VarRead]
                    };
                }
                Names::All => {
                    spec.repeated_args = EVERY_WORD;
                }
            }
            spec.traits |= *traits;
            if let Some(semantics) = writes {
                spec.semantics = SemanticsDeclaration::Declared(*semantics);
            }
        }
    }
}
