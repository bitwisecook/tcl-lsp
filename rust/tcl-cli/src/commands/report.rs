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

//! `report` verb: an issue report for one file.
//!
//! The report is the language server's: this verb hosts the server
//! in-process and asks it with `tcl-lsp.generateIssueReport`, the command
//! the editors call ([`tcl_lsp_server::issue_report`]). Nothing about the
//! report is decided here.
//!
//! `--replay` writes a report's files into a temporary workspace and runs
//! this verb again there, as a child process whose `XDG_CONFIG_HOME` holds
//! the reporter's user configuration rather than the replaying user's.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, anyhow, bail};
use tcl_cli_support::{OutputTarget, write_text_output};
use tcl_lsp_server::issue_report::{self, local};

use crate::cli::IssueReportArgs;

/// Run `tcl report`.
///
/// # Errors
///
/// When the file cannot be read, the server cannot answer, or the output
/// cannot be written.
pub fn run(args: &IssueReportArgs) -> anyhow::Result<u8> {
    let target = OutputTarget::from_arg(args.output.as_deref());
    if let Some(report) = &args.replay {
        return replay(report, &target);
    }
    let request = request(args)?;
    let report = local::generate(&request).map_err(|err| anyhow!(err))?;
    write_text_output(&target, &report.markdown)?;
    if let OutputTarget::File(path) = &target {
        eprintln!("wrote {}\n{}", path.display(), issue_report::PRIVACY_NOTICE);
    }
    Ok(0)
}

fn request(args: &IssueReportArgs) -> anyhow::Result<local::LocalRequest> {
    let (file, position) = match &args.target {
        Some(target) => {
            let (file, position) = split_target(target);
            let file = std::fs::canonicalize(&file)
                .with_context(|| format!("cannot open {}", file.display()))?;
            (Some(file), position)
        }
        None => (None, None),
    };
    let root = match &args.root {
        Some(root) => std::fs::canonicalize(root)
            .with_context(|| format!("cannot open {}", root.display()))?,
        None => match &file {
            Some(file) => default_root(file),
            None => std::env::current_dir()?.canonicalize()?,
        },
    };
    let file = file.unwrap_or_else(|| root.clone());
    if !file.starts_with(&root) {
        bail!(
            "{} is not under the workspace root {}",
            file.display(),
            root.display()
        );
    }
    let position = match position {
        Some((line, column)) => {
            let text = std::fs::read_to_string(&file)
                .with_context(|| format!("cannot read {}", file.display()))?;
            Some(local::lsp_position(&text, line, column))
        }
        None => None,
    };
    Ok(local::LocalRequest {
        file,
        root,
        position,
        minimize: args.minimize.clone(),
        include_libraries: args.include_libraries,
        recorded_root: args.recorded_root.clone(),
    })
}

/// `FILE`, `FILE:LINE` or `FILE:LINE:COL`, as an editor's "copy path with
/// position" writes it. A name that exists as written is a file even when it
/// ends in digits after a colon.
fn split_target(target: &str) -> (PathBuf, Option<(u32, u32)>) {
    if Path::new(target).exists() {
        return (PathBuf::from(target), None);
    }
    let mut parts = target.rsplitn(3, ':');
    let last = parts.next().and_then(|p| p.parse::<u32>().ok());
    let middle = parts.next();
    match (
        last,
        middle.map(|m| (m, m.parse::<u32>().ok())),
        parts.next(),
    ) {
        (Some(column), Some((_, Some(line))), Some(file)) if line > 0 => {
            (PathBuf::from(file), Some((line, column.max(1))))
        }
        (Some(line), Some((head, None)), rest) if line > 0 => {
            let file = rest.map_or_else(|| head.to_owned(), |rest| format!("{rest}:{head}"));
            (PathBuf::from(file), Some((line, 1)))
        }
        _ => (PathBuf::from(target), None),
    }
}

/// The nearest directory above `file` holding a `.tcl-lsp.ini` or a `.git`,
/// else `file`'s own directory.
fn default_root(file: &Path) -> PathBuf {
    if let Some(root) = tcl_lsp_core::config_ini::project_root_for(file) {
        return root;
    }
    let parent = file.parent().unwrap_or(file).to_path_buf();
    parent
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .map_or(parent.clone(), Path::to_path_buf)
}

/// Replay `report` and write the differences to `target`; 1 when there are
/// any.
fn replay(report: &Path, target: &OutputTarget) -> anyhow::Result<u8> {
    let text = std::fs::read_to_string(report)
        .with_context(|| format!("cannot read {}", report.display()))?;
    let recorded = issue_report::bundle_from_markdown(&text)
        .ok_or_else(|| anyhow!("{} holds no tcl-lsp issue report bundle", report.display()))?;

    let scratch = Scratch::new()?;
    let workspace = scratch.path.join("workspace");
    let config = scratch.path.join("config");
    std::fs::create_dir_all(&workspace)?;
    std::fs::create_dir_all(&config)?;
    let replay = local::materialise(&recorded, &workspace, &config).map_err(|err| anyhow!(err))?;

    let mut target_arg = replay.request.file.display().to_string();
    if let Some(position) = replay.request.position {
        let source = std::fs::read_to_string(&replay.request.file)?;
        let (line, column) = local::line_column(&source, position);
        target_arg = format!("{target_arg}:{line}:{column}");
    }
    let replayed_path = scratch.path.join("replayed.md");
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("report")
        .arg(&target_arg)
        .arg("--root")
        .arg(&workspace)
        .arg("-o")
        .arg(&replayed_path)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_CACHE_HOME", scratch.path.join("cache"))
        .env("TCL_LSP_INDEX_CACHE_DIR", scratch.path.join("indexes"));
    if let Some(code) = &replay.request.minimize {
        command.arg("--minimize").arg(code);
    }
    if replay.request.include_libraries {
        command.arg("--include-libraries");
    }
    if let Some(root) = &replay.request.recorded_root {
        command.arg("--recorded-root").arg(root);
    }
    let run = command.output().context("cannot run the replay")?;
    if !run.status.success() {
        bail!(
            "the replay failed: {}",
            String::from_utf8_lossy(&run.stderr).trim()
        );
    }
    let replayed = issue_report::bundle_from_markdown(&std::fs::read_to_string(&replayed_path)?)
        .ok_or_else(|| anyhow!("the replay wrote no bundle"))?;

    let views = issue_report::ReplayViews::new(&recorded, &replayed);
    let before = pretty(&views.recorded);
    let after = pretty(&views.replayed);
    let skipped = if views.unreachable.is_empty() {
        String::new()
    } else {
        format!(
            "not compared, outside the workspace and not found here: {}\n",
            views.unreachable.join(", ")
        )
    };
    if before == after {
        write_text_output(target, &format!("no differences\n{skipped}"))?;
        return Ok(0);
    }
    let before: Vec<&str> = before.lines().collect();
    let after: Vec<&str> = after.lines().collect();
    let diff = tcl_cli_support::difflib::unified_diff(
        &before,
        &after,
        &report.display().to_string(),
        "replay",
        3,
    );
    let mut out = skipped;
    for line in diff {
        out.push_str(&line);
        if !line.ends_with('\n') {
            out.push('\n');
        }
    }
    write_text_output(target, &out)?;
    Ok(1)
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// A temporary directory, removed when dropped.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> anyhow::Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let path =
            std::env::temp_dir().join(format!("tcl-report-replay-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        // The real path, so the child's canonical root and the files written
        // here agree when the temporary directory sits behind a symlink.
        let path = path.canonicalize()?;
        Ok(Self { path })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_splits_into_file_and_position() {
        assert_eq!(
            split_target("no/such/main.tcl:12:5"),
            (PathBuf::from("no/such/main.tcl"), Some((12, 5)))
        );
        assert_eq!(
            split_target("no/such/main.tcl:12"),
            (PathBuf::from("no/such/main.tcl"), Some((12, 1)))
        );
        assert_eq!(
            split_target("no/such/main.tcl"),
            (PathBuf::from("no/such/main.tcl"), None)
        );
        assert_eq!(
            split_target(r"C:\w\main.tcl:3:4"),
            (PathBuf::from(r"C:\w\main.tcl"), Some((3, 4)))
        );
    }
}
