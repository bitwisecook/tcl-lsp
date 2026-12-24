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

//! The capability seam, proven with real hosts over the VM's real `ValueOps`.
//!
//! The same `tcl-cmd-core::platform` command body runs against a fully-capable
//! `NativeHost` and a sandboxed one (subprocess capability off — the posture a
//! WASM/WASI host has). The native host executes; the sandboxed host yields the
//! faithful "unsupported" error rather than panicking — the native-vs-WASM
//! divergence the architecture is built around.

use tcl_cmd_core::platform;
use tcl_dialect::TclVersion;
use tcl_platform::SystemEncoding;
use tcl_vm::host_native::NativeHost;
use tcl_vm::{Value, Vm};

#[test]
fn exec_runs_on_native_host() {
    let mut vm = Vm::new();
    let host = NativeHost::new();
    let args = [Value::string("echo"), Value::string("hello")];
    let result = platform::exec(
        &mut vm,
        &host,
        &args,
        TclVersion::V9_1,
        SystemEncoding::Utf8.into(),
    )
    .expect("native host should run exec");
    assert_eq!(&*result.to_str(), "hello");
}

#[test]
fn exec_ignorestderr_lets_stderr_output_pass() {
    let mut vm = Vm::new();
    let host = NativeHost::new();
    let script = ["sh", "-c", "echo out; echo err >&2"];
    let plain: Vec<Value> = script.iter().copied().map(Value::string).collect();
    let err = platform::exec(
        &mut vm,
        &host,
        &plain,
        TclVersion::V9_1,
        SystemEncoding::Utf8.into(),
    )
    .expect_err("stderr output is an error by default");
    assert_eq!((err.message(), err.error_code()), ("out\nerr", None));
    let ignoring: Vec<Value> = std::iter::once("-ignorestderr")
        .chain(script)
        .map(Value::string)
        .collect();
    let result = platform::exec(
        &mut vm,
        &host,
        &ignoring,
        TclVersion::V9_1,
        SystemEncoding::Utf8.into(),
    )
    .expect("-ignorestderr accepts stderr output");
    assert_eq!(&*result.to_str(), "out");
    let err = platform::exec(
        &mut vm,
        &host,
        &ignoring,
        TclVersion::V8_4,
        SystemEncoding::Utf8.into(),
    )
    .expect_err("8.4 has no -ignorestderr");
    assert_eq!(
        err.message(),
        "bad switch \"-ignorestderr\": must be -keepnewline or --"
    );
}

#[test]
fn exec_unsupported_on_sandboxed_host() {
    let mut vm = Vm::new();
    // The conditional `process` capability is off — exactly what `Host::process`
    // returns `None` for on every WASM target.
    let host = NativeHost::sandboxed();
    let args = [Value::string("echo"), Value::string("hello")];
    let err = platform::exec(
        &mut vm,
        &host,
        &args,
        TclVersion::V9_1,
        SystemEncoding::Utf8.into(),
    )
    .expect_err("a sandboxed host has no subprocess");
    assert!(
        err.message().contains("no subprocess support"),
        "expected the faithful unsupported error, got: {}",
        err.message()
    );
}

#[test]
fn pwd_reads_working_directory() {
    let mut vm = Vm::new();
    let host = NativeHost::new();
    let result = platform::pwd(&mut vm, &host).expect("pwd should resolve");
    // An absolute path on the native (unix) host.
    assert!(result.to_str().starts_with('/'), "got: {}", result.to_str());
}

/// A host whose files are a table in memory, or no files at all: the
/// filesystem seam `source` reads through, with nothing on disk behind it.
mod seam {
    use std::collections::BTreeMap;
    use tcl_platform::{
        Capabilities, Clock, Env, Filesystem, Host, HostError, Metadata, StdIo, SystemEncoding,
    };
    use tcl_vm::host_native::NativeHost;

    pub struct Files(pub BTreeMap<String, Vec<u8>>);

    impl Filesystem for Files {
        fn exists(&self, path: &str) -> bool {
            self.0.contains_key(path)
        }
        fn metadata(&self, _path: &str) -> Result<Metadata, HostError> {
            Err(HostError::Unsupported)
        }
        fn read(&self, path: &str) -> Result<Vec<u8>, HostError> {
            self.0.get(path).cloned().ok_or(HostError::NotFound)
        }
        fn write(&self, _path: &str, _data: &[u8]) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
        fn read_dir(&self, _path: &str) -> Result<Vec<String>, HostError> {
            Err(HostError::Unsupported)
        }
        fn create_dir_all(&self, _path: &str) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
        fn remove(&self, _path: &str, _recursive: bool) -> Result<(), HostError> {
            Err(HostError::Unsupported)
        }
    }

    pub struct Seam {
        inner: NativeHost,
        files: Option<Files>,
        system: SystemEncoding,
    }

    impl Seam {
        pub fn with_files(files: &[(&str, &[u8])]) -> Self {
            Self {
                inner: NativeHost::new(),
                files: Some(Files(
                    files
                        .iter()
                        .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
                        .collect(),
                )),
                system: SystemEncoding::Utf8,
            }
        }

        pub fn without_files() -> Self {
            Self {
                inner: NativeHost::new(),
                files: None,
                system: SystemEncoding::Utf8,
            }
        }

        pub fn system_encoding_is(mut self, system: SystemEncoding) -> Self {
            self.system = system;
            self
        }
    }

    impl Host for Seam {
        fn capabilities(&self) -> Capabilities {
            Capabilities::empty()
        }
        fn clock(&self) -> &dyn Clock {
            self.inner.clock()
        }
        fn stdio(&self) -> &dyn StdIo {
            self.inner.stdio()
        }
        fn env(&self) -> &dyn Env {
            self.inner.env()
        }
        fn system_encoding(&self) -> SystemEncoding {
            self.system
        }
        fn filesystem(&self) -> Option<&dyn Filesystem> {
            self.files.as_ref().map(|files| files as &dyn Filesystem)
        }
    }
}

fn vm_on(host: seam::Seam) -> Vm {
    let mut vm = Vm::new();
    vm.set_compiler(Box::new(
        tcl_compiler::compile_service::BytecodeCompileService::default(),
    ));
    vm.set_host(std::rc::Rc::new(host));
    vm
}

fn eval(vm: &mut Vm, script: &str) -> tcl_runtime_api::Completion<Value> {
    vm.eval_source(script).expect("the script compiles")
}

/// `source` reads through the host's filesystem and not the operating
/// system's: a file that exists only in the host's table is sourced, a path
/// the host does not hold is Tcl's `couldn't read file` with the POSIX reason,
/// and a host with no filesystem reads nothing.
#[test]
fn source_reads_through_the_hosts_filesystem() {
    let mut vm = vm_on(seam::Seam::with_files(&[(
        "/virtual/lib.tcl",
        b"proc virtual_double {x} {expr {$x * 2}}\nset sourced here",
    )]));
    let sourced = eval(&mut vm, "source /virtual/lib.tcl");
    assert_eq!(sourced.code, tcl_runtime_api::Code::Ok);
    assert_eq!(sourced.result.to_str().as_ref(), "here");
    assert_eq!(
        eval(&mut vm, "virtual_double 21").result.to_str().as_ref(),
        "42"
    );

    let missing = eval(&mut vm, "source /virtual/absent.tcl");
    assert_eq!(missing.code, tcl_runtime_api::Code::Error);
    assert_eq!(
        missing.result.to_str().as_ref(),
        "couldn't read file \"/virtual/absent.tcl\": no such file or directory"
    );

    let mut bare = vm_on(seam::Seam::without_files());
    let refused = eval(&mut bare, "source /virtual/lib.tcl");
    assert_eq!(refused.code, tcl_runtime_api::Code::Error);
    assert_eq!(
        refused.result.to_str().as_ref(),
        "couldn't read file \"/virtual/lib.tcl\": no such file or directory"
    );
}

/// Pinned Tcl 9.0.5 reports EILSEQ for invalid UTF-8 and rejects combined
/// source options. It reads the same byte literally with ISO-8859-1 (#2330).
#[test]
fn source_honours_its_encoding_option() {
    let path = "/virtual/latin1.tcl";
    let bytes = b"set touched 1\nscan [string index \"\xe9\" 0] %c";
    let mut vm = vm_on(seam::Seam::with_files(&[(path, bytes)]));
    for form in [
        "source -encoding utf-8 /virtual/latin1.tcl",
        "source /virtual/latin1.tcl",
    ] {
        let result = eval(&mut vm, form);
        assert_eq!(result.code, tcl_runtime_api::Code::Error);
        assert_eq!(
            result.result.to_str().as_ref(),
            "couldn't read file \"/virtual/latin1.tcl\": invalid or incomplete multibyte or wide character"
        );
        assert_eq!(
            eval(&mut vm, "info exists touched")
                .result
                .to_str()
                .as_ref(),
            "0"
        );
    }
    let latin1 = eval(&mut vm, "source -encoding iso8859-1 /virtual/latin1.tcl");
    assert_eq!(latin1.code, tcl_runtime_api::Code::Ok);
    assert_eq!(latin1.result.to_str().as_ref(), "233");

    for form in [
        "source -nopkg -encoding iso8859-1 /virtual/latin1.tcl",
        "source -encoding iso8859-1 -nopkg /virtual/latin1.tcl",
    ] {
        let result = eval(&mut vm, form);
        assert_eq!(result.code, tcl_runtime_api::Code::Error);
        assert_eq!(
            result.result.to_str().as_ref(),
            "wrong # args: should be \"source ?-encoding encoding? fileName\""
        );
    }

    let unknown = eval(&mut vm, "source -encoding klingon /virtual/latin1.tcl");
    assert_eq!(unknown.code, tcl_runtime_api::Code::Error);
    assert_eq!(
        unknown.result.to_str().as_ref(),
        "unknown encoding \"klingon\""
    );

    let bare = eval(&mut vm, "source -encoding utf-8");
    assert_eq!(bare.code, tcl_runtime_api::Code::Error);
    assert_eq!(
        bare.result.to_str().as_ref(),
        "bad option \"-encoding\": must be -nopkg"
    );
}

/// A single-byte table from C Tcl's catalogue reads a sourced file as pinned
/// tclsh 8.5.19 to 9.1.0 do (#2330): 9.0 leaves cp1252's 0x81 undefined, so
/// strict reading fails there.
#[test]
fn source_reads_a_single_byte_table() {
    let files: &[(&str, &[u8])] = &[
        ("/virtual/cp1252.tcl", b"set s \"\x80\x8a\xe9\""),
        ("/virtual/undefined.tcl", b"set s \"\x81\""),
        // `set s "a\u009cb"`, then EBCDIC's EOF byte 0x3f, then `error`.
        (
            "/virtual/ebcdic.tcl",
            b"\xa2\x85\xa3\x40\xa2\x40\x7f\x81\x1a\x82\x7f\x3f\x85\x99\x99\x96\x99",
        ),
    ];
    for release in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut vm = vm_on(seam::Seam::with_files(files));
        vm.set_runtime_version(release);
        let read = eval(&mut vm, "source -encoding cp1252 /virtual/cp1252.tcl");
        assert_eq!(read.code, tcl_runtime_api::Code::Ok);
        assert_eq!(read.result.to_str().as_ref(), "\u{20ac}\u{160}\u{e9}");
        let ebcdic = eval(&mut vm, "source -encoding ebcdic /virtual/ebcdic.tcl");
        assert_eq!(ebcdic.code, tcl_runtime_api::Code::Ok);
        assert_eq!(ebcdic.result.to_str().as_ref(), "a\u{9c}b");
        let undefined = eval(&mut vm, "source -encoding cp1252 /virtual/undefined.tcl");
        if release < TclVersion::V9_0 {
            assert_eq!(undefined.result.to_str().as_ref(), "\u{81}");
        } else {
            assert_eq!(undefined.code, tcl_runtime_api::Code::Error);
            assert_eq!(
                undefined.result.to_str().as_ref(),
                "couldn't read file \"/virtual/undefined.tcl\": invalid or incomplete multibyte or wide character"
            );
        }
    }
}

/// Tcl 9 reads a script as UTF-8 whatever the host's system encoding is; before
/// it the default is the system encoding, which the host states.
#[test]
fn source_defaults_to_the_system_encoding_before_tcl_nine() {
    let bytes: &[u8] = b"scan [string index \"\xc3\xa9\" 0] %c";
    let mut nine = vm_on(
        seam::Seam::with_files(&[("/virtual/latin1.tcl", bytes)])
            .system_encoding_is(tcl_platform::SystemEncoding::Iso88591),
    );
    let current = eval(&mut nine, "source /virtual/latin1.tcl");
    assert_eq!(current.code, tcl_runtime_api::Code::Ok);
    assert_eq!(current.result.to_str().as_ref(), "233");

    let mut vm = vm_on(
        seam::Seam::with_files(&[("/virtual/latin1.tcl", bytes)])
            .system_encoding_is(tcl_platform::SystemEncoding::Iso88591),
    );
    vm.set_runtime_version(tcl_dialect::TclVersion::V8_6);
    let legacy = eval(&mut vm, "source /virtual/latin1.tcl");
    assert_eq!(legacy.code, tcl_runtime_api::Code::Ok);
    assert_eq!(legacy.result.to_str().as_ref(), "195");
}

/// Source strips the UTF-8 BOM, translates CR/CRLF, and stops before the
/// control-Z marker under both pinned Tcl 8.6.18 and 9.0.5 (#2330).
#[test]
fn source_normalises_before_parsing_and_ignores_bytes_after_eof() {
    let path = "/virtual/source.tcl";
    let bytes = b"\xef\xbb\xbfset title {a\rb\r\nc}\rset title\x1a\xff";
    for release in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
        let mut vm = vm_on(seam::Seam::with_files(&[(path, bytes)]));
        vm.set_runtime_version(release);
        let result = eval(&mut vm, "source -encoding utf-8 /virtual/source.tcl");
        assert_eq!(result.code, tcl_runtime_api::Code::Ok);
        assert_eq!(result.result.to_str().as_ref(), "a\nb\nc");
    }
}

/// `exec` decodes with the interpreter's current `encoding system`, which a
/// script can change, not the host's locale default.
#[test]
fn exec_decodes_with_the_scripts_encoding_system() {
    let mut vm = Vm::new();
    vm.set_compiler(Box::new(
        tcl_compiler::compile_service::BytecodeCompileService::default(),
    ));
    let length = |vm: &mut Vm, encoding: &str| {
        let script = format!(
            "encoding system {encoding}; string length [exec sh -c {{printf '\\303\\251'}}]"
        );
        eval(vm, &script).result.to_str().to_string()
    };
    assert_eq!(length(&mut vm, "iso8859-1"), "2");
    assert_eq!(length(&mut vm, "utf-8"), "1");
}

/// With `-ignorestderr` the child writes to the interpreter's own stderr, so
/// a background descendant still holding it does not keep `exec` waiting.
#[test]
fn exec_ignorestderr_does_not_wait_for_stderr_to_close() {
    let mut vm = Vm::new();
    let host = NativeHost::new();
    let args: Vec<Value> = ["-ignorestderr", "sh", "-c", "sleep 5 >&2 &"]
        .into_iter()
        .map(Value::string)
        .collect();
    let started = std::time::Instant::now();
    platform::exec(
        &mut vm,
        &host,
        &args,
        TclVersion::V9_1,
        SystemEncoding::Utf8.into(),
    )
    .expect("the child exits cleanly");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "exec waited {:?} for the background child's stderr",
        started.elapsed()
    );
}
