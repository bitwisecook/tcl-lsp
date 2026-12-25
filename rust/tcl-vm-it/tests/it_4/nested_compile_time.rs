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

//! A command nested inside others is checked once, not once for each command
//! around it (issue #2950).

use std::time::{Duration, Instant};

fn compile_time(depth: usize) -> Duration {
    let source = format!(
        "puts [string length {}x{}]",
        "[list ".repeat(depth),
        "]".repeat(depth)
    );
    (0..2)
        .map(|_| {
            let start = Instant::now();
            assert_eq!(super::common::vm_output(&source, "tcl9.0"), "1");
            start.elapsed()
        })
        .min()
        .expect("two runs")
}

#[test]
fn deeper_nesting_does_not_repeat_the_inner_checks() {
    super::install_surfaces();
    let short = compile_time(40);
    let long = compile_time(160);
    // Checking every inner command again at each level takes 49 times as long.
    assert!(long < short * 24, "40 deep took {short:?} and 160 {long:?}");
}
