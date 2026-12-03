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

//! Moved from `tcl-compiler/src/command_binding/retained_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry;

use tcl_compiler::command_binding::ir::Module;
use tcl_compiler::command_binding::ir::TopLevelKind;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

const SOURCE: &str = "namespace eval N {proc p {} {return OK}}; N::p";

fn lowered(registry: &CommandRegistry) -> Module {
    tcl_compiler::lowering::lower_to_ir_with_config(
        SOURCE,
        registry.facts(),
        tcl_lexer::LexerConfig::default(),
    )
}

#[test]
fn positioned_module_projection_refuses_each_changed_original_input() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let original = lowered(registry);
    let retained = original.facts.retained_source_bindings.as_ref().unwrap();
    assert!(
        retained
            .positioned_for_module(&original, registry.facts())
            .is_some()
    );
    let mutations: &[fn(&mut Module)] = &[
        |module| module.source = tcl_lexer::SourceImage::document("return OTHER"),
        |module| module.source = tcl_lexer::SourceImage::native(module.source.bytes()),
        |module| module.lexer_config.strict_quoting = !module.lexer_config.strict_quoting,
        |module| module.top_level_namespace = "::Other".to_owned(),
        |module| {
            module.native_namespace = Some(tcl_core_types::ByteNamespacePath::from_segments([
                b"Other".as_slice(),
            ]));
        },
        |module| {
            module.top_level_namespace_context = Some(
                tcl_names::namespace::SourceNamespaceKey::authored("::Different"),
            );
        },
        |module| module.top_level_kind = TopLevelKind::ProcedureBody,
        |module| module.facts.source_entry.unknown_entry = !module.source_entry().unknown_entry,
        |module| {
            module.facts.source_entry.compilation_scope =
                tcl_runtime_api::SourceCompilationScope::EnteredSource;
        },
        |module| module.facts.source_entry.native_compilation.loop_depth += 1,
        |module| module.registry_snapshot = None,
    ];
    for (index, mutate) in mutations.iter().enumerate() {
        let mut changed = original.clone();
        mutate(&mut changed);
        assert!(
            retained
                .positioned_for_module(&changed, registry.facts())
                .is_none(),
            "input {index}"
        );
    }
    let foreign = tcl_registry::model::ingress::static_context_for("tcl8.4").commands();
    assert!(
        retained
            .positioned_for_module(&original, foreign.facts())
            .is_none()
    );
    let mut replaced_snapshot = original.clone();
    replaced_snapshot.registry_snapshot = Some(foreign.snapshot());
    assert!(
        retained
            .positioned_for_module(&replaced_snapshot, registry.facts())
            .is_none()
    );
}

#[test]
fn shared_projection_equals_fresh_original_source_in_every_engine_profile() {
    crate::install_surfaces();
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(engine).commands();
        let module = lowered(registry);
        assert!(module.facts.retained_source_bindings.is_some(), "{engine}");
        let reused =
            tcl_compiler::command_binding::scan_module_command_mutations(&module, registry.facts());
        let mut fresh = module;
        fresh.facts.retained_source_bindings = None;
        assert_eq!(
            reused,
            tcl_compiler::command_binding::scan_module_command_mutations(&fresh, registry.facts()),
            "{engine}"
        );
    }
}
