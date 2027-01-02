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

//! `tclvm` sources the `init.tcl` of the library `TCL_LIBRARY` names, as
//! `Tcl_Init` does, so `package require` reaches the packages in it.

use std::path::{Path, PathBuf};
use std::process::Command;

use tcl_dialect::TclVersion;

struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tclvm-library-init-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("creates the scratch directory");
        Self(dir)
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("creates the directory");
        std::fs::write(&path, source).expect("writes the file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(release: &str, library: &Path, script: &Path) -> (String, String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
        .env("TCL_LIBRARY", library)
        .env_remove("TCLLIBPATH")
        .args(["--tcl-version", release])
        .arg(script)
        .output()
        .expect("run tclvm");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

const REQUIRE: &str = "puts [catch {package require fixpkg} m]<$m>\n\
                       interp create k\n\
                       puts [k eval {catch {package require fixpkg} m; set m}]\n";

#[test]
fn a_require_reaches_the_packages_of_the_named_library() {
    let scratch = Scratch::new("require");
    scratch.write(
        "library/init.tcl",
        "proc fixUnknown {name args} {\n\
             set dir [file join $::tcl_library $name]\n\
             source [file join $dir pkgIndex.tcl]\n\
         }\n\
         package unknown fixUnknown\n",
    );
    scratch.write(
        "library/fixpkg/pkgIndex.tcl",
        "package ifneeded fixpkg 1.2 [list source [file join $dir fixpkg.tcl]]\n",
    );
    scratch.write("library/fixpkg/fixpkg.tcl", "package provide fixpkg 1.2\n");
    let script = scratch.write("script.tcl", REQUIRE);
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        assert_eq!(
            run(release, &scratch.0.join("library"), &script),
            ("0<1.2>\n1.2\n".to_owned(), String::new(), 0),
            "{release}"
        );
    }
}

/// A new interpreter reads `TCL_LIBRARY` itself, and only when it names a
/// library: the shell's own is its other choice.
#[test]
fn a_child_reads_the_library_the_variable_names_now() {
    let scratch = Scratch::new("child");
    scratch.write("library/init.tcl", "set which shell\n");
    let other = scratch.write("other/init.tcl", "set which other\n");
    let source = format!(
        "interp create a; puts [a eval {{set which}}]\n\
         set env(TCL_LIBRARY) {{{}}}\n\
         interp create b; puts [b eval {{set which}}]\n\
         puts [string equal [b eval {{set tcl_library}}] $env(TCL_LIBRARY)]\n\
         unset env(TCL_LIBRARY)\n\
         interp create c; puts [c eval {{set which}}]\n",
        other.parent().expect("a parent").display()
    );
    let script = scratch.write("script.tcl", &source);
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        assert_eq!(
            run(release, &scratch.0.join("library"), &script),
            ("shell\nother\n1\nshell\n".to_owned(), String::new(), 0),
            "{release}"
        );
    }
}

#[test]
fn a_library_that_fails_is_reported_and_the_script_still_runs() {
    let scratch = Scratch::new("failing");
    let init = scratch.write("library/init.tcl", "error {not this release}\n");
    let script = scratch.write("script.tcl", "puts [catch {nosuch} m]<$m>\n");
    assert_eq!(
        run("9.0", init.parent().expect("a parent"), &script),
        (
            "1<invalid command name \"nosuch\">\n".to_owned(),
            "application-specific initialization failed: not this release\n".to_owned(),
            0
        )
    );
    assert_eq!(
        run("9.0", &scratch.0.join("missing"), &script).1,
        String::new()
    );
}

/// The library of 8.5 has a `clock` that loads `clock.tcl`, which needs parts of
/// C Tcl (#3738). A script's own `clock` is still one.
#[test]
fn the_clock_of_the_library_does_not_replace_ours() {
    let scratch = Scratch::new("clock");
    scratch.write(
        "library/init.tcl",
        "namespace eval ::tcl::clock [list variable TclLibDir $::tcl_library]\n\
         proc clock args {\n\
             namespace eval ::tcl::clock [list namespace ensemble create -command ::clock \\\n\
                 -subcommands {format scan}]\n\
             foreach cmd {format scan} {\n\
                 proc ::tcl::clock::$cmd args {\n\
                     variable TclLibDir\n\
                     source [file join $TclLibDir clock.tcl]\n\
                     return [uplevel 1 [info level 0]]\n\
                 }\n\
             }\n\
             return [uplevel 1 [info level 0]]\n\
         }\n",
    );
    scratch.write(
        "library/clock.tcl",
        "proc ::tcl::clock::format args {ParseFormatArgs}\n\
         proc ::tcl::clock::scan args {getenv}\n",
    );
    let script = scratch.write(
        "script.tcl",
        "puts [clock format 0 -gmt 1]\n\
         puts [clock scan {1 Jan 2000} -gmt 1]\n\
         interp create k\n\
         puts [k eval {clock format 0 -gmt 1}]\n\
         proc clock args {return mine}\n\
         puts [clock format 0]\n",
    );
    for release in ["8.5", "8.6", "9.0", "9.1"] {
        assert_eq!(
            run(release, &scratch.0.join("library"), &script),
            (
                "Thu Jan 01 00:00:00 GMT 1970\n946684800\nThu Jan 01 00:00:00 GMT 1970\nmine\n"
                    .to_owned(),
                String::new(),
                0
            ),
            "{release}"
        );
    }
}

/// The library of 8.6 puts loaders of `clock.tcl` at three members of `clock`,
/// which a script can call directly (#3769), or source the file itself.
#[test]
fn the_clock_members_of_the_library_do_not_replace_ours() {
    let scratch = Scratch::new("clock-members");
    scratch.write(
        "library/init.tcl",
        "namespace eval ::tcl::clock [list variable TclLibDir $::tcl_library]\n\
         foreach cmd {add format scan} {\n\
             proc ::tcl::clock::$cmd args {\n\
                 variable TclLibDir\n\
                 source [file join $TclLibDir clock.tcl]\n\
                 return [uplevel 1 [info level 0]]\n\
             }\n\
         }\n",
    );
    scratch.write(
        "library/clock.tcl",
        "proc ::tcl::clock::format args {ParseFormatArgs; GetSystemTimeZone}\n\
         proc ::tcl::clock::scan args {GetSystemTimeZone}\n\
         proc ::tcl::clock::add args {GetSystemTimeZone}\n\
         proc ::tcl::clock::GetSystemTimeZone {} {getenv}\n",
    );
    let script = scratch.write(
        "script.tcl",
        "proc all {} {\n\
             foreach c {::tcl::clock:: {clock }} {\n\
                 puts [eval ${c}format 0 -gmt 1]\n\
                 puts [eval ${c}scan {{1 Jan 2000}} -gmt 1],[eval ${c}add 0 1 day -gmt 1]\n\
             }\n\
         }\n\
         all\n\
         source [file join [info library] clock.tcl]\n\
         all\n\
         proc ::tcl::clock::format args {return mine}\n\
         puts [clock format 0]\n",
    );
    let pair = "Thu Jan 01 00:00:00 GMT 1970\n946684800,86400\n";
    for release in ["8.6", "9.0", "9.1"] {
        assert_eq!(
            run(release, &scratch.0.join("library"), &script),
            (pair.repeat(4) + "mine\n", String::new(), 0),
            "{release}"
        );
    }
}

/// `clock` with the library of each release that is fetched into `tmp/`, and
/// without one. A `tclsh` built there has to
/// give the same answers.
#[test]
fn clock_answers_the_same_with_and_without_the_library() {
    let scratch = Scratch::new("clock-libraries");
    let script = scratch.write(
        "script.tcl",
        "puts [clock format 1000000000 -format {%Y-%m-%d %H:%M:%S} -gmt 1]\n\
         puts [clock scan {2001-09-09 01:46:40} -gmt 1]\n\
         puts [catch {clock add 0 1 day -gmt 1} m]:$m\n",
    );
    let trees = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp");
    for release in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let add = if release == TclVersion::V8_4 {
            "1:bad option \"add\": must be clicks, format, scan, or seconds"
        } else {
            "0:86400"
        };
        let answers = format!("2001-09-09 01:46:40\n1000000000\n{add}\n");
        let expected = (answers.clone(), String::new(), 0);
        let name = release.version_string();
        assert_eq!(run(name, Path::new(""), &script), expected, "{name}");
        let tree = trees.join(format!("tcl{}", release.patchlevel()));
        let library = tree.join("library");
        if !library.join("init.tcl").is_file() {
            continue;
        }
        assert_eq!(run(name, &library, &script), expected, "{name}: library");
        let tclsh = tree.join("unix/tclsh");
        if tclsh.is_file() {
            let output = Command::new(tclsh)
                .env("TCL_LIBRARY", &library)
                .arg(&script)
                .output()
                .expect("run tclsh");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                answers,
                "{name}: tclsh"
            );
        }
    }
}

/// The `clock.tcl` of 9.x, sourced by a script, stores its settings with
/// `::tcl::unsupported::clock::configure` (#3805) and leaves `clock` working.
#[test]
fn a_script_can_source_the_clock_file_of_the_library() {
    let scratch = Scratch::new("clock-file");
    let script = scratch.write(
        "script.tcl",
        "puts [catch {source [file join $tcl_library clock.tcl]} m]:$m\n\
         puts [clock format 1000000000 -format {%Y-%m-%d %H:%M:%S} -gmt 1]\n\
         puts [clock scan {2001-09-09 01:46:40} -gmt 1]\n",
    );
    let trees = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp");
    for release in [TclVersion::V9_0, TclVersion::V9_1] {
        let library = trees.join(format!("tcl{}/library", release.patchlevel()));
        if !library.join("clock.tcl").is_file() {
            continue;
        }
        let name = release.version_string();
        assert_eq!(
            run(name, &library, &script),
            (
                "0:\n2001-09-09 01:46:40\n1000000000\n".to_owned(),
                String::new(),
                0
            ),
            "{name}"
        );
    }
}
