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

//! Moved from `tcl-compiler/src/command_binding/object_callbacks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_compiler::command_binding::*;

fn analyse(
    source: &str,
    dialect: &str,
) -> (SourceCommandBindings, Arc<tcl_registry::CommandRegistry>) {
    analyse_entered(source, dialect, false)
}

/// Entered by an embedding host that registers its own native commands:
/// its object types may carry conversion hooks that run anything.
fn analyse_hosted(
    source: &str,
    dialect: &str,
) -> (SourceCommandBindings, Arc<tcl_registry::CommandRegistry>) {
    analyse_entered(source, dialect, true)
}

fn analyse_entered(
    source: &str,
    dialect: &str,
    host_extensible_command_table: bool,
) -> (SourceCommandBindings, Arc<tcl_registry::CommandRegistry>) {
    let registry = Arc::clone(tcl_registry::model::ingress::static_context_for(dialect).commands());
    let profile = registry.profile().unwrap();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        registry.facts(),
        SourceAnalysisOptions {
            host_extensible_command_table,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (bindings, registry)
}

#[test]
fn scalar_math_hooks_preserve_implementation_but_withdraw_unknown_worlds() {
    crate::install_surfaces();
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for function in ["sqrt", "sin", "double", "abs"] {
            let source = format!(
                "proc f {{input}} {{set keep SAFE; expr {{{function}($input)}}; set answer $keep}}"
            );
            let (bindings, _) = analyse(&source, dialect);
            let after = bindings.invocation_at_source(
                "set",
                u32::try_from(source.rfind("set answer").unwrap()).unwrap(),
            );
            assert!(
                after.variable_context.dynamic_bindings,
                "{dialect}: native {function} converts an unknown original object"
            );
            let source = format!(
                "proc f {{}} {{set input [llength {{a b}}]; set keep SAFE; expr {{{function}($input)}}; set answer $keep}}"
            );
            let (bindings, _) = analyse(&source, dialect);
            let after = bindings.invocation_at_source(
                "set",
                u32::try_from(source.rfind("set answer").unwrap()).unwrap(),
            );
            assert!(
                !after.variable_context.dynamic_bindings,
                "{dialect}: native {function} receives a current Integer object"
            );
        }
    }
}

#[test]
fn indexed_and_iterated_methods_require_every_original_object_protocol() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl9.1"] {
        for body in [
            "set input [lseq 3]; lindex $input 0",
            "set input [lseq 3]; lrange $input 0 1",
            "set input [lseq 3]; foreach element $input {}",
            "set input [dict create k 1]; lrange $input 0 1",
        ] {
            let source = format!("proc f {{}} {{set keep SAFE; {body}; set answer $keep}}");
            let (bindings, _) = analyse(&source, dialect);
            let after = bindings.invocation_at_source(
                "set",
                u32::try_from(source.rfind("set answer").unwrap()).unwrap(),
            );
            assert!(
                !after.variable_context.dynamic_bindings,
                "{dialect}: {body}"
            );
        }
        for body in [
            "lindex $input 0",
            "lrange $input 0 1",
            "foreach element $input {}",
            "set input [lseq 3]; lindex $input $indices",
            "set input [dict create k 1]; lindex $input 0 0",
        ] {
            let source =
                format!("proc f {{input indices}} {{set keep SAFE; {body}; set answer $keep}}");
            let (bindings, _) = analyse(&source, dialect);
            let after = bindings.invocation_at_source(
                "set",
                u32::try_from(source.rfind("set answer").unwrap()).unwrap(),
            );
            assert!(after.variable_context.dynamic_bindings, "{dialect}: {body}");
        }
    }
}

/// A fresh interpreter holds only its own object types, whose conversion
/// hooks run no script, so a list or numeric command over a value of
/// unknown contents leaves the command world as it found it. Native code
/// that could register a foreign type arrives through `load`, which ends
/// the claim.
///
/// ```tcl
/// proc p {n} {incr n; lindex $n 0; llength $n; nosuch}
/// catch {p 3} m; puts $m
/// proc q {} {global g; set y [incr g]; nosuch}
/// catch {q} m; puts $m
/// ```
///
/// tclsh 8.4.20 to 9.1.0 print `invalid command name "nosuch"` for `p`;
/// for `q`, 8.5.19 to 9.1.0 print the same and 8.4.20, whose `incr`
/// needs an existing variable, `can't read "g": no such variable`.
#[test]
fn a_list_or_numeric_command_over_unknown_contents_keeps_the_command_world() {
    crate::install_surfaces();
    let unresolved = |source: &str, release: &str| {
        tcl_compiler::analyser::Analyser::new()
            .analyse(source, release)
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
            .count()
    };
    for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            "proc p {n} {incr n; lindex $n 0; llength $n; nosuch}\n",
            "set n [gets stdin]\nset k [llength $n]\nnosuch\n",
            "proc p {} {global g; set y [incr g]; nosuch}\n",
        ] {
            assert_eq!(unresolved(source, release), 1, "{release}: {source}");
        }
        assert_eq!(
            unresolved(
                "catch {load ./ext.so} e\nset n [gets stdin]\nset k [llength $n]\nnosuch\n",
                release
            ),
            0,
            "{release}"
        );
    }
}

/// The value a later `set answer $keep` reads after `source`'s calls: a
/// closed callback world keeps the literal `SAFE`.
fn keeps_safe(
    bindings: &SourceCommandBindings,
    registry: &tcl_registry::CommandRegistry,
    source: &str,
) -> bool {
    let after = bindings.invocation_at_source(
        "set",
        u32::try_from(source.rfind("set answer").unwrap()).unwrap(),
    );
    !after.variable_context.dynamic_bindings
        && after
            .variable_context
            .literal_value("keep", registry.facts())
            == Some("SAFE")
}

#[test]
fn increment_hooks_require_the_completed_original_cell_object() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        for body in ["incr input", "incr input $amount"] {
            let source =
                format!("proc f {{input amount}} {{set keep SAFE; {body}; set answer $keep}}");
            let (bindings, registry) = analyse(&source, dialect);
            assert!(
                !keeps_safe(&bindings, &registry, &source),
                "{dialect}: {body}"
            );
        }
        let source =
            "proc f {} {set input [llength {a b}]; set keep SAFE; incr input; set answer $keep}";
        let (bindings, registry) = analyse(source, dialect);
        assert!(keeps_safe(&bindings, &registry, source), "{dialect}");
    }
}

#[test]
fn increment_input_class_is_captured_after_the_read_callback() {
    crate::install_surfaces();
    let source = "proc replace {name element operation} {upvar 1 $name slot; set slot [llength {a b}]}; proc f {input} {trace add variable input read replace; set keep SAFE; incr input; set answer $keep}";
    let (bindings, registry) = analyse(source, "tcl8.6");
    assert!(
        keeps_safe(&bindings, &registry, source),
        "the completed callback installed the actual Integer object"
    );
}

#[test]
fn stock_conversion_effects_stay_open_on_unknown_zero_trip_inputs() {
    crate::install_surfaces();
    // Native proof: naming.list.zero-trip-foreach-preparation-world
    // docs/design/analysis/name-resolution-proofs/list.zero-trip-foreach-preparation-world.md

    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let source = "proc f {items} {set keep SAFE; foreach item $items {}; set answer $keep}";
        let (bindings, registry) = analyse_hosted(source, dialect);
        assert!(
            !keeps_safe(&bindings, &registry, source),
            "{dialect}: unknown custom scalar may mutate before zero trip"
        );
    }
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc f {items} {set items [list $items]; set keep SAFE; foreach item $items {}; set answer $keep}";
        let (bindings, registry) = analyse(source, dialect);
        assert!(
            keeps_safe(&bindings, &registry, source),
            "{dialect}: current ordinary value list and original variable name"
        );
    }
}

#[test]
fn unknown_list_inputs_withdraw_callback_worlds_on_every_engine() {
    crate::install_surfaces();
    // Native proof: naming.list.length-custom-intrep-release-world
    // docs/design/analysis/name-resolution-proofs/list.length-custom-intrep-release-world.md

    // Native proof: naming.list.length-custom-string-update-world
    // docs/design/analysis/name-resolution-proofs/list.length-custom-string-update-world.md

    let source = "proc f {input} {set keep SAFE; llength $input; set answer $keep}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let (bindings, registry) = analyse_hosted(source, dialect);
        assert!(!keeps_safe(&bindings, &registry, source), "{dialect}");
    }
}

#[test]
fn sequence_provider_result_does_not_preserve_unknown_or_replaced_handler_effects() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl9.1"] {
        for setup in [
            "set input [lseq $count];",
            "rename lseq stock_sequence; proc lseq {args} {return 3}; set input [lseq 3];",
        ] {
            let source = format!(
                "proc f {{count}} {{set keep SAFE; {setup} llength $input; set answer $keep}}"
            );
            let (bindings, registry) = analyse_hosted(&source, dialect);
            assert!(
                !keeps_safe(&bindings, &registry, &source),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn ordinary_and_audited_provider_inputs_close_only_their_current_native_methods() {
    crate::install_surfaces();
    for (setup, closed) in [
        ("set input [dict create a b];", true),
        ("set input [lseq 3];", true),
        ("set input [lseq 3]; missing_mutator input;", false),
    ] {
        for dialect in ["tcl9.0", "tcl9.1"] {
            let source =
                format!("proc f {{}} {{{setup} set keep SAFE; llength $input; set answer $keep}}");
            let (bindings, registry) = analyse(&source, dialect);
            assert_eq!(
                keeps_safe(&bindings, &registry, &source),
                closed,
                "{dialect}: {source}"
            );
            if setup == "set input [lseq 3];" {
                let call = bindings.invocation_at_source(
                    "llength",
                    u32::try_from(source.find("llength").unwrap()).unwrap(),
                );
                let place = tcl_compiler::var_resolve::resolve_literal_access(
                    "input",
                    &call.variable_context,
                    false,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                assert_eq!(
                    call.variable_context.contents_representation_at(&place),
                    tcl_syntax::value::ValueRepresentation::Unknown
                );
            }
        }
    }
}
