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

//! Channel input: bytes to characters, line endings and the end of the file.
//!
//! The readers leave the source just after the last byte they used, so an
//! adapter's `tell` and `seek` need no correction.

use std::io::{BufRead, Seek};

use tcl_dialect::TclVersion;
use tcl_syntax::text::{TclText, push_codepoint};

use super::{ChannelConfig, ChannelEncoding, ConfigOption, OutputTranslation};
use crate::encoding::{DecodeStep, Encoding, LONGEST_SEQUENCE, decode_step, sequence_limit};

/// What one channel remembers between reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct InputState {
    /// The last read met the end of the file.
    pub eof: bool,
    /// The channel has read since it was opened or moved.
    pub filled: bool,
    /// A line feed now belongs to the carriage return before it.
    after_return: bool,
    /// The second unit of a character that the last count split in two.
    split: Option<u32>,
    /// The table an escape-driven text has selected.
    selected: u8,
}

impl InputState {
    /// Read on after `option` has changed the configuration from `before` to
    /// `after`.
    pub fn reconfigure(
        &mut self,
        option: ConfigOption,
        before: ChannelConfig,
        after: ChannelConfig,
    ) {
        if before.encoding != after.encoding {
            self.selected = 0;
        }
        if matches!(option, ConfigOption::EofChar | ConfigOption::Translation) {
            self.eof = false;
        }
    }
}

/// How much of the channel a read takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    All,
    Characters(usize),
    /// Up to a line ending, which is consumed and not returned.
    Line,
}

/// What a read returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputValue {
    /// A binary channel's bytes.
    Bytes(Vec<u8>),
    Text(TclText),
}

impl InputValue {
    /// The length `gets` reports.
    #[must_use]
    pub fn char_len(&self, version: TclVersion) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len(),
            Self::Text(text) => text.char_len(version.string_character_model()),
        }
    }

    /// Drop a final line feed, as `read -nonewline` does.
    pub fn drop_newline(&mut self) {
        match self {
            Self::Bytes(bytes) => {
                bytes.pop_if(|byte| *byte == b'\n');
            }
            Self::Text(text) => {
                if let Some(rest) = text.as_bytes().strip_suffix(b"\n") {
                    *text = TclText::from_bytes(rest.to_vec());
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Value(InputValue),
    /// `gets` found nothing before the end of the file.
    End,
    /// The `strict` profile refuses the next bytes, which stay unread; `gets`
    /// leaves its whole line unread.
    Invalid,
}

/// Read `extent` from `source`.
///
/// # Errors
/// The source's own failure.
pub fn read_input<R: BufRead + Seek + ?Sized>(
    source: &mut R,
    state: &mut InputState,
    config: ChannelConfig,
    extent: Extent,
) -> std::io::Result<Input> {
    let before = *state;
    state.eof = false;
    state.filled = true;
    let mut reader = Reader {
        source,
        state,
        config,
        encoding: config.encoding.conversion(),
        extent,
        out: Vec::new(),
        count: 0,
        consumed: 0,
    };
    let stop = reader.run()?;
    let Reader {
        source,
        out,
        consumed,
        ..
    } = reader;
    if stop == Stop::Invalid {
        if extent == Extent::Line {
            unread(source, consumed)?;
            *state = InputState {
                eof: false,
                ..before
            };
        }
        return Ok(Input::Invalid);
    }
    state.eof = stop == Stop::End;
    if extent == Extent::Line && state.eof && out.is_empty() {
        return Ok(Input::End);
    }
    Ok(Input::Value(if is_binary(config) {
        InputValue::Bytes(out)
    } else {
        InputValue::Text(TclText::from_bytes(out))
    }))
}

/// Whether a read gives a byte array.
fn is_binary(config: ChannelConfig) -> bool {
    config.input_translation == OutputTranslation::Lf
        && config.encoding == ChannelEncoding::binary(config.version)
}

fn unread<R: Seek + ?Sized>(source: &mut R, bytes: usize) -> std::io::Result<()> {
    if bytes > 0 {
        source.seek_relative(-i64::try_from(bytes).map_err(std::io::Error::other)?)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The extent is complete.
    Done,
    End,
    Invalid,
}

enum Next {
    Char(u32, usize),
    End,
    Invalid,
}

struct Reader<'a, R: ?Sized> {
    source: &'a mut R,
    state: &'a mut InputState,
    config: ChannelConfig,
    encoding: Encoding,
    extent: Extent,
    /// The value so far: a binary channel's bytes, or Tcl UTF.
    out: Vec<u8>,
    /// Characters in `out`, kept for a counted read.
    count: usize,
    consumed: usize,
}

impl<R: BufRead + Seek + ?Sized> Reader<'_, R> {
    fn run(&mut self) -> std::io::Result<Stop> {
        let newline = u32::from('\n');
        let carriage_return = u32::from('\r');
        if self.extent == Extent::Characters(0) {
            return Ok(Stop::Done);
        }
        if let Some(unit) = self.state.split.take() {
            push_codepoint(&mut self.out, unit);
            self.count += 1;
        }
        let mut lone_return = false;
        while !self.is_full() {
            if self.take_plain_run()? {
                lone_return = false;
                continue;
            }
            let point = match self.next_char()? {
                Next::Char(point, used) => {
                    if self.ends_input(point) {
                        self.give_back(used)?;
                        return Ok(Stop::End);
                    }
                    point
                }
                Next::End => return Ok(Stop::End),
                Next::Invalid => return Ok(Stop::Invalid),
            };
            let after_return = std::mem::take(&mut self.state.after_return);
            let ends_line = match self.config.input_translation {
                OutputTranslation::Auto if point == newline && after_return => continue,
                OutputTranslation::Auto if point == carriage_return => {
                    self.state.after_return = true;
                    true
                }
                OutputTranslation::Auto | OutputTranslation::Lf => point == newline,
                OutputTranslation::Cr => point == carriage_return,
                OutputTranslation::CrLf => {
                    // C's `gets` skips the character after a lone return, so
                    // it overlooks a pair that starts there.
                    let skipped = std::mem::take(&mut lone_return) && self.extent == Extent::Line;
                    let pair = point == carriage_return && !skipped && self.take_newline()?;
                    lone_return = point == carriage_return && !skipped && !pair;
                    if lone_return && self.source.fill_buf()?.is_empty() {
                        self.push(point);
                        return Ok(Stop::End);
                    }
                    pair
                }
            };
            if !ends_line {
                self.push(point);
            } else if self.extent == Extent::Line {
                if std::mem::take(&mut self.state.after_return) {
                    self.take_newline()?;
                }
                return Ok(Stop::Done);
            } else {
                self.push(newline);
            }
        }
        Ok(Stop::Done)
    }

    fn ends_input(&self, point: u32) -> bool {
        self.config
            .input_end
            .is_some_and(|end| u32::from(end) == point)
    }

    fn is_full(&self) -> bool {
        matches!(self.extent, Extent::Characters(limit) if self.count >= limit)
    }

    fn consume(&mut self, bytes: usize) {
        self.source.consume(bytes);
        self.consumed += bytes;
    }

    /// Take the buffered bytes that stand for themselves and end no line.
    fn take_plain_run(&mut self) -> std::io::Result<bool> {
        if !self.encoding.keeps_ascii() {
            return Ok(false);
        }
        let raw = is_binary(self.config);
        let end = self.config.input_end;
        let buffer = self.source.fill_buf()?;
        let limit = match self.extent {
            Extent::Characters(limit) => buffer.len().min(limit - self.count),
            Extent::All | Extent::Line => buffer.len(),
        };
        let run = buffer[..limit]
            .iter()
            .position(|&byte| {
                matches!(byte, b'\r' | b'\n') || Some(byte) == end || !(raw || byte.is_ascii())
            })
            .unwrap_or(limit);
        self.out.extend_from_slice(&buffer[..run]);
        self.count += run;
        self.consume(run);
        if run > 0 {
            self.state.after_return = false;
        }
        Ok(run > 0)
    }

    /// Decode the next character and consume its bytes; an invalid one stays.
    fn next_char(&mut self) -> std::io::Result<Next> {
        loop {
            let mut bytes = [0; LONGEST_SEQUENCE];
            let mut len = 0;
            while len
                < sequence_limit(
                    self.encoding,
                    self.config.version,
                    &bytes[..len],
                    self.state.selected,
                )
            {
                let Some(&byte) = self.source.fill_buf()?.first() else {
                    break;
                };
                bytes[len] = byte;
                self.consume(1);
                len += 1;
            }
            if len == 0 {
                return Ok(Next::End);
            }
            let step = decode_step(
                &bytes[..len],
                self.encoding,
                self.config.version,
                self.config.profile,
                &mut self.state.selected,
            );
            let used = match step {
                DecodeStep::Char(_, used) | DecodeStep::Skip(used) => used,
                DecodeStep::Failed(_) => 0,
            };
            self.give_back(len - used)?;
            match step {
                DecodeStep::Char(point, used) => return Ok(Next::Char(point, used)),
                DecodeStep::Skip(_) => {}
                DecodeStep::Failed(_) => return Ok(Next::Invalid),
            }
        }
    }

    fn give_back(&mut self, bytes: usize) -> std::io::Result<()> {
        unread(self.source, bytes)?;
        self.consumed -= bytes;
        Ok(())
    }

    /// Consume a line feed that comes next.
    fn take_newline(&mut self) -> std::io::Result<bool> {
        match self.next_char()? {
            Next::Char(point, _) if point == u32::from('\n') => Ok(true),
            Next::Char(_, used) => {
                self.give_back(used)?;
                Ok(false)
            }
            Next::End | Next::Invalid => Ok(false),
        }
    }

    fn push(&mut self, point: u32) {
        if is_binary(self.config) {
            self.out.push(point.to_le_bytes()[0]);
            self.count += 1;
            return;
        }
        if let Extent::Characters(limit) = self.extent {
            let model = self.config.version.string_character_model();
            let mut units = [point, 0, 0, 0];
            let width = model.address_codepoint(point, &mut units);
            if width == 2 && self.count + 1 == limit {
                push_codepoint(&mut self.out, units[0]);
                self.state.split = Some(units[1]);
                self.count += 1;
                return;
            }
            self.count += width;
        }
        push_codepoint(&mut self.out, point);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};

    use super::*;
    use crate::channel::ChannelDirection;
    use tcl_platform::SystemEncoding;

    /// A channel in `encoding` over `bytes`, read `buffer` bytes at a time.
    struct Source {
        reader: BufReader<Cursor<Vec<u8>>>,
        state: InputState,
        config: ChannelConfig,
    }

    impl Source {
        fn new(bytes: &[u8], buffer: usize, version: TclVersion, encoding: &str) -> Self {
            let mut config =
                ChannelConfig::file(version, SystemEncoding::Utf8, ChannelDirection::Input);
            config.set_encoding(version, encoding).expect(encoding);
            Self {
                reader: BufReader::with_capacity(buffer, Cursor::new(bytes.to_vec())),
                state: InputState::default(),
                config,
            }
        }

        fn read(&mut self, extent: Extent) -> Input {
            read_input(&mut self.reader, &mut self.state, self.config, extent).expect("a read")
        }
    }

    fn text(value: &str) -> Input {
        Input::Value(InputValue::Text(TclText::from(value)))
    }

    #[test]
    fn a_pair_split_between_buffers_is_one_character() {
        let bytes = [b'x', 0x82, 0xa0, 0x82, 0xa2, b'\n'].repeat(5);
        for buffer in 1..9 {
            let mut source = Source::new(&bytes, buffer, TclVersion::V9_0, "shiftjis");
            assert_eq!(
                source.read(Extent::All),
                text(&"xあい\n".repeat(5)),
                "{buffer}"
            );
            assert!(source.state.eof);
        }
    }

    #[test]
    fn an_escape_text_keeps_its_table_between_reads() {
        for buffer in [1, 3, 64] {
            let bytes = b"A\x1b$B$\"$$\x1b(BB\n";
            let mut source = Source::new(bytes, buffer, TclVersion::V8_6, "iso2022-jp");
            assert_eq!(source.read(Extent::Characters(2)), text("Aあ"));
            assert_eq!(source.read(Extent::Line), text("いB"));
            assert_eq!(source.read(Extent::Line), Input::End);
        }
    }

    #[test]
    fn a_refused_line_stays_unread() {
        let mut source = Source::new(b"a\n\x82", 64, TclVersion::V9_0, "shiftjis");
        assert_eq!(source.read(Extent::Line), text("a"));
        for _ in 0..2 {
            assert_eq!(source.read(Extent::Line), Input::Invalid);
            assert!(!source.state.eof);
        }
    }
}
