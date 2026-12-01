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

//! Rewritten from `tcl-compiler/src/var_escape/cfg_propagation/handlers.rs`
//! (item 264a). The originals drove the crate-private CFG handlers
//! (`handle_upvar`, `handle_info`, ...) on a hand-built `CfgState`; these
//! read the public flow-sensitive escape result of a compiled script.

use crate::unit_p10::support::{cfg_procedure_escape, cfg_top_level_escape, some_version_is_frame};
use tcl_compiler::var_escape::cfg_propagation::state::CfgEscapeResult;
use tcl_compiler::var_escape::types::{EscapeReasonKind, EscapeTag};

fn escape(source: &str) -> CfgEscapeResult {
    cfg_top_level_escape(source, "tcl8.6")
}

#[test]
fn upvar_escapes_dst_at_def_version() {
    crate::install_surfaces();
    let s = escape("upvar src dst");
    assert!(some_version_is_frame(&s, "dst"), "{:?}", s.ssa_tags);
    assert_eq!(s.name_tags.get("dst"), Some(&EscapeTag::Frame));
}

#[test]
fn upvar_records_caller_source_for_default_level() {
    crate::install_surfaces();
    assert!(
        escape("upvar caller_var local_alias")
            .upvar_source_names
            .contains("caller_var")
    );
}

#[test]
fn upvar_global_level_zero_does_not_record_caller_source() {
    crate::install_surfaces();
    let s = escape("upvar #0 global_var alias");
    assert!(s.upvar_source_names.is_empty());
    assert!(some_version_is_frame(&s, "alias"), "{:?}", s.ssa_tags);
}

#[test]
fn global_escapes_named_vars() {
    crate::install_surfaces();
    let s = cfg_procedure_escape("proc p {} {global a b}", "tcl8.6", "::p");
    assert!(some_version_is_frame(&s, "a"), "{:?}", s.ssa_tags);
    assert!(some_version_is_frame(&s, "b"), "{:?}", s.ssa_tags);
}

#[test]
fn variable_escapes_declared_names() {
    crate::install_surfaces();
    let s = cfg_procedure_escape("proc p {} {variable a 1 b 2 c}", "tcl8.6", "::p");
    for name in ["a", "b", "c"] {
        assert!(some_version_is_frame(&s, name), "{name}: {:?}", s.ssa_tags);
    }
}

#[test]
fn namespace_upvar_escapes_dst() {
    crate::install_surfaces();
    let s = escape("namespace upvar ns src dst");
    assert!(some_version_is_frame(&s, "dst"), "{:?}", s.ssa_tags);
}

#[test]
fn info_frame_inspecting_is_pessimistic() {
    crate::install_surfaces();
    for sub in ["level", "frame", "vars", "locals"] {
        assert!(
            escape(&format!("info {sub}")).dynamic_barrier(),
            "{sub} should be pessimistic"
        );
    }
}

#[test]
fn info_exists_literal_escapes_target() {
    crate::install_surfaces();
    let s = escape("info exists myvar");
    assert!(some_version_is_frame(&s, "myvar"), "{:?}", s.ssa_tags);
}

#[test]
fn info_safe_subcommand_does_nothing() {
    crate::install_surfaces();
    let s = escape("info patchlevel");
    assert!(!s.dynamic_barrier());
    assert!(s.ssa_tags.is_empty(), "{:?}", s.ssa_tags);
}

/// A literal first-argument name is a known target; a substituted one
/// spills every known name and does not adopt the earlier literal
/// assignment as a guess.
#[test]
fn source_first_names_keep_actual_values_and_terminal_unknown_targets() {
    crate::install_surfaces();
    for (source, known) in [
        ("append {$literal} value", true),
        ("append {} value", true),
        ("append $selector value", false),
    ] {
        let s = escape(&format!(
            "set protected 1\nset selector guessed_target\n{source}"
        ));
        assert_eq!(s.dynamic_barrier(), !known, "{source}");
        if !known {
            assert!(
                some_version_is_frame(&s, "protected"),
                "{source}: {:?}",
                s.ssa_tags
            );
            assert!(
                !s.name_tags.contains_key("guessed_target"),
                "{source}: {:?}",
                s.name_tags
            );
        }
    }
}

#[test]
fn dynamic_name_first_unresolved_spills_all_known() {
    crate::install_surfaces();
    let s = cfg_procedure_escape("proc p {a b n} {set $n value}", "tcl8.6", "::p");
    assert!(some_version_is_frame(&s, "a"), "{:?}", s.ssa_tags);
    assert!(some_version_is_frame(&s, "b"), "{:?}", s.ssa_tags);
}

#[test]
fn original_empty_and_sigil_name_operands_keep_escape_reasons() {
    crate::install_surfaces();
    let has_info_exists_reason = |s: &CfgEscapeResult, name: &str| {
        s.tag_reasons.get(name).is_some_and(|reasons| {
            reasons
                .iter()
                .any(|reason| reason.kind == EscapeReasonKind::InfoExists)
        })
    };
    for (source, expected) in [
        ("info exists {}", ""),
        ("info exists {$literal}", "$literal"),
    ] {
        let s = cfg_top_level_escape(source, "tcl9.0");
        assert!(
            some_version_is_frame(&s, expected),
            "{source}: {:?}",
            s.ssa_tags
        );
        assert!(!s.dynamic_barrier(), "{source}");
        assert!(has_info_exists_reason(&s, expected), "{source}");
    }
    let s = cfg_procedure_escape(
        "proc p {} {info exists {}; info exists {$literal}}",
        "tcl8.6",
        "::p",
    );
    for expected in ["", "$literal"] {
        assert!(
            some_version_is_frame(&s, expected),
            "{expected}: {:?}",
            s.ssa_tags
        );
        assert!(has_info_exists_reason(&s, expected), "{expected}");
    }
}

#[test]
fn owned_info_operands_preserve_original_literal_names() {
    crate::install_surfaces();
    for (source, expected) in [
        (r"info exists {$literal}", "$literal"),
        (r"info exists \$literal", "$literal"),
        (r"info exists {[literal]}", "[literal]"),
        (r"info exists \[literal\]", "[literal]"),
    ] {
        let s = cfg_top_level_escape(source, "tcl9.0");
        assert!(!s.dynamic_barrier(), "{source}");
        assert!(some_version_is_frame(&s, expected), "{source}: {expected}");
    }
}

#[test]
fn owned_info_unknown_ambiguous_and_missing_operands_are_pessimistic() {
    crate::install_surfaces();
    for source in [
        "info cancel",
        "info constants",
        "info c",
        "info exists",
        "info exists $dynamic",
    ] {
        assert!(
            cfg_top_level_escape(source, "tcl9.0").dynamic_barrier(),
            "{source}"
        );
    }
    assert!(!cfg_top_level_escape("info consts", "tcl9.0").dynamic_barrier());
}
