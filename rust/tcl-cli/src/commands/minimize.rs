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

//! `minimize` (`minimise` / `repro`) verb: reduce a diagnostic to a minimal
//! reproducer, per input document, with [`tcl_compiler::minimize`] — the
//! reducer `tcl-lsp.minimizeDiagnostic` runs too.

use std::fmt::Write as _;

use serde::Serialize;
use tcl_cli_support::{OutputTarget, ensure_ascii, read_input_documents, write_text_output};
use tcl_compiler::minimize::{Request, minimize};

use crate::cli::InputArgs;

/// One per-document result in the `minimize --json` payload. Field order is
/// fixed (`file, code, original_lines, reduced_lines, renamed,
/// reproduces, source`); `serde_json::to_string_pretty` preserves declaration
/// order, so the JSON is byte-faithful.
#[derive(Serialize)]
struct MinimizeItem {
    file: String,
    code: String,
    original_lines: usize,
    reduced_lines: usize,
    renamed: bool,
    reproduces: bool,
    source: String,
}

/// `tcl minimize [INPUT...] CODE` — reduce a diagnostic to a minimal
/// reproducer.
///
/// The diagnostic CODE is the final positional argument (see the `Minimize`
/// command doc in `cli.rs`); the inputs are everything before it.
pub fn run_minimize(input: &InputArgs, no_rename: bool, json: bool) -> anyhow::Result<u8> {
    let Some((code_arg, file_inputs)) = input.inputs.split_last() else {
        anyhow::bail!("the following arguments are required: code");
    };
    let code = code_arg.to_string_lossy();
    let code = code.as_ref();
    let documents = read_input_documents(
        file_inputs,
        &input.source,
        !input.no_recursive,
        input.declared_encoding(),
    )?;
    let rename = !no_rename;

    let mut results: Vec<MinimizeItem> = Vec::new();
    let explicit_dialect = input.dialect_profile()?;
    for document in &documents {
        // Per document, like `diag`: the reproducer is reduced under the same
        // dialect and spec packs the diagnostic was reported under.
        let dialect = document.effective_dialect(explicit_dialect).name;
        let request = Request {
            code,
            dialect,
            pack_overlay: tcl_cli_support::spec_pack_key(dialect),
            source_encoding: input.declared_encoding(),
            rename,
        };
        // A document the code does not fire on is skipped.
        if let Some(r) = minimize(&document.source, &request) {
            results.push(MinimizeItem {
                file: document.label.clone(),
                code: code.to_owned(),
                original_lines: r.original_lines,
                reduced_lines: r.reduced_lines,
                renamed: r.renamed,
                reproduces: r.reproduces,
                source: r.source,
            });
        }
    }

    if results.is_empty() {
        eprintln!("{code} does not fire on any input.");
        return Ok(1);
    }

    // Honour the shared `-o/--output FILE` flag (default stdout).
    let target = OutputTarget::from_arg(input.output.as_deref());
    if json {
        write_text_output(
            &target,
            &ensure_ascii(&serde_json::to_string_pretty(&results)?),
        )?;
        return Ok(0);
    }

    let mut rendered = String::new();
    for res in &results {
        let renamed = if res.renamed { "True" } else { "False" };
        let _ = writeln!(
            rendered,
            "# {}: {} ({}\u{2192}{} lines, renamed={})",
            res.file, res.code, res.original_lines, res.reduced_lines, renamed
        );
        rendered.push_str(&res.source);
        rendered.push('\n');
    }
    write_text_output(&target, &rendered)?;
    Ok(0)
}
