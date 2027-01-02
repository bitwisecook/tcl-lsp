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

use tcl_cmd_core::channel::source::Replay;
use tcl_platform::{ExecOutput, HostError, PipelineChannel, PipelineChildren};

/// A pipeline and the ends of the pipes to it.
pub(crate) struct Pipe {
    pub(super) output: Option<Replay<File>>,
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
