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

//! Moved from `tcl-compiler/src/analyser/commands/original_nested_source_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::commands::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceMap;
use tcl_lexer::TokenType;

use std::sync::Arc;

use tcl_compiler::analyser::state::Analyser;
use tcl_lexer::Token;

#[test]
fn named_receiver_inventory_uses_original_ordered_source_carriers() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    for (source, marker, expected) in [
        (
            "oo::class create C {}; C create obj; obj ping",
            "obj ping",
            true,
        ),
        (
            "oo::class create C {}; C create obj; rename obj moved; moved ping",
            "moved ping",
            true,
        ),
        (
            "oo::class create C {}; C create obj; rename obj {}; obj ping",
            "obj ping",
            false,
        ),
        (
            "oo::class create C {}; C create obj; proc obj args {}; obj ping",
            "obj ping",
            false,
        ),
        (
            "oo::class create C {}; C create obj; rename C {}; obj ping",
            "obj ping",
            false,
        ),
    ] {
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind(marker).unwrap()).unwrap();
        let recorded = analyser.var_command_sites.iter().any(|site| {
            site.cmd_span.start() == offset
                && site.receiver == tcl_compiler::analyser::state::DispatchReceiver::InstanceCommand
        });
        assert_eq!(recorded, expected, "{source}");
        assert_eq!(
            tcl_compiler::registry_invocation::source_structure::source_class_instance_words_at(
                source, &analysis, offset,
            )
            .is_some(),
            expected,
            "{source}",
        );
        assert!(analysis.created_instance_commands.is_empty());
    }
}

#[test]
fn direct_callbacks_retain_selected_schema_and_exact_prefix_producers() {
    crate::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    for source in [
        "lsort -command {compare fixed} {b a}",
        "rename lsort sorter; sorter -command {compare fixed} {b a}",
        "interp alias {} sorter {} lsort -command {compare fixed}; sorter {b a}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let callbacks = analysis
            .command_invocations
            .iter()
            .filter(|invocation| {
                invocation.name == "compare" && invocation.callback_arity.is_some()
            })
            .collect::<Vec<_>>();
        let [callback] = callbacks.as_slice() else {
            panic!("expected exactly one authentic callback: {source}");
        };
        let prefix = callback.original_callback_prefix.as_ref().unwrap();
        assert_eq!(prefix.name_input().bytes(), b"compare");
        assert_eq!(prefix.baked_argument_count(), 1);
        assert_eq!(callback.callback_arity, prefix.appended_arity());
        assert_eq!(callback.callback_baked_args, prefix.baked_argument_count());
        assert_eq!(
            callback.original_name_input.as_ref(),
            Some(prefix.name_input())
        );
        assert!(callback.argc.is_none() && !callback.rename_safe);
    }
    for source in [
        "proc lsort args {}; lsort -command {compare fixed} {b a}",
        "rename lsort {}; lsort -command {compare fixed} {b a}",
        "lsort -command $computed {b a}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            !analysis
                .command_invocations
                .iter()
                .any(|invocation| invocation.name == "compare"
                    && invocation.callback_arity.is_some()),
            "{source}"
        );
    }
}

fn reference_only_script(
    _arguments: tcl_registry::InvocationArguments<'_>,
) -> Vec<(u8, tcl_registry::ScriptTiming)> {
    vec![(0, tcl_registry::ScriptTiming::ReferenceOnly)]
}

#[test]
fn source_user_class_setters_join_original_moves_aliases_and_whole_substitutions() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    for source in [
        "oo::class create C {}; rename C Held; set object [Held \"new\"]",
        "oo::class create C {}; rename C Held; interp alias {} make {} Held new; set object [make]",
    ] {
        let mut analyser = Analyser::new();
        let result = analyser.analyse(source, "tcl8.6");
        assert_eq!(
            result.instance_classes.get("object").map(String::as_str),
            Some("::C"),
            "{source}"
        );
        let offset = u32::try_from(source.find("set object").unwrap()).unwrap();
        let construction =
            tcl_compiler::registry_invocation::source_structure::source_handle_construction_at(
                source, &result, offset,
            )
            .unwrap();
        let call = tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
            source,
            &result,
            construction.construction().words[0].span().start(),
        )
        .unwrap();
        assert!(call.constructor_shape(&result).is_some());
        assert_eq!(
            call.class_declaration()
                .source_class(&result)
                .unwrap()
                .metadata()
                .qualified_name,
            "::C"
        );
    }
    for source in [
        "oo::class create C {}; proc set args {}; set object [C new]",
        "oo::class create C {}; set object [C new; format changed]",
        "oo::class create C {}; set object \"prefix[C new]\"",
        "oo::class create C {}; set object [C new] surplus",
        "oo::class create C {}; proc C args {}; set object [C new]",
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        assert!(!result.instance_classes.contains_key("object"), "{source}");
    }
}

#[test]
fn source_named_constructors_do_not_publish_permanent_speculative_commands() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    let source =
        "oo::class create C {}; rename C Held; interp alias {} make {} Held create; make object";
    let result = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(
        result.instance_classes.get("object").map(String::as_str),
        Some("::C")
    );
    assert!(result.created_instance_commands.is_empty());
    for source in [
        "Unknown create object",
        "oo::class create C {}; proc C args {}; C create object",
        "oo::class create C {}; rename C {}; C create object",
        "oo::class create C {self method create args {return ordinary}}; C create object",
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        assert!(!result.instance_classes.contains_key("object"), "{source}");
        assert!(
            !result.created_instance_commands.contains("object"),
            "{source}"
        );
    }
}
