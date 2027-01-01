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

//! The commands `tclsh` loads through `tclIndex` on their first call, in an
//! interpreter without the script library (#3483). Every expected value is
//! that of tclsh 8.4.20, 8.6.18, 9.0.5 and 9.1.0. The library's own code
//! needs `if`, which needs the bignum backend.
#![cfg(have_tommath)]

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

const SCRIPT: &str = r#"
set out [list [info commands parray][info commands readFile]]
lappend out [catch {parray missing} m] $m [string length [info body parray]]
foreach script {
    {writeFile $path "one\ntwo"} {readFile $path} {foreachLine line $path {lappend seen $line}}
    {set seen} {readFile $path bogus} {writeFile $path} {readFile /nonexistent/file}
} {
    lappend out [catch $script m] $m
}
lappend out [info procs readFile]
interp create -safe safe
lappend out [safe eval {catch {parray a} m; set m}]
join $out |
"#;

#[test]
fn library_commands_load_on_their_first_call() {
    let before_9 = "1|invalid command name \"writeFile\"|1|invalid command name \"readFile\"|\
         1|invalid command name \"foreachLine\"|1|can't read \"seen\": no such variable|\
         1|invalid command name \"readFile\"|1|invalid command name \"writeFile\"|\
         1|invalid command name \"readFile\"||";
    let since_9 = "0||0|one\ntwo|0||0|one two|1|bad mode \"bogus\": must be binary or text|\
         1|wrong # args: should be \"writeFile filename ?mode? data\"|\
         1|couldn't open \"/nonexistent/file\": no such file or directory|readFile|";
    for (version, body, files) in [
        (TclVersion::V8_4, 468, before_9),
        (TclVersion::V8_6, 472, before_9),
        (TclVersion::V9_0, 472, since_9),
        (TclVersion::V9_1, 472, since_9),
    ] {
        let path = std::env::temp_dir().join(format!(
            "tcl-library-commands-{}-{}",
            std::process::id(),
            version.version_string()
        ));
        let mut interp = Interp::new();
        interp.set_runtime_version(version);
        let script = format!("set path {{{}}}{SCRIPT}", path.display());
        assert_eq!(interp.eval_str(script.as_bytes()), Code::Ok, "{version:?}");
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            String::from_utf8_lossy(&interp.result_bytes()),
            format!("|1|\"missing\" isn't an array|{body}|{files}invalid command name \"parray\""),
            "{version:?}"
        );
    }
}

/// `init.tcl` of 8.5 has a `clock` that loads `clock.tcl`, which needs parts of
/// C Tcl (#3738). A script's own `clock` is still one.
#[test]
fn the_clock_of_the_library_does_not_replace_ours() {
    let mut interp = Interp::new();
    interp.set_runtime_version(TclVersion::V8_5);
    let script = "proc clock args {proc ::tcl::clock::format args {source clock.tcl}}\n\
                  set out [clock format 0 -gmt 1]\n\
                  namespace eval n {proc clock args {return ::tcl::clock:clock.tcl}}\n\
                  lappend out [n::clock]\n\
                  proc clock args {return mine}\n\
                  lappend out [clock format 0]";
    assert_eq!(interp.eval_str(script.as_bytes()), Code::Ok);
    assert_eq!(
        String::from_utf8_lossy(&interp.result_bytes()),
        "Thu Jan 01 00:00:00 GMT 1970 ::tcl::clock:clock.tcl mine"
    );
}

/// 8.6's `init.tcl` puts loaders of `clock.tcl` at three members of `clock`,
/// which a script can call directly (#3769).
#[test]
fn the_clock_members_of_the_library_do_not_replace_ours() {
    let mut interp = Interp::new();
    interp.set_runtime_version(TclVersion::V8_6);
    let script = "foreach cmd {add format scan} {\n\
                      proc ::tcl::clock::$cmd args {source clock.tcl}\n\
                  }\n\
                  namespace eval ::tcl::clock {proc scan args {GetSystemTimeZone}}\n\
                  lappend out [::tcl::clock::format 0 -gmt 1] [clock format 0 -gmt 1]\n\
                  lappend out [::tcl::clock::scan {1 Jan 2000} -gmt 1]\n\
                  lappend out [clock add 0 1 day -gmt 1]\n\
                  proc ::tcl::clock::format args {return mine}\n\
                  lappend out [clock format 0]";
    assert_eq!(interp.eval_str(script.as_bytes()), Code::Ok);
    assert_eq!(
        String::from_utf8_lossy(&interp.result_bytes()),
        "{Thu Jan 01 00:00:00 GMT 1970} {Thu Jan 01 00:00:00 GMT 1970} 946684800 86400 mine"
    );
}
