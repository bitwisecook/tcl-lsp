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

//! The channel of a command pipeline, `open "|command"`.

use std::fs::File;
use std::io::{BufRead, ErrorKind, Read, Seek, SeekFrom};

use tcl_platform::{ExecOutput, HostError, PipelineChannel, PipelineChildren};

const READ_SIZE: usize = 4096;

/// A pipeline and the ends of the pipes to it.
pub(crate) struct Pipe {
    pub(super) output: Option<Replay>,
    pub(super) input: Option<File>,
    pub(super) pids: Vec<u32>,
    children: Option<Box<dyn PipelineChildren>>,
}

impl Pipe {
    pub(super) fn new(channel: PipelineChannel) -> Self {
        Self {
            output: channel.output.map(Replay::new),
            input: channel.input,
            pids: channel.pids,
            children: Some(channel.children),
        }
    }

    /// Close the pipes and wait for the commands; `None` once that is done.
    pub(super) fn finish(&mut self) -> Option<Result<ExecOutput, HostError>> {
        self.output = None;
        self.input = None;
        Some(self.children.take()?.wait())
    }
}

/// A channel nobody closed still waits for its commands.
impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

/// The reading end of a pipe, which can step back over what the read in
/// progress has taken.
pub(super) struct Replay {
    pub(super) source: File,
    buffer: Vec<u8>,
    at: usize,
}

impl Replay {
    fn new(source: File) -> Self {
        Self {
            source,
            buffer: Vec::new(),
            at: 0,
        }
    }

    /// Start a read: what earlier ones took is gone.
    pub(super) fn forget(&mut self) -> &mut Self {
        self.buffer.drain(..self.at);
        self.at = 0;
        self
    }

    /// The bytes read from the pipe that no read has taken yet.
    pub(super) fn waiting(&self) -> usize {
        self.buffer.len() - self.at
    }
}

impl Read for Replay {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let taken = self.fill_buf()?.read(out)?;
        self.consume(taken);
        Ok(taken)
    }
}

impl BufRead for Replay {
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

impl Seek for Replay {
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
        let mut replay = Replay::new(std::os::fd::OwnedFd::from(reader).into());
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
}
