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

use tcl_cmd_core::CmdError;
use tcl_cmd_core::platform::{self, ExecSwitch};
use tcl_dialect::TclVersion;
use tcl_vm::host_native::NativeHost;
use tcl_vm::{Value, Vm};

fn no_switches(word: &str) -> Result<ExecSwitch, CmdError> {
    panic!("unexpected exec switch {word}")
}

#[test]
fn exec_runs_on_native_host() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let host = NativeHost::new();
    let args = [Value::string("echo"), Value::string("hello")];
    let result = platform::exec(&mut vm, &host, TclVersion::V9_1, no_switches, &args)
        .expect("native host should run exec");
    assert_eq!(&*result.to_str(), "hello");
}

#[test]
fn exec_unsupported_on_sandboxed_host() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    // The conditional `process` capability is off — exactly what `Host::process`
    // returns `None` for on every WASM target.
    let host = NativeHost::sandboxed();
    let args = [Value::string("echo"), Value::string("hello")];
    let err = platform::exec(&mut vm, &host, TclVersion::V9_1, no_switches, &args)
        .expect_err("a sandboxed host has no subprocess");
    assert!(
        err.message()
            .expect("Unicode capability diagnostic")
            .contains("no subprocess support"),
        "expected the faithful unsupported error, got: {}",
        err.message().expect("Unicode capability diagnostic")
    );
}

#[test]
fn pwd_reads_working_directory() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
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

    pub struct Files(pub BTreeMap<String, std::rc::Rc<Vec<u8>>>);
    struct SourceFile(std::rc::Rc<Vec<u8>>);
    impl tcl_platform::SourceFile for SourceFile {
        fn read_all(&mut self) -> Result<Vec<u8>, HostError> {
            Ok(self.0.as_ref().clone())
        }
    }

    impl Filesystem for Files {
        fn exists(&self, path: &str) -> bool {
            self.0.contains_key(path)
        }
        fn metadata(&self, _path: &str) -> Result<Metadata, HostError> {
            Err(HostError::Unsupported)
        }
        fn read(&self, path: &str) -> Result<Vec<u8>, HostError> {
            self.0
                .get(path)
                .map(|bytes| bytes.as_ref().clone())
                .ok_or(HostError::NotFound)
        }
        fn open_source_bytes(
            &self,
            path: &[u8],
        ) -> Result<Box<dyn tcl_platform::SourceFile>, HostError> {
            let path = std::str::from_utf8(path).map_err(|_| HostError::Unsupported)?;
            let file = self.0.get(path).cloned().ok_or(HostError::NotFound)?;
            Ok(Box::new(SourceFile(file)))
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
                        .map(|(path, bytes)| ((*path).to_owned(), std::rc::Rc::new(bytes.to_vec())))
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

    /// The seam's catalogue holds no encoding beyond the built-in ones.
    impl tcl_platform::EncodingCatalogue for Seam {
        fn lookup(
            &self,
            _name: &[u8],
        ) -> Result<Option<SystemEncoding>, tcl_platform::EncodingCatalogueUnavailable> {
            Ok(None)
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
        fn encoding_catalogue(&self) -> Option<&dyn tcl_platform::EncodingCatalogue> {
            Some(self)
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
    vm_of_release_on(tcl_dialect::TclVersion::V9_0, host)
}

fn vm_of_release_on(release: tcl_dialect::TclVersion, host: seam::Seam) -> Vm {
    let mut vm = tcl_vm::test_support::native_vm_for_release(release, Box::new(std::io::stdout()));
    vm.set_compiler(Box::new(
        tcl_compile::compile_service::BytecodeCompileService::default(),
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
    crate::install_surfaces();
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

/// A file's `return -code error` settles where `source` ends, so the trace
/// starts at its `-errorinfo` and names the `source` command that received it
/// (tclsh 8.4.20 to 9.1.0).
#[test]
fn a_sourced_returned_error_logs_the_source_command() {
    crate::install_surfaces();
    let mut vm = vm_on(seam::Seam::with_files(&[(
        "/virtual/fails.tcl",
        b"return -code error -errorinfo {SOURCE INFO} -errorcode {SOURCE CODE} FAILURE",
    )]));
    let caught = eval(
        &mut vm,
        "list [catch {source /virtual/fails.tcl} m] $m $::errorInfo $::errorCode",
    );
    assert_eq!(
        caught.result.to_str().as_ref(),
        "1 FAILURE {SOURCE INFO\n    invoked from within\n\"source /virtual/fails.tcl\"} {SOURCE CODE}"
    );
}

/// `source -encoding` decodes the file as the encoding it names: the same
/// bytes are `é` as ISO-8859-1 and a replacement character as UTF-8, and a
/// name the VM does not know is Tcl's `unknown encoding`. Tcl 9's `-nopkg`
/// is a separate two-word form: it never stands beside `-encoding`, and the
/// word where either option belongs is matched exactly (tclsh 9.0.4/9.1.0).
#[test]
fn source_honours_its_encoding_option() {
    crate::install_surfaces();
    let bytes: &[u8] = b"set r [string length \"\xe9\"]\nscan [string index \"\xe9\" 0] %c";
    let mut vm = vm_on(seam::Seam::with_files(&[("/virtual/latin1.tcl", bytes)]));
    let as_latin1 = eval(&mut vm, "source -encoding iso8859-1 /virtual/latin1.tcl");
    assert_eq!(as_latin1.code, tcl_runtime_api::Code::Ok);
    assert_eq!(as_latin1.result.to_str().as_ref(), "233");

    for form in [
        "source -encoding utf-8 /virtual/latin1.tcl",
        "source /virtual/latin1.tcl",
        "source -nopkg /virtual/latin1.tcl",
    ] {
        let refused = eval(&mut vm, form);
        assert_eq!(refused.code, tcl_runtime_api::Code::Error, "{form}");
        assert_eq!(
            refused.result.to_str().as_ref(),
            "couldn't read file \"/virtual/latin1.tcl\": \
             invalid or incomplete multibyte or wide character",
            "{form}"
        );
    }

    for (form, message) in [
        (
            "source -nopkg -encoding iso8859-1 /virtual/latin1.tcl",
            "wrong # args: should be \"source ?-encoding encoding? fileName\"",
        ),
        (
            "source -encoding iso8859-1 -nopkg /virtual/latin1.tcl",
            "wrong # args: should be \"source ?-encoding encoding? fileName\"",
        ),
        (
            "source -encoding utf-8",
            "bad option \"-encoding\": must be -nopkg",
        ),
        (
            "source -enc utf-8 /virtual/latin1.tcl",
            "bad option \"-enc\": must be -encoding",
        ),
    ] {
        let refused = eval(&mut vm, form);
        assert_eq!(refused.code, tcl_runtime_api::Code::Error, "{form}");
        assert_eq!(refused.result.to_str().as_ref(), message, "{form}");
    }

    let unknown = eval(&mut vm, "source -encoding klingon /virtual/latin1.tcl");
    assert_eq!(unknown.code, tcl_runtime_api::Code::Error);
    assert_eq!(
        unknown.result.to_str().as_ref(),
        "unknown encoding \"klingon\""
    );
}

/// A single-byte table from C Tcl's catalogue reads a sourced file as pinned
/// tclsh 8.5.19 to 9.1.0 do (#2997): 9.0 leaves cp1252's 0x81 undefined, so
/// strict reading fails there.
#[test]
fn source_reads_a_single_byte_table() {
    crate::install_surfaces();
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
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let mut vm = vm_of_release_on(release, seam::Seam::with_files(files));
        let read = eval(&mut vm, "source -encoding cp1252 /virtual/cp1252.tcl");
        assert_eq!(read.code, tcl_runtime_api::Code::Ok);
        assert_eq!(read.result.to_str().as_ref(), "\u{20ac}\u{160}\u{e9}");
        let ebcdic = eval(&mut vm, "source -encoding ebcdic /virtual/ebcdic.tcl");
        assert_eq!(ebcdic.code, tcl_runtime_api::Code::Ok);
        assert_eq!(ebcdic.result.to_str().as_ref(), "a\u{9c}b");
        let undefined = eval(&mut vm, "source -encoding cp1252 /virtual/undefined.tcl");
        if release < tcl_dialect::TclVersion::V9_0 {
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
    crate::install_surfaces();
    let bytes: &[u8] = b"scan [string index \"\xc3\xa9\" 0] %c";
    let mut nine = vm_on(
        seam::Seam::with_files(&[("/virtual/latin1.tcl", bytes)])
            .system_encoding_is(tcl_platform::SystemEncoding::Iso88591),
    );
    let current = eval(&mut nine, "source /virtual/latin1.tcl");
    assert_eq!(current.code, tcl_runtime_api::Code::Ok);
    assert_eq!(current.result.to_str().as_ref(), "233");

    let mut vm = vm_of_release_on(
        tcl_dialect::TclVersion::V8_6,
        seam::Seam::with_files(&[("/virtual/latin1.tcl", bytes)])
            .system_encoding_is(tcl_platform::SystemEncoding::Iso88591),
    );
    let legacy = eval(&mut vm, "source /virtual/latin1.tcl");
    assert_eq!(legacy.code, tcl_runtime_api::Code::Ok);
    assert_eq!(legacy.result.to_str().as_ref(), "195");
}
/// Source strips the UTF-8 BOM, translates CR/CRLF, and stops before the
/// control-Z marker under both pinned Tcl 8.6.18 and 9.0.5 (#2997).
#[test]
fn source_normalises_before_parsing_and_ignores_bytes_after_eof() {
    crate::install_surfaces();
    let path = "/virtual/source.tcl";
    let bytes = b"\xef\xbb\xbfset title {a\rb\r\nc}\rset title\x1a\xff";
    for release in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
        let mut vm = vm_of_release_on(release, seam::Seam::with_files(&[(path, bytes)]));
        let result = eval(&mut vm, "source -encoding utf-8 /virtual/source.tcl");
        assert_eq!(result.code, tcl_runtime_api::Code::Ok);
        assert_eq!(result.result.to_str().as_ref(), "a\nb\nc");
    }
}
