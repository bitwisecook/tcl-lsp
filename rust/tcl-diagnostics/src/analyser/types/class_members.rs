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

//! Per-object member state: the folded `oo::objdefine` effects on one
//! receiver binding.

use super::logical_object_members::LogicalSourceObjectMemberState;
use std::collections::HashMap;
use tcl_binding::declarations::MethodDef;

/// Effective **per-object member state** for one receiver binding — the
/// durable home for `oo::objdefine` effects, folded in source
/// order across every block on the same binding (the same binding identity
/// [`ObjectMethodDef::objdefine_offset`](tcl_model::class_members::ObjectMethodDef::objdefine_offset) anchors: the innermost proc / method
/// body declaring the receiver variable, or the top level).
///
/// [`AnalysisResult::object_methods`] stays the per-block *declaration*
/// record (navigation to each declared member, reassignment abstention);
/// this is the *folded* record — what the object's own table and visibility
/// look like after the last walked block — which is what dispatch-order
/// consumers (definition, completion) and the `oo::objdefine` W315 need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectMemberState {
    /// Independently selected Logical source names and visibility masks.
    pub logical_source_members: Option<LogicalSourceObjectMemberState>,
    /// The object's own member table after every walked block: declared
    /// methods, minus retractions, with renames applied — each entry
    /// carrying its effective visibility.
    pub methods: HashMap<String, MethodDef>,
    /// Names this binding's blocks explicitly `export` — including names the
    /// object's *class* provides, which is exactly the flip that had nowhere
    /// to live.  Kept mutually exclusive with
    /// [`Self::unexports`], last writer wins, the same contract as the
    /// class-side pairs.
    pub exports: std::collections::HashSet<String>,
    /// Names explicitly `unexport`ed — see [`Self::exports`].
    pub unexports: std::collections::HashSet<String>,
    /// Byte offset of the binding's first `oo::objdefine` receiver word —
    /// the anchor a consumer resolves to a variable binding, exactly as
    /// [`ObjectMethodDef::objdefine_offset`](tcl_model::class_members::ObjectMethodDef::objdefine_offset) is resolved.
    pub anchor_offset: u32,
    /// True when any contributing block ran under a conditional: the
    /// cross-block table is then not order-provable, and the per-object
    /// W315 abstains rather than judge retractions against it.
    pub conditional: bool,
}
