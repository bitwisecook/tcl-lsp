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

//! Rewritten from `tcl-compiler/src/var_escape/helpers.rs` (item 264a). The
//! originals called private or `#[cfg(test)]` helpers
//! (`original_substitution_invocations`, `scan_value_for_info_hazards`,
//! `is_frameless_runtime_command[_in]`, `is_name_first_command`); these read
//! the escape summary of a lowered script, or the registry trait the helper
//! consulted.

use crate::unit_p10::support::{procedure_escape, top_level_escape};
use tcl_registry::CommandRegistry;
use tcl_registry::prelude::Traits;

/// The registry query the `#[cfg(test)]` `is_frameless_runtime_command_in`
/// made: the selected descriptor's effective semantics carry
/// `FRAMELESS_RUNTIME`.
fn frameless_in(cmd: &str, registry: &CommandRegistry) -> bool {
    registry.get(cmd).is_some_and(|spec| {
        registry
            .effective_semantics()
            .command(spec.descriptor_key().label())
            .is_some_and(|command| command.has_traits(Traits::FRAMELESS_RUNTIME))
    })
}

/// What the escape analysis records for the `[info ...]` substitutions in a
/// quoted value: whether it spills, and the names it tags.
fn value_hazards(value: &str) -> (bool, Vec<String>) {
    let summary = top_level_escape(&format!("set result \"{value}\""), "tcl8.6");
    let mut names: Vec<String> = summary.tags.keys().cloned().collect();
    names.sort();
    (summary.dynamic_barrier(), names)
}

#[test]
fn authored_body_scope_substitutions_keep_actual_expr_names_and_unknown_execution() {
    crate::install_surfaces();
    let s = procedure_escape(
        "proc p {} {puts [info exists {$lexical}]; if {[info exists {$expression}]} {puts yes}; puts {[info exists {$inert}]}}",
        "tcl8.6",
        "::p",
    );
    assert!(s.is_frame("$lexical"), "{:?}", s.tags);
    assert!(s.is_frame("$expression"), "{:?}", s.tags);
    assert!(!s.tags.contains_key("$inert"), "{:?}", s.tags);
}

#[test]
fn original_substitutions_keep_inert_data_and_literal_operand_values() {
    crate::install_surfaces();
    let inert = top_level_escape("set observed {[info exists target]}", "tcl8.6");
    assert!(inert.tags.is_empty(), "{:?}", inert.tags);
    let quoted = top_level_escape(
        r#"set observed "prefix[info exists {$literal[tail]}]suffix""#,
        "tcl8.6",
    );
    assert!(!quoted.dynamic_barrier());
    assert!(
        quoted.tags.contains_key("$literal[tail]"),
        "{:?}",
        quoted.tags
    );
}

#[test]
fn original_substitutions_include_expression_roles_and_refuse_changed_ownership() {
    crate::install_surfaces();
    let s = top_level_escape("expr {[info exists target]}", "tcl8.6");
    assert!(s.is_frame("target"), "{:?}", s.tags);
}

#[test]
fn frameless_metadata_uses_the_selected_descriptor_before_optional_root_fallback() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    assert!(frameless_in("list", &registry));
    assert!(frameless_in("::list", &registry));
    for label in [
        "::::list",
        ":list",
        "list::",
        "list:::member",
        "missing",
        "",
    ] {
        assert!(!frameless_in(label, &registry), "{label}");
    }
    let mut rooted = registry.get_exact("list").unwrap().clone();
    rooted.name = "::list";
    rooted.traits = Traits::empty();
    registry.insert(rooted);
    assert!(frameless_in("list", &registry));
    assert!(!frameless_in("::list", &registry));
}

#[test]
fn frameless_runtime_command_membership() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let frameless = registry.commands_with_trait(Traits::FRAMELESS_RUNTIME);
    for cmd in ["list", "string", "expr", "set"] {
        assert!(frameless.contains(&cmd), "{cmd}");
    }
    for cmd in ["foreach", "proc"] {
        assert!(!frameless.contains(&cmd), "{cmd}");
    }
}

#[test]
fn name_first_command_is_the_documented_six() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let name_first = registry.commands_with_trait(Traits::FIRST_ARG_VARNAME);
    for cmd in ["set", "incr", "append", "lappend", "lset", "unset"] {
        assert!(name_first.contains(&cmd), "{cmd}");
    }
    assert!(!name_first.contains(&"string"));
    assert!(!name_first.contains(&"list"));
}

#[test]
fn scan_value_finds_info_exists_literal() {
    crate::install_surfaces();
    let (pess, names) = value_hazards("foo [info exists bar] baz");
    assert!(!pess);
    assert_eq!(names, vec!["bar".to_string()]);
}

#[test]
fn scan_value_dynamic_info_exists_is_pessimistic() {
    crate::install_surfaces();
    let (pess, _) = value_hazards("[info exists $dyn]");
    assert!(pess);
}

#[test]
fn scan_value_frame_inspecting_is_pessimistic() {
    crate::install_surfaces();
    for value in ["[info level]", "[info frame]", "[info vars]"] {
        assert!(value_hazards(value).0, "{value}");
    }
}

#[test]
fn scan_value_safe_info_does_not_escape() {
    crate::install_surfaces();
    let (pess, names) = value_hazards("[info patchlevel]");
    assert!(!pess);
    assert_eq!(names, [] as [String; 0]);
}

#[test]
fn scan_value_unknown_info_subcommand_is_pessimistic() {
    crate::install_surfaces();
    // Unknown ``info`` subcommands are conservative — pessimistic.
    assert!(value_hazards("[info totally_made_up]").0);
}

/// A literal `{*}` expansion is expanded before the `info` subcommand is
/// classified, so its name is tagged without a spill; a substituted
/// expansion spills.
#[test]
fn authored_substitution_expansions_cannot_relabel_original_name_words() {
    crate::install_surfaces();
    let literal = procedure_escape(
        "proc p {} {puts [info {*}{exists {$expanded}}]}",
        "tcl8.6",
        "::p",
    );
    assert!(!literal.dynamic_barrier());
    assert!(literal.is_frame("$expanded"), "{:?}", literal.tags);
    let dynamic = procedure_escape("proc p {} {puts [info {*}$dynamic]}", "tcl8.6", "::p");
    assert!(dynamic.dynamic_barrier());
    assert!(dynamic.tags.is_empty(), "{:?}", dynamic.tags);
}

#[test]
fn scan_value_no_info_means_no_hazard() {
    crate::install_surfaces();
    let (pess, names) = value_hazards("plain text");
    assert!(!pess);
    assert_eq!(names, [] as [String; 0]);
}
