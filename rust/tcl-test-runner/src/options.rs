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

//! The arguments of `tcl test`.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::shell::ShellKind;

pub const USAGE: &str = "[--shell NAME | --tclsh PATH] [--cwd DIR] [--name NAME]... \
[--match PATTERN]... [--skip PATTERN]... [--json] [--stop-on-eof] PATH... [-- TCLTEST-OPTION...]";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Options {
    /// Test files, or directories whose `*.test` files to run.
    pub paths: Vec<PathBuf>,
    /// The kind of shell to look for; `tclsh` when absent.
    pub shell: Option<ShellKind>,
    /// The shell to run, instead of looking for one.
    pub tclsh: Option<PathBuf>,
    /// The directory the shell starts in.
    pub cwd: Option<PathBuf>,
    /// Run only the tests with these exact names.
    pub names: Vec<String>,
    /// Run only the tests whose name matches one of these glob patterns.
    pub matching: Vec<String>,
    /// Leave out the tests whose name matches one of these glob patterns.
    pub skip: Vec<String>,
    /// Write JSON lines rather than text.
    pub json: bool,
    /// Stop when standard input closes.
    pub stop_on_eof: bool,
    /// Further options for tcltest itself.
    pub tcltest: Vec<OsString>,
}

impl Options {
    /// Read the arguments after `test`, for a program without a parser of its
    /// own.
    ///
    /// # Errors
    ///
    /// When an option is unknown or lacks its value, or no path is given.
    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let Some(flag) = arg.to_str().filter(|word| word.starts_with("--")) else {
                options.paths.push(arg.into());
                continue;
            };
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag {
                "--shell" => options.shell = Some(text(value()?)?.parse()?),
                "--tclsh" => options.tclsh = Some(value()?.into()),
                "--cwd" => options.cwd = Some(value()?.into()),
                "--name" => options.names.push(text(value()?)?),
                "--match" => options.matching.push(text(value()?)?),
                "--skip" => options.skip.push(text(value()?)?),
                "--json" => options.json = true,
                "--stop-on-eof" => options.stop_on_eof = true,
                "--" => {
                    options.tcltest = args.by_ref().collect();
                }
                _ => return Err(format!("unknown option {flag}\nusage: {USAGE}")),
            }
        }
        if options.paths.is_empty() {
            return Err(format!("no test file given\nusage: {USAGE}"));
        }
        Ok(options)
    }
}

fn text(value: OsString) -> Result<String, String> {
    value
        .into_string()
        .map_err(|value| format!("not valid text: {}", value.display()))
}

#[cfg(test)]
mod tests {
    use super::Options;
    use crate::shell::ShellKind;

    fn parse(words: &[&str]) -> Result<Options, String> {
        Options::from_args(words.iter().map(Into::into))
    }

    #[test]
    fn options_and_paths_mix_and_the_rest_goes_to_tcltest() {
        let options = parse(&[
            "a.test",
            "--shell",
            "tcltest",
            "--name",
            "x 1",
            "--json",
            "b",
            "--",
            "-constraints",
            "unix",
        ])
        .expect("options");
        assert_eq!(options.paths.len(), 2);
        assert_eq!(options.shell, Some(ShellKind::Tcltest));
        assert_eq!(options.names, ["x 1"]);
        assert!(options.json);
        assert_eq!(options.tcltest, ["-constraints", "unix"]);
    }

    #[test]
    fn a_wrong_command_line_is_refused() {
        for words in [
            &["--json"][..],
            &["a", "--name"],
            &["a", "--bogus"],
            &["a", "--shell", "sh"],
        ] {
            assert!(parse(words).is_err(), "{words:?}");
        }
    }
}
