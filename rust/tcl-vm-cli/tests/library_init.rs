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
