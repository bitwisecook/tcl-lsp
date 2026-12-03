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

//! Moved from `tcl-compiler/src/command_binding/numeric_operand_cache.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn reached_integer_comparison_populates_only_the_current_operand_cache() {
    crate::install_surfaces();
    for (profile, _expected) in [
        ("tcl8.4", None),
        ("tcl8.5", Some(tcl_registry::TclType::Numeric)),
        ("tcl8.6", Some(tcl_registry::TclType::Numeric)),
        ("tcl9.0", Some(tcl_registry::TclType::Numeric)),
        ("tcl9.1", Some(tcl_registry::TclType::Numeric)),
        ("jim", None),
    ] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let source = "proc f {} {set x 0; expr {$x < 3}; set view $x}";
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(registry.profile()),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: registry
                    .profile()
                    .map(tcl_native_model::InvocationDialect::of_profile),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
        assert_eq!(reads.len(), 1, "{profile}");
        assert!(!reads[0].context_alternatives().is_empty(), "{profile}");
    }
}

#[test]
fn string_comparison_and_unproved_inputs_cannot_mint_a_numeric_cache() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for source in [
        "proc f {} {set x hello; expr {$x < \"world\"}; set view $x}",
        "proc f {x} {expr {$x < 3}; set view $x}",
        "proc observe args {}; proc f {} {set x 0; trace add variable x read observe; expr {$x < 3}; set view $x}",
    ] {
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(registry.profile()),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: registry
                    .profile()
                    .map(tcl_native_model::InvocationDialect::of_profile),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
        assert_eq!(reads.len(), 1, "{source}");
        assert!(!reads[0].context_alternatives().is_empty(), "{source}");
    }
}

#[test]
fn scalar_index_cache_requires_the_reached_original_integer_branch() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, _expected) in [
        (
            "proc f {} {set x 0; lrange {a b} $x end; set view $x}",
            Some(tcl_registry::TclType::Int),
        ),
        (
            "proc f {} {set x 0; incr x; lindex {a b} $x; set view $x}",
            Some(tcl_registry::TclType::Int),
        ),
        ("proc f {} {set x 0; lindex {a b} $x; set view $x}", None),
        (
            "proc f {} {set x end-1; lrange {a b} $x end; set view $x}",
            None,
        ),
    ] {
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(registry.profile()),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: registry
                    .profile()
                    .map(tcl_native_model::InvocationDialect::of_profile),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
        assert_eq!(reads.len(), 1, "{source}");
        assert!(!reads[0].context_alternatives().is_empty(), "{source}");
    }
}
