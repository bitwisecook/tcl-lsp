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

//! Moved from `tcl-compiler/src/native_compilation_admission.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::native_compilation_admission::*;

#[test]
fn lowered_and_cfg_entries_retain_the_same_compiler_obligation() {
    crate::install_surfaces();
    let registry = tcl_registry::registry::CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.4").unwrap());
    let source = "set flag 0; set before 1; if {$flag} {set}";
    let direct = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.4",
    );
    assert!(
        direct
            .ir_module
            .top_level
            .facts
            .native_compilation_admission
            .is_none()
    );
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
            frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
            loop_depth: 0,
            catch_depth: Some(0),
        },
        ..Default::default()
    };
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_source_entry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        &entry,
    );
    let admission = unit
        .ir_module
        .top_level
        .facts
        .native_compilation_admission
        .as_ref()
        .expect("C8.4 rejects unreachable bad set at chunk entry");
    assert_eq!(
        admission.source.as_ref().unwrap().text.try_text().unwrap(),
        source
    );
    assert!(admission.failure.is_some());
    let retained = unit
        .top_level
        .cfg
        .facts
        .native_compilation_admission
        .as_ref()
        .unwrap();
    assert!(Arc::ptr_eq(admission, retained));
    assert_eq!(
        admission.failure.as_ref().unwrap().dependencies,
        retained.failure.as_ref().unwrap().dependencies
    );
    let mut legacy = unit.ir_module.top_level.clone();
    legacy.facts.native_compilation_admission = None;
    assert_eq!(
        script_admission_plan(&legacy, NativeCompilationAdmissionScope::Script),
        NativeCompilationAdmissionPlan::RefuseMissingSource
    );
    let restored = retained_script_admission(&legacy).unwrap();
    assert!(restored.requires_native_provider());
    assert!(restored.failure.is_some());
    assert!(restored.source.is_none());
}
