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

//! `interp alias`, `rename` and the matching of computed command names against a moved command.

use super::*;

fn command_name_pattern_with_closer(
    word: &str,
    candidate: &str,
    closer: tcl_lexer::BracedVarStyle,
) -> bool {
    let mut input = Analyser::new().prepare_analysis_input("tcl").unwrap();
    input.config.braced_var = closer;
    let config = input.lexer_config();
    let source = format!("marker {word}");
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(&source, 0, config).remove(0);
    let tokens = crate::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(&source),
        config,
        &segment,
    );
    let original = crate::registry_invocation::original_native_compiler_words(
        &tcl_lexer::SourceImage::document(&source),
        tokens.words(),
        0,
        config,
    )
    .unwrap();
    let metadata = crate::registry_invocation::InvocationMetadataContext::for_source_input(
        input.borrowed_context_registry().commands(),
        &input,
        config,
        Some(input.unit_profile()),
    );
    crate::dynamic_names::original_command_name_overlap(&original[1], candidate, metadata)
        .unwrap()
        .may_equal
}

fn dynamic_command_name_may_equal(word: &str, candidate: &str) -> bool {
    command_name_pattern_with_closer(word, candidate, tcl_lexer::BracedVarStyle::FirstClose)
}

#[test]
fn command_mutation_overlap_retains_the_original_configured_closer() {
    assert!(dynamic_command_name_may_equal("a:::$x:b", "::a::b"));
    assert!(!dynamic_command_name_may_equal("a:::$x:b", "::a::OTHER"));
    assert!(command_name_pattern_with_closer(
        "${a{b}}",
        "::string",
        tcl_lexer::BracedVarStyle::Tcl9Nesting
    ));
    assert!(!command_name_pattern_with_closer(
        "${a{b}}",
        "::string",
        tcl_lexer::BracedVarStyle::FirstClose
    ));
    for (closer, trusted) in [
        (tcl_lexer::BracedVarStyle::FirstClose, true),
        (tcl_lexer::BracedVarStyle::Tcl9Nesting, false),
    ] {
        let mut input = Analyser::new().prepare_analysis_input("tcl").unwrap();
        input.config.braced_var = closer;
        let mut analyser = Analyser::new().with_resolved_input(input);
        analyser.analyse_and_retain_result_for_test("proc ${a{b}} {} {}", "tcl");
        assert_eq!(
            analyser.static_provenance_command_is_trusted("::string"),
            trusted
        );
    }
}

#[test]
fn dynamic_command_name_patterns_keep_only_proven_fixed_fragments() {
    assert!(!dynamic_command_name_may_equal(
        "${ns}::define::$method",
        "::string"
    ));
    assert!(dynamic_command_name_may_equal("$name", "::string"));
    assert!(dynamic_command_name_may_equal(
        "${ns}::::helper",
        "::T::helper"
    ));
    assert!(dynamic_command_name_may_equal(
        "$array(index)::define",
        "::anything"
    ));
}

#[test]
fn command_mutation_matching_preserves_constructed_colon_keys() {
    assert!(dynamic_command_name_may_equal("p", ":::::p"));
    assert!(dynamic_command_name_may_equal(":p", ":::p"));
    assert!(!dynamic_command_name_may_equal(":p", ":::::p"));
    // Written separator runs canonicalise once; an already constructed
    // namespace key must not be interpreted as that written spelling.
    assert!(dynamic_command_name_may_equal(":::::p", "::p"));
    assert!(!dynamic_command_name_may_equal(":::::p", ":::::p"));
    assert!(dynamic_command_name_may_equal("x:::y", "::x::y"));
    assert!(dynamic_command_name_may_equal("x:::", "::x::"));
    assert!(!dynamic_command_name_may_equal("x:::y", "::x:::y"));
}

// handle_rename

#[test]
fn handle_rename_records_static_move() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(
        &["target".to_string(), "target_orig".to_string()],
        &[],
        &[],
        &[],
        42,
    );
    assert!(!dynamic, "a fully static rename is not dynamic");
    assert_eq!(
        a.renamed_commands.get("::target_orig").map(String::as_str),
        Some("::target")
    );
    assert_eq!(
        a.result
            .renamed_commands
            .get("::target_orig")
            .map(String::as_str),
        Some("::target")
    );
    assert_eq!(a.rename_offsets.get("::target_orig"), Some(&42));
    // The old name is recorded as deleted from this offset —
    // confirmed against tclsh 9.0.4: `target` becomes an unknown
    // command, not still callable under its original arity.
    assert_eq!(a.deleted_commands.get("::target"), Some(&42));
}

#[test]
fn handle_rename_deletion_records_old_name_as_deleted() {
    // `rename OLD {}` deletes OLD — no new binding to record (it is
    // not a "dynamic" rename either, nothing to widen for), but OLD
    // itself must be recorded as gone (confirmed against tclsh
    // 9.0.4: also "invalid command name" afterwards).
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["target".to_string(), String::new()], &[], &[], &[], 7);
    assert!(!dynamic);
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.get("::target"), Some(&7));
}

#[test]
fn handle_rename_dynamic_old_name_reports_dynamic() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["$x".to_string(), "y".to_string()], &[], &[], &[], 0);
    assert!(dynamic, "rename $x y cannot be resolved statically");
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}

#[test]
fn handle_rename_dynamic_new_name_reports_dynamic() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["x".to_string(), "y[z]".to_string()], &[], &[], &[], 0);
    assert!(dynamic, "rename x y[z] cannot be resolved statically");
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}

#[test]
fn handle_rename_wrong_shape_no_op() {
    let mut a = Analyser::new();
    let dynamic = a.handle_rename(&["onlyone".to_string()], &[], &[], &[], 0);
    assert!(!dynamic);
    assert_eq!(a.renamed_commands.len(), 0);
    assert_eq!(a.deleted_commands.len(), 0);
}
