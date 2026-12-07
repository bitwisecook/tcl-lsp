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

//! In-process whole-file Tcl 9.0 analyser latency.

use std::{env, fs, io, time::Instant};

use tcl_diagnostics::analyser::Analyser;

const DIALECT: &str = "tcl9.0";
const REPEATS: usize = 20;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or_else(|| invalid("usage: analyser_repeat_probe <687-line fixture>"))?;
    let source = fs::read_to_string(path)?;
    if source.lines().count() != 687 || !source.ends_with("set probe 1\n") {
        return Err(invalid("expected the 687-line Overrides fixture").into());
    }
    tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)
        .map_err(|_| invalid("could not install the shipped analysis surfaces"))?;

    let mut first = None;
    println!("probe\twhole-file-analyser\t{DIALECT}\t687\t{REPEATS}");
    for sample in 0..=REPEATS {
        let start = Instant::now();
        let result = Analyser::new().analyse(&source, DIALECT);
        let elapsed = start.elapsed();
        if result.analysis_context_unavailable.is_some() || result.diagnostics.is_empty() {
            return Err(invalid("analysis unavailable or fixture produced no diagnostics").into());
        }
        let mut diagnostics: Vec<_> = result
            .diagnostics
            .iter()
            .map(|row| {
                (
                    row.code.as_str(),
                    row.span.start(),
                    row.span.end(),
                    row.message.clone(),
                )
            })
            .collect();
        diagnostics.sort_unstable();
        if let Some(first) = &first {
            if diagnostics != *first {
                return Err(invalid("repeated analysis produced different diagnostics").into());
            }
        } else {
            for (code, start, end, message) in &diagnostics {
                println!("diagnostic\t{code}\t{start}\t{end}\t{message:?}");
            }
            first = Some(diagnostics);
        }
        let kind = if sample == 0 { "cold" } else { "repeat" };
        println!("sample\t{kind}\t{sample}\t{}", elapsed.as_nanos());
    }
    Ok(())
}
