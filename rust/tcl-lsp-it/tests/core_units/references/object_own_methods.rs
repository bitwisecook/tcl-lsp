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

use super::{analyse, references};

fn reference_positions(source: &str, line: u32, character: u32) -> Vec<(u32, u32)> {
    let analysis = analyse(source);
    let mut positions = references(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        line,
        character,
        &analysis,
        true,
    )
    .iter()
    .map(|range| (range.start_line, range.start_character))
    .collect::<Vec<_>>();
    positions.sort_unstable();
    positions
}

#[test]
fn object_own_method_references_reach_their_receiver_calls_2597() {
    super::super::install_surfaces();
    for (source, line, character, expected) in [
        (
            "oo::class create C {}\nC create one\noo::objdefine one method ping {} { return pong }\none ping\nC create two\ntwo ping\n",
            2,
            25,
            vec![(2, 25), (3, 4)],
        ),
        (
            "oo::class create C {}\nset o [C new]\noo::objdefine $o method ping {} { return pong }\n$o ping\n",
            2,
            24,
            vec![(2, 24), (3, 3)],
        ),
        (
            "oo::class create C {}\nC create one\noo::objdefine one {\n    method ping {} { return 1 }\n}\none ping\n",
            3,
            11,
            vec![(3, 11), (5, 4)],
        ),
        (
            "oo::class create C {}\noo::objdefine C method make {} { return 1 }\nC make\n",
            1,
            23,
            vec![(1, 23), (2, 2)],
        ),
        (
            "oo::class create C {}\noo::define C self {\n    method make {} { return 1 }\n}\nC make\n",
            2,
            11,
            vec![(2, 11), (4, 2)],
        ),
    ] {
        assert_eq!(
            reference_positions(source, line, character),
            expected,
            "{source}"
        );
    }
}
