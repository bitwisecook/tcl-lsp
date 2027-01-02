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

//! Where the places of an older text are in the text after its edits.

use tcl_lexer::Span;

/// One edit: the bytes from `start` to `old_end` became those to `new_end`.
#[derive(Clone, Copy, Debug)]
struct Edit {
    start: u32,
    old_end: u32,
    new_end: u32,
    /// The new text goes on with a letter where a word before the edit ends.
    extends_before: bool,
    /// It has one right in front of a word after the edit.
    extends_after: bool,
}

/// The edits that a text got since someone took places from it.
#[derive(Clone, Debug, Default)]
pub(crate) struct MovedText(Vec<Edit>);

impl MovedText {
    /// Beyond this, the last edits count as one, with all that is between.
    const MOST_EDITS: usize = 64;

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// The text was `old` until now, and is `new`.
    pub(crate) fn record(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let (old, new) = (old.as_bytes(), new.as_bytes());
        let same = |(a, b): &(&u8, &u8)| a == b;
        let start = old.iter().zip(new).take_while(same).count();
        let (old_rest, new_rest) = (&old[start..], &new[start..]);
        let tail = (old_rest.iter().rev().zip(new_rest.iter().rev()))
            .take_while(same)
            .count();
        let offset = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        let mut edit = Edit {
            start: offset(start),
            old_end: offset(old.len() - tail),
            new_end: offset(new.len() - tail),
            extends_before: false,
            extends_after: false,
        };
        while let Some(last) = self.0.last().copied() {
            let touches = edit.start <= last.new_end && last.start <= edit.old_end;
            if !touches && self.0.len() < Self::MOST_EDITS {
                break;
            }
            self.0.pop();
            let end = last.new_end.max(edit.old_end);
            edit = Edit {
                start: last.start.min(edit.start),
                old_end: end - last.new_end + last.old_end,
                new_end: end - edit.old_end + edit.new_end,
                ..edit
            };
        }
        let is_letter = |at: u32| {
            (new.get(at as usize)).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        };
        edit.extends_before = is_letter(edit.start);
        edit.extends_after = edit.new_end > 0 && is_letter(edit.new_end - 1);
        self.0.push(edit);
    }

    /// Where `span` is now, or `None` if an edit changed the word there.
    pub(crate) fn place(&self, span: Span) -> Option<Span> {
        self.0.iter().try_fold(span, |span, edit| {
            if span.end() < edit.start || span.end() == edit.start && !edit.extends_before {
                Some(span)
            } else if span.start() > edit.old_end
                || span.start() == edit.old_end && !edit.extends_after
            {
                let now = |at: u32| at - edit.old_end + edit.new_end;
                Some(Span::new(now(span.start()), now(span.end())))
            } else {
                None
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each `make` of the first text, as it is found in the last one.
    fn places(texts: &[&str]) -> Vec<Option<u32>> {
        let mut moved = MovedText::default();
        for pair in texts.windows(2) {
            moved.record(pair[0], pair[1]);
        }
        let last = texts[texts.len() - 1];
        (texts[0].match_indices("make"))
            .map(|(at, word)| {
                let at = u32::try_from(at).unwrap();
                let now = moved.place(Span::new(at, at + 4))?;
                assert_eq!(&last[now.start() as usize..now.end() as usize], word);
                Some(now.start())
            })
            .collect()
    }

    #[test]
    fn places_follow_the_edits_around_them() {
        let text = "make\nputs a\nmake\n";
        assert_eq!(places(&[text, text]), [Some(0), Some(12)]);
        assert_eq!(
            places(&[text, "\n\nmake\nputs a\nmake\n"]),
            [Some(2), Some(14)]
        );
        assert_eq!(places(&[text, "make\nmake\n"]), [Some(0), Some(5)]);
        assert_eq!(
            places(&[text, "make\nputs a\nmake\n# é\n"]),
            [Some(0), Some(12)]
        );
        assert_eq!(
            places(&[
                text,
                "# 1\nmake\nputs a\nmake\n",
                "# 1\nmake\nputs a\nmake 2\n"
            ]),
            [Some(4), Some(16)]
        );
    }

    #[test]
    fn a_changed_word_has_no_place() {
        let text = "make\nputs a\nmake\n";
        assert_eq!(places(&[text, "makes\nputs a\nmake\n"]), [None, Some(13)]);
        assert_eq!(places(&[text, "remake\nputs a\nmake\n"]), [None, Some(14)]);
        assert_eq!(places(&[text, "make\nputs a\n"]), [Some(0), None]);
        assert_eq!(places(&[text, "", text]), [None, None]);
    }

    #[test]
    fn many_edits_count_as_one() {
        let begin = "make\n".to_owned();
        let middle = "a\n\n".repeat(MovedText::MOST_EDITS * 2);
        let end = "make\n";
        let mut texts = vec![format!("{begin}{middle}{end}")];
        for i in 0..MovedText::MOST_EDITS * 2 {
            let mut text = texts[i].clone();
            text.insert(begin.len() + 1 + i * 4, 'b');
            texts.push(text);
        }
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let last = u32::try_from(texts[texts.len() - 1].len() - end.len()).unwrap();
        assert_eq!(places(&texts), [Some(0), Some(last)]);
    }
}
