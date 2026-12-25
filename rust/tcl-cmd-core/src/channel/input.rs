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

/// `byte` as a code unit of `N` bytes: a line ending or an end character
/// is a whole unit, so half of a UTF-16 character is neither.
fn unit<const N: usize>(byte: u8) -> [u8; N] {
    let at = if cfg!(target_endian = "big") {
        N - 1
    } else {
        0
    };
    std::array::from_fn(|index| if index == at { byte } else { 0 })
}

/// The untranslated input in code units of `N` bytes: `read` appends at most the bytes it is asked for,
/// and fewer only at the end.
struct Source<'a, const N: usize, R> {
    state: &'a mut InputState,
    end: Option<[u8; N]>,
    read: R,
}

impl<E, const N: usize, R: FnMut(&mut Vec<u8>, usize) -> Result<usize, E>> Source<'_, N, R> {
    /// Append at most `limit` units to `out`; whether the input ended first.
    fn fill(&mut self, out: &mut Vec<u8>, limit: usize) -> Result<bool, E> {
        let limit = limit.saturating_mul(N);
        let start = out.len();
        let kept = limit.min(self.state.unread.len());
        out.extend(self.state.unread.drain(..kept));
        let ended = kept < limit && (self.read)(out, limit - kept)? < limit - kept;
        let (units, _) = out[start..].as_chunks::<N>();
        let stop = self
            .end
            .and_then(|end| units.iter().position(|&unit| unit == end));
        if let Some(stop) = stop {
            for byte in out.drain(start + stop * N..).rev() {
                self.state.unread.push_front(byte);
            }
            return Ok(true);
        }
        Ok(ended)
    }

    /// The next unit, unless the input has ended; `buffer` then holds the
    /// bytes left over at the end.
    fn next(&mut self, buffer: &mut Vec<u8>) -> Result<Option<[u8; N]>, E> {
        buffer.clear();
        self.fill(buffer, 1)?;
        Ok(buffer.first_chunk().copied())
    }

    fn unread(&mut self, bytes: &[u8]) {
        for &byte in bytes.iter().rev() {
            self.state.unread.push_front(byte);
        }
    }

    /// Whether the units read ahead start with the character that ends the
    /// input.
    fn at_end_character(&self) -> bool {
        self.end
            .is_some_and(|end| self.state.unread.iter().take(N).eq(&end))
    }

    /// The next unit, which stays unread unless it is a newline.
    fn newline_or_peek(&mut self, buffer: &mut Vec<u8>) -> Result<Option<[u8; N]>, E> {
        let next = self.next(buffer)?;
        if next != Some(unit(b'\n')) {
            self.unread(buffer);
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
        let (newline, carriage_return) = (unit(b'\n'), unit(b'\r'));
        let mut ended = false;
        let (units, partial) = raw.as_chunks::<N>();
        match translation {
            OutputTranslation::Lf => out.extend_from_slice(units.as_flattened()),
            OutputTranslation::Cr => out.extend(units.iter().flat_map(|&unit| {
                if unit == carriage_return {
                    newline
                } else {
                    unit
                }
            })),
            OutputTranslation::Auto => {
                for &unit in units {
                    let returned = unit == carriage_return;
                    let joined = std::mem::replace(&mut self.state.after_return, returned);
                    if returned {
                        out.extend(newline);
                    } else if !(joined && unit == newline) {
                        out.extend(unit);
                    }
                }
            }
            OutputTranslation::CrLf => {
                let mut rest = units;
                while let Some((&unit, tail)) = rest.split_first() {
                    rest = tail;
                    let paired = unit == carriage_return
                        && if let Some(&next) = rest.first() {
                            next == newline
                        } else {
                            let next = self.newline_or_peek(buffer)?;
                            ended = next.is_none() && !self.at_end_character();
                            next == Some(newline)
                        };
                    if paired {
                        rest = rest.get(1..).unwrap_or_default();
                    }
                    out.extend(if paired { newline } else { unit });
                }
            }
        }
        out.extend_from_slice(partial);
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
    let encoding = encoding(config);
    let complete = |bytes: &[u8]| crate::encoding::complete_characters(bytes, encoding, version);
    if encoding == SystemEncoding::Unicode {
        read_units::<2, E>(count, complete, config, state, read)
    } else {
        read_units::<1, E>(count, complete, config, state, read)
    }
}

fn encoding(config: ChannelConfig) -> SystemEncoding {
    config
        .encoding
        .system_encoding()
        .unwrap_or(SystemEncoding::Iso88591)
}

fn read_units<const N: usize, E>(
    count: Option<usize>,
    complete: impl Fn(&[u8]) -> usize,
    config: ChannelConfig,
    state: &mut InputState,
    read: impl FnMut(&mut Vec<u8>, usize) -> Result<usize, E>,
) -> Result<(Vec<u8>, bool), E> {
    let mut source = Source::<N, _> {
        state,
        end: config.input_end.map(unit),
        read,
    };
    let (mut bytes, mut raw, mut buffer) = (Vec::new(), Vec::new(), Vec::new());
    loop {
        // A character takes a unit at least, so this never reads too far.
        let missing = count.map_or(usize::MAX, |count| count.saturating_sub(complete(&bytes)));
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
    if encoding(config) == SystemEncoding::Unicode {
        read_line_units::<2, E>(config, state, ready, read)
    } else {
        read_line_units::<1, E>(config, state, ready, read)
    }
}

fn read_line_units<const N: usize, E>(
    config: ChannelConfig,
    state: &mut InputState,
    ready: bool,
    read: impl FnMut(&mut Vec<u8>, usize) -> Result<usize, E>,
) -> Result<(Option<Vec<u8>>, bool), E> {
    let mut source = Source::<N, _> {
        state,
        end: config.input_end.map(unit),
        read,
    };
    let (newline, carriage_return) = (unit(b'\n'), unit(b'\r'));
    let (mut line, mut buffer) = (Vec::new(), Vec::new());
    loop {
        let Some(unit) = source.next(&mut buffer)? else {
            line.append(&mut buffer);
            return Ok(((!line.is_empty()).then_some(line), true));
        };
        let joined = std::mem::take(&mut source.state.after_return);
        match config.input_translation {
            OutputTranslation::Auto if unit == newline && joined => {}
            OutputTranslation::Auto if unit == carriage_return => {
                source.state.after_return =
                    !ready || source.newline_or_peek(&mut buffer)? != Some(newline);
                return Ok((Some(line), false));
            }
            OutputTranslation::Auto | OutputTranslation::Lf if unit == newline => {
                return Ok((Some(line), false));
            }
            OutputTranslation::Cr if unit == carriage_return => return Ok((Some(line), false)),
            OutputTranslation::CrLf if unit == carriage_return => {
                match source.next(&mut buffer)? {
                    Some(next) if next == newline => return Ok((Some(line), false)),
                    // C does not look for a line ending in this character.
                    Some(other) => {
                        line.extend(unit);
                        line.extend(other);
                    }
                    None => {
                        line.extend(unit);
                        line.append(&mut buffer);
                        // C ends the line before the end character.
                        if source.at_end_character() {
                            return Ok((Some(line), false));
                        }
                    }
                }
            }
            _ => line.extend(unit),
        }
    }
}
