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

//! Original scalar compiler operands and their actual registration scopes.

pub use tcl_native_model::native_scalar_compilation::*;

use crate::native_compilation::NativeCompilationWordShape as Shape;
use tcl_dialect::TclVersion;

/// The compile-time constant a scalar instruction folds to, which names the
/// core's representation evidence.
pub trait NativeScalarCompiledConstant {
    /// What the compiler pushes in this instruction's place when it knows
    /// every operand (`TclWordKnownAtCompileTime`: a simple word in 8.4, a
    /// static backslash word too from 8.5), and the representation that
    /// value carries; `None` where the instruction runs. 8.4 to 9.0 push the
    /// length of a known string as a literal, a pure string whose pooled
    /// object may carry anything (tclCompCmds.c `STR_LENGTH`,
    /// `TclCompileStringLenCmd`); 9.1 pushes an integer object.
    #[must_use]
    fn compiled_constant(
        self,
        operands: &[Shape],
        version: TclVersion,
    ) -> Option<crate::value_transfer::RepresentationEvidence>;
}

impl NativeScalarCompiledConstant for NativeScalarOperation {
    fn compiled_constant(
        self,
        operands: &[Shape],
        version: TclVersion,
    ) -> Option<crate::value_transfer::RepresentationEvidence> {
        use crate::value_transfer::RepresentationEvidence;
        let Self::StringLength = self else {
            return None;
        };
        let [operand] = operands else {
            return None;
        };
        let known = matches!(
            operand,
            Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
        ) || (*operand == Shape::BackslashLiteral && version >= TclVersion::V8_5);
        known.then_some(if version >= TclVersion::V9_1 {
            RepresentationEvidence::Constructed(crate::TclType::Int)
        } else {
            RepresentationEvidence::Unknown
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_length_is_a_literal_before_9_1() {
        use crate::value_transfer::RepresentationEvidence;
        let length = NativeScalarOperation::StringLength;
        for version in [
            TclVersion::V8_4,
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
        ] {
            for shape in [Shape::Literal, Shape::QuotedLiteral, Shape::BracedLiteral] {
                assert_eq!(
                    length.compiled_constant(&[shape], version),
                    Some(RepresentationEvidence::Unknown),
                    "{version:?} {shape:?}"
                );
            }
            assert_eq!(
                length.compiled_constant(&[Shape::Substituted], version),
                None
            );
        }
        assert_eq!(
            length.compiled_constant(&[Shape::BackslashLiteral], TclVersion::V8_4),
            None
        );
        assert_eq!(
            length.compiled_constant(&[Shape::BackslashLiteral], TclVersion::V8_6),
            Some(RepresentationEvidence::Unknown)
        );
        assert_eq!(
            length.compiled_constant(&[Shape::Literal], TclVersion::V9_1),
            Some(RepresentationEvidence::Constructed(crate::TclType::Int))
        );
        assert_eq!(
            NativeScalarOperation::ListLength
                .compiled_constant(&[Shape::Literal], TclVersion::V8_6),
            None
        );
    }
}
