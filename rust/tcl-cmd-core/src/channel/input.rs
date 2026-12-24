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

//! What a channel does to its input before a script sees it: line endings
//! become newlines as `-translation` asks, and `-eofchar` ends the input.

use std::collections::VecDeque;

use tcl_dialect::TclVersion;
use tcl_platform::SystemEncoding;

use super::{ChannelConfig, OutputTranslation};

/// What a channel remembers between two reads.
#[derive(Debug, Clone, Default)]
pub struct InputState {
    /// Bytes taken from the source that no read has used.
    unread: VecDeque<u8>,
    /// Under `auto`, the last read ended with a carriage return, so a newline
    /// that follows belongs to the same line ending.
    after_return: bool,
}

impl InputState {
    /// How many bytes were read ahead of the script. A seekable source moves
    /// back by as many, and the bytes are forgotten.
    pub fn rewind(&mut self) -> usize {
        std::mem::take(&mut self.unread).len()
    }
}

/// The untranslated input: `read` appends at most the bytes it is asked for,
/// and fewer only at the end.
struct Source<'a, R> {
    state: &'a mut InputState,
    end: Option<u8>,
    read: R,
}

impl<E, R: FnMut(&mut Vec<u8>, usize) -> Result<usize, E>> Source<'_, R> {
    /// Append at most `limit` bytes to `out`; whether the input ended first.
    fn fill(&mut self, out: &mut Vec<u8>, limit: usize) -> Result<bool, E> {
        let start = out.len();
        let kept = limit.min(self.state.unread.len());
        out.extend(self.state.unread.drain(..kept));
        let ended = kept < limit && (self.read)(out, limit - kept)? < limit - kept;
        let stop = self
            .end
            .and_then(|end| out[start..].iter().position(|&byte| byte == end));
        if let Some(stop) = stop {
            for byte in out.drain(start + stop..).rev() {
                self.state.unread.push_front(byte);
            }
            return Ok(true);
        }
        Ok(ended)
    }

    /// The next byte, unless the input has ended.
    fn next(&mut self, buffer: &mut Vec<u8>) -> Result<Option<u8>, E> {
        buffer.clear();
        self.fill(buffer, 1)?;
        Ok(buffer.first().copied())
    }

    /// Whether the bytes read ahead start with the character that ends the input.
    fn at_end_character(&self) -> bool {
        self.end.is_some() && self.state.unread.front().copied() == self.end
    }

    /// The next byte, which stays unread unless it is a newline.
    fn newline_or_peek(&mut self, buffer: &mut Vec<u8>) -> Result<Option<u8>, E> {
        let next = self.next(buffer)?;
        if let Some(byte) = next.filter(|&byte| byte != b'\n') {
            self.state.unread.push_front(byte);
        }
        Ok(next)
    }

    /// Append `raw` to `out` with its line endings translated; whether looking
    /// past `raw` met the end of the input.
    fn translate(
        &mut self,
        raw: &[u8],
        translation: OutputTranslation,
        out: &mut Vec<u8>,
        buffer: &mut Vec<u8>,
    ) -> Result<bool, E> {
        let mut ended = false;
        match translation {
            OutputTranslation::Lf => out.extend_from_slice(raw),
            OutputTranslation::Cr => out.extend(
                raw.iter()
                    .map(|&byte| if byte == b'\r' { b'\n' } else { byte }),
            ),
            OutputTranslation::Auto => {
                for &byte in raw {
                    let joined = std::mem::replace(&mut self.state.after_return, byte == b'\r');
                    match byte {
                        b'\r' => out.push(b'\n'),
                        b'\n' if joined => {}
                        _ => out.push(byte),
                    }
                }
            }
            OutputTranslation::CrLf => {
                let mut rest = raw;
                while let Some((&byte, tail)) = rest.split_first() {
                    rest = tail;
                    let paired = byte == b'\r'
                        && match rest.first() {
                            Some(&next) => next == b'\n',
                            None => {
                                let next = self.newline_or_peek(buffer)?;
                                ended = next.is_none() && !self.at_end_character();
                                next == Some(b'\n')
                            }
                        };
                    if paired {
                        rest = rest.get(1..).unwrap_or_default();
                    }
                    out.push(if paired { b'\n' } else { byte });
                }
            }
        }
        Ok(ended)
    }
}

/// Read `count` characters (all of them for `None`) under `config` through
/// `read`, which appends at most the bytes it is asked for and fewer only at
/// the end of the input. Returns the translated bytes and whether the input
/// ended first.
///
/// # Errors
/// The first failure `read` reports.
pub fn read_characters<E>(
    count: Option<usize>,
    config: ChannelConfig,
    version: TclVersion,
    state: &mut InputState,
    read: impl FnMut(&mut Vec<u8>, usize) -> Result<usize, E>,
) -> Result<(Vec<u8>, bool), E> {
    let encoding = config
        .encoding
        .system_encoding()
        .unwrap_or(SystemEncoding::Iso88591);
    let mut source = Source {
        state,
        end: config.input_end,
        read,
    };
    let (mut bytes, mut raw, mut buffer) = (Vec::new(), Vec::new(), Vec::new());
    loop {
        // A character takes a byte at least, so this never reads too far.
        let missing = count.map_or(usize::MAX, |count| {
            count.saturating_sub(crate::encoding::complete_characters(
                &bytes, encoding, version,
            ))
        });
        if missing == 0 {
            return Ok((bytes, false));
        }
        raw.clear();
        let filled = source.fill(&mut raw, missing)?;
        let looked = source.translate(&raw, config.input_translation, &mut bytes, &mut buffer)?;
        if filled || looked {
            return Ok((bytes, true));
        }
    }
}

/// Read one line under `config` through `read`, as [`read_characters`] does.
/// Returns the line without its ending (`None` at the end of the input) and
/// whether the input ended first. `ready` says that the source gives its next
/// byte without waiting, so a newline after a carriage return is used now
/// rather than by the next read.
///
/// # Errors
/// The first failure `read` reports.
pub fn read_line<E>(
    config: ChannelConfig,
    state: &mut InputState,
    ready: bool,
    read: impl FnMut(&mut Vec<u8>, usize) -> Result<usize, E>,
) -> Result<(Option<Vec<u8>>, bool), E> {
    let mut source = Source {
        state,
        end: config.input_end,
        read,
    };
    let (mut line, mut buffer) = (Vec::new(), Vec::new());
    loop {
        let Some(byte) = source.next(&mut buffer)? else {
            return Ok(((!line.is_empty()).then_some(line), true));
        };
        let joined = std::mem::take(&mut source.state.after_return);
        match (config.input_translation, byte) {
            (OutputTranslation::Auto, b'\n') if joined => continue,
            (OutputTranslation::Auto, b'\r') => {
                source.state.after_return =
                    !ready || source.newline_or_peek(&mut buffer)? != Some(b'\n');
                return Ok((Some(line), false));
            }
            (OutputTranslation::Auto | OutputTranslation::Lf, b'\n')
            | (OutputTranslation::Cr, b'\r') => return Ok((Some(line), false)),
            (OutputTranslation::CrLf, b'\r') => {
                match source.next(&mut buffer)? {
                    Some(b'\n') => return Ok((Some(line), false)),
                    // C does not look for a line ending in this byte.
                    Some(other) => line.extend([byte, other]),
                    None => {
                        line.push(byte);
                        // C ends the line before the end character.
                        if source.at_end_character() {
                            return Ok((Some(line), false));
                        }
                    }
                }
            }
            _ => line.push(byte),
        }
    }
}
