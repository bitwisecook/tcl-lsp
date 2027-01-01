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

//! `tcl test`: [`tcl_test_runner`] behind the command line.

use anyhow::anyhow;
use tcl_test_runner::Options;

use crate::cli::TestArgs;

pub fn run(args: &TestArgs) -> anyhow::Result<u8> {
    let options = Options {
        paths: args.paths.clone(),
        shell: args
            .tclsh
            .is_none()
            .then(|| args.shell.parse())
            .transpose()
            .map_err(|error: String| anyhow!(error))?,
        tclsh: args.tclsh.clone(),
        cwd: args.cwd.clone(),
        names: args.name.clone(),
        matching: args.matching.clone(),
        skip: args.skip.clone(),
        json: args.json,
        stop_on_eof: args.stop_on_eof,
        tcltest: args.tcltest.clone(),
    };
    tcl_test_runner::run(&options, &mut std::io::stdout().lock()).or_else(|error| {
        eprintln!("tcl test: {error}");
        Ok(tcl_test_runner::NOT_RUN)
    })
}
