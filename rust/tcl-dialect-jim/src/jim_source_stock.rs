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

//! Authored stock Jim class recipe.

use tcl_registry::definer::{SourceJimClassHelper as H, SourceJimClassRecipeData};

pub static RECIPE: SourceJimClassRecipeData = SourceJimClassRecipeData {
    suffixes: &[
        (H::BaseClass, Some(b"baseclass")),
        (H::Dispatcher, None),
        (H::New, Some(b"new")),
        (H::Finalize, Some(b"finalize")),
        (H::Method, Some(b"method")),
        (H::Variables, Some(b"vars")),
        (H::ClassVariables, Some(b"classvars")),
        (H::ClassName, Some(b"classname")),
        (H::Methods, Some(b"methods")),
        (H::DefaultConstructor, Some(b"defaultconstructor")),
        (H::ConstructorAlias, Some(b"constructor")),
        (H::Destroy, Some(b"destroy")),
        (H::Get, Some(b"get")),
        (H::Evaluate, Some(b"eval")),
    ],
    publications: &[
        H::Dispatcher,
        H::New,
        H::Finalize,
        H::Method,
        H::Variables,
        H::ClassVariables,
        H::ClassName,
        H::Methods,
        H::DefaultConstructor,
        H::ConstructorAlias,
        H::Destroy,
        H::Get,
        H::Evaluate,
    ],
    inherited_aliases: &[
        H::ClassName,
        H::ClassVariables,
        H::ConstructorAlias,
        H::DefaultConstructor,
        H::Destroy,
        H::Evaluate,
        H::Finalize,
        H::Get,
        H::Method,
        H::Methods,
        H::New,
        H::Variables,
    ],
    publication_preserves_references: true,
    object_command_footprint:
        tcl_registry::definer::SourceJimObjectCommandFootprint::GlobalGeneratedReference,
    inheritance_dependencies: &["lsort", "lmap", "info", "lindex", "split"],
    method_entry_dependencies: &[
        "exists", "uplevel", "lindex", "info", "set", "foreach", "upvar", "unset", "eval", "lsort",
        "dict", "ref",
    ],
    method_entry_reserved_locals: &[b"self", b"__", b"__body"],
    method_entry_self_name: "self",
    direct_dependencies: &[
        "set", "foreach", "dict", "proc", "if", "exists", "tailcall", "alias", "return",
    ],
};
