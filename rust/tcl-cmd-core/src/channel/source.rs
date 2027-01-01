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

//! Input a channel reads as it comes: a pipe's, or the process's own.

use std::fs::File;
use std::io::{BufRead, ErrorKind, Read, Seek, SeekFrom};

const READ_SIZE: usize = 4096;

/// What `stdin` reads.
#[derive(Default)]
pub enum InputSource {
    /// Nothing: always at the end.
    #[default]
    Empty,
    File(File),
    Reader(Box<dyn Read>),
}

impl InputSource {
    /// The process's own standard input. It is read without a buffer, so a
    /// child process finds what has not been read.
    #[must_use]
    pub fn process() -> Self {
        let stdin = std::io::stdin();
        #[cfg(unix)]
        let file = std::os::fd::AsFd::as_fd(&stdin).try_clone_to_owned();
        // Windows gives a console's characters only to the library's reader.
        #[cfg(windows)]
        let file = if std::io::IsTerminal::is_terminal(&stdin) {
            return Self::Reader(Box::new(stdin));
        } else {
            std::os::windows::io::AsHandle::as_handle(&stdin).try_clone_to_owned()
        };
        #[cfg(any(unix, windows))]
        return file.map_or_else(|_| Self::Empty, |file| Self::File(file.into()));
        #[cfg(not(any(unix, windows)))]
        Self::Reader(Box::new(stdin))
    }
}

impl Read for InputSource {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Empty => Ok(0),
            Self::File(file) => file.read(out),
            Self::Reader(reader) => reader.read(out),
        }
    }
}

impl Seek for InputSource {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::File(file) => file.seek(to),
            Self::Empty | Self::Reader(_) => Err(ErrorKind::NotSeekable.into()),
        }
    }
}

/// A source that can step back over what the read in progress has taken.
#[derive(Default)]
pub struct Replay<R> {
    source: R,
    buffer: Vec<u8>,
    at: usize,
}

impl<R> Replay<R> {
    pub const fn new(source: R) -> Self {
        Self {
            source,
            buffer: Vec::new(),
            at: 0,
        }
    }

    pub const fn source(&self) -> &R {
        &self.source
    }

    /// Start a read: what earlier ones took is gone.
    pub fn forget(&mut self) -> &mut Self {
        self.buffer.drain(..self.at);
        self.at = 0;
        self
    }

    /// The bytes read from the source that no read has taken yet.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.buffer.len() - self.at
    }
}

impl<R: Read> Read for Replay<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let taken = self.fill_buf()?.read(out)?;
        self.consume(taken);
        Ok(taken)
    }
}

impl<R: Seek> Replay<R> {
    /// Where the channel stands in its source.
    ///
    /// # Errors
    /// The source has no position.
    pub fn position(&mut self) -> std::io::Result<u64> {
        let waiting = self.waiting() as u64;
        Ok(self.source.stream_position()?.saturating_sub(waiting))
    }

    /// Move the channel in its source. What was waiting is gone even when the
    /// source can't move, as in C.
    ///
    /// # Errors
    /// The source can't move there.
    pub fn move_to(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let waiting = i64::try_from(self.waiting()).unwrap_or(i64::MAX);
        self.buffer.clear();
        self.at = 0;
        self.source.seek(match to {
            SeekFrom::Current(offset) => SeekFrom::Current(offset.saturating_sub(waiting)),
            to => to,
        })
    }
}

impl<R: Read> BufRead for Replay<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.at == self.buffer.len() {
            self.buffer.resize(self.at + READ_SIZE, 0);
            let read = loop {
                match self.source.read(&mut self.buffer[self.at..]) {
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    read => break read,
                }
            };
            self.buffer
                .truncate(self.at + read.as_ref().copied().unwrap_or(0));
            read?;
        }
        Ok(&self.buffer[self.at..])
    }

    fn consume(&mut self, amount: usize) {
        self.at += amount;
    }
}

impl<R> Seek for Replay<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Current(offset) => i64::try_from(self.at)
                .ok()
                .and_then(|at| at.checked_add(offset))
                .and_then(|at| usize::try_from(at).ok())
                .filter(|&at| at <= self.buffer.len()),
            _ => None,
        };
        self.at = at.ok_or(ErrorKind::NotSeekable)?;
        Ok(self.at as u64)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_read_can_step_back_to_where_it_began() {
        let (reader, mut writer) = std::io::pipe().expect("a pipe");
        std::io::Write::write_all(&mut writer, b"abcdef").expect("room for six bytes");
        drop(writer);
        let mut replay = Replay::new(File::from(std::os::fd::OwnedFd::from(reader)));
        let mut bytes = [0; 2];
        replay.read_exact(&mut bytes).expect("two bytes");
        replay.forget();
        replay.read_exact(&mut bytes).expect("two more");
        assert_eq!((&bytes, replay.waiting()), (b"cd", 2));
        replay.seek_relative(-2).expect("within the read");
        assert!(replay.seek_relative(-1).is_err());
        let mut rest = String::new();
        replay.read_to_string(&mut rest).expect("the rest");
        assert_eq!(rest, "cdef");
    }

    #[test]
    fn a_move_counts_from_where_the_channel_stands() {
        let mut replay = Replay::new(std::io::Cursor::new(b"abcdef"));
        let mut bytes = [0; 2];
        replay.read_exact(&mut bytes).expect("two bytes");
        assert_eq!(replay.position().expect("a position"), 2);
        assert_eq!(replay.move_to(SeekFrom::Current(1)).expect("a move"), 3);
        replay.read_exact(&mut bytes).expect("two more");
        assert_eq!(&bytes, b"de");
    }
}
