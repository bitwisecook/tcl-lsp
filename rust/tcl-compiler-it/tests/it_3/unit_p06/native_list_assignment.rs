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

//! Moved from `tcl-compiler/src/command_binding/native_list_assignment.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_registry::CommandRegistry;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationFrame;
use tcl_registry::native_compilation::NativeCompilationMode;

fn analyse(
    source: &str,
    entry: Option<&tcl_runtime_api::NativeCompilationEntry>,
    profile: &'static tcl_dialect::DialectProfile,
) -> (SourceCommandBindings, Arc<CommandRegistry>) {
    analyse_in_compilation(
        source,
        entry,
        profile,
        NativeCompilationContext {
            frame: NativeCompilationFrame::ScriptCode,
            mode: NativeCompilationMode::BytecodeObject,
            catch_depth: Some(0),
            loop_depth: 0,
        },
    )
}

fn analyse_in_compilation(
    source: &str,
    entry: Option<&tcl_runtime_api::NativeCompilationEntry>,
    profile: &'static tcl_dialect::DialectProfile,
    compilation: NativeCompilationContext,
) -> (SourceCommandBindings, Arc<CommandRegistry>) {
    let registry = Arc::new(CommandRegistry::build_default().project_for_profile(profile));
    let analysis = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            native_entry: entry,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: compilation,
            ..Default::default()
        },
    );
    (analysis, registry)
}

#[test]
fn original_native_assignment_projects_each_store_before_the_next_target() {
    crate::install_surfaces();
    // Implementation contract: naming.variable.original-set-read-completion
    // docs/design/analysis/name-resolution-proofs/original-set-read-completion.md
    for engine in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        let (_owner, entry) =
            crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
        let source = "lassign {one} first second; list $first $second";
        let (analysis, _registry) = analyse(source, Some(&entry), profile);
        let call = analysis.invocation_at_source(
            "list",
            u32::try_from(source.rfind("list").unwrap()).unwrap(),
        );
        assert_eq!(
            call.original_retained_written_name_input(1)
                .unwrap()
                .bytes(),
            b"one"
        );
        assert_eq!(
            call.original_retained_written_name_input(2)
                .unwrap()
                .bytes(),
            b""
        );
        let source = "lassign {one two} n\\uD800 a(k); list [set n\\uD800] $a(k)";
        let (analysis, _) = analyse(source, Some(&entry), profile);
        let call = analysis.invocation_at_source(
            "list",
            u32::try_from(source.rfind("list").unwrap()).unwrap(),
        );
        assert_eq!(
            call.original_retained_written_name_input(1)
                .unwrap()
                .bytes(),
            b"one"
        );
        assert_eq!(
            call.original_retained_written_name_input(2)
                .unwrap()
                .bytes(),
            b"two"
        );
        let (_analysis, _registry) = analyse(
            "catch {lassign {one two} first [error STOP]} caught; set first",
            Some(&entry),
            profile,
        );
    }
}
#[test]
fn disabled_or_unknown_native_assignment_never_borrows_a_first_store() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let (_owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let source = "lassign {one two} first [set first]";
    let mut disabled = entry.clone();
    disabled.inline_compilation_disabled = true;
    // No captured entry with an explicit authored BytecodeObject context
    // still selects the source compiler recipe; it is not an unknown mode.
    let (_authored, _registry) = analyse(source, None, profile);
    for (entry, compilation) in [
        (None, NativeCompilationContext::default()),
        (
            Some(&disabled),
            NativeCompilationContext {
                frame: NativeCompilationFrame::ScriptCode,
                mode: NativeCompilationMode::BytecodeObject,
                catch_depth: Some(0),
                loop_depth: 0,
            },
        ),
    ] {
        let (analysis, _registry) = analyse_in_compilation(source, entry, profile, compilation);
        assert!(
            !analysis
                .invocation_at_source("lassign", 0)
                .compiled_candidates
                .iter()
                .any(|proof| proof.operation
                    == tcl_registry::SemanticOperationId::Intrinsic(
                        tcl_registry::IntrinsicId::ListAssign
                    ))
        );
    }
    let (_analysis, _registry) = analyse(
        "trace add variable first write mystery; lassign {one two} first [set first]",
        Some(&entry),
        profile,
    );
}
