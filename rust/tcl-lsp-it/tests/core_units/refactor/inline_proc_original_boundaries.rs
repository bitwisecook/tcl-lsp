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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::refactor::{Refactoring, inline_proc};

fn action(source: &str, call: &str, dialect: &str) -> Option<Refactoring> {
    let analysis = Analyser::new().analyse(source, dialect);
    let cursor = u32::try_from(source.rfind(call)?).ok()?;
    inline_proc(source, cursor, &analysis, analysis.resolved_registry()?)
}

#[test]
fn inlining_uses_actual_words_and_preserves_expression_construction() {
    crate::install_surfaces();
    for (source, needle, expected) in [
        (
            "proc p {x} {puts pre-${x}-post}\np VALUE",
            "p VALUE",
            "puts pre-VALUE-post",
        ),
        ("proc p {x} {expr {$x + 1}}\np 7", "p 7", "expr {7 + 1}"),
        (
            "proc p {x} {expr {{${x}} eq \"$x\"}}\np 7",
            "p 7",
            "expr {{${x}} eq \"7\"}",
        ),
    ] {
        let action = action(source, needle, "tcl").unwrap();
        assert!(action.disabled.is_none());
        assert!(action.try_apply(source).unwrap().ends_with(expected));
    }
}

#[test]
fn logical_inline_selects_nested_source_calls_and_ignores_lambda_arguments() {
    crate::install_surfaces();
    let source = "interp alias {} run {} eval\nproc p {x} {expr {$x + 1}}\nrun {p 2}";
    let nested_action = action(source, "p 2", "tcl").unwrap();
    assert!(nested_action.disabled.is_none());
    assert!(
        nested_action
            .try_apply(source)
            .unwrap()
            .ends_with("run {expr {2 + 1}}")
    );
    let inert = "proc eval args {}; proc p {x} {expr {$x + 1}}; eval {p 2}";
    assert!(action(inert, "p 2", "tcl").is_none());
}

#[test]
fn inline_refuses_a_body_builtin_shadowed_at_the_call_destination() {
    crate::install_surfaces();
    let source =
        "proc p {x} {puts $x}\nnamespace eval Other {\nproc puts {x} {return SHADOW}\np VALUE\n}\n";
    let action = action(source, "p VALUE", "tcl8.6").expect("actual procedure call");
    assert!(action.disabled.is_some());
    assert_eq!(
        action.edits,
        [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
    );
}

#[test]
fn logical_inline_keeps_braced_data_and_refuses_erased_or_free_reads() {
    crate::install_surfaces();
    let literal = "proc p {x} {puts {$x}}\np VALUE\n";
    let result = action(literal, "p VALUE", "tcl8.6").unwrap();
    assert!(result.disabled.is_none());
    assert!(result.try_apply(literal).unwrap().ends_with("puts {$x}\n"));
    for source in [
        "proc p {unused} {puts SAFE}\nset value VALUE\np $value\n",
        "proc p {x} {puts $outside}\np VALUE\n",
    ] {
        let needle = if source.contains("p $value") {
            "p $value"
        } else {
            "p VALUE"
        };
        let result = action(source, needle, "tcl8.6").unwrap();
        assert!(result.disabled.is_some());
        assert_eq!(
            result.edits,
            [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
        );
    }
}

#[test]
fn alias_prefix_expansion_defaults_and_arity_follow_public_inline_contract() {
    crate::install_surfaces();
    for (source, needle, expected) in [
        (
            "proc p {x {y 2}} {expr {$x + $y}}\ninterp alias {} wrapped {} p 3\nwrapped\n",
            "wrapped\n",
            "expr {3 + 2}",
        ),
        (
            "proc p {x y} {expr {$x + $y}}\np {*}{3 4}\n",
            "p {*}",
            "expr {3 + 4}",
        ),
    ] {
        let result = action(source, needle, "tcl8.6").unwrap();
        assert!(result.disabled.is_none());
        assert!(result.try_apply(source).unwrap().contains(expected));
    }
    let arity = "proc p {x} {puts $x}\np 1 2\n";
    let result = action(arity, "p 1 2", "tcl8.6").unwrap();
    assert!(result.disabled.is_some());
    assert_eq!(
        result.edits,
        [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
    );
}

#[test]
fn inline_uses_the_current_original_call_header() {
    crate::install_surfaces();
    let source = "proc p {x} {expr {$x + 1}}\np 2";
    let analysis = Analyser::new().analyse(source, "tcl");
    let cursor = u32::try_from(source.rfind("p 2").unwrap()).unwrap();
    let action = inline_proc(
        source,
        cursor,
        &analysis,
        analysis.resolved_registry().unwrap(),
    )
    .unwrap();
    assert!(action.disabled.is_none());
    assert!(action.try_apply(source).unwrap().ends_with("expr {2 + 1}"));
    assert!(
        inline_proc(
            &format!("{source} "),
            cursor,
            &analysis,
            analysis.resolved_registry().unwrap()
        )
        .is_none()
    );
}

#[test]
fn inline_uses_written_actuals_and_formal_defaults() {
    crate::install_surfaces();
    let source = "proc p {x {y 3} args} {expr {$x + $y}}\np 2";
    let result = action(source, "p 2", "tcl").unwrap();
    assert!(result.disabled.is_none());
    assert!(result.try_apply(source).unwrap().ends_with("expr {2 + 3}"));
}

#[test]
fn inline_refuses_dynamic_or_disagreed_formal_bindings() {
    crate::install_surfaces();
    for source in [
        "proc p {x} {puts $x}; p $value",
        "proc p {args x} {puts $x}; p 1 2",
        "proc p {x args} {puts $x}; p 2 [observable]",
    ] {
        let call = source.rfind("p ").unwrap();
        let result = inline_proc(
            source,
            u32::try_from(call).unwrap(),
            &Analyser::new().analyse(source, "tcl"),
            (tcl_registry::model::resolve_environment("tcl")
                .default_context_registry()
                .commands())
            .facts(),
        );
        assert!(
            result.is_none_or(|action| action.disabled.is_some() && action.edits.is_empty()),
            "{source}"
        );
    }
}
