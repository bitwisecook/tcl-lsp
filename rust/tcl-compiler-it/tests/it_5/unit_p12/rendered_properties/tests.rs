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

//! Moved from `tcl-compiler/src/rendered_properties.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::rendered_properties::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

#[test]
fn const_with_slash_gets_starts_with_slash() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set path /etc/hosts", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    let p = fu
        .rendered_props
        .iter()
        .find(|((n, _), _)| fu.ssa.var_name(*n) == "path")
        .expect("path entry");
    assert!(p.1.may.contains(RenderedProperties::HAS_FORWARD_SLASH));
    assert!(p.1.must.contains(RenderedProperties::STARTS_WITH_SLASH));
}

#[test]
fn const_with_dash_gets_starts_with_dash() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set flag -x", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    let p = fu
        .rendered_props
        .iter()
        .find(|((n, _), _)| fu.ssa.var_name(*n) == "flag")
        .expect("flag entry");
    assert!(p.1.must.contains(RenderedProperties::STARTS_WITH_DASH));
}

#[test]
fn pure_var_ref_inherits_props() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for(
        "set path /etc/hosts\nset copy $path",
        registry().facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let copy = fu
        .rendered_props
        .iter()
        .find(|((n, _), _)| fu.ssa.var_name(*n) == "copy")
        .expect("copy entry");
    assert!(copy.1.may.contains(RenderedProperties::HAS_FORWARD_SLASH));
    assert!(copy.1.must.contains(RenderedProperties::STARTS_WITH_SLASH));
}

#[test]
fn expr_result_is_numeric_no_props() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set n [expr {1 + 2}]", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    // n should have neither forward slash nor starts-with bits.
    if let Some(((_, _), p)) = fu
        .rendered_props
        .iter()
        .find(|((n, _), _)| fu.ssa.var_name(*n) == "n")
    {
        assert!(!p.may.contains(RenderedProperties::HAS_FORWARD_SLASH));
        assert!(!p.must.contains(RenderedProperties::STARTS_WITH_DASH));
    }
}

fn source_result_hint_cases() -> [(&'static str, bool); 7] {
    [
        ("set output [subst {VALUE}]", true),
        (r#"set output "[subst {VALUE}]""#, true),
        ("set output {[subst VALUE]}", false),
        (r"set output \[subst\ VALUE\]", false),
        ("set output prefix[subst {VALUE}]", false),
        (
            "interp alias {} decode {} subst; set output [decode {VALUE}]",
            true,
        ),
        (
            "proc subst args {return REPLACED}; set output [subst {VALUE}]",
            false,
        ),
    ]
}

fn assert_source_unescaped(
    inferred: RenderedValueProps,
    unescaped: bool,
    dialect: &str,
    source: &str,
) {
    assert_eq!(
        inferred.may.contains(RenderedProperties::WAS_UNESCAPED),
        unescaped,
        "{dialect}: {source}"
    );
}

#[test]
fn phi_join_of_const_slash_and_const_other() {
    crate::install_surfaces();
    // if { ... } { set x /abs } else { set x notslash }
    let cu = CompilationUnit::build_for(
        "if { $::flag } { set x /abs } else { set x notslash }\nputs $x",
        registry().facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    // The phi'd version of x has HAS_FORWARD_SLASH (may-union)
    // but neither STARTS_WITH_SLASH nor STARTS_WITH_DASH
    // (must-intersection).
    let merged = fu
        .rendered_props
        .iter()
        .filter(|((n, _), _)| fu.ssa.var_name(*n) == "x")
        .map(|(_, p)| *p)
        .fold(RenderedValueProps::bottom(), rendered_join);
    assert!(merged.may.contains(RenderedProperties::HAS_FORWARD_SLASH));
}

#[test]
fn source_result_hints_use_actual_whole_words_per_dialect() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        for (source, unescaped) in source_result_hint_cases() {
            let cu = CompilationUnit::build_for(source, registry.facts(), false);
            let fu = cu.function("::top").unwrap();
            let (_, inferred) = fu
                .rendered_props
                .iter()
                .find(|((n, _), _)| fu.ssa.var_name(*n) == "output")
                .expect("output value");
            assert_source_unescaped(*inferred, unescaped, dialect, source);
        }
    }
}
