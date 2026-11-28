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
        &registry,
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
