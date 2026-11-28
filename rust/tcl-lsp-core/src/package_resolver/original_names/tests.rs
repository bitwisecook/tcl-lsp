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

use super::{LexerConfig, index_commands_by_offset};

#[test]
fn command_offset_index_retains_the_first_complete_matching_segment() {
    let source = "set auto_index(a) [list source a.tcl]\nset auto_index(b) [list source b.tcl]\n";
    let parsed = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        LexerConfig::default(),
    );
    assert_eq!(parsed.len(), 2);
    let first = parsed[0].argv[0].span.start();
    let second = parsed[1].argv[0].span.start();
    let mut duplicate = parsed[0].clone();
    duplicate.texts[1] = "different duplicate".to_owned();
    let mut empty = parsed[0].clone();
    empty.argv.clear();
    let commands = [empty, parsed[1].clone(), parsed[0].clone(), duplicate];
    let index = index_commands_by_offset(&commands);
    assert_eq!(index.len(), 2);
    assert!(index.len() <= commands.len());
    assert!(std::ptr::eq(index[&first], &raw const commands[2]));
    assert!(std::ptr::eq(index[&second], &raw const commands[1]));
    for offset in [first, second, first + 1, u32::MAX] {
        let old = commands.iter().find(|command| {
            command
                .argv
                .first()
                .is_some_and(|word| word.span.start() == offset)
        });
        let new = index.get(&offset).copied();
        match (old, new) {
            (Some(old), Some(new)) => assert!(std::ptr::eq(old, new)),
            (None, None) => {}
            _ => panic!("head-offset join changed: {offset}"),
        }
    }
    let empty: [tcl_source::segment::SegmentedCommand; 0] = [];
    assert!(index_commands_by_offset(&empty).is_empty());
}
