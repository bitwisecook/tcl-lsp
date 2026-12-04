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

//! The solver over hand-built SSA: constants, phi joins, folded-type refinement and parameters.

use super::*;

/// A definition the static typing knows nothing of takes the type its
/// evaluation proved — the stated intrep, else the one the route
/// constructed — and a known static type stands, element facts and all.
#[test]
fn a_folded_type_refines_only_what_the_static_typing_leaves_unknown() {
    use crate::value_transfer::FoldedType;
    use tcl_registry::value_transfer::RepresentationEvidence;
    let stated = FoldedType {
        intrep: Some(TclType::String),
        shape: None,
        representation: RepresentationEvidence::Unknown,
    };
    let built = FoldedType {
        intrep: None,
        shape: None,
        representation: RepresentationEvidence::Constructed(TclType::ByteArray),
    };
    assert_eq!(
        refined_by_folded_type(TypeLattice::overdefined(), Some(&stated)),
        TypeLattice::of(TclType::String)
    );
    assert_eq!(
        refined_by_folded_type(TypeLattice::unknown(), Some(&built)),
        TypeLattice::of(TclType::ByteArray)
    );
    assert_eq!(
        refined_by_folded_type(TypeLattice::of(TclType::List), Some(&stated)),
        TypeLattice::of(TclType::List),
        "a known static type stands"
    );
    assert_eq!(
        refined_by_folded_type(TypeLattice::overdefined(), None),
        TypeLattice::overdefined()
    );
}
