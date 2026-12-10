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

//! Helpers shared by the `value_transfers_cli_*` test binaries: the built
//! `tcl` binary isolated from the machine's configuration, the tclsh
//! oracles of each release, and the rewrite and diagnostic readers.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// An `XDG_CONFIG_HOME` for one spawn that names no directory — unique to
/// the spawn and never created — so no `tcl-lsp/config.ini` can be found
/// under it: the global policy layer every verb resolves is empty, and a
/// developer's own `config.ini` cannot change what these witnesses see.
pub fn absent_config_home() -> PathBuf {
    static SPAWNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let spawn = SPAWNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "value-transfers-cli-tests-{}-{spawn}",
        std::process::id()
    ))
}

/// The built `tcl` binary, isolated from the machine's global configuration.
pub fn tcl() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tcl"));
    command.env("XDG_CONFIG_HOME", absent_config_home());
    command
}

/// Run the built `tcl` binary with `args`, returning captured stdout text.
pub fn run_tcl(args: &[&str]) -> String {
    let output = tcl()
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

/// A scratch workspace named `name` whose `.tcl-lsp/` directory holds
/// `pack`, the one pack the CLI then discovers from its working directory,
/// or nothing.
pub fn scratch_workspace(name: &str, pack: Option<&str>) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("value-transfers-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".tcl-lsp")).expect("a scratch workspace");
    if let Some(pack) = pack {
        std::fs::write(root.join(".tcl-lsp").join("tenant.tclspec"), pack).expect("the pack");
    }
    root
}

/// The releases the oracle runs, oldest first.
pub const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// Run `script` from a file under `tclsh`: whether it exited cleanly and
/// what it printed. A script run from a file exits non-zero on an error,
/// where one read from stdin does not.
pub fn run_tclsh(tclsh: &str, script: &str) -> Option<(bool, String)> {
    let output = run_tclsh_file(Path::new(tclsh), script)?;
    Some((
        output.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

pub fn run_tclsh_file(tclsh: &Path, script: &str) -> Option<tcl_test_support::ScriptOutcome> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "value-transfers-cli-{}-{}.tcl",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&path, script).ok()?;
    // Tcl reads a script in the system encoding, which follows the locale.
    let output = Command::new(tclsh)
        .arg(&path)
        .env("LC_ALL", "C.UTF-8")
        .output();
    let _ = std::fs::remove_file(&path);
    let output = output.ok()?;
    Some(tcl_test_support::ScriptOutcome {
        exit_code: output.status.code(),
        stdout: output.stdout,
        stderr: output.stderr,
    })
}

/// Every release from `first` on with its reference interpreter, oldest
/// first, as the shared oracle lookup finds it
/// ([`tcl_test_support::witness_tclsh`]): a release with none fails the test
/// where `TCL_LSP_REQUIRE_TCLSH` requires it, and is reported as skipped
/// otherwise.
pub fn tclshs_from(first: &str) -> Vec<(&'static str, String)> {
    RELEASES
        .iter()
        .filter(|&&series| series >= first)
        .filter_map(|&series| {
            let version = tcl_dialect::TclVersion::from_version_string(series)?;
            let tclsh = tcl_test_support::witness_tclsh(version)?;
            Some((series, tclsh.path.to_string_lossy().into_owned()))
        })
        .collect()
}

/// Program (4): a `switch` over the string two appends build, whose `baz`
/// arm no run reaches.
pub const PROGRAM_FOUR_BUILD: &str = "set acc \"\"; append acc foo; append acc bar\n";

/// Program (4)'s arms: `default` is the one that runs.
pub const PROGRAM_FOUR_ARMS: &str =
    "{\n    baz     { puts never }\n    default { puts always }\n}\n";

/// `(line, column, code)` of every diagnostic `tcl diag` reports for
/// `source` under `dialect`, with `enable` turned on.
pub fn diagnostics_at(source: &str, dialect: &str, enable: &[&str]) -> Vec<(u64, u64, String)> {
    let mut args = vec!["diag", "--json", "--source", source, "--dialect", dialect];
    for code in enable {
        args.extend(["--enable", code]);
    }
    let output = tcl()
        .args(&args)
        .output()
        .expect("failed to spawn tcl binary");
    // `tcl diag` exits 1 when it reports a warning or an error, 0 otherwise.
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report
        .as_array()
        .expect("a report per input")
        .iter()
        .flat_map(|file| file["diagnostics"].as_array().expect("diagnostics").iter())
        .map(|diagnostic| {
            (
                diagnostic["line"].as_u64().expect("a line"),
                diagnostic["column"].as_u64().expect("a column"),
                diagnostic["code"].as_str().expect("a code").to_owned(),
            )
        })
        .collect()
}

/// `tcl opt --profile full` over `source` under `series`' dialect: the
/// rewritten program, with the report the verb appends as comments.
pub fn opt_under(source: &str, series: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        &format!("tcl{series}"),
    ])
}

/// `opt`'s program without its trailing report.
pub fn statements_of(optimised: &str) -> String {
    optimised
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `bump` of the summary witnesses.
pub const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";

/// `source` and its `opt` rewrite under `tclsh`: both exit alike and print
/// alike — a fold never turns the program's error into a value.
pub fn rewrite_behaves_alike(source: &str, series: &str, tclsh: &str) -> String {
    let optimised = statements_of(&opt_under(source, series));
    assert_eq!(
        run_tclsh(tclsh, source),
        run_tclsh(tclsh, &optimised),
        "tclsh{series}:\n{source}\n---\n{optimised}"
    );
    optimised
}
