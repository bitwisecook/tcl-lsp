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

//! Literal fold policies of Tcl command descriptors.

use tcl_cmd_core::literal_value::{parse_range, split_list};

pub(crate) fn fold_split(args: &[&str]) -> Option<String> {
    fold_split_versioned(args, None)
}

pub(crate) fn fold_split_versioned(
    args: &[&str],
    version: Option<tcl_dialect::TclVersion>,
) -> Option<String> {
    tcl_registry::value_transfer::evaluate_literal(
        &tcl_registry::value_transfer::builtins::SPLIT,
        "split",
        None,
        args,
        version,
    )
}

pub(crate) fn fold_lrange(args: &[&str]) -> Option<String> {
    let [source, first, last] = args else {
        return None;
    };
    let length = split_list(source)?.len();
    parse_range(first, last, length)?;

    let contract = tcl_registry::native_result::NativeResultContract::ListRange {
        list_at: 0,
        first_at: 1,
        last_at: 2,
    };
    let dialects = tcl_dialect::TclVersion::ALL
        .into_iter()
        .map(tcl_native_model::InvocationDialect::for_version)
        .chain([tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        )]);
    let mut result = None;
    for dialect in dialects {
        let arguments = tcl_registry::InvocationArguments::literals(args).with_dialect(dialect);
        let value = contract
            .select(arguments, 0)
            .constant_range_literal_result(arguments)?;
        if result.as_ref().is_some_and(|previous| previous != &value) {
            return None;
        }
        result = Some(value);
    }
    result
}

#[cfg(test)]
mod tests;
