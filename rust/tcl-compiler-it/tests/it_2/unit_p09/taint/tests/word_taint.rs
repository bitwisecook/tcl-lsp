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

//! The taint of a word: literal reference names, escape grammar, retained source words, interpolation and deep nesting.

use super::*;

#[test]
fn configured_word_taint_keeps_literal_reference_names_and_index_reads() {
    crate::install_surfaces();
    let setup = "set literal SAFE\nset {$literal} [gets stdin]\nset {} [gets stdin]\n\
                 set arr(key) SAFE\nset index [gets stdin]\nset a\\{b SAFE\nset {a{b}c} [gets stdin]\n";
    for label in ["tcl8.6", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(label).commands();
        let word_tainted = |word: &str| {
            top_taints(&format!("{setup}set out {word}"), registry, "out")
                .last()
                .is_some_and(|taint| taint.is_tainted())
        };
        for (word, tainted) in [
            ("$literal", false),
            ("${$literal}", true),
            ("${}", true),
            ("prefix${$literal}", true),
            (r"prefix\$literal", false),
            ("$arr($index)", true),
            (r"prefix\[gets\ stdin\]", false),
        ] {
            assert_eq!(word_tainted(word), tainted, "{label}: {word}");
        }
        assert_eq!(word_tainted("${a{b}c}"), label == "tcl9.1", "{label}");
    }
}

#[test]
fn mixed_source_word_reuses_the_retained_nested_command_invocation() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let (_owner, unit) = retained_warning_unit(
        "set input [gets stdin]\nset payload \"prefix[string length $input]\"",
        &context,
    );
    let unit = unit.with_interprocedural(registry.facts(), None);
    let payload = unit.top_level.ssa.var_symbol("payload").unwrap();
    assert!(
        unit.top_level
            .taints
            .iter()
            .filter(|((symbol, _), _)| *symbol == payload)
            .all(|(_, taint)| !taint.is_tainted()),
        "the actual selected string-length sanitizer remains clean in a mixed word"
    );
}

#[test]
fn taint_source_word_requires_its_actual_retained_owner_and_span() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (input, tainted) in [("SAFE", false), ("[gets stdin]", true)] {
        let payload = top_taints(
            &format!("set input {input}\nset payload $input"),
            registry,
            "payload",
        );
        assert_eq!(
            payload.last().is_some_and(|taint| taint.is_tainted()),
            tainted,
            "the source read selects the SSA value of `input`: {input}"
        );
    }
}

/// Taint propagates through an interpolated-string word that embeds a
/// tainted variable: `set out "prefix_${x}_suffix"` where `$x` is tainted.
#[test]
fn interpolated_string_word_propagates_taint() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default();
    let cu = CompilationUnit::build_for(
        "set x [gets stdin]\nset out \"prefix_${x}_suffix\"",
        registry.facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let out_tainted = fu
        .taints
        .iter()
        .any(|((name, _ver), t)| fu.ssa.var_name(*name) == "out" && t.is_tainted());
    assert!(
        out_tainted,
        "expected 'out' to be tainted via interpolated string embedding tainted $x"
    );
}
