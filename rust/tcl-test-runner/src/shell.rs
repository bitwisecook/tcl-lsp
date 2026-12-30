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

//! The four shells a test file may be written for.
//!
//! `make tcltest` in the Tcl sources builds `tcltest`: `tclsh` with Tcl's own C
//! test commands (`testobj`, `testchannel`, …), which it offers as the package
//! `Tcltest` (8.x) or `tcl::test` (9.x) and has loaded from the start. Tk's
//! `tktest` is the same to `wish`, with `Tktest` or `tk::test`. A test of those
//! commands is skipped, by a constraint, in the plain shells.

use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;

use serde::Serialize;

use crate::options::Options;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellKind {
    #[default]
    Tclsh,
    Tcltest,
    Wish,
    Tktest,
}

impl ShellKind {
    const ALL: [Self; 4] = [Self::Tclsh, Self::Tcltest, Self::Wish, Self::Tktest];

    fn name(self) -> &'static str {
        match self {
            Self::Tclsh => "tclsh",
            Self::Tcltest => "tcltest",
            Self::Wish => "wish",
            Self::Tktest => "tktest",
        }
    }

    /// The shell that has `command` built in, when only a test shell does.
    pub fn with_command(command: &str) -> Option<Self> {
        let registry = tcl_registry::model::ingress::static_context_for(
            tcl_dialect::model::DEFAULT_ENVIRONMENT_ID,
        )
        .commands();
        registry
            .specs(command)
            .iter()
            .filter_map(|spec| spec.required_package)
            .find_map(tcl_registry::test_shell_of_package)?
            .parse()
            .ok()
    }
}

impl fmt::Display for ShellKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ShellKind {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name() == name)
            .ok_or_else(|| format!("unknown shell {name}: use tclsh, tcltest, wish or tktest"))
    }
}

pub struct Shell {
    pub path: PathBuf,
    pub kind: ShellKind,
    pub tcl: String,
    pub tcltest: String,
}

/// What the shell is, asked of the shell itself: its file may have any name.
const PROBE: &str = "\
set tcltest [package require tcltest]
proc has {args} {
    foreach name $args {
        if {[package provide $name] ne {}} {return 1}
    }
    return 0
}
puts \"[has Tk][has Tcltest tcl::test][has Tktest tk::test] [info patchlevel] $tcltest\"
exit
";

impl Shell {
    pub fn find(options: &Options) -> Result<Self, String> {
        let kind = options.shell.unwrap_or_default();
        let path = match &options.tclsh {
            Some(path) => runnable_anywhere(path)?,
            None => locate(kind).ok_or_else(|| missing(kind))?,
        };
        let shell = Self::probe(&path)?;
        if let Some(wanted) = options.shell.filter(|wanted| *wanted != shell.kind) {
            return Err(format!(
                "{} is a {} shell, not {wanted}",
                path.display(),
                shell.kind
            ));
        }
        Ok(shell)
    }

    fn probe(path: &Path) -> Result<Self, String> {
        let shown = path.display();
        let failed = |error: std::io::Error| format!("cannot run {shown}: {error}");
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        if let Some(mut stdin) = child.stdin.take() {
            // A shell that stops early says why on standard error.
            let _ = stdin.write_all(PROBE.as_bytes());
        }
        let output = child.wait_with_output().map_err(failed)?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let words: Vec<&str> = stdout.split_whitespace().collect();
        let [flags, tcl, tcltest] = words[..] else {
            return Err(format!(
                "{shown} cannot run tcltest: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        };
        let kind = match flags.as_bytes() {
            [_, _, b'1'] => ShellKind::Tktest,
            [_, b'1', _] => ShellKind::Tcltest,
            [b'1', _, _] => ShellKind::Wish,
            _ => ShellKind::Tclsh,
        };
        Ok(Self {
            path: path.to_path_buf(),
            kind,
            tcl: tcl.to_owned(),
            tcltest: tcltest.to_owned(),
        })
    }
}

/// `path`, still the same file from another directory: a file runs from
/// `--cwd`. A bare name stays, for `PATH` to find.
fn runnable_anywhere(path: &Path) -> Result<PathBuf, String> {
    if path.components().count() < 2 {
        return Ok(path.to_path_buf());
    }
    std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn missing(kind: ShellKind) -> String {
    match kind {
        ShellKind::Tclsh | ShellKind::Wish => {
            format!("no {kind} found on PATH; name one with --tclsh")
        }
        ShellKind::Tcltest | ShellKind::Tktest => format!(
            "no {kind} found; `make {kind}` in the unix directory of the {} sources builds it, then name it with --tclsh",
            if kind == ShellKind::Tktest {
                "Tk"
            } else {
                "Tcl"
            }
        ),
    }
}

/// The shell in `TCL_VENV`, else the newest on `PATH`. A test shell is also
/// looked for beside the plain one.
fn locate(kind: ShellKind) -> Option<PathBuf> {
    let venv = std::env::var_os("TCL_VENV").map(|venv| PathBuf::from(venv).join("bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = venv.into_iter().collect();
    if matches!(kind, ShellKind::Tcltest | ShellKind::Tktest)
        && let Some(plain) = locate(ShellKind::Tclsh)
    {
        dirs.extend(
            plain
                .canonicalize()
                .ok()
                .and_then(|plain| plain.parent().map(Path::to_path_buf)),
        );
    }
    let names = ["9.1", "9.0", "8.6", "8.5", "8.4", ""]
        .map(|version| format!("{kind}{version}{}", std::env::consts::EXE_SUFFIX));
    let first = |dirs: &mut dyn Iterator<Item = PathBuf>| {
        let dirs: Vec<PathBuf> = dirs.collect();
        names.iter().find_map(|name| {
            dirs.iter()
                .map(|dir| dir.join(name))
                .find(|file| is_executable(file))
        })
    };
    first(&mut dirs.into_iter()).or_else(|| first(&mut std::env::split_paths(&path)))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}
