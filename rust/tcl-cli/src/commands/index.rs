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

use std::path::Path;

use tcl_lsp_core::workspace_index::persistence;

use crate::cli::IndexCommand;

pub fn run(drop: bool, action: Option<&IndexCommand>) -> anyhow::Result<u8> {
    anyhow::ensure!(
        !drop || action.is_none(),
        "--drop cannot be combined with an index subcommand"
    );
    let action = if drop {
        &IndexCommand::Clear
    } else {
        action.unwrap_or(&IndexCommand::Status)
    };
    if matches!(action, IndexCommand::Clear) {
        let report = persistence::drop_saved_indexes()?;
        for (path, error) in &report.failures {
            eprintln!("{}: {error}", path.display());
        }
        println!("Cleared {} index databases.", report.cleared);
        return Ok(u8::from(!report.failures.is_empty()));
    }
    let mut failed = false;
    let mut total = 0;
    for path in persistence::databases()? {
        if matches!(action, IndexCommand::Libs)
            && path.parent().and_then(Path::file_name) != Some(std::ffi::OsStr::new("lib"))
        {
            continue;
        }
        match inspect_database(&path, action) {
            Ok(()) => total += 1,
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                failed = true;
            }
        }
    }
    match action {
        IndexCommand::Verify => println!("Verified {total} index databases."),
        IndexCommand::Gc => println!("Processed {total} index databases."),
        _ => {}
    }
    Ok(u8::from(failed))
}

fn inspect_database(path: &Path, action: &IndexCommand) -> anyhow::Result<()> {
    if matches!(action, IndexCommand::Gc) {
        return persistence::compact_database(path).map_err(anyhow::Error::from_boxed);
    }
    if let IndexCommand::Show { name } = action {
        for row in persistence::show(path, name).map_err(anyhow::Error::from_boxed)? {
            println!("{row}");
        }
        return Ok(());
    }
    let facts = matches!(action, IndexCommand::Verify)
        || matches!(action, IndexCommand::Dump { table, canonical, .. } if table == "facts" || *canonical);
    let report = persistence::inspect(path, facts).map_err(anyhow::Error::from_boxed)?;
    let files = report["files"]
        .as_object()
        .expect("files are a JSON object");
    match action {
        IndexCommand::Status | IndexCommand::Libs => {
            println!(
                "{}  {} files  {} bytes",
                path.display(),
                files.len(),
                report["bytes"]
            );
        }
        IndexCommand::Schema => println!("{}", report["schema"]),
        IndexCommand::Files => {
            for key in files.keys() {
                println!("{key}");
            }
        }
        IndexCommand::Explain { file } => {
            for (key, value) in files {
                if key == file
                    || key
                        .strip_suffix(file)
                        .is_some_and(|prefix| prefix.ends_with('/'))
                {
                    println!("{}", serde_json::json!({"file": key, "validation": value}));
                }
            }
        }
        IndexCommand::Dump {
            canonical,
            table,
            format: _,
        } => match table.as_str() {
            "schema" => println!("{}", report["schema"]),
            "files" | "facts" => {
                for (key, value) in files {
                    let data = if *canonical || table == "facts" {
                        &value["facts"]
                    } else {
                        value
                    };
                    println!("{}", serde_json::json!({"file": key, "value": data}));
                }
            }
            _ => anyhow::bail!("unknown index table {table}"),
        },
        IndexCommand::Verify
        | IndexCommand::Clear
        | IndexCommand::Gc
        | IndexCommand::Show { .. } => {}
    }
    Ok(())
}
