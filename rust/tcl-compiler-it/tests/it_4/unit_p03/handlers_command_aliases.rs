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

//! Moved from `tcl-compiler/src/analyser/handlers/tests/command_aliases.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

/// A command-table mutation inside a child interpreter's eval body
/// belongs to *that* interpreter, not to a flat file-wide map.
///
/// tclsh 9.0.4, verified: after `interp create c; c eval { rename puts
/// myputs }` the parent's `puts` still works, the parent has no `myputs`,
/// the child has `myputs` and no `puts`; and `c eval { rename set {} }`
/// leaves the parent's `set` alone.
#[test]
fn rename_inside_a_child_body_does_not_touch_the_parent_command_table() {
    crate::install_surfaces();
    let src = "interp create c\nc eval { rename puts myputs }\nputs hi\n";
    let r = Analyser::new().analyse(src, "tcl8.6");
    assert_eq!(
        r.renamed_commands.len(),
        0,
        "a child's rename must not enter the parent's rename map: {:?}",
        r.renamed_commands
    );
    assert!(
        !r.diagnostics.iter().any(|d| d.message.contains("'puts'")),
        "the parent's own `puts` is still a live builtin: {:?}",
        r.diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect::<Vec<_>>()
    );
}

/// The incremental per-item path must agree with full analysis here: a
/// deferred proc body is walked by a fresh `Analyser` that does not
/// inherit the interpreter stack, so a `rename` buried in a proc defined
/// inside a child body is the shape most likely to diverge.
#[test]
fn per_item_agrees_on_a_rename_nested_in_a_child_body() {
    crate::install_surfaces();
    let src = "interp create c\n\
                   c eval { proc setup {} { rename puts myputs } }\n\
                   puts hi\n";
    let codes = |r: &tcl_diagnostics::analyser::types::AnalysisResult| {
        let mut v: Vec<(String, u32)> = r
            .diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.span.start()))
            .collect();
        v.sort();
        v
    };
    let full = Analyser::new().analyse(src, "tcl8.6");
    let per_item = Analyser::new().analyse_per_item(src, "tcl8.6");
    assert_eq!(codes(&full), codes(&per_item));
    assert!(
        !full
            .diagnostics
            .iter()
            .any(|d| d.message.contains("'puts'")),
        "{:?}",
        codes(&full)
    );
}

/// The same rename written in the parent still records normally — the
/// guard narrows the fact to its interpreter, it does not disable it.
#[test]
fn rename_in_the_parent_still_records_the_command_move() {
    crate::install_surfaces();
    let src = "interp create c\nrename puts myputs\n";
    let r = Analyser::new().analyse(src, "tcl8.6");
    assert_eq!(
        r.renamed_commands.get("::myputs").map(String::as_str),
        Some("::puts"),
        "{:?}",
        r.renamed_commands
    );
}

/// `interp alias {} A {} B` inside a child's eval body creates the alias
/// in the *child* (an empty srcPath is "the interpreter I am running
/// in"), so it must home under that child's `@interp@` domain rather than
/// at the parent's global root.
#[test]
fn empty_path_interp_alias_inside_a_child_body_homes_in_that_child() {
    crate::install_surfaces();
    let src = "interp create c\nc eval { interp alias {} shout {} puts }\n";
    let r = Analyser::new().analyse(src, "tcl8.6");
    assert!(
        !r.command_aliases.contains_key("::shout"),
        "the parent gained no alias: {:?}",
        r.command_aliases.keys().collect::<Vec<_>>()
    );
    assert!(
        r.command_aliases.contains_key("::@interp@c::shout"),
        "the child's alias homes under its own domain: {:?}",
        r.command_aliases.keys().collect::<Vec<_>>()
    );
}

/// The same alias written at the top level is unchanged.
#[test]
fn empty_path_interp_alias_at_top_level_still_homes_globally() {
    crate::install_surfaces();
    let src = "interp alias {} shout {} puts\n";
    let r = Analyser::new().analyse(src, "tcl8.6");
    assert!(
        r.command_aliases.contains_key("::shout"),
        "{:?}",
        r.command_aliases.keys().collect::<Vec<_>>()
    );
}

// handle_interp_alias

#[test]
fn handle_interp_alias_records_canonical_form() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    a.registry = Some(std::sync::Arc::clone(
        tcl_registry::model::ingress::static_context_for("tcl").commands(),
    ));
    a.handle_interp_alias(
        &[
            "alias".to_string(),
            String::new(),
            "myset".to_string(),
            String::new(),
            "set".to_string(),
        ],
        &[],
        42,
    );
    assert!(a.command_aliases.contains_key("::myset"));
    assert!(a.result.command_aliases.contains_key("::myset"));
    // The resolution map keys the target as the global command it invokes,
    // while the published record keeps the written spelling. tclsh 8.4.20,
    // 8.6.18, 9.0.4 and 9.1.0: after `namespace eval n {proc set args
    // {return n-set}}; namespace eval n {interp alias {} ::ms {} set}`,
    // `ms x 1` returns 1 (the global `set`) and `interp alias {} ::ms`
    // returns `set`.
    let (target, prepended) = &a.command_aliases["::myset"];
    assert_eq!(target, "::set");
    assert_eq!(a.result.command_aliases["::myset"].target, "set");
    assert_eq!(prepended.as_slice(), [] as [String; 0]);
    assert_eq!(a.alias_offsets.get("::myset"), Some(&42));
    // The offset is also promoted onto the finalised `AnalysisResult`
    // (not just the in-progress `Analyser`), so a cross-document
    // consumer such as `tcl_lsp_core::WorkspaceIndex` can tell an
    // unconditional alias apart from one nested in a proc/class body.
    assert_eq!(a.result.alias_offsets.get("::myset"), Some(&42));
}

#[test]
fn handle_interp_alias_with_prepended_args() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    a.registry = Some(std::sync::Arc::clone(
        tcl_registry::model::ingress::static_context_for("tcl").commands(),
    ));
    a.handle_interp_alias(
        &[
            "alias".to_string(),
            String::new(),
            "logerr".to_string(),
            String::new(),
            "puts".to_string(),
            "stderr".to_string(),
        ],
        &[],
        0,
    );
    let (target, prepended) = &a.command_aliases["::logerr"];
    assert_eq!(target, "::puts");
    assert_eq!(a.result.command_aliases["::logerr"].target, "puts");
    assert_eq!(prepended, &vec!["stderr".to_string()]);
}

#[test]
fn handle_interp_alias_wrong_shape_no_op() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    a.registry = Some(std::sync::Arc::clone(
        tcl_registry::model::ingress::static_context_for("tcl").commands(),
    ));
    a.handle_interp_alias(&["alias".to_string()], &[], 0);
    assert_eq!(a.command_aliases.len(), 0);
    assert_eq!(a.alias_offsets.len(), 0);
}

/// A `try` handler body is `Selected` — conditional and control flow — so
/// a `rename` there may never run and is not a straight-line deletion,
/// as one inside a loop body is not. A
/// `finally` body always runs, so its `rename` still is one.
#[test]
fn a_rename_in_a_try_handler_is_not_a_straight_line_deletion() {
    crate::install_surfaces();
    let destroys_foo = |src: &str| {
        let mut a = tcl_diagnostics::analyser::Analyser::new();
        a.analyse(src, "tcl8.6")
            .destroyed_commands
            .contains_key("::foo")
    };
    assert!(!destroys_foo(
        "proc foo {} {}\ntry { set x 1 } on error {} { rename foo {} }\n"
    ));
    assert!(!destroys_foo(
        "proc foo {} {}\ntry { set x 1 } trap {POSIX ENOENT} {} { rename foo {} }\n"
    ));
    assert!(destroys_foo(
        "proc foo {} {}\ntry { set x 1 } finally { rename foo {} }\n"
    ));
    assert!(destroys_foo("proc foo {} {}\nrename foo {}\n"));
}
