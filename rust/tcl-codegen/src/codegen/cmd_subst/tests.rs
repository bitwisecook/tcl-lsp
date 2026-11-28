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
fn a_builtin_is_named_by_any_root_marker() {
    // tclsh8.5, 8.6, 9.0 and 9.1, `tcl::unsupported::disassemble script`:
    //   set x 1, ::set x 1, :::set x 1, ::::set x 1 -> push push storeStk done
    // A colon run of two or more is one root marker in every release.
    for head in ["set", "::set", ":::set", "::::set"] {
        assert!(names_builtin(head, "set"), "{head}");
    }
    for head in [":set", "n::set", "::n::set", "sett"] {
        assert!(!names_builtin(head, "set"), "{head}");
    }
    assert!(names_builtin("tcl::dict::with", "tcl::dict::with"));
    assert!(!names_builtin("::tcl::dict::with", "tcl::dict::with"));
}

// unroll_nested_set.

#[test]
fn unroll_simple() {
    let r = unroll_nested_set("[set y [set z 42]]").unwrap();
    assert_eq!(r, vec!["y", "z", "42"]);
}

#[test]
fn unroll_not_nested() {
    assert!(unroll_nested_set("hello").is_none());
}

// is_pure_cmd_subst.

#[test]
fn pure_cmd_subst_simple() {
    assert!(is_pure_cmd_subst("[expr {1+2}]"));
}

#[test]
fn pure_cmd_subst_nested() {
    assert!(is_pure_cmd_subst("[set x [set y 1]]"));
}

#[test]
fn pure_cmd_subst_not() {
    assert!(!is_pure_cmd_subst("hello"));
    assert!(!is_pure_cmd_subst("[a] [b]"));
    assert!(!is_pure_cmd_subst("[llength $args]:[join $args ,]"));
}

// has_command_separator.

#[test]
fn separator_semicolon() {
    assert!(has_command_separator("set x 1; set y 2"));
}

#[test]
fn separator_newline() {
    assert!(has_command_separator("set x 1\nset y 2"));
}

#[test]
fn separator_in_braces_ignored() {
    assert!(!has_command_separator("{set x 1; set y 2}"));
}

#[test]
fn separator_in_quotes_ignored() {
    assert!(!has_command_separator("\"set x 1; set y 2\""));
}

#[test]
fn no_separator() {
    assert!(!has_command_separator("set x 1"));
}

#[test]
fn original_substitution_geometry_preserves_braces_quotes_and_comments() {
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        for substitution in [
            "[list {]}]",
            "[list \"]\"]",
            "[list a; # ] ignored\nlist b]",
            "[list {[}]",
            "[list a; list b]",
        ] {
            assert!(is_pure_cmd_subst_with_config(substitution, config));
        }
        assert!(!is_pure_cmd_subst_with_config(
            "[list {]}]:[list z]",
            config
        ));
        assert!(!is_pure_cmd_subst_with_config("[list {]", config));
        assert!(!has_command_separator_with_config("[list \";\"]", config));
        assert!(has_command_separator_with_config(
            "[list a; list b]",
            config
        ));
        assert!(parse_cmd_parts_with_config("[list {]", config).is_none());
    }
}

// parse_cmd_parts.

#[test]
fn standalone_default_source_parts_preserve_outer_presentation_whitespace() {
    assert_eq!(
        parse_cmd_parts(" \t[list {a [inert]}]\n"),
        vec![("list".into(), false), ("a [inert]".into(), true),]
    );
    assert_eq!(
        parse_cmd_parts_expand(" \t[list {*}$args]\n"),
        vec![("list".into(), false, false), ("$args".into(), false, true),]
    );
    let actual =
        parse_cmd_parts_with_config(" \t[list a]\n", tcl_lexer::LexerConfig::default()).unwrap();
    assert_eq!(actual, vec![("[list a]".into(), false)]);
}

#[test]
fn parse_simple_cmd() {
    let parts = parse_cmd_parts("[set x 42]");
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], ("set".into(), false));
    assert_eq!(parts[1], ("x".into(), false));
    assert_eq!(parts[2], ("42".into(), false));
}

#[test]
fn parse_braced_arg() {
    let parts = parse_cmd_parts("[expr {1+2}]");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0], ("expr".into(), false));
    assert_eq!(parts[1], ("1+2".into(), true));
}

#[test]
fn parse_quoted_arg() {
    let parts = parse_cmd_parts("[puts \"hello world\"]");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0], ("puts".into(), false));
    assert_eq!(parts[1], ("hello world".into(), false));
}

#[test]
fn parse_nested_cmd() {
    let parts = parse_cmd_parts("[set x [expr {1+2}]]");
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], ("set".into(), false));
    assert_eq!(parts[1], ("x".into(), false));
    assert_eq!(parts[2], ("[expr {1+2}]".into(), false));
}

// Registry drift: inline codegen hook stamping.
