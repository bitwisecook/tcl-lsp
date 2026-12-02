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

//! `TclOO`: the `oo::class` / `oo::define` member table, built-in object methods, manufacturers and grammars.

use super::{DeclaredMemberVisibility, MemberOptionValue, OptionalMemberArgument};
use crate::ArgRole;
use tcl_dialect::model::SpecSurface;

/// Tcl 9's `method NAME ?EXPORT-FLAG? PARAMS BODY` declaration flags.
///
/// These are intentionally a closed registry vocabulary rather than arbitrary
/// `-word` parsing: Tcl rejects every other spelling at this position.
pub(super) const TCLOO_METHOD_VISIBILITY_OPTIONS: &[MemberOptionValue] = &[
    MemberOptionValue {
        value: "-export",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Public),
    },
    MemberOptionValue {
        value: "-private",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Private),
    },
    MemberOptionValue {
        value: "-unexport",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Unexported),
    },
];

/// The optional `TclOO` method visibility word shared by `TclOO` and Clay.
pub const TCLOO_METHOD_VISIBILITY_ARGUMENT: OptionalMemberArgument = OptionalMemberArgument {
    // The method name is fixed; the optional flag appears before params/body.
    position: 1,
    values: TCLOO_METHOD_VISIBILITY_OPTIONS,
};

/// The `namespace path` a `TclOO` member body runs with — see
/// [`super::DefinitionBodyGrammar::member_body_namespace_path`].
///
/// Exposed on its own so a consumer holding only the analyser's
/// "this frame resolves like a `TclOO` method body" flag (rather than the
/// whole grammar) still reads the path from registry data.
pub const TCLOO_MEMBER_BODY_NAMESPACE_PATH: &[&str] = &["::oo::Helpers"];

/// The commands Tcl creates in a fresh `TclOO` object's private namespace:
/// `info commands [info object namespace $o]::*` answers `my` on tclsh 8.6
/// and `my myclass` on 9.0 and 9.1. Both are listed, so a consumer that does
/// not separate the releases still treats `myclass` as possibly local.
pub const TCLOO_RECEIVER_NAMESPACE_COMMANDS: &[&str] = &["my", "myclass"];
