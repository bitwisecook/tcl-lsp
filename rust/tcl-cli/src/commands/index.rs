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

mod browse;
mod relations;
#[cfg(feature = "tui")]
mod terminal;
mod web;

pub fn run(
    drop: bool,
    database: Option<&Path>,
    action: Option<&IndexCommand>,
) -> anyhow::Result<u8> {
    anyhow::ensure!(
        !drop || action.is_none(),
        "--drop cannot be combined with an index subcommand"
    );
    anyhow::ensure!(
        database.is_none()
            || (!drop
                && !matches!(
                    action,
                    Some(IndexCommand::Build { .. } | IndexCommand::Clear | IndexCommand::Gc)
                )),
        "--database is only available for index inspection"
    );
    match action {
        Some(IndexCommand::Serve { port }) => return web::run(*port, database),
        Some(IndexCommand::Tui) => {
            #[cfg(feature = "tui")]
            return terminal::run(database);
            #[cfg(not(feature = "tui"))]
            anyhow::bail!(
                "this build of tcl lacks terminal UI support; use `tcl index serve` or build with --features tui"
            );
        }
        _ => {}
    }
    if !drop && action.is_none() {
        return overview(database);
    }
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
    if let IndexCommand::Record { table, key } | IndexCommand::Validate { table, key } = action {
        let catalog = browse::Catalog::new(database);
        let id = catalog.single_database()?;
        let table = (*table).into();
        let request = if matches!(action, IndexCommand::Validate { .. }) {
            browse::Request::Validate {
                id,
                table,
                key: key.clone(),
            }
        } else {
            browse::Request::Record {
                id,
                table,
                key: key.clone(),
            }
        };
        let report = catalog.execute(request)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(u8::from(report["matched"] == false));
    }
    let mut failed = false;
    let mut total = 0;
    let paths = database.map_or_else(persistence::databases, |path| Ok(vec![path.to_owned()]))?;
    for path in paths {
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

fn overview(database: Option<&Path>) -> anyhow::Result<u8> {
    if let Some(path) = database {
        let summary = persistence::summarize(path).map_err(anyhow::Error::from_boxed)?;
        print_overview(&summary);
    } else {
        let status = persistence::status();
        println!(
            "Index cache directory: {}",
            status["root"].as_str().unwrap_or_default()
        );
        if status["disabled"].as_bool() == Some(true) {
            println!("Index reuse is disabled by TCL_LSP_INDEX_CACHE_DISABLE.");
        }
        if let Some(error) = status["error"].as_str() {
            anyhow::bail!("{error}");
        }
        let databases = status["databases"]
            .as_array()
            .expect("databases are an array");
        if databases.is_empty() {
            println!(
                "No saved indexes. Enable workspace index persistence or run `tcl index build <dirlist>`."
            );
            return Ok(0);
        }
        let mut failed = false;
        for summary in databases {
            if let Some(error) = summary["error"].as_str() {
                eprintln!(
                    "{}: {error}",
                    summary["database"].as_str().unwrap_or_default()
                );
                failed = true;
            } else {
                print_overview(summary);
            }
        }
        if failed {
            return Ok(1);
        }
    }
    println!("\nInspect one database with `tcl index --database PATH files`.");
    println!(
        "Use `info` for build metadata, `explain FILE` for inputs, `show NAME` for definitions, or `dump` for saved records."
    );
    Ok(0)
}

fn print_overview(summary: &serde_json::Value) {
    let source = &summary["producer"]["source"];
    println!("\n{}", summary["database"].as_str().unwrap_or_default());
    match source["kind"].as_str() {
        Some("workspace") => {
            for root in source["roots"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                println!("  Workspace {root}");
            }
        }
        // registry-axis-ok: irreducible — index producer metadata kind; until never
        Some("library") => {
            println!(
                "  Library {}",
                source["directory"].as_str().unwrap_or_default()
            );
            for package in source["packages"].as_array().into_iter().flatten() {
                if let (Some(name), Some(version)) =
                    (package["name"].as_str(), package["version"].as_str())
                {
                    println!("  Package {name} {version}");
                }
            }
        }
        Some("artifact") => println!(
            "  {} from {}",
            source["namespace"].as_str().unwrap_or("Artifact"),
            source["file"].as_str().unwrap_or_default()
        ),
        _ => {}
    }
    let files = summary["files"].as_u64().unwrap_or_default();
    let artifacts = summary["artifacts"].as_u64().unwrap_or_default();
    let files_label = if files == 1 { "file" } else { "files" };
    let artifacts_label = if artifacts == 1 {
        "artifact"
    } else {
        "artifacts"
    };
    println!(
        "  {files} {files_label}, {artifacts} {artifacts_label}, {} bytes",
        summary["bytes"]
    );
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
    if matches!(action, IndexCommand::Status | IndexCommand::Libs) {
        let summary = persistence::summarize(path).map_err(anyhow::Error::from_boxed)?;
        let kind = if summary["layer"] == "artifacts" {
            "artifacts"
        } else {
            "files"
        };
        println!(
            "{}  {} {kind}  {} bytes",
            path.display(),
            summary[kind],
            summary["bytes"]
        );
        return Ok(());
    }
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
    match action {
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
                    let context = value["context"].as_str().unwrap_or_default();
                    println!(
                        "{}",
                        serde_json::json!({"database": path, "file": key, "validation": value, "analysisContext": report["contexts"][context]})
                    );
                }
            }
        }
        IndexCommand::Dump {
            canonical,
            table,
            format: _,
        } => print_dump(path, &report, table, *canonical)?,
        IndexCommand::Status
        | IndexCommand::Libs
        | IndexCommand::Verify
        | IndexCommand::Clear
        | IndexCommand::Gc
        | IndexCommand::Show { .. }
        | IndexCommand::Build { .. }
        | IndexCommand::Info
        | IndexCommand::Tui
        | IndexCommand::Record { .. }
        | IndexCommand::Validate { .. }
        | IndexCommand::Serve { .. } => {}
    }
    Ok(())
}

fn print_dump(
    path: &Path,
    report: &serde_json::Value,
    table: &str,
    canonical: bool,
) -> anyhow::Result<()> {
    match table {
        "schema" => println!("{}", report["schema"]),
        "artifacts" => {
            for (key, bytes) in report["artifacts"].as_object().into_iter().flatten() {
                println!(
                    "{}",
                    serde_json::json!({"database": path, "artifact": key, "bytes": bytes})
                );
            }
        }
        "contexts" => {
            for (key, value) in report["contexts"].as_object().into_iter().flatten() {
                println!(
                    "{}",
                    serde_json::json!({"database": path, "context": key, "inputs": value})
                );
            }
        }
        // registry-axis-ok: irreducible — names of CLI index tables; until never
        "files" | "facts" => {
            for (key, value) in report["files"].as_object().into_iter().flatten() {
                let data = if canonical || table == "facts" {
                    &value["facts"]
                } else {
                    value
                };
                println!("{}", serde_json::json!({"file": key, "value": data}));
            }
        }
        _ => anyhow::bail!("unknown index table {table}"),
    }
    Ok(())
}
