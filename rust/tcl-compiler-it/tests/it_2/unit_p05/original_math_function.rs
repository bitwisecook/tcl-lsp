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

//! Moved from `tcl-unit/src/command_binding/original_math_function.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::SourceCommandBindings;

use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;

use tcl_binding::command_binding::*;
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
        registry.facts(),
        tcl_binding::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    );
    let result = bindings.original_math_functions_in_source(
        registry.facts(),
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
        assert!(call.matches_source(&image, config, registry.facts()));
        assert!(call.selected_registry_spec(registry.facts()).is_some());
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
            tcl_binding::command_binding::SourceCommandDefinitionKind::Procedure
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
            assert!(call.matches_source(&image, config, registry.facts()));
        }
    }
}

#[test]
fn original_fixed_function_absence_retains_source_snapshot_without_command_name() {
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    // naming.expression.original-fixed-function-source-presence
    // docs/design/analysis/name-resolution-proofs/original-fixed-function-source-presence.md
    // Related observed engine purpose: naming.expression.original-implicit-function-slot-presence
    // docs/design/analysis/name-resolution-proofs/original-implicit-function-slot-presence.md
    // Jim Pi() is a native syntax error, not a command-table call. This
    // source-only absence projection claims no executed operand topology.
    use tcl_binding::command_binding::SourceCommandSlotPresence as Presence;
    crate::install_surfaces();
    for environment in ["tcl8.4", "jim"] {
        let (bindings, registry, _image, config, calls) = functions("expr {Pi()}", environment);
        let [call] = calls.as_slice() else {
            panic!("{environment}: original checked occurrence")
        };
        assert_eq!(call.dispatch(), NativeMathFunctionDispatch::FixedTable);
        assert_eq!(call.bytes(), b"Pi");
        assert_eq!(call.diagnostic_presence(), Presence::absent());
        assert!(call.original_function_command_name().is_none());
        assert!(call.command_reference().is_none());
        assert!(call.registry_identity().is_none());
        assert_eq!(
            bindings.original_math_functions_in_source(
                registry.facts(),
                &SourceImage::document("expr {Pi()} "),
                config,
                Span::new(6, 8),
            ),
            [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
        );
        for source in [
            "expr {Pi([unknown])}",
            "set auto_index(unknownfuture) {source lib.tcl}; unknownfuture; expr {Pi()}",
            "proc expr args {return ignored}; expr {Pi()}",
        ] {
            let (_, _, _, _, calls) = functions(source, environment);
            assert!(
                calls
                    .iter()
                    .all(|call| call.diagnostic_presence() == Presence::unavailable()),
                "{environment}: {source}"
            );
        }
        let (_, _, _, _, calls) = functions("expr {abs(-3)}", environment);
        assert_eq!(calls[0].diagnostic_presence(), Presence::present());
        assert!(calls[0].original_function_command_name().is_none());
    }
}

#[test]
fn original_function_lookup_keeps_absence_and_unknown_separate() {
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    // naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    // Native dispatch control: naming.expression.original-implicit-function-slot-presence
    // docs/design/analysis/name-resolution-proofs/original-implicit-function-slot-presence.md
    use tcl_binding::command_binding::SourceCommandSlotPresence as Presence;
    crate::install_surfaces();
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let (bindings, registry, _image, _config, calls) = functions("expr {Pi()}", name);
        let [call] = calls.as_slice() else {
            panic!("{name}: original function");
        };
        let lookup = call
            .original_function_command_name()
            .expect("sealed function-name value");
        assert_eq!(lookup.function_bytes(), b"Pi");
        assert_eq!(lookup.source(), "Pi()");
        assert_eq!(lookup.command_bytes(), b"tcl::mathfunc::Pi");
        assert_eq!(call.diagnostic_presence(), Presence::absent());
        assert!(call.command_reference().is_none());
        assert!(call.registry_identity().is_none());
        assert_eq!(
            bindings.diagnostic_math_function_presence_at(registry.facts(), "Pi", 6),
            Presence::absent()
        );
        for source in [
            "expr {Pi([unknown])}",
            "set auto_index(unknownfuture) {source lib.tcl}; unknownfuture; expr {Pi()}",
            "rename expr old; proc expr args {return ignored}; expr {Pi()}",
        ] {
            let (_, _, _, _, calls) = functions(source, name);
            assert!(
                calls
                    .iter()
                    .all(|call| call.original_function_command_name().is_none()),
                "{name}: {source}"
            );
        }
    }
}

#[test]
fn original_math_topology_is_exact_without_fabricating_head_words() {
    crate::install_surfaces();
    // Implementation contract: naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    let (bindings, registry, image, config, calls) =
        functions("expr {max(abs(1), abs(2))}", "tcl8.6");
    assert_eq!(
        calls
            .iter()
            .map(|call| (call.ordinal(), call.bytes(), call.span()))
            .collect::<Vec<_>>(),
        vec![
            (0, b"max".as_slice(), Span::new(6, 9)),
            (1, b"abs".as_slice(), Span::new(10, 13)),
            (2, b"abs".as_slice(), Span::new(18, 21)),
        ]
    );
    let foreign = SourceImage::native(image.bytes());
    assert_eq!(
        bindings.original_math_functions_in_source(
            registry.facts(),
            &foreign,
            config,
            Span::new(0, 25)
        ),
        [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
    );
    let changed = LexerConfig {
        strict_quoting: !config.strict_quoting,
        ..config
    };
    assert_eq!(
        bindings.original_math_functions_in_source(
            registry.facts(),
            &image,
            changed,
            Span::new(0, 25)
        ),
        [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
    );
    let wrong_registry =
        registry.project_for_profile(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
    assert_eq!(
        bindings.original_math_functions_in_source(
            wrong_registry.facts(),
            &image,
            config,
            Span::new(0, 25)
        ),
        [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
    );
    assert!(
        calls[0]
            .selected_registry_spec(wrong_registry.facts())
            .is_none()
    );
    assert_eq!(
        functions("expr {abs([bad}", "tcl8.6").4,
        [] as [tcl_binding::command_binding::OriginalMathFunctionOccurrence; 0]
    );
    for source in [
        "if {abs(-3)} {set x 1}",
        "while {abs(-3)} {break}",
        "for {} {abs(-3)} {} {break}",
    ] {
        let (_, _, _, _, calls) = functions(source, "tcl8.6");
        assert_eq!(
            calls.len(),
            1,
            "{source}: selected original expression role"
        );
        assert_eq!(calls[0].bytes(), b"abs");
    }
}

#[test]
fn original_math_realm_preserves_each_condition_across_region_queries() {
    crate::install_surfaces();
    let source = "if {abs(0)} {} elseif {int(2.5)} {}";
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let realm = tcl_binding::realm::document_realm_bindings(source, profile, registry.facts());
    let image = SourceImage::document(source);
    let query =
        |region| realm.original_math_functions_in_source(registry.facts(), &image, config, region);
    let first_query = query(Span::new(4, 7));
    let full = query(Span::new(0, u32::try_from(source.len()).unwrap()));
    let [first, second] = full.as_slice() else {
        panic!("expected both conditions' functions, found {full:?}");
    };
    assert_eq!(first.bytes(), b"abs");
    assert_eq!(second.bytes(), b"int");
    assert_eq!(first_query.as_slice(), std::slice::from_ref(first));
    assert_eq!(
        query(second.span()).as_slice(),
        std::slice::from_ref(second)
    );
}
