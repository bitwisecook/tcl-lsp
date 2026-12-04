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

//! Source self-method and self-property references over the class relation
//! order of [`tcl_binding::command_binding::class_metadata`].

mod source_method_reference;

pub use source_method_reference::{
    OriginalSourceSelfMethodReference, OriginalSourceSelfMethodReferenceObligation,
    OriginalSourceSelfPropertyReference, OriginalSourceSelfPropertyReferenceObligation,
    original_source_self_method_references, original_source_self_property_references,
};
