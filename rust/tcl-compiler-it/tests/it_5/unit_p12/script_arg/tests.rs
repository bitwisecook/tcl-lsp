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

//! Moved from `tcl-compiler/src/script_arg.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::script_arg::*;
use tcl_registry::CommandRegistry;
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands;

fn reg() -> &'static CommandRegistry {
    tcl_registry::model::ingress::static_context_for("tcl8.6").commands()
}

/// Segment `src` as one command and resolve its argument `idx` (1-based
/// over the arguments) as a list-quoted script.
fn resolve(src: &str, idx: usize) -> Option<SegmentedCommand> {
    let cmds = segment_commands(src);
    let seg = cmds.first()?;
    list_quoted_script_command(reg().facts(), *seg.argv.get(idx)?, seg.texts.get(idx)?)
}

#[test]
fn tp_resolves_a_literal_list_build_to_its_effective_command() {
    crate::install_surfaces();
    let cmd = resolve("uplevel #0 [list upvar #0 ::tk::Priv ::tk::Priv]", 2)
        .expect("a literal `[list upvar …]` resolves");
    assert_eq!(
        cmd.texts,
        vec!["upvar", "#0", "::tk::Priv", "::tk::Priv"],
        "the `list` word is dropped and the rest keep their order"
    );
    // Spans still point at the user's own text.
    let src = "uplevel #0 [list upvar #0 ::tk::Priv ::tk::Priv]";
    assert_eq!(
        &src[cmd.argv[0].span.start() as usize..cmd.argv[0].span.end() as usize],
        "upvar"
    );
}

#[test]
fn tn_a_dynamic_head_stays_unresolved() {
    crate::install_surfaces();
    assert!(
        resolve("uplevel #0 [list $cb ::tk::Priv]", 2).is_none(),
        "`[list $cb …]` names no statically known command"
    );
    assert!(
        resolve("uplevel #0 [$build ::tk::Priv]", 2).is_none(),
        "a computed substitution is not a list build"
    );
}

#[test]
fn tn_a_braced_body_is_not_this_shape() {
    crate::install_surfaces();
    assert!(
        resolve("uplevel #0 {upvar #0 a b}", 2).is_none(),
        "a literal braced body is already walked as a script; this \
         predicate answers only for the built shape"
    );
}

#[test]
fn tn_a_multi_command_substitution_stays_unresolved() {
    crate::install_surfaces();
    assert!(
        resolve("uplevel #0 [list a; list b]", 2).is_none(),
        "two commands in one substitution: the value is the *last* one's \
         result, so the shape is not a single list build"
    );
}

#[test]
fn tn_a_non_list_builder_stays_unresolved() {
    crate::install_surfaces();
    assert!(
        resolve("uplevel #0 [concat upvar #0 a b]", 2).is_none(),
        "`concat` does not carry BUILDS_COMMAND_PREFIX — its result is \
         not a well-formed one-command list"
    );
}
