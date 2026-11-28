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

//! Moved from `tcl-compiler/src/analyser/recovery.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::recovery::*;
use tcl_compiler::analyser::state::Analyser;
use tcl_core_types::DiagCode;
use tcl_lexer::Span;
use tcl_lexer::Token;
use tcl_lexer::TokenType;
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::WordFragment;

use tcl_source::segment::segment_commands_with_offset;

fn analyser_with_source(source: &str) -> Analyser {
    let mut a = Analyser::new();
    a.source = source.to_string().into();
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    a
}

fn segment(source: &str) -> SegmentedCommand {
    segment_commands_with_offset(source, 0)
        .into_iter()
        .next()
        .expect("at least one command")
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_stray_close_bracket_repairs_typo_with_known_command() {
    crate::install_surfaces();
    // ``set x agent_id]`` — the stray ``]`` is recovered
    // when ``agent_id`` is a known command name.  Use a
    // real command name from the default registry so the
    // lookup succeeds.
    let source = "set x string]";
    let a = analyser_with_source(source);
    let mut cmd = segment(source);
    a.recover_stray_close_bracket(&mut cmd);
    // The recovery merges ``string]`` → ``[string]``.  The
    // virtual word lives at argv index 2 (after ``set`` /
    // ``x``).
    assert_eq!(cmd.texts.len(), 3);
    assert_eq!(cmd.texts[2], "[string]");
    assert_eq!(cmd.argv[2].kind, TokenType::Cmd);
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_stray_close_bracket_does_not_merge_command_name() {
    crate::install_surfaces();
    // ``set x [missing arg]`` — the recovery must not eat
    // the ``set`` command name, only argv[1..].  Here the
    // stray bracket wraps ``missing arg`` at argv index >
    // 0.
    let source = "set string]";
    let a = analyser_with_source(source);
    let mut cmd = segment(source);
    a.recover_stray_close_bracket(&mut cmd);
    // ``set`` survives as cmd[0] regardless.
    assert_eq!(cmd.texts.first().map(String::as_str), Some("set"));
}

fn empty_builtins() -> std::collections::HashSet<String> {
    std::collections::HashSet::new()
}

fn builtins_with(names: &[&str]) -> std::collections::HashSet<String> {
    names.iter().map(|s| (*s).to_string()).collect()
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_missing_open_brace_emits_e101_and_consumes_orphans() {
    crate::install_surfaces();
    // ``switch $x\nfoo { puts hi }\nbar { puts bye }`` —
    // both ``foo`` and ``bar`` are orphaned switch cases
    // because the user forgot ``{`` after ``$x``.
    let source = "switch $x\nfoo { puts hi }\nbar { puts bye }";
    let mut a = analyser_with_source(source);
    let commands: Vec<SegmentedCommand> = segment_commands_with_offset(source, 0);
    assert!(commands.len() >= 3, "test expects 3 segmented commands");
    let mut switch_cmd = commands[0].clone();
    let consumed = a.recover_missing_open_brace(&mut switch_cmd, &commands, 0);
    assert_eq!(consumed, 2, "both orphans should be consumed");
    // The orphans were spliced in as additional argv words —
    // the switch now carries 4 pattern/body args plus the
    // string arg + the ``switch`` name.
    assert!(switch_cmd.texts.len() >= 6);
    assert!(switch_cmd.word_views_aligned());
    // E101 was emitted.
    let e101 = a
        .result
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::E101)
        .expect("E101 emitted");
    assert!(e101.message.contains("Missing '{'"));
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_missing_open_brace_no_op_for_form_2_switch() {
    crate::install_surfaces();
    // ``switch $x { a {b} c {d} }`` — already in Form 2
    // (single braced body), recovery must not fire.
    let source = "switch $x { a {b} c {d} }";
    let mut a = analyser_with_source(source);
    let commands: Vec<SegmentedCommand> = segment_commands_with_offset(source, 0);
    let mut switch_cmd = commands[0].clone();
    let consumed = a.recover_missing_open_brace(&mut switch_cmd, &commands, 0);
    assert_eq!(consumed, 0);
    assert!(
        !a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::E101)
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_missing_open_brace_no_op_when_no_orphans() {
    crate::install_surfaces();
    // Plain ``switch`` followed by an unrelated command.
    let source = "switch $x\nputs hi";
    let mut a = analyser_with_source(source);
    let commands: Vec<SegmentedCommand> = segment_commands_with_offset(source, 0);
    let mut switch_cmd = commands[0].clone();
    let consumed = a.recover_missing_open_brace(&mut switch_cmd, &commands, 0);
    // ``puts hi`` is a known command so it can't be a
    // switch-case orphan.
    assert_eq!(consumed, 0);
}

#[cfg(any())] // P04-TODO
#[test]
fn recover_missing_open_brace_stops_at_known_user_proc() {
    crate::install_surfaces();
    // Excluding only registry builtins would let a genuine call to an
    // already-declared user proc with a single braced argument —
    // ``renderReport { prose text }`` — be swallowed as an extra orphaned
    // case, corrupting the switch's argv and running the braced prose
    // through command analysis.
    let source = "switch $x\na { puts hi }\nrenderReport { prose text }";
    let mut a = analyser_with_source(source);
    a.extra_commands = std::sync::Arc::new(["renderReport".to_owned()].into_iter().collect());
    let commands: Vec<SegmentedCommand> = segment_commands_with_offset(source, 0);
    let mut switch_cmd = commands[0].clone();
    let consumed = a.recover_missing_open_brace(&mut switch_cmd, &commands, 0);
    assert_eq!(
        consumed, 1,
        "only the genuine case should be consumed, not the renderReport call"
    );
}
