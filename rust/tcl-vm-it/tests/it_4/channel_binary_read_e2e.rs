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

//! A channel configured `-translation binary`, or opened `rb`, reads one
//! character per byte, as tclsh does; 8.5 and 8.6's `clock.tcl` reads its
//! zoneinfo files this way.

use tcl_compile::compile_service::BytecodeCompileService;
use tcl_dialect::{DialectProfile, TclVersion};

const BYTES: &[u8] = b"\xff\xfea\xc3\xa9\nb";

fn eval(release: TclVersion, script: &str) -> String {
    let mut vm = tcl_vm::test_support::native_vm_for_release(release, Box::new(std::io::sink()));
    let profile =
        DialectProfile::find(release.dialect_profile_name()).expect("the release has a profile");
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let reached = vm.try_eval_source(script).expect("the script compiles");
    assert!(
        reached.code.is_ok(),
        "{release:?}: {}",
        reached.result.to_str()
    );
    reached.result.to_str().to_string()
}

#[test]
fn binary_reads_keep_every_byte_on_every_release() {
    crate::install_surfaces();
    let directory = std::env::temp_dir().join(format!("tclvm-binary-read-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    let path = directory.join("bytes.dat");
    std::fs::write(&path, BYTES).expect("scratch file");
    let path = path.to_string_lossy().into_owned();
    for release in TclVersion::ALL {
        let script = format!(
            "set f [open {{{path}}} r]; fconfigure $f -translation binary
             set d [read $f]; close $f; binary scan $d c* v
             set f [open {{{path}}} r]; fconfigure $f -translation binary
             set n [gets $f l]; close $f
             list [string length $d] $v $n [string length $l]"
        );
        assert_eq!(
            eval(release, &script),
            "7 {-1 -2 97 -61 -87 10 98} 5 5",
            "{release:?}"
        );
        if release != TclVersion::V8_4 {
            let script =
                format!("set f [open {{{path}}} rb]; set d [read $f]; close $f; string length $d");
            assert_eq!(eval(release, &script), "7", "{release:?} rb");
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
}
