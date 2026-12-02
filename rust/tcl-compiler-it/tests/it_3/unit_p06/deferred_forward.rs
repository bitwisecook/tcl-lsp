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

//! Moved from `tcl-compiler/src/command_binding/deferred_forward.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_dialect::TclVersion;
//
//
//
//

fn analyse(source: &str, version: TclVersion) -> SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_forward_registration_refuses_incomplete_or_unowned_prefixes() {
    crate::install_surfaces();
    // naming.tcloo.original-forward-registration-prefix
    // docs/design/analysis/name-resolution-proofs/tcloo-original-forward-registration-prefix.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for source in [
            "oo::class create C {forward pass}",
            "oo::class create C {forward pass $target}",
            "oo::class create C {forward pass {*}{::later FIXED}}",
            "oo::class create C {self forward pass ::later}",
            "proc ::oo::define::forward args {}; oo::class create C {forward pass ::later}",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
    }
}

#[test]
fn original_forward_registration_retains_prefix_without_entering_target() {
    crate::install_surfaces();
    // naming.tcloo.original-forward-registration-prefix
    // docs/design/analysis/name-resolution-proofs/tcloo-original-forward-registration-prefix.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let source = r"oo::class create C {forward a::b ::later FIXED; forward m\uD800 ::later; forward m\uD801 {}}";
        let bindings = analyse(source, version);
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{version:?}"
        );
    }
}

#[test]
fn original_forward_masks_script_entries_and_future_dispatch_stays_unknown() {
    crate::install_surfaces();
    // naming.tcloo.original-forward-registration-prefix
    // docs/design/analysis/name-resolution-proofs/tcloo-original-forward-registration-prefix.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for (source, _forwarded) in [
            (
                "oo::class create C {method pass {} {return OLD}; forward pass ::later}",
                true,
            ),
            (
                "oo::class create C {forward pass ::later; method pass {} {return SCRIPT}}",
                false,
            ),
            (
                "oo::class create Base {method pass {} {return BASE}}; oo::class create C {superclass Base; forward pass ::later}",
                true,
            ),
            (
                "oo::class create Base {forward pass ::later}; oo::class create C {superclass Base; method pass {} {next}}",
                false,
            ),
        ] {
            let bindings = analyse(source, version);
            assert!(
                bindings.original_completed_command_world().is_some(),
                "{version:?}: {source}"
            );
        }
        let source = "oo::class create C {forward pass ::later}; C create object; object pass";
        let bindings = analyse(source, version);
        let offset = u32::try_from(source.rfind("object pass").unwrap()).unwrap();
        assert!(
            bindings
                .invocation_at_source("object", offset)
                .named_object_receiver_method_entry()
                .is_none()
        );
        assert!(
            bindings.original_completed_command_world().is_none(),
            "unproved forward invocation does not acquire Normal"
        );
    }
}
