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

//! Reads and stores under logical source metadata: literal names, quiet scalar mutations, dictionary scopes and conditional store symbols.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn quiet_logical_scalar_mutation_withdraws_prior_literal_contents() {
    crate::install_surfaces();
    let (context, unit) =
        logical_metadata_fixture("set counter 9; incr counter; info exists counter");
    let registry = context.commands();
    let statements = &unit.ir_module.top_level.statements;
    let before_update = &unit
        .ir_module
        .top_level
        .retained_source_tokens_for_statement(&statements[1])
        .expect("original scalar update source words")
        .source_binding()
        .unwrap()
        .variable_context;
    assert_eq!(
        before_update.literal_value("counter", registry.facts()),
        Some("9")
    );
    let after_update = &unit
        .ir_module
        .top_level
        .retained_source_tokens_for_statement(&statements[2])
        .expect("original post-update source words")
        .source_binding()
        .unwrap()
        .variable_context;
    assert!(
        after_update
            .literal_value("counter", registry.facts())
            .is_none()
    );
    assert!(!after_update.dynamic_bindings);
    assert!(!after_update.dynamic_traces);
}

// Item 264a: the src originals of the tests below scanned statements with the
// crate-private `SsaInvocationContext` (`uses_of_classified_in_context`,
// `logical_structure`, `normal`, `selected_barrier_defs`) or read the private
// `conditional_logical_scalar_store_at`. These read what the unit's built
// SSA records at each source command instead.

/// Every name the built top-level SSA reads (any use class) at the
/// non-synthetic statements that start where `needle` first occurs in
/// `source`.
fn reads_at(
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
    source: &str,
    needle: &str,
) -> BTreeSet<String> {
    let start = u32::try_from(source.find(needle).expect("needle in source")).unwrap();
    let ssa = &unit.top_level.ssa;
    ssa.blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter(|statement| {
            statement.statement.synthetic_marker().is_none()
                && statement.statement.span().start() == start
        })
        .flat_map(|statement| statement.uses.keys())
        .map(|&symbol| ssa.var_name(symbol).to_owned())
        .collect()
}

/// Every name the built top-level SSA defines at the non-synthetic statements
/// that start where `needle` first occurs in `source`.
fn defs_at(
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
    source: &str,
    needle: &str,
) -> BTreeSet<String> {
    let start = u32::try_from(source.find(needle).expect("needle in source")).unwrap();
    let ssa = &unit.top_level.ssa;
    ssa.blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter(|statement| statement.statement.span().start() == start)
        .flat_map(|statement| statement.defs.keys())
        .map(|&symbol| ssa.var_name(symbol).to_owned())
        .collect()
}

#[test]
fn lowered_literal_read_names_keep_empty_and_dollar_data() {
    crate::install_surfaces();
    // Public native literal-name cases: experiments/name-handling/results/frame-local-name-geometry.
    let source = "info exists {}; info exists {$name}";
    let (_context, unit) = logical_metadata_fixture(source);
    let empty = reads_at(&unit, source, "info exists {}");
    assert!(empty.contains(""), "{empty:?}");
    let dollar = reads_at(&unit, source, "info exists {$name}");
    assert!(dollar.contains("$name"), "{dollar:?}");
    assert!(!dollar.contains("name"), "{dollar:?}");
}

#[test]
fn readonly_logical_roles_retain_source_reads_without_normal_or_native_ownership() {
    crate::install_surfaces();
    let (_context, unit) = logical_metadata_fixture("info exists {}; info exists {$name}");
    for statement in &unit.ir_module.top_level.statements {
        let tokens = statement.tokens().unwrap();
        let variables = &tokens.source_binding().unwrap().variable_context;
        assert!(variables.interpreter.is_none());
        assert!(variables.execution.is_none());
    }
}

#[test]
fn quiet_logical_scalar_mutations_keep_original_names_without_numeric_or_normal_results() {
    crate::install_surfaces();
    let source = "incr {}; incr {$counter}; info exists {$counter}";
    let (context, unit) = logical_metadata_fixture(source);
    let registry = context.commands();
    let script = &unit.ir_module.top_level;
    for ((statement, needle), expected) in script
        .statements
        .iter()
        .zip(["incr {}", "incr {$counter}", "info exists {$counter}"])
        .zip(["", "$counter", "$counter"])
    {
        let tokens = script
            .retained_source_tokens_for_statement(statement)
            .expect("original consumed or direct source words");
        let variables = &tokens.source_binding().unwrap().variable_context;
        assert!(variables.interpreter.is_none());
        assert!(variables.execution.is_none());
        assert!(
            variables
                .literal_value(expected, registry.facts())
                .is_none()
        );
        let reads = reads_at(&unit, source, needle);
        assert!(reads.contains(expected), "{needle}: {reads:?}");
        assert!(!reads.contains("counter"), "{needle}: {reads:?}");
    }
}

#[test]
fn empty_dictionary_scope_source_phases_keep_original_names_and_unknown_alias_contents() {
    crate::install_surfaces();
    let source = "set protected VALUE; dict with {} {}; dict with {$dict} {# comment only\n}; info exists {$dict}";
    let (context, unit) = logical_metadata_fixture(source);
    let registry = context.commands();
    let script = &unit.ir_module.top_level;
    let before = script
        .retained_source_tokens_for_statement(&script.statements[1])
        .unwrap();
    assert_eq!(
        before
            .source_binding()
            .unwrap()
            .variable_context
            .literal_value("protected", registry.facts()),
        Some("VALUE")
    );
    for (needle, expected) in [
        ("dict with {}", ""),
        ("dict with {$dict}", "$dict"),
        ("info exists {$dict}", "$dict"),
    ] {
        let reads = reads_at(&unit, source, needle);
        assert!(reads.contains(expected), "{needle}: {reads:?}");
        assert!(!reads.contains("dict"), "{needle}: {reads:?}");
    }
    let tokens = script
        .retained_source_tokens_for_statement(script.statements.last().unwrap())
        .unwrap();
    let variables = &tokens.source_binding().unwrap().variable_context;
    assert!(
        variables
            .literal_value("protected", registry.facts())
            .is_none()
    );
    assert!(!variables.dynamic_bindings);
    assert!(!variables.dynamic_traces);
    assert!(variables.interpreter.is_none());
    assert!(variables.execution.is_none());
}

#[test]
fn conditional_logical_store_symbols_keep_original_empty_and_dollar_names() {
    crate::install_surfaces();
    let source = "set {$literal} 9; set {} 8";
    let (_context, unit) = logical_metadata_fixture(source);
    let function = &unit.top_level;
    let mut found = HashSet::new();
    for (&block, data) in &function.cfg.blocks {
        for index in 0..data.statements.len() {
            let Some(symbols) = function.ssa.source_symbols_at(block, index) else {
                continue;
            };
            assert!(!symbols.contains_key("literal"));
            for name in ["$literal", ""] {
                if symbols.contains_key(name) {
                    found.insert(name.to_owned());
                }
            }
        }
    }
    assert_eq!(found, HashSet::from(["$literal".to_owned(), String::new()]));
    assert!(defs_at(&unit, source, "set {$literal}").contains("$literal"));
    assert!(defs_at(&unit, source, "set {} 8").contains(""));
}

#[test]
fn conditional_store_symbol_owner_refuses_after_dynamic_target_and_unknown_command() {
    crate::install_surfaces();
    let (_context, unit) =
        logical_metadata_fixture("set {$literal} 9; set $target 8; opaque_writer; set {$later} 7");
    let function = &unit.top_level;
    let mut checked = 0;
    for (&block, data) in &function.cfg.blocks {
        for (index, statement) in data.statements.iter().enumerate() {
            let Some(tokens) = statement.tokens() else {
                continue;
            };
            if tokens
                .argv_texts
                .get(1)
                .is_some_and(|name| name == "$later")
            {
                checked += 1;
                assert!(
                    !function
                        .ssa
                        .source_symbols_at(block, index)
                        .unwrap()
                        .contains_key("$later")
                );
            }
        }
    }
    assert_eq!(checked, 1);
}

#[test]
fn original_literal_empty_reads_and_mutations_keep_name_data() {
    crate::install_surfaces();
    // Native cases: experiments/name-handling/results/ssa-empty-read-write-names.
    let source = "info exists {}; info exists {$name}; incr {}; incr {$counter}; dict with {} {}; dict with {$dict} {}";
    let (_context, unit) = logical_metadata_fixture(source);
    assert_eq!(unit.ir_module.top_level.statements.len(), 6);
    for (needle, expected) in [
        ("info exists {}", ""),
        ("info exists {$name}", "$name"),
        ("incr {}", ""),
        ("incr {$counter}", "$counter"),
        ("dict with {}", ""),
        ("dict with {$dict}", "$dict"),
    ] {
        let reads = reads_at(&unit, source, needle);
        assert!(reads.contains(expected), "{expected:?}: {reads:?}");
        if let Some(unprefixed) = expected.strip_prefix('$') {
            assert!(!reads.contains(unprefixed), "{expected:?}: {reads:?}");
        }
    }
}

/// Whether the non-synthetic statement starting where `needle` occurs in
/// `source` is followed by the caller-frame-opaque marker: the built SSA's
/// record that the command's variable lookups can no longer be resolved.
fn caller_frame_opaque_at(
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
    source: &str,
    needle: &str,
) -> bool {
    let start = u32::try_from(source.find(needle).expect("needle in source")).unwrap();
    unit.top_level.ssa.blocks.values().any(|block| {
        block.statements.iter().any(|statement| {
            statement.statement.span().start() == start
                && statement.statement.synthetic_marker()
                    == Some(tcl_compiler::command_binding::ir::SyntheticMarker::CallerFrameOpaque)
        })
    })
}

/// Rewritten (item 264a): after an unknown command the later literal read
/// keeps a lookup hazard, observed as the caller-frame-opaque marker the
/// built SSA puts beside it (the private scan reported the unprefixed name
/// as a read). The same read before any unknown command has none.
#[test]
fn readonly_logical_roles_keep_unknown_read_hazards_after_unclosed_commands() {
    crate::install_surfaces();
    let source = "info exists {}; opaque_reader; info exists {$name}";
    let (_context, unit) = logical_metadata_fixture(source);
    assert!(caller_frame_opaque_at(&unit, source, "info exists {$name}"));
    let clean = "info exists {}; info exists {$name}";
    let (_context, unit) = logical_metadata_fixture(clean);
    assert!(!caller_frame_opaque_at(&unit, clean, "info exists {$name}"));
}

/// Rewritten (item 264a): a dynamic scalar target leaves the later literal
/// mutation a lookup hazard, observed as its caller-frame-opaque marker.
#[test]
fn dynamic_scalar_targets_keep_later_unknown_read_hazards() {
    crate::install_surfaces();
    let source = "incr {}; incr $name; incr {$counter}";
    let (_context, unit) = logical_metadata_fixture(source);
    assert!(caller_frame_opaque_at(&unit, source, "incr {$counter}"));
}

/// Rewritten (item 264a): a body the analysis cannot see, a variable
/// observer or a computed dictionary name leaves a later read of a literal
/// `$`-name a lookup hazard, observed as its caller-frame-opaque marker.
#[test]
fn dictionary_scope_bodies_and_variable_observers_keep_lookup_hazards() {
    crate::install_surfaces();
    for source in [
        "dict with {} {opaque_body}; info exists {$name}",
        "trace add variable protected write observer; dict with {} {}; info exists {$name}",
        "dict with $target {}; info exists {$name}",
    ] {
        let (_context, unit) = logical_metadata_fixture(source);
        assert!(
            caller_frame_opaque_at(&unit, source, "info exists {$name}"),
            "{source}"
        );
    }
}

/// Rewritten (item 264a): the loop's iteration bindings define the empty
/// and `$`-led element names (global-frame qualified at the top level),
/// never the unprefixed name; observed in place of the private
/// `selected_barrier_defs`.
#[test]
fn original_loop_name_lists_keep_empty_and_dollar_elements() {
    crate::install_surfaces();
    // Native foreach cases: experiments/name-handling/results/ssa-empty-read-write-names.
    let (_context, unit) = logical_metadata_fixture("foreach {{} {$name}} $values {}");
    let defined: BTreeSet<String> = unit
        .top_level
        .ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .flat_map(|statement| statement.defs.keys())
        .map(|&symbol| unit.top_level.ssa.var_name(symbol).to_owned())
        .collect();
    assert!(defined.contains("::"), "{defined:?}");
    assert!(defined.contains("::$name"), "{defined:?}");
    assert!(
        !defined
            .iter()
            .any(|name| name.ends_with("::name") || name == "name"),
        "{defined:?}"
    );
}
