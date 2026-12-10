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

//! What a target reads from source, witnessed through the built `tcl`
//! binary against the reference tclsh of every release: escapes the
//! releases decode apart, source text read in `encoding system`, and the
//! value a caller passes. Every count below was measured on tclsh 8.4.20,
//! 8.5.19, 8.6.18, 9.0.5 and 9.1.0 running the script from a file in the C
//! locale, whose system encoding is `iso8859-1`.

use std::path::PathBuf;
use std::process::Command;

const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// One backslash, so no escape in a witness is spelt where a tool might
/// read it before tclsh does.
const BS: char = '\\';

fn absent_config_home() -> PathBuf {
    static SPAWNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let spawn = SPAWNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "target-source-reads-cli-{}-{spawn}",
        std::process::id()
    ))
}

fn tcl() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tcl"));
    command.env("XDG_CONFIG_HOME", absent_config_home());
    command
}

/// `tcl opt --profile full` over `source` under `dialect` (`tcl8.6`, `tcl`),
/// or under the dialect `opt` settles on for a file that names none; the
/// program without its trailing report.
fn opt(source: &str, dialect: Option<&str>) -> String {
    let mut args = vec!["opt", "--source", source, "--profile", "full"];
    if let Some(dialect) = dialect {
        args.extend(["--dialect", dialect]);
    }
    let output = tcl().args(&args).output().expect("spawn tcl");
    assert!(
        output.status.success(),
        "tcl {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("utf-8 stdout")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The codes `tcl diag` reports for `source` under `dialect`.
fn diag_codes(source: &str, dialect: &str) -> Vec<String> {
    let args = ["diag", "--json", "--source", source, "--dialect", dialect];
    let output = tcl().args(args).output().expect("spawn tcl");
    assert!(matches!(output.status.code(), Some(0 | 1)), "tcl {args:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report
        .as_array()
        .expect("a report per input")
        .iter()
        .flat_map(|file| file["diagnostics"].as_array().expect("diagnostics").iter())
        .map(|diagnostic| diagnostic["code"].as_str().expect("a code").to_owned())
        .collect()
}

/// Every release with its reference tclsh, oldest first.
fn tclshs() -> Vec<(&'static str, PathBuf)> {
    RELEASES
        .iter()
        .filter_map(|&series| {
            let version = tcl_dialect::TclVersion::from_version_string(series)?;
            let tclsh = tcl_test_support::witness_tclsh(version)?;
            Some((series, tclsh.path))
        })
        .collect()
}

/// `script` run from a file under `tclsh` in the C locale: its exit code and
/// the bytes it printed.
fn run_in_c_locale(tclsh: &PathBuf, script: &str) -> (Option<i32>, Vec<u8>) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "target-source-reads-{}-{}.tcl",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&path, script).expect("write the script");
    let output = Command::new(tclsh)
        .arg(&path)
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .output()
        .expect("run tclsh");
    let _ = std::fs::remove_file(&path);
    (output.status.code(), output.stdout)
}

/// A witness: a program printing one count, and what each release prints,
/// oldest first.
struct Witness {
    source: String,
    prints: [&'static str; 5],
}

impl Witness {
    fn new(source: String, prints: [&'static str; 5]) -> Self {
        Self {
            source: format!("{source}\n"),
            prints,
        }
    }

    /// Each tclsh prints what the witness says it does, so the counts below
    /// stay measurements.
    fn holds_under_tclsh(&self) {
        for (series, tclsh) in tclshs() {
            let index = RELEASES
                .iter()
                .position(|&s| s == series)
                .expect("a release");
            let (code, stdout) = run_in_c_locale(&tclsh, &self.source);
            assert_eq!(code, Some(0), "tclsh{series}:\n{}", self.source);
            assert_eq!(
                String::from_utf8_lossy(&stdout).trim_end(),
                self.prints[index],
                "tclsh{series}:\n{}",
                self.source
            );
        }
    }

    /// Whether every release prints the same count.
    fn unanimous(&self) -> Option<&'static str> {
        self.prints[1..]
            .iter()
            .all(|print| *print == self.prints[0])
            .then_some(self.prints[0])
    }

    /// `rewrite` prints under every tclsh what the source prints there.
    fn rewrite_runs_alike(&self, rewrite: &str, label: &str) {
        for (series, tclsh) in tclshs() {
            assert_eq!(
                run_in_c_locale(&tclsh, &self.source),
                run_in_c_locale(&tclsh, &format!("{rewrite}\n")),
                "tclsh{series} under {label}:\n{}---\n{rewrite}",
                self.source
            );
        }
    }

    /// Under each release the rewrite prints what that release prints, and
    /// under a profile naming none (`tcl`, or no `--dialect`) every tclsh
    /// runs the rewrite as it runs the source: a count the releases answer
    /// apart is never folded, one they share is.
    fn rewrites_hold(&self) {
        self.rewrites(true);
    }

    /// [`Self::rewrites_hold`] for a count the releases share but no
    /// release-less rewrite need fold: a procedure's parameter, which `tcl
    /// opt` never seeds from one file's callers (#2134), or a non-ASCII
    /// value, which the folder declines wherever source may read in the
    /// system encoding (`docs/design/compiler/precision-limitations.md`).
    fn rewrites_run_alike(&self) {
        self.rewrites(false);
    }

    fn rewrites(&self, folds_shared: bool) {
        self.holds_under_tclsh();
        for (index, series) in RELEASES.iter().enumerate() {
            let dialect = format!("tcl{series}");
            let rewrite = opt(&self.source, Some(&dialect));
            let tclsh = tclshs().into_iter().find(|(s, _)| s == series);
            if let Some((_, tclsh)) = tclsh {
                let (_, printed) = run_in_c_locale(&tclsh, &format!("{rewrite}\n"));
                assert_eq!(
                    String::from_utf8_lossy(&printed).trim_end(),
                    self.prints[index],
                    "tclsh{series}:\n{}---\n{rewrite}",
                    self.source
                );
            }
        }
        for dialect in [Some("tcl"), None] {
            let rewrite = opt(&self.source, dialect);
            let label = dialect.unwrap_or("no dialect");
            self.rewrite_runs_alike(&rewrite, label);
            match self.unanimous() {
                Some(_) if !folds_shared => {}
                Some(count) => assert!(
                    rewrite.contains(&format!("puts {count}")),
                    "{label} folds what every release reads alike:\n{}---\n{rewrite}",
                    self.source
                ),
                None => assert!(
                    !rewrite.lines().any(|line| line.starts_with("puts ")
                        && line[5..].chars().all(|c| c.is_ascii_digit())),
                    "{label} folds a count the releases read apart:\n{}---\n{rewrite}",
                    self.source
                ),
            }
        }
    }
}

fn length_of(word: &str, prints: [&'static str; 5]) -> Witness {
    Witness::new(format!("puts [string length {word}]"), prints)
}

/// `\x` takes every hex digit that follows under 8.4 and 8.5 and keeps the
/// low byte (`tclParse.c` 8.4.20:616-625, 8.5.19:903-914), and at most two
/// from 8.6 (TIP 388): `"\x41424344"` is `D`, one character, under 8.4.20
/// and 8.5.19, and `A424344`, seven, under 8.6.18, 9.0.5 and 9.1.0. Two
/// digits read alike everywhere.
#[test]
fn hex_escapes_past_two_digits_read_apart() {
    length_of(&format!("\"{BS}x41424344\""), ["1", "1", "7", "7", "7"]).rewrites_hold();
    length_of(&format!("{BS}x4142"), ["1", "1", "3", "3", "3"]).rewrites_hold();
    length_of(&format!("\"{BS}x41\""), ["1"; 5]).rewrites_hold();
    Witness::new(
        format!("set z \"{BS}x41424344\"; puts [string length $z]"),
        ["1", "1", "7", "7", "7"],
    )
    .rewrites_hold();
}

/// `\u` reads one to four hex digits under every release, so `"\u12345"` is
/// two characters and `"\u41"` one from tclsh 8.4.20 to 9.1.0. `\U` is no
/// escape before 8.6 (`\U0001F600` is the nine characters `U0001F600` under
/// 8.4.20 and 8.5.19); 8.6.18 reads it as one character, U+FFFD past the
/// basic plane, and 9.0.5 and 9.1.0 as the scalar itself. `\U41` is `U41`
/// before 8.6 and `A` from it.
#[test]
fn unicode_escape_lengths_read_apart_only_for_long_u() {
    length_of(&format!("\"{BS}u12345\""), ["2"; 5]).rewrites_run_alike();
    length_of(&format!("\"{BS}u41\""), ["1"; 5]).rewrites_hold();
    length_of(&format!("\"{BS}u00e9\""), ["1"; 5]).rewrites_run_alike();
    length_of(&format!("\"{BS}U0001F600\""), ["9", "9", "1", "1", "1"]).rewrites_hold();
    length_of(&format!("\"{BS}U41\""), ["3", "3", "1", "1", "1"]).rewrites_hold();
}

/// An octal escape takes a third digit whenever one follows under 8.4 and
/// 8.5, and only while the value stays a byte from 8.6: `"\400"` is one
/// character (NUL) under 8.4.20 and 8.5.19 and two (`" 0"`) under 8.6.18,
/// 9.0.5 and 9.1.0; `"\777"` is one and two likewise. `"\101"` is `A`
/// under every release.
#[test]
fn octal_escapes_past_a_byte_read_apart() {
    length_of(&format!("\"{BS}400\""), ["1", "1", "2", "2", "2"]).rewrites_hold();
    length_of(&format!("\"{BS}777\""), ["1", "1", "2", "2", "2"]).rewrites_hold();
    length_of(&format!("\"{BS}101\""), ["1"; 5]).rewrites_hold();
}

/// Tcl 8.4–8.6 read a script in `encoding system`; under the C locale that
/// is `iso8859-1`, so the two UTF-8 bytes of `é` are two characters to
/// tclsh 8.4.20, 8.5.19 and 8.6.18, and one to 9.0.5 and 9.1.0, which read
/// every script as UTF-8. A copy of the literal reads back as the source
/// did under every release.
#[test]
fn non_ascii_source_reads_in_the_system_encoding_before_9_0() {
    length_of("\"\u{e9}\"", ["2", "2", "2", "1", "1"]).rewrites_hold();
    length_of("\u{e9}", ["2", "2", "2", "1", "1"]).rewrites_hold();
    Witness::new(
        "set s \u{e9}; puts [string length $s]".to_owned(),
        ["2", "2", "2", "1", "1"],
    )
    .rewrites_hold();
    let copy = Witness::new("set s \u{e9}; set t $s; puts $t".to_owned(), [""; 5]);
    for dialect in [
        Some("tcl8.4"),
        Some("tcl8.6"),
        Some("tcl9.0"),
        Some("tcl"),
        None,
    ] {
        copy.rewrite_runs_alike(&opt(&copy.source, dialect), dialect.unwrap_or("no dialect"));
    }
}

/// A computed non-ASCII value is written into rewritten source only where
/// every release the target may run under reads source as UTF-8: `"\u00e9"`
/// is one character everywhere, but written as `é` it is two to tclsh
/// 8.4.20–8.6.18 in the C locale.
#[test]
fn a_computed_non_ascii_value_is_written_only_where_source_is_utf8() {
    let source = format!("puts [string range \"{BS}u00e9x\" 0 0]\n");
    for dialect in [
        Some("tcl8.4"),
        Some("tcl8.5"),
        Some("tcl8.6"),
        Some("tcl"),
        None,
    ] {
        let rewrite = opt(&source, dialect);
        assert!(rewrite.is_ascii(), "{dialect:?}:\n{rewrite}");
    }
    for dialect in ["tcl9.0", "tcl9.1"] {
        let rewrite = opt(&source, Some(dialect));
        assert!(rewrite.contains("puts \u{e9}"), "{dialect}:\n{rewrite}");
    }
}

/// The value a caller passes is its word decoded under the release that runs
/// it: `"a\x4142\tb"` passes four characters (`aB`, a tab, `b`) under tclsh
/// 8.4.20 and 8.5.19 and six (`aA42`, a tab, `b`) under 8.6.18, 9.0.5 and
/// 9.1.0, to a builtin and to a procedure alike. A braced word passes its
/// backslash as written, five characters everywhere.
#[test]
fn a_quoted_argument_passes_its_release_decoded_value() {
    length_of(&format!("\"a{BS}x4142{BS}tb\""), ["4", "4", "6", "6", "6"]).rewrites_hold();
    length_of(&format!("{{a{BS}x41}}"), ["5"; 5]).rewrites_hold();
    let callee = "proc p {a} {return [string length $a]}";
    Witness::new(
        format!("{callee}\nputs [p \"a{BS}x4142{BS}tb\"]"),
        ["4", "4", "6", "6", "6"],
    )
    .rewrites_hold();
    Witness::new(
        format!("{callee}\nputs [p a{BS}x4142]"),
        ["2", "2", "4", "4", "4"],
    )
    .rewrites_hold();
    Witness::new(format!("{callee}\nputs [p {{a{BS}x41}}]"), ["5"; 5]).rewrites_run_alike();
    Witness::new(format!("{callee}\nputs [p \"a{BS}x41\"]"), ["2"; 5]).rewrites_run_alike();
}

/// `tcl diag` reads a decoded literal only under the release a file names:
/// the `if` below never takes its first arm under 8.6, which reads the word
/// as three characters, and always takes it under 8.4, which reads one; a
/// file that names no release may run under either, so no arm is dead.
#[test]
fn diag_reads_a_decoded_literal_only_where_the_release_decides_it() {
    let source = format!(
        "proc p {{}} {{\n    if {{[string length \"{BS}x4142\"] == 1}} {{\n        puts one\n    }} else {{\n        puts three\n    }}\n}}\np\n"
    );
    let release_less = diag_codes(&source, "tcl");
    let named = diag_codes(&source, "tcl8.6");
    assert!(
        named
            .iter()
            .any(|code| code.starts_with('I') || code.starts_with('W')),
        "8.6 decides the branch: {named:?}"
    );
    assert!(
        release_less.len() < named.len(),
        "tcl decides nothing 8.4 and 8.6 answer apart: {release_less:?} vs {named:?}"
    );
}
