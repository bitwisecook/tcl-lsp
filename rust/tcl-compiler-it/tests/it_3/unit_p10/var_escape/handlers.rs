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

//! Rewritten from `tcl-compiler/src/var_escape/handlers.rs` (item 264a). The
//! originals drove the `#[cfg(test)]` handlers (`handle_upvar`,
//! `handle_info`, ...) on a hand-built `EscapeState`; these lower a script
//! and read the public escape summary of its top level or procedure body.

use crate::unit_p10::support::{procedure_escape, top_level_escape};
use tcl_compiler::var_escape::types::{EscapeReasonKind, EscapeTag};

fn escape(source: &str) -> tcl_compiler::var_escape::types::ProcEscapeSummary {
    top_level_escape(source, "tcl8.6")
}

#[test]
fn upvar_escapes_local_dst() {
    crate::install_surfaces();
    assert!(escape("upvar src dst").is_frame("dst"));
}

#[test]
fn upvar_with_level_escapes_dst() {
    crate::install_surfaces();
    assert!(escape("upvar 1 src dst").is_frame("dst"));
}

#[test]
fn upvar_records_caller_source_for_default_level() {
    crate::install_surfaces();
    let s = escape("upvar caller_var local_alias");
    assert!(s.upvar_source_names.contains("caller_var"));
}

#[test]
fn upvar_global_level_zero_does_not_record_caller_source() {
    crate::install_surfaces();
    let s = escape("upvar #0 global_var alias");
    assert!(s.upvar_source_names.is_empty());
    assert!(s.is_frame("alias"));
}

#[test]
fn global_escapes_named_vars() {
    crate::install_surfaces();
    let s = procedure_escape("proc p {} {global a b c}", "tcl8.6", "::p");
    assert!(s.is_frame("a"));
    assert!(s.is_frame("b"));
    assert!(s.is_frame("c"));
}

#[test]
fn variable_escapes_declared_names() {
    crate::install_surfaces();
    // ``variable a 1 b 2 c`` — every-other-arg starting at 0.
    let s = procedure_escape("proc p {} {variable a 1 b 2 c}", "tcl8.6", "::p");
    assert!(s.is_frame("a"));
    assert!(s.is_frame("b"));
    assert!(s.is_frame("c"));
}

#[test]
fn namespace_upvar_escapes_dst() {
    crate::install_surfaces();
    assert!(escape("namespace upvar ns src dst").is_frame("dst"));
}

#[test]
fn info_dynamic_subcommand_is_pessimistic() {
    crate::install_surfaces();
    assert!(escape("info $dyn").dynamic_barrier());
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
    assert!(escape("info exists myvar").is_frame("myvar"));
}

#[test]
fn info_exists_dynamic_target_is_pessimistic() {
    crate::install_surfaces();
    assert!(escape("info exists $dyn").dynamic_barrier());
}

#[test]
fn info_safe_subcommand_does_nothing() {
    crate::install_surfaces();
    let s = escape("info patchlevel");
    assert!(!s.dynamic_barrier());
    assert!(s.tags.is_empty(), "{:?}", s.tags);
}

#[test]
fn info_default_escapes_its_varname_target() {
    crate::install_surfaces();
    // `info default procname arg varname` writes `varname` in the current
    // frame (registry VarWrite arg role) — it must escape even though
    // `default` is otherwise an interpreter-global read.
    let s = escape("info default myproc argA outvar");
    assert!(s.is_frame("outvar"), "outvar must escape to the frame");
    // The other operands (procname / arg name) are not var writes.
    assert!(!s.is_frame("myproc"));
    assert!(!s.is_frame("argA"));
    // It is not a full pessimistic spill — only the write target escapes.
    assert!(!s.dynamic_barrier());
}

#[test]
fn info_default_dynamic_varname_is_pessimistic() {
    crate::install_surfaces();
    assert!(escape("info default p a $dyn").dynamic_barrier());
}

#[test]
fn info_unknown_subcommand_is_pessimistic() {
    crate::install_surfaces();
    assert!(escape("info totally_made_up").dynamic_barrier());
}

/// A literal first-argument name (even an empty or `$`-led one) is a known
/// target; a substituted one is not, so the analysis spills every known
/// name and does not adopt the earlier literal assignment as a guess.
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
            assert!(s.tags.contains_key("protected"), "{source}: {:?}", s.tags);
            assert!(
                !s.tags.contains_key("guessed_target"),
                "{source}: {:?}",
                s.tags
            );
        }
    }
}

#[test]
fn dynamic_name_first_unresolved_spills_all_known() {
    crate::install_surfaces();
    let s = procedure_escape("proc p {a b n} {set $n value}", "tcl8.6", "::p");
    assert!(s.is_frame("a"));
    assert!(s.is_frame("b"));
}

#[test]
fn dynamic_name_first_static_name_is_noop() {
    crate::install_surfaces();
    // Static name → no dynamic-name-first behaviour.
    assert!(escape("set plain_name value").tags.is_empty());
}

#[test]
fn original_empty_and_sigil_name_operands_keep_escape_reasons() {
    crate::install_surfaces();
    let has_info_exists_reason = |s: &tcl_compiler::var_escape::types::ProcEscapeSummary,
                                  name: &str| {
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
        let s = top_level_escape(source, "tcl9.0");
        assert_eq!(s.tags.get(expected), Some(&EscapeTag::Frame), "{source}");
        assert!(!s.dynamic_barrier(), "{source}");
        assert!(has_info_exists_reason(&s, expected), "{source}");
    }
    let s = procedure_escape(
        "proc p {} {info exists {}; info exists {$literal}}",
        "tcl8.6",
        "::p",
    );
    for expected in ["", "$literal"] {
        assert_eq!(s.tags.get(expected), Some(&EscapeTag::Frame), "{expected}");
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
        let s = top_level_escape(source, "tcl9.0");
        assert!(!s.dynamic_barrier(), "{source}");
        assert!(s.is_frame(expected), "{source}: {expected}");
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
            top_level_escape(source, "tcl9.0").dynamic_barrier(),
            "{source}"
        );
    }
    assert!(!top_level_escape("info consts", "tcl9.0").dynamic_barrier());
}

/// A namespace subcommand that neither links nor runs a script tags
/// nothing. (The original handed `eval ns body` to the `#[cfg(test)]`
/// handler, which ignores it; analysed as a script, `namespace eval` runs
/// its body, an unknown command, and so spills.)
#[test]
fn namespace_other_subcommand_is_noop() {
    crate::install_surfaces();
    let s = escape("namespace qualifiers ::a::b");
    assert!(s.tags.is_empty(), "{:?}", s.tags);
    assert!(!s.dynamic_barrier());
}
