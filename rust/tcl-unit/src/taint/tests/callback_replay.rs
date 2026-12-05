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

//! Stored-callback replay: registration points, list builders, batching, name search and the mapping back to original offsets.

use super::*;

/// Release-independent offset bookkeeping (8.4–9.1).
#[test]
fn callback_replay_insertions_map_back_to_original_offsets() {
    let insertions = CallbackReplayInsertions(vec![(4, 3), (10, 5)]);
    assert_eq!(
        insertions.original_span(Span::new(0, 4)),
        Some(Span::new(0, 4))
    );
    assert_eq!(insertions.original_span(Span::new(5, 6)), None);
    assert_eq!(
        insertions.original_span(Span::new(7, 9)),
        Some(Span::new(4, 6))
    );
    assert_eq!(insertions.original_span(Span::new(13, 14)), None);
    assert_eq!(
        insertions.original_span(Span::new(11, 13)),
        Some(Span::new(8, 10))
    );
    assert_eq!(
        insertions.original_span(Span::new(18, 20)),
        Some(Span::new(10, 12))
    );
    assert!(!insertions.shifts(Span::new(0, 2)));
    assert!(insertions.shifts(Span::new(7, 8)));
}
