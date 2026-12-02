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

//! Typing under retained source metadata: selected owners, availability, and facts withdrawn for foreign or changed sources.

use super::*;

#[test]
fn original_type_metadata_retains_actual_availability_and_independent_source_grammar() {
    // naming.compiler.retained-representation-metadata
    // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
    use std::sync::Arc;
    use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
    crate::install_surfaces();

    let base =
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let mut commands = base
        .commands()
        .project_for_profile(base.commands().profile().unwrap());
    commands.insert_ambient_package("example", "1.0");
    let actual = Arc::new(base.with_command_store(Arc::new(commands)));
    let registry = actual.commands();
    let config = tcl_lexer::LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        list_parse: tcl_dialect::ListParse::Lenient,
        ..tcl_lexer::LexerConfig::for_profile(Some(profile))
    };
    let unit = CompilationUnit::build_with_context_registry(
        "proc f {lst} {return [llength $lst]}",
        UnitBuildOptions {
            registry: registry.facts(),
            dialect: Some(profile),
            defer_top_level: false,
            config,
            declared_commands: None,
            external_call_sites: None,
        },
        None,
        Arc::clone(&actual),
    );
    let function = unit.function("::f").unwrap();
    let metadata = TypePropagationMetadata::for_function(function, registry.facts()).unwrap();
    assert!(core::ptr::eq(
        metadata.context.unwrap().context(),
        actual.context()
    ));
    assert!(
        metadata
            .context
            .unwrap()
            .context()
            .ambient_package("example")
    );
    assert_eq!(metadata.config, config);
    assert_eq!(metadata.numbers, profile.grammar.numbers);
    assert_ne!(metadata.numbers, registry.numbers());
    assert!(
        tcl_syntax::word_rules::WordValueRules::from_config(&metadata.config)
            .split_list("{a")
            .is_ok()
    );
    assert!(
        tcl_syntax::word_rules::WordValueRules::TCL
            .split_list("{a")
            .is_err()
    );
    assert_eq!(
        tcl_lexer::word_parts::whole_var_ref(b"${a{b}", metadata.config)
            .unwrap()
            .unwrap()
            .name,
        b"a{b",
    );
    assert!(
        tcl_lexer::word_parts::whole_var_ref(
            b"${a{b}",
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        )
        .is_err()
    );
    let mut stale = function.clone();
    stale.source_config.braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
    assert!(TypePropagationMetadata::for_function(&stale, registry.facts()).is_none());
}
