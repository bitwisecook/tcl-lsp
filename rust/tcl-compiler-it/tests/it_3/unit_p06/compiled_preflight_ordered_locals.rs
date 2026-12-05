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

//! Moved from `tcl-compiler/src/command_binding/compiled_preflight/ordered_locals.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_binding::command_binding::SourceAnalysisOptions;
use tcl_binding::command_binding::SourceCommandBindings;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationFrame;
use tcl_registry::native_compilation::NativeCompilationMode;

fn inventory(source: &[u8]) -> SourceCommandBindings {
    inventory_in(source, "tcl8.6")
}

fn inventory_in(source: &[u8], engine: &str) -> SourceCommandBindings {
    let selected = tcl_registry::model::ingress::static_context_for(engine);
    let registry = selected.commands();
    let profile = registry.profile().unwrap();
    SourceCommandBindings::analyse_image_in_frame_with_options(
        &tcl_lexer::SourceImage::native(source),
        &tcl_names::variable::VariableExecutionFrame::Global,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn ordered_source_locals_keep_counted_primary_and_namespace_attempts() {
    crate::install_surfaces();
    // Implementation contract: naming.source.ordered-compiler-local-inventory
    // docs/design/analysis/name-resolution-proofs/ordered-compiler-local-inventory.md
    let source = b"proc p {formal} {set k\0a 1; set k\0b 2; global g; set g 3}; p VALUE";
    let bindings = inventory(source);
    let local = bindings
        .compiler_invocations()
        .values()
        .flatten()
        .find_map(|invocation| invocation.source_locals())
        .expect("complete authentic procedure compilation");
    assert_eq!(local.locals()[0].as_ref().unwrap().as_bytes(), b"formal");
    assert_eq!(
        local
            .primary_for(b"k\0b", local.compilation())
            .unwrap()
            .as_bytes(),
        b"k\0a"
    );
    assert!(local.primary_for(b"k\0bb", local.compilation()).is_none());
    assert!(local.primary_for(b"g", local.compilation()).is_some());
    assert!(
        local
            .primary_for(
                b"k\0b",
                NativeCompilationContext {
                    mode: NativeCompilationMode::Direct,
                    ..local.compilation()
                }
            )
            .is_none()
    );
    let mut foreign = local.chunk().clone();
    foreign.source = Arc::new(tcl_names::origin::SourceOriginId::authored_image(
        tcl_lexer::SourceImage::document(std::str::from_utf8(source).unwrap()),
    ));
    assert!(!local.owns(
        &foreign,
        local.config(),
        local.frame(),
        local.compilation(),
        local.protocol()
    ));
}

#[test]
fn source_locals_retain_recursive_word_allocations_and_anonymous_slot_order() {
    crate::install_surfaces();
    // Implementation contract: naming.source.ordered-compiler-local-inventory
    // docs/design/analysis/name-resolution-proofs/ordered-compiler-local-inventory.md
    let recursive = inventory(b"proc p {} {set [set k\0a first] 1; set k\0b 2}; p");
    let local = recursive
        .compiler_invocations()
        .values()
        .flatten()
        .find_map(|invocation| invocation.source_locals())
        .expect("original nested word compiles before its outer receiver");
    assert_eq!(
        local
            .primary_for(b"k\0b", local.compilation())
            .unwrap()
            .as_bytes(),
        b"k\0a"
    );
    for (engine, anonymous) in [("tcl8.5", true), ("tcl8.6", false)] {
        let each = inventory_in(
            b"proc p {} {foreach item {A B} {set k\0a $item}; set k\0b 2}; p",
            engine,
        );
        let local = each
            .compiler_invocations()
            .values()
            .flatten()
            .find_map(|invocation| invocation.source_locals())
            .expect("Registry-selected recursive control preparations");
        // C8.5 reserves foreach temporaries in the local table; C8.6
        // retains its independent stack-based preparation instead.
        assert_eq!(
            local.locals().iter().any(Option::is_none),
            anonymous,
            "{engine}"
        );
        assert_eq!(
            local
                .primary_for(b"k\0b", local.compilation())
                .unwrap()
                .as_bytes(),
            b"k\0a"
        );
        let mut foreign_config = local.config();
        foreign_config.strict_quoting = !foreign_config.strict_quoting;
        assert!(!local.owns(
            local.chunk(),
            foreign_config,
            local.frame(),
            local.compilation(),
            local.protocol()
        ));
    }
}

#[test]
fn source_locals_preserve_partial_namespace_allocations_and_withdraw_missing_attempts() {
    crate::install_surfaces();
    // Implementation contract: naming.source.ordered-compiler-local-inventory
    // docs/design/analysis/name-resolution-proofs/ordered-compiler-local-inventory.md
    let partial = inventory(b"proc p {} {global first {} later; set k\0a 1; set k\0b 2}; p");
    let local = partial
        .compiler_invocations()
        .values()
        .flatten()
        .find_map(|invocation| invocation.source_locals())
        .expect("Registry retains the declined namespace compiler prefix");
    assert_eq!(local.locals()[0].as_ref().unwrap().as_bytes(), b"first");
    assert_eq!(
        local
            .primary_for(b"k\0b", local.compilation())
            .unwrap()
            .as_bytes(),
        b"k\0a"
    );
    let missing =
        inventory(b"proc p {} {upvar 1 outer first other ::bad; set k\0a 1; set k\0b 2}; p");
    assert!(
        missing
            .compiler_invocations()
            .values()
            .flatten()
            .all(|invocation| invocation.source_locals().is_none())
    );
}
