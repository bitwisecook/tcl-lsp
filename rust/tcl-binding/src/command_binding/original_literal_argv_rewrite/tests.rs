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

use super::*;

#[test]
fn original_boolean_inversion_checks_leaf_token_coordinates() {
    let parser = ExprParseContext::for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile(),
    );
    let config = LexerConfig::for_profile(Some(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile(),
    ));
    let original = b"!($left eq $right)";
    let candidate = b"$left ne$right";
    let CheckedExprParse::Parsed(tree) =
        tcl_syntax::expr::parser::parse_expr_bytes_checked_with_context(original, &parser)
    else {
        panic!("checked original");
    };
    let CheckedExprParse::Parsed(mut proposed) =
        tcl_syntax::expr::parser::parse_expr_bytes_checked_with_context(candidate, &parser)
    else {
        panic!("checked candidate");
    };
    let original_tokens = expression_syntax_signature(original, &parser, config).unwrap();
    let candidate_tokens = expression_syntax_signature(candidate, &parser, config).unwrap();
    assert!(same_boolean_comparison_inversion(
        &tree,
        &proposed,
        &original_tokens,
        &candidate_tokens
    ));
    let ExprNode::Binary { left, .. } = &mut proposed else {
        panic!("candidate binary");
    };
    let ExprNode::Var { start, .. } = left.as_mut() else {
        panic!("original variable leaf");
    };
    *start += 1;
    assert!(!same_boolean_comparison_inversion(
        &tree,
        &proposed,
        &original_tokens,
        &candidate_tokens
    ));
}

#[test]
fn original_expression_gap_tree_checks_issued_leaf_positions() {
    let parser =
        ExprParseContext::for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let config = LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl8.6"));
    let original = b" 1 + 2 * 3 ";
    let CheckedExprParse::Parsed(tree) =
        tcl_syntax::expr::parser::parse_expr_bytes_checked_with_context(original, &parser)
    else {
        panic!("original checked Native tree");
    };
    assert!(same_expression_gaps(
        original, b"1+2*3", &parser, config, &tree
    ));
    for candidate in [b"1+2*4".as_slice(), b"1-2*3", b"1+2* 3 + 0"] {
        assert!(!same_expression_gaps(
            original, candidate, &parser, config, &tree
        ));
    }
    let mut wrong_position = tree.clone();
    let ExprNode::Binary { left, .. } = &mut wrong_position else {
        panic!("original binary");
    };
    let ExprNode::Literal { start, .. } = left.as_mut() else {
        panic!("original literal");
    };
    *start += 1;
    assert!(!same_expression_gaps(
        original,
        b"1+2*3",
        &parser,
        config,
        &wrong_position
    ));
    let strings = b"{a  b} eq {a  b}";
    let CheckedExprParse::Parsed(tree) =
        tcl_syntax::expr::parser::parse_expr_bytes_checked_with_context(strings, &parser)
    else {
        panic!("original checked strings");
    };
    assert!(!same_expression_gaps(
        strings,
        b"{a b}eq{a b}",
        &parser,
        config,
        &tree
    ));
}

#[test]
fn authored_braced_argument_roundtrip_keeps_input_channels_and_escape_boundaries_separate() {
    for version in tcl_dialect::TclVersion::ALL {
        let policy = NamePolicyProtocol::authored_tcl(version);
        let config = LexerConfig::for_dialect(version.dialect_profile_name());
        for image in [
            SourceImage::document(""),
            SourceImage::native(b"".as_slice()),
        ] {
            for value in [b"1 + 2".as_slice(), b"{plain}", b"a\\b"] {
                assert!(
                    braced_source_word(value, &image, config, policy).is_some(),
                    "{version:?} {:?} {value:?}",
                    image.channel()
                );
            }
            assert_eq!(
                braced_source_word(b"a\0b", &image, config, policy).is_some(),
                image.channel() == tcl_lexer::SourceChannel::NativeValue,
            );
            assert_eq!(
                braced_source_word(b"a\xc0\x80b", &image, config, policy).is_some(),
                image.channel() == tcl_lexer::SourceChannel::Document,
            );
            assert!(braced_source_word(b"a}b", &image, config, policy).is_none());
            assert!(braced_source_word(b"a\\\nb", &image, config, policy).is_none());
        }
    }
}
