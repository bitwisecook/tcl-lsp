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

//! Moved from `tcl-compiler/src/command_binding/original_math_function.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;

use tcl_compiler::command_binding::*;
use tcl_registry::mathfunc::NativeMathFunctionDispatch;

fn functions(
    source: &str,
    name: &str,
) -> (
    SourceCommandBindings,
    tcl_registry::CommandRegistry,
    SourceImage,
    LexerConfig,
    Vec<OriginalMathFunctionOccurrence>,
) {
    let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some(name)).unwrap();
    let dialect = tcl_native_model::InvocationDialect::of_point(point);
    let profile = tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let config = LexerConfig::from_grammar(dialect.lexer_grammar);
    let image = SourceImage::document(source);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        &registry,
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    );
    let result = bindings.original_math_functions_in_source(
        &registry,
        &image,
        config,
        Span::new(0, u32::try_from(source.len()).unwrap()),
    );
    (bindings, registry, image, config, result)
}

#[test]
fn original_math_function_purposes_separate_fixed_tables_and_command_slots() {
    crate::install_surfaces();
    // Implementation contract: naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let (_, registry, image, config, calls) = functions("expr {abs(-3)}", name);
        let [call] = calls.as_slice() else {
            panic!("{name}: checked original function");
        };
        assert_eq!(call.bytes(), b"abs");
        assert_eq!(call.span(), Span::new(6, 9));
        assert_eq!(call.ordinal(), 0);
        assert_eq!(call.argument_count(), 1);
        assert!(call.matches_source(&image, config, &registry));
        assert!(call.selected_registry_spec(&registry).is_some());
        if matches!(name, "tcl8.4" | "jim") {
            assert_eq!(call.dispatch(), NativeMathFunctionDispatch::FixedTable);
            assert!(call.command_reference().is_none());
            assert_eq!(call.registry_identity(), Some("abs"));
        } else {
            assert_eq!(call.dispatch(), NativeMathFunctionDispatch::CommandTable);
            assert!(call.command_reference().is_some());
            assert_eq!(call.registry_identity(), Some("::tcl::mathfunc::abs"));
        }
    }
}

#[test]
fn original_math_navigation_retains_installed_allocation_and_operand_barriers() {
    crate::install_surfaces();
    // Implementation contract: naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc ::tcl::mathfunc::custom {x} {return $x}; expr {custom(3)}";
        let (_, _, _, _, calls) = functions(source, name);
        let [call] = calls.as_slice() else {
            panic!("{name}: installed custom function");
        };
        let reference = call
            .command_reference()
            .expect("actual current function slot");
        let definition = reference
            .definition()
            .expect("installed function procedure");
        assert_eq!(
            definition.kind(),
            tcl_compiler::command_binding::SourceCommandDefinitionKind::Procedure
        );
        assert_eq!(definition.allocation().site.offset, 0);
        assert!(call.registry_identity().is_none());
        let (_, _, _, _, calls) = functions("expr {abs([unknown])}", name);
        assert_eq!(calls.len(), 1);
        assert!(calls[0].command_reference().is_none());
        assert!(calls[0].registry_identity().is_none());
    }
}

#[test]
fn original_math_occurrences_cover_expressions_in_command_substitutions() {
    crate::install_surfaces();
    // Implementation contract: naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    // tclsh 8.5-9.1 call `tcl::mathfunc::custom` once for each nested
    // `expr` below (`hit=4`).
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for nested in [
            "set x [expr {custom(3)}]",
            "puts [expr {custom(3)}]",
            "set y \"a[expr {custom(3)}]b\"",
            "set z [list [expr {custom(3)}]]",
        ] {
            let source = format!("proc ::tcl::mathfunc::custom {{x}} {{return $x}}; {nested}");
            let (_, registry, image, config, calls) = functions(&source, name);
            let start = u32::try_from(source.rfind("custom(").unwrap()).unwrap();
            let [call] = calls.as_slice() else {
                panic!("{name}: {nested}: {calls:?}");
            };
            assert_eq!(call.bytes(), b"custom", "{name}: {nested}");
            assert_eq!(call.span(), Span::new(start, start + 6), "{name}: {nested}");
            assert!(call.matches_source(&image, config, &registry));
        }
    }
}
