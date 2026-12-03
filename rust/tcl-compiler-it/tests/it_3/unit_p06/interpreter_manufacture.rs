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

//! Moved from `tcl-compiler/src/command_binding/interpreter_manufacture.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::SourceCommandSlotPresence;

#[test]
fn interpreter_factory_installs_only_the_actual_parent_slot() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let owner =
            tcl_registry::model::ingress::static_context_for(version.dialect_profile_name());
        let registry = owner.commands();
        let source = "namespace eval n {interp create -safe sandbox}; sandbox eval {set x 1}";
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(registry.profile()),
            registry.facts(),
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("sandbox eval").unwrap()).unwrap();
        let call = bindings.invocation_at_source("sandbox", offset);
        assert_eq!(
            call.selected_slot_presence(),
            SourceCommandSlotPresence::present(),
            "{version:?}: {call:#?}"
        );
        let target = call.proved_target().expect("actual child command slot");
        assert_eq!(target.command, "::sandbox");
        assert!(
            target
                .identity
                .as_ref()
                .and_then(|identity| identity.allocation.as_ref())
                .is_some()
        );
        assert!(call.command_reference("::n::sandbox").is_none());
        assert!(
            call.command_reference("sandbox")
                .and_then(|reference| reference.definition().cloned())
                .is_none()
        );
    }
}
