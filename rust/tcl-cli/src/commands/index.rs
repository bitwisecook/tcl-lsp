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

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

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
    if let IndexCommand::Build {
        directories,
        server,
        dialect,
    } = action
    {
        return build(directories, server.as_deref(), dialect.as_deref());
    }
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

fn build(
    arguments: &[OsString],
    server: Option<&Path>,
    dialect: Option<&str>,
) -> anyhow::Result<u8> {
    let fallback;
    let arguments = if arguments.is_empty() {
        fallback = [std::env::var_os("TCL_LIBRARY")
            .context("provide a library directory or Tcl path list, or set TCL_LIBRARY")?];
        &fallback[..]
    } else {
        arguments
    };
    let mut directories = Vec::new();
    for argument in arguments {
        let path = Path::new(argument);
        if path.is_dir() || argument.to_str().is_none() {
            directories.push(path.to_path_buf());
        } else if let Some(list) = argument.to_str() {
            let paths = tcl_syntax::list::split_list(list).map_err(|error| {
                anyhow::anyhow!("invalid Tcl path list {list:?}: {}", error.message())
            })?;
            directories.extend(paths.iter().map(|path| PathBuf::from(path.as_ref())));
        }
    }
    anyhow::ensure!(
        !directories.is_empty(),
        "provide at least one library directory"
    );
    let server = server.map_or_else(default_server, Path::to_path_buf);
    let status = std::process::Command::new(&server)
        .arg("--build-library-index")
        .arg(dialect.unwrap_or_default())
        .args(directories)
        .stdin(std::process::Stdio::null())
        .status()
        .with_context(|| {
            format!(
                "could not run {}; use --server to select the binary used by your editor",
                server.display()
            )
        })?;
    Ok(u8::from(!status.success()))
}

fn default_server() -> PathBuf {
    let name = format!("tcl-lsp-server{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name(&name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

fn inspect_database(path: &Path, action: &IndexCommand) -> anyhow::Result<()> {
    if matches!(action, IndexCommand::Info) {
        let info = persistence::inspect_producer(path).map_err(anyhow::Error::from_boxed)?;
        println!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(());
    }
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
    let artifacts = report["artifacts"]
        .as_object()
        .expect("artifacts are a JSON object");
    match action {
        IndexCommand::Status | IndexCommand::Libs => {
            if path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "artifacts")
            {
                println!(
                    "{}  {} artifacts  {} bytes",
                    path.display(),
                    artifacts.len(),
                    report["bytes"]
                );
            } else {
                println!(
                    "{}  {} files  {} bytes",
                    path.display(),
                    files.len(),
                    report["bytes"]
                );
            }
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
            "artifacts" => {
                for (key, bytes) in artifacts {
                    println!(
                        "{}",
                        serde_json::json!({"database": path, "artifact": key, "bytes": bytes})
                    );
                }
            }
            // registry-axis-ok: irreducible — names of CLI index tables; until never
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
        | IndexCommand::Show { .. }
        | IndexCommand::Build { .. }
        | IndexCommand::Info => {}
    }
    Ok(())
}
