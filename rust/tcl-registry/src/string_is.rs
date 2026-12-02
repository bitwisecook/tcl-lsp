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

//! Representation facts proved by successful string classification.

use crate::TclType;
use tcl_dialect::TclVersion;

/// Project the successful class test's representation into a registry type.
#[must_use]
pub fn string_is_member_type(args: &[&str]) -> Option<TclType> {
    use tcl_cmd_core::string_is::{MemberType, member_type};

    match member_type(args)? {
        MemberType::Integer => Some(TclType::Int),
        MemberType::Numeric => Some(TclType::Numeric),
        MemberType::Dictionary => Some(TclType::Dict),
    }
}

/// Conditional C class type under the independently selected invocation
/// family and release. Lexical numeral grammar supplies no class availability,
/// and this projection supplies no physical cache, frame or store effects.
#[must_use]
pub fn string_is_member_type_for_dialect(
    args: &[&str],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<TclType> {
    let point = dialect.execution_point()?;
    if point.family() != tcl_dialect::model::Family::Tcl {
        return None;
    }
    let version = point.tcl_version();
    // The class word abbreviates against the release's own class table.
    let class = tcl_cmd_core::string_is::resolve_class(
        args.first().copied()?,
        version.unwrap_or(tcl_dialect::TclVersion::V9_1),
    )
    .ok()?;
    (version.is_some() || tcl_cmd_core::string_is::classes(TclVersion::V8_4).contains(&class))
        .then(|| string_is_member_type(args))?
}
