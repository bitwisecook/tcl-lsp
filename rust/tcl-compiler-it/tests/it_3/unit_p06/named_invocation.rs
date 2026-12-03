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

//! Moved from `tcl-compiler/src/command_binding/named_invocation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationFrame;
use tcl_registry::native_compilation::NativeCompilationMode;
//
//
//
//

fn analyse(source: &str) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn named_private_invocation_resolves_after_argument_mutations() {
    crate::install_surfaces();
    let source = "info body [proc ::tcl::info::body {name} {rename ::set ::saved;return PRIVATE}]; saved final 1";
    let analysis = analyse(source);
    let binding = analysis.invocation_at_source("info", 0);
    let selected = binding
        .named_invocation()
        .expect("compiler selected a private command name");
    assert_eq!(selected.captured_name(), "::tcl::info::body");
    assert_eq!(selected.arguments_from, 1);
    assert!(
        selected
            .proved_target()
            .is_some_and(|target| !target.registry_backed)
    );
    assert_eq!(
        binding.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    let final_at = u32::try_from(source.rfind("saved final").unwrap()).unwrap();
    assert!(
        analysis
            .invocation_at_source("saved", final_at)
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed && target.command == "::set")
    );
}

#[test]
fn named_private_invocation_does_not_dispatch_a_replaced_public_head() {
    crate::install_surfaces();
    let source = "proc P {} {}; info body [proc info {args} {rename set saved;return CUSTOM};set name P]; set final 1";
    let analysis = analyse(source);
    let offset = u32::try_from(source.find("info body").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("info", offset);
    assert!(
        binding
            .proved_target()
            .is_some_and(|target| !target.registry_backed)
    );
    let selected = binding
        .named_invocation()
        .expect("private name retained despite public replacement");
    assert!(
        selected
            .proved_target()
            .is_some_and(|target| target.registry_backed)
    );
    let final_at = u32::try_from(source.rfind("set final").unwrap()).unwrap();
    assert!(
        analysis
            .invocation_at_source("set", final_at)
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed)
    );
}

#[test]
fn no_body_handler_preserves_completion_without_selected_frame() {
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let profile = registry.profile().unwrap();
    let entry: crate::unit_support::native_entry::CapturedNativeEntry =
        crate::unit_support::native_entry::captured_native_entry(profile);
    let original = entry
        .commands
        .iter()
        .find(|row| row.slot.namespace.is_root() && row.slot.simple == "set")
        .expect("captured original root set row");
    let tcl_runtime_api::native_compilation::NativeCommandImplementation::Registry {
        identity, ..
    } = &original.implementation
    else {
        panic!("original set must carry its genuine registry implementation");
    };
    let expected_token = tcl_names::command::RuntimeCommandTokenIdentity {
        interpreter: entry.interpreter,
        token: original.token,
    };
    let analyse_native = |source| {
        SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            registry.facts(),
            SourceAnalysisOptions {
                native_entry: Some(&entry),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ScriptCode,
                    loop_depth: 0,
                    catch_depth: Some(0),
                },
                ..Default::default()
            },
        )
    };
    let source = "rename ::set ::saved; saved final 1";
    let analysis = analyse_native(source);
    let offset = u32::try_from(source.find("saved final").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("saved", offset);
    let target = binding
        .proved_execution_target()
        .expect("original set survives rename");
    assert_eq!(target.registry_identity(), Some(identity.as_str()));
    assert_eq!(target.kind, tcl_names::command::BindingKind::Builtin);
    assert_eq!(
        target
            .identity
            .as_ref()
            .and_then(|identity| identity.runtime),
        Some(expected_token)
    );

    // A real selected body still requires its original caller frame.
    let source = "uplevel 1 {rename ::set ::saved}; saved final 1";
    let analysis = analyse_native(source);
    let offset = u32::try_from(source.find("saved final").unwrap()).unwrap();
    assert!(
        analysis
            .invocation_at_source("saved", offset)
            .proved_execution_target()
            .is_none()
    );
}
