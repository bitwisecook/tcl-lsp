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

//! Moved from `rust/tcl-compiler/src/cfg_builder/tests/flow_facts.rs` (item 264a, package P08).

//! Deep nesting through the public module CFG build, which walks the escaping
//! loop jumps of every nested body.

use super::*;

/// `escaping_loop_jumps` and the
/// mutually-recursive `switch_escaping_jumps` recurse once per nested
/// `if`/`switch`/`Block`/`UpFrame`/`try` body, with no depth cap of
/// their own before this fix. Transitively bounded to
/// `MAX_LOWER_DEPTH` (256) by the lowering pass today, so this is
/// defence-in-depth / consistency with every other full-tree walker in
/// this crate, not a currently-reproducible crash. 1000 levels of
/// source nesting is comfortably past this new cap; the assertion is
/// that `escaping_loop_jumps` returns at all, not what it returns.
/// Spawns its own big-stack thread since the lexer/CST/segmenter
/// stages upstream of the lowering cap still walk the full
/// un-truncated source nesting before that cap trims it — same
/// rationale as
/// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
#[test]
fn deeply_nested_if_survives_escaping_loop_jumps() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("break\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = build_cfg(&lower_module(&src), false);
        })
        .unwrap()
        .join()
        .unwrap();
}
