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

//! [`tcl_lexer::region_continues_past_first_command`] against the full parse.

use tcl_lexer::{
    LexerConfig, SourceImage, Span, native_script_words_in, region_continues_past_first_command,
};

fn end(source: &str) -> u32 {
    u32::try_from(source.len()).expect("a short source")
}

fn continues(source: &str) -> bool {
    region_continues_past_first_command(
        &SourceImage::document(source),
        Span::new(0, end(source)),
        LexerConfig::default(),
    )
}

#[test]
fn a_later_word_continues_the_region() {
    assert!(continues("set a 1\nset b 2"));
    assert!(continues("set a 1; set b 2"));
    assert!(continues("\n# note\nset a 1\n\n# note\n;set b {"));
}

#[test]
fn one_command_and_its_trivia_do_not() {
    for source in [
        "",
        "\n\n",
        "# only a comment",
        "set a 1",
        "set a 1\n\n# trailing note\n",
        "proc p {} {\n    set a 1\n    set b 2\n",
        "proc p {} \"set a 1\nset b 2",
        "set a [list 1\nset b 2]",
    ] {
        assert!(!continues(source), "{source:?}");
    }
}

/// A region with a second command never ends inside its first, so a caller
/// looking for an unclosed first command may skip the full parse.
#[test]
fn an_unclosed_first_command_never_continues() {
    let config = LexerConfig::default();
    for source in [
        "proc p {} {\nif {[S 0 a]} {\nemit x\n}\nif {$v} {emit \"y z\"}\n}\nputs [list {a b}]\n",
        "proc p {} {\nif {[S 0 a]} {\nemit x\n}\nputs \"open [list a",
        "namespace eval n {\nproc p {a {b c}} {\nset x \"q {\"\nputs $x\n",
        "set a {b\nset c \"d}\nputs \"e\n",
    ] {
        let image = SourceImage::document(source);
        for start in 0..end(source) {
            let region = Span::new(start, end(source));
            let unclosed = native_script_words_in(image.clone(), region, config)
                .ok()
                .and_then(|plan| plan.fatal_tail)
                .is_some_and(|tail| tail.cut.command == 0 && tail.cut.offset == region.end());
            assert!(
                !(unclosed && region_continues_past_first_command(&image, region, config)),
                "{:?}",
                &source[start as usize..]
            );
        }
    }
}
