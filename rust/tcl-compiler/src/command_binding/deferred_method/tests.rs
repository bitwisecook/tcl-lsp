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

use super::SourceCommandBindings;
use crate::command_binding::SourceAnalysisOptions;
use tcl_registry::CommandRegistry;

#[test]
fn original_overlapping_mixin_keeps_declared_body_without_a_dispatch_chain() {
    // naming.tcloo.original-lexical-member-context
    // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
    let source = "oo::class create M {method a::b {arg} {}}\n\
                      oo::class create C {mixin M; method a::b {} {next 1 2}}";
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            config,
            &registry,
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.find("next 1 2").unwrap()).unwrap();
        let origin = bindings.source_origin().unwrap();
        let body = bindings
            .declared_receiver_body_entry_at(origin, offset)
            .expect(name);
        assert_eq!(body.source().base(), offset, "{name}");
        let mut commands = tcl_source::segment::segment_commands_with_offset_and_config(
            "next 1 2", offset, config,
        );
        let command = commands.pop().unwrap();
        let mut tokens = crate::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            &command,
        );
        bindings.stamp_original_tokens(&mut tokens);
        let binding = tokens.source_binding.as_ref().unwrap();
        assert!(
            binding
                .original_catalogue_source_candidate_from_tokens(&tokens, &registry)
                .is_some(),
            "{name}: conditional source helper retains the exact original vector",
        );
        assert!(
            bindings.original_completed_command_world().is_none(),
            "{name}: the overlapping runtime method chain remains unavailable",
        );
    }
}

#[test]
fn original_receiver_formal_admission_preserves_counted_opaque_names() {
    let source = r"oo::class create C {self {method first arg\uD800 {return FIRST}; method second arg\uD801 {return SECOND}}}; C first value; C second value";
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            &registry,
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        for (method, expected) in [
            ("first", b"arg\xed\xa0\x80".as_slice()),
            ("second", b"arg\xed\xa0\x81".as_slice()),
        ] {
            let offset = u32::try_from(source.rfind(&format!("C {method}")).unwrap()).unwrap();
            let binding = bindings.invocation_at_source("C", offset);
            let (_, entry) = binding
                .class_definition_method_entry()
                .unwrap_or_else(|| panic!("{name}: selected original {method}"));
            let body = bindings
                .declared_receiver_body_entry_at(&entry.declaration().source, entry.body().base())
                .expect("independent original receiver body declaration");
            let topology = body
                .original_formal_topology()
                .expect("independent original formal-list producer");
            assert_eq!(topology.parameters()[0].name, expected, "{name}");
        }
    }
}

#[test]
fn constructor_declaration_retains_its_formal_and_exact_read_source() {
    let source = "oo::class create C {constructor {s} {::set re {a+}; ::regexp $re $s}}";
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        &registry,
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find("::regexp").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("::regexp", offset);
    assert!(binding.proved_handler_target().is_some(), "{binding:#?}");
    assert!(
        bindings
            .variable_accesses
            .values()
            .flatten()
            .any(|access| { access.original_spelling == "$re" })
    );
}

/// The receipts a stock creation through a user metaclass stamped, by the
/// created command and the metaclass that made it.
fn custom_metaclass_receipts(source: &str, dialect: &str) -> Vec<(String, String)> {
    let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let entry: crate::environment_ingress::CapturedNativeEntry =
        crate::environment_ingress::captured_native_entry(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry,
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.rfind("puts done").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("puts", offset);
    let mut stamped = binding
        .lookup_state
        .as_ref()
        .map_or_else(Vec::new, |lookup| {
            lookup
                .state
                .class_definitions
                .iter()
                .filter_map(|(token, receipt)| {
                    Some((
                        token.origin.clone(),
                        receipt.custom_metaclass.as_ref()?.command.clone(),
                    ))
                })
                .collect::<Vec<_>>()
        });
    stamped.sort();
    stamped
}

#[test]
fn a_user_metaclass_that_adds_nothing_stamps_only_the_class_it_names() {
    // tclsh 8.6.18/9.0.4/9.1.0: `info object class ::N` is ::Meta, while a
    // stock class a definition script makes (::oo::define::Inner) is an
    // instance of ::oo::class.
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            custom_metaclass_receipts(
                "oo::class create Meta {superclass oo::class}; Meta create N {method m {} {}}; puts done",
                dialect
            ),
            [("::N".to_owned(), "::Meta".to_owned())],
            "{dialect}"
        );
        let inner = custom_metaclass_receipts(
            "oo::class create Meta {superclass oo::class}; Meta create N {::oo::class create Inner; method m {} {}}; puts done",
            dialect,
        );
        assert!(
            inner.iter().all(|(created, _)| created == "::N"),
            "{dialect}: {inner:?}"
        );
    }
}

#[test]
fn an_override_of_create_on_the_metaclass_is_not_walked_as_the_stock_creation() {
    // tclsh 8.6.18/9.0.4: a per-object `create` method or an object mixin on
    // Meta runs when `Meta create N {}` is called ("own", "mixin"). A class
    // mixin or filter on Meta leaves `Meta create` stock but runs when a class
    // Meta made creates (`N create C` prints "mixin"), so neither creation is
    // walked as the stock one there.
    let mix = "oo::class create Mix {method create args {next {*}$args}; method f args {next {*}$args}}; ";
    for (prefix, suffix) in [
        (
            "oo::objdefine Meta method create args {next {*}$args}; ",
            "",
        ),
        ("oo::objdefine Meta mixin Mix; ", ""),
        ("oo::define Meta mixin Mix; ", "N create C {}; "),
        (
            "oo::define Meta mixin Mix; oo::define Meta filter f; ",
            "N create C {}; ",
        ),
    ] {
        let source = format!(
            "{mix}oo::class create Meta {{superclass oo::class}}; {prefix}Meta create N {{}}; {suffix}puts done"
        );
        for dialect in ["tcl8.6", "tcl9.0"] {
            // The creation the override changes is never walked as stock.
            let changed = if suffix.is_empty() { "::N" } else { "::C" };
            let stamped = custom_metaclass_receipts(&source, dialect);
            assert!(
                stamped.iter().all(|(created, _)| created != changed),
                "{dialect}: {source}: {stamped:?}"
            );
        }
    }
}
