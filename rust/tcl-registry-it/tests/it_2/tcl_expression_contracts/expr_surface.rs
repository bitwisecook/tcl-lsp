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

use tcl_dialect::TclVersion;
use tcl_registry::expr_surface::RuntimeExprSurface;
use tcl_syntax::expr::BinOp;
use tcl_syntax::expr::parser::parse_expr;

#[test]
fn tip461_operators_follow_the_profile_grammar_base() {
    crate::install_surfaces();
    let old = RuntimeExprSurface::for_tcl_version(TclVersion::V8_6);
    let modern = RuntimeExprSurface::for_tcl_version(TclVersion::V9_0);

    // TP: the 9.0 string-ordering operator is accepted at its floor.
    assert!(modern.supports_operator(BinOp::StrLt));
    // FN: the same operator is rejected before its floor.
    assert!(!old.supports_operator(BinOp::StrLt));
    // TN: a base operator remains valid in both releases.
    assert!(old.supports_operator(BinOp::Add));
    // FP guard: the failure has the C grammar classification and wording.
    let node = parse_expr("{a} lt {b}", None);
    let error = old.validate(&node).expect_err("8.6 must reject lt");
    assert_eq!(error.error_code(), "TCL PARSE EXPR BAREWORD");
    assert_eq!(
        error.message("{a} lt {b}"),
        "invalid bareword \"lt\"\nin expression \"{a} lt {b}\";\nshould be \"$lt\" or \"{lt}\" or \"lt(...)\" or ..."
    );
}

/// The word-form operators are an `f5-tcl` **trunk** fact — measured
/// valid in tmsh and iApp `expr` too, not iRules-only
/// (`docs/design/f5/bigip-irule-parser-measurements.md` §4a). The surface
/// reads the acceptance off the family's `ExprGrammar` word table, so
/// every F5Tcl-cored profile admits them while plain Tcl stays
/// byte-identical.
#[test]
fn f5_word_operators_follow_the_family_expr_grammar() {
    crate::install_surfaces();
    let word_ops = [
        BinOp::WordAnd,
        BinOp::WordOr,
        BinOp::Contains,
        BinOp::StartsWith,
        BinOp::EndsWith,
        BinOp::StrEquals,
        BinOp::Matches,
        BinOp::MatchesGlob,
        BinOp::MatchesRegex,
    ];
    for name in ["f5-irules", "f5-tmsh", "f5-iapps"] {
        let surface = RuntimeExprSurface::for_profile(
            tcl_registry::model::ingress::resolve_environment(name).analyser_profile(),
        );
        for op in word_ops {
            assert!(surface.supports_operator(op), "{name}: {op:?}");
        }
        // The shared 8.4-core word operators remain valid too.
        assert!(surface.supports_operator(BinOp::StrEq), "{name}: eq");
    }
    // Plain-Tcl parity: no release ever admits the F5 word forms.
    for version in [TclVersion::V8_4, TclVersion::V8_6, TclVersion::V9_1] {
        let surface = RuntimeExprSurface::for_tcl_version(version);
        for op in word_ops {
            assert!(!surface.supports_operator(op), "{version:?}: {op:?}");
        }
    }
    // The config-schema `f5-bigip` identity has no Tcl expr surface of
    // its own and is deliberately excluded from the family derivation.
    assert!(
        tcl_registry::model::ingress::resolve_environment("f5-bigip")
            .analyser_profile()
            .f5_core_expr_grammar()
            .is_none()
    );
}
