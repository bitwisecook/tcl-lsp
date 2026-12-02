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

//! Internal Safe Base procedures autoloadable from the pinned Tcl libraries.
//!
//! Presence and formal parameters were read from each pinned Tcl 8.4–9.1
//! interpreter. The runtime does not embed Safe Base, so these helpers have
//! no runtime backing; unknown effects remain conservative.

use tcl_registry::prelude::*;
use tcl_dialect::model::{Family, SpecSurface};

const TCL84_85: &[SpecSurface] = &[SpecSurface::core_in(Family::Tcl, &[("8.4", Some("8.6"))])];
const TCL85_86: &[SpecSurface] = &[SpecSurface::core_in(Family::Tcl, &[("8.5", Some("9.0"))])];

const ROWS: &[(&str, &[SpecSurface], Arity)] = &[
    ("safe::AddSubDirs", SpecSurface::ALL_TCL, Arity::exact(1)),
    ("safe::AliasEncoding", TCL85_86, Arity::at_least(2)),
    (
        "safe::AliasEncodingSystem",
        SpecSurface::TCL90_PLUS,
        Arity::at_least(1),
    ),
    (
        "safe::AliasExeName",
        SpecSurface::TCL86_PLUS,
        Arity::exact(1),
    ),
    (
        "safe::AliasFileSubcommand",
        SpecSurface::TCL86_PLUS,
        Arity::exact(3),
    ),
    (
        "safe::AliasGlob",
        SpecSurface::TCL86_PLUS,
        Arity::at_least(1),
    ),
    ("safe::AliasLoad", SpecSurface::ALL_TCL, Arity::at_least(2)),
    (
        "safe::AliasSource",
        SpecSurface::ALL_TCL,
        Arity::at_least(1),
    ),
    ("safe::AliasSubset", TCL84_85, Arity::at_least(3)),
    (
        "safe::BadSubcommand",
        SpecSurface::TCL86_PLUS,
        Arity::at_least(3),
    ),
    ("safe::CheckFileName", SpecSurface::ALL_TCL, Arity::exact(2)),
    ("safe::CheckInterp", SpecSurface::ALL_TCL, Arity::exact(1)),
    ("safe::DeleteHookName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::DetokPath", SpecSurface::TCL90_PLUS, Arity::exact(2)),
    (
        "safe::DirInAccessPath",
        SpecSurface::TCL86_PLUS,
        Arity::exact(2),
    ),
    ("safe::Exists", SpecSurface::TCL84, Arity::exact(1)),
    (
        "safe::FileInAccessPath",
        SpecSurface::ALL_TCL,
        Arity::exact(2),
    ),
    ("safe::GetAccessPath", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::InterpCreate", SpecSurface::TCL8X, Arity::exact(5)),
    (
        "safe::InterpCreate",
        SpecSurface::TCL90_PLUS,
        Arity::exact(7),
    ),
    ("safe::InterpInit", SpecSurface::TCL8X, Arity::exact(5)),
    ("safe::InterpInit", SpecSurface::TCL90_PLUS, Arity::exact(7)),
    ("safe::InterpNested", SpecSurface::ALL_TCL, Arity::exact(0)),
    ("safe::InterpSetConfig", SpecSurface::TCL8X, Arity::exact(5)),
    (
        "safe::InterpSetConfig",
        SpecSurface::TCL90_PLUS,
        Arity::exact(7),
    ),
    ("safe::InterpStateName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::InterpStatics", SpecSurface::ALL_TCL, Arity::exact(0)),
    ("safe::IsInterp", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::Lappend", SpecSurface::TCL84, Arity::at_least(0)),
    ("safe::Log", SpecSurface::TCL84, Arity::new(2, 3)),
    ("safe::Log", SpecSurface::TCL85_PLUS, Arity::at_least(0)),
    ("safe::NestedOk", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::NestedOkName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::PathListName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::PathNumberName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::PathToken", SpecSurface::TCL84, Arity::new(1, 2)),
    ("safe::PathToken", SpecSurface::TCL85_PLUS, Arity::exact(1)),
    (
        "safe::RejectExcessColons",
        SpecSurface::TCL86_PLUS,
        Arity::exact(1),
    ),
    ("safe::Set", SpecSurface::TCL84, Arity::at_least(0)),
    ("safe::Setup", SpecSurface::TCL86_PLUS, Arity::exact(0)),
    ("safe::StaticsOk", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::StaticsOkName", SpecSurface::TCL84, Arity::exact(1)),
    ("safe::Subset", TCL84_85, Arity::at_least(3)),
    (
        "safe::SyncAccessPath",
        SpecSurface::ALL_TCL,
        Arity::exact(1),
    ),
    ("safe::Toplevel", SpecSurface::TCL84, Arity::at_least(0)),
    ("safe::TranslatePath", SpecSurface::ALL_TCL, Arity::exact(2)),
    ("safe::Unset", SpecSurface::TCL84, Arity::at_least(0)),
    ("safe::VarName", SpecSurface::TCL86_PLUS, Arity::exact(1)),
    (
        "safe::VirtualPathListName",
        SpecSurface::TCL84,
        Arity::exact(1),
    ),
];

pub fn specs() -> Vec<CommandSpec> {
    ROWS.iter()
        .map(|&(name, surface, arity)| CommandSpec {
            name,
            surface: Some(surface),
            arity,
            runtime_backing: tcl_registry::runtime_backing::RuntimeBacking::None,
            ..CommandSpec::DEFAULT
        })
        .collect()
}
