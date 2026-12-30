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

//! The pure iRules functions in the simulator, observed through a
//! `LiveSession`'s registered commands.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use tcl_runtime_api::{Completion, NativeExecutionError};
use tcl_vm::{Code, NativeCommand, Value, Vm};

use crate::support::install_surfaces;

use std::fmt::Write as _;

use tcl_dialect::{DialectProfile, TclVersion};
use tcl_registry::CommandRegistry;
use tcl_registry::value_transfer::{
    Budget, EvalAnswer, ExactValueOrUnavailable, LiteralInputs, resolve_semantics,
};
use tcl_syntax::list::{join_list, list_element};

use tcl_irule_test::LiveSession;

/// How a vector's answer reads: text, or bytes written as hex.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    Text,
    Hex,
}

/// The published vectors: each call's words, what the reference gives
/// (`clouddocs.f5.com/api/irules/<command>.html`, or the standard it
/// names — RFC 4648 § 10, the CRC catalogue's `CRC-32` check, RFC 1321
/// § A.5, FIPS 180's examples), and how it reads.
const VECTORS: &[(&str, &[&str], &str, Reads)] = &[
    ("b64encode", &[""], "", Reads::Text),
    ("b64encode", &["f"], "Zg==", Reads::Text),
    ("b64encode", &["fo"], "Zm8=", Reads::Text),
    ("b64encode", &["foo"], "Zm9v", Reads::Text),
    ("b64encode", &["foob"], "Zm9vYg==", Reads::Text),
    ("b64encode", &["fooba"], "Zm9vYmE=", Reads::Text),
    ("b64encode", &["foobar"], "Zm9vYmFy", Reads::Text),
    ("b64encode", &["abc"], "YWJj", Reads::Text),
    ("b64decode", &["Zm9vYmFy"], "foobar", Reads::Text),
    ("b64decode", &["Zm9vYg=="], "foob", Reads::Text),
    ("b64decode", &["Zg=="], "f", Reads::Text),
    ("crc32", &["123456789"], "-873187034", Reads::Text),
    ("crc32", &["abc"], "891568578", Reads::Text),
    ("crc32", &[""], "0", Reads::Text),
    ("md5", &[""], "d41d8cd98f00b204e9800998ecf8427e", Reads::Hex),
    (
        "md5",
        &["a"],
        "0cc175b9c0f1b6a831c399e269772661",
        Reads::Hex,
    ),
    (
        "md5",
        &["abc"],
        "900150983cd24fb0d6963f7d28e17f72",
        Reads::Hex,
    ),
    (
        "md5",
        &["message digest"],
        "f96b697d7cb7938d525a2f31aaf161d0",
        Reads::Hex,
    ),
    (
        "sha1",
        &["abc"],
        "a9993e364706816aba3e25717850c26c9cd0d89d",
        Reads::Hex,
    ),
    (
        "sha1",
        &["abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"],
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
        Reads::Hex,
    ),
    (
        "sha256",
        &["abc"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        Reads::Hex,
    ),
    (
        "sha384",
        &["abc"],
        "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed\
         8086072ba1e7cc2358baeca134c825a7",
        Reads::Hex,
    ),
    (
        "sha512",
        &["abc"],
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
         2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        Reads::Hex,
    ),
    (
        "findstr",
        &["<sip:+12065551234@sip.example.com>", "@", "1", ">"],
        "sip.example.com",
        Reads::Text,
    ),
    (
        "findstr",
        &["aaa123456xxyz", "aaa", "3", "xyz"],
        "123456x",
        Reads::Text,
    ),
    (
        "findstr",
        &[
            "<meta HTTP-EQUIV=\"REFRESH\" CONTENT=\"0; URL=https://host.domain.com/path/file.ext?...&var=val\">",
            "URL=",
            "4",
            "\">",
        ],
        "https://host.domain.com/path/file.ext?...&var=val",
        Reads::Text,
    ),
    (
        "substr",
        &["abcdefghijklm", "2", "x"],
        "cdefghijklm",
        Reads::Text,
    ),
    ("substr", &["abcdefghijklm", "2", "gh"], "cdef", Reads::Text),
    ("substr", &["abcdefghijklm", "2", "4"], "cdef", Reads::Text),
    (
        "substr",
        &["abcdefghijklm", "2", "20"],
        "cdefghijklm",
        Reads::Text,
    ),
    (
        "getfield",
        &["www.example.com:8080", ":", "1"],
        "www.example.com",
        Reads::Text,
    ),
    (
        "getfield",
        &["www.example.com:8080", ":", "2"],
        "8080",
        Reads::Text,
    ),
    (
        "getfield",
        &["sub.domain.com", ".domain.com", "1"],
        "sub",
        Reads::Text,
    ),
    (
        "domain",
        &["www.sub.my.domain.com", "1"],
        "com",
        Reads::Text,
    ),
    (
        "domain",
        &["www.sub.my.domain.com", "2"],
        "domain.com",
        Reads::Text,
    ),
    (
        "domain",
        &["www.sub.my.domain.com", "3"],
        "my.domain.com",
        Reads::Text,
    ),
    (
        "domain",
        &["www.sub.my.domain.com", "4"],
        "sub.my.domain.com",
        Reads::Text,
    ),
    (
        "URI::basename",
        &["/main/index.jsp?user=test&login=check"],
        "index.jsp",
        Reads::Text,
    ),
    (
        "URI::path",
        &["/path/to/file.ext?param=value"],
        "/path/to/",
        Reads::Text,
    ),
    (
        "URI::path",
        &["/path/to/file.ext?param=value", "depth"],
        "2",
        Reads::Text,
    ),
    (
        "URI::path",
        &["/path/to/file.ext?param=value", "1"],
        "/path/to/",
        Reads::Text,
    ),
    (
        "URI::path",
        &["/path/to/file.ext?param=value", "2"],
        "/to/",
        Reads::Text,
    ),
    (
        "URI::path",
        &["/path/to/file.ext?param=value", "1", "3"],
        "/path/to/",
        Reads::Text,
    ),
    (
        "URI::query",
        &["/path/to/file.ext?param1=value1&param2=value2"],
        "param1=value1&param2=value2",
        Reads::Text,
    ),
    (
        "URI::query",
        &["/path/to/file.ext?param1=value1&param2=value2", "param2"],
        "value2",
        Reads::Text,
    ),
    (
        "URI::query",
        &["?param1=val1&param2=val2", "param1"],
        "val1",
        Reads::Text,
    ),
    (
        "URI::query",
        &["param1=val1&param2=val2", "param1"],
        "",
        Reads::Text,
    ),
    (
        "URI::host",
        &["http://example.com/file.ext"],
        "example.com",
        Reads::Text,
    ),
    (
        "URI::host",
        &["http://example.com:80/file.ext"],
        "example.com",
        Reads::Text,
    ),
    (
        "URI::host",
        &["https://example.com:443/file.ext"],
        "example.com",
        Reads::Text,
    ),
    ("URI::host", &["/example.com"], "", Reads::Text),
    (
        "URI::host",
        &["/uri?url=http://example.com/uri"],
        "",
        Reads::Text,
    ),
    (
        "URI::port",
        &["http://example.com/file.ext"],
        "80",
        Reads::Text,
    ),
    (
        "URI::port",
        &["https://example.com:443/file.ext"],
        "443",
        Reads::Text,
    ),
    (
        "URI::port",
        &["https://example.com:8443/file.ext"],
        "8443",
        Reads::Text,
    ),
    (
        "URI::port",
        &["ftp://example.com/file.ext"],
        "21",
        Reads::Text,
    ),
    (
        "URI::port",
        &["sip://example.com/file.ext"],
        "5060",
        Reads::Text,
    ),
    ("URI::port", &["/example.com"], "80", Reads::Text),
    (
        "URI::port",
        &["/uri?url=http://example.com/uri"],
        "80",
        Reads::Text,
    ),
    ("URI::protocol", &["http://test.com"], "http", Reads::Text),
    ("URI::protocol", &["https://test.com"], "https", Reads::Text),
    (
        "URI::protocol",
        &["myproto://test.com"],
        "myproto",
        Reads::Text,
    ),
    ("URI::protocol", &["/test.com"], "", Reads::Text),
    (
        "URI::protocol",
        &["/uri?url=http://test.example.com/uri"],
        "",
        Reads::Text,
    ),
    (
        "URI::decode",
        &[
            "parameter=my%20URL%20encoded%20parameter%20value%20with%20metacharacters%20(%26*%40%23%5b%5d)",
        ],
        "parameter=my URL encoded parameter value with metacharacters (&*@#[])",
        Reads::Text,
    ),
    (
        "URI::encode",
        &["my URL encoded parameter value with metacharacters (&*@#)"],
        "my%20URL%20encoded%20parameter%20value%20with%20metacharacters%20(%26*%40%23)",
        Reads::Text,
    ),
    (
        "URI::compare",
        &["/dir1/somepath", "/dir1/somepath"],
        "1",
        Reads::Text,
    ),
    (
        "URI::compare",
        &["/dir1/somepath", "/dir1/otherpath"],
        "0",
        Reads::Text,
    ),
    (
        "IP::addr",
        &["10.42.2.0/24", "equals", "10.42.2.1"],
        "1",
        Reads::Text,
    ),
    (
        "IP::addr",
        &["10.42.2.2", "equals", "10.42.2.0/24"],
        "1",
        Reads::Text,
    ),
    (
        "IP::addr",
        &["10.42.2.2", "equals", "10.42.3.2"],
        "0",
        Reads::Text,
    ),
];

/// Calls outside what the reference states: the route declines each,
/// and the simulator answers with the generated stub's empty string.
const UNMODELLED: &[(&str, &[&str])] = &[
    // TMM raises `conversion error`, which the reference does not word.
    ("b64decode", &["\\a b c d"]),
    // "this does not really work" in 11.5.4 and 11.6.0.
    ("substr", &["abcdefghijklm", "2", "0"]),
    // A scheme the reference lists no default port for.
    ("URI::port", &["myproto://example.com/file.ext"]),
    ("getfield", &["a:b", ":", "3"]),
    ("URI::path", &["/path/to/file.ext", "0"]),
    ("IP::addr", &["10.0.0.01", "equals", "10.0.0.1"]),
];

fn lib_dir() -> PathBuf {
    install_surfaces();
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tcl-irule-test/tcl")
        .canonicalize()
        .expect("orchestrator tcl dir")
}

/// The command address the session registers a pure function under, and the
/// mock name its stub table is keyed by.
fn publication(command: &str) -> (String, String) {
    let publication = tcl_registry::simulator_mock_name::SimulatorMockName::for_label(command)
        .expect("a published pure function");
    (
        publication.command_address(),
        publication.suffix().to_owned(),
    )
}

/// The registry's route for the call under the iRules profile: its
/// answer's text, or `None` when it declines.
fn route(reg: &CommandRegistry, command: &str, words: &[&str]) -> Option<String> {
    let spec = reg.get(command).expect(command);
    let resolved = resolve_semantics(spec, None, None);
    let semantics = resolved.semantics().expect("a declared route");
    let inputs = LiteralInputs::new(command, None, words, Some(DialectProfile::irules()));
    match semantics.evaluate(&inputs, &mut Budget::evaluation()) {
        EvalAnswer::Evaluated(outcome) => match outcome.result {
            ExactValueOrUnavailable::Exact(value) => {
                Some(String::from_utf8(value.bytes).expect("text"))
            }
            ExactValueOrUnavailable::Unavailable(_) => None,
        },
        EvalAnswer::Pending | EvalAnswer::Declined(_) => None,
    }
}

/// Bytes held as characters U+0000 to U+00FF, written as hex.
fn hex(text: &str) -> String {
    text.chars().fold(String::new(), |mut hex, c| {
        let _ = write!(hex, "{:02x}", u32::from(c));
        hex
    })
}

fn call_script(command: &str, words: &[&str]) -> String {
    let mut call = vec![command.to_owned()];
    call.extend(words.iter().map(|word| (*word).to_owned()));
    join_list(&call)
}

/// The iRules pure functions over their shared cores
/// (`tcl_cmd_core::irules`): the simulator's host command and the
/// registry's direct route give one answer, the reference's, for every
/// published vector; outside the reference the route declines and the
/// simulator keeps the generated stub; and the two Tcl-expressible ones
/// match `tclsh` — `b64encode` as `binary encode base64`, `crc32` as `zlib
/// crc32` masked to 32 bits (8.6 on, where Tcl has both).
#[test]
fn irules_pure_functions_match_the_simulator_and_the_oracle() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    let profile = DialectProfile::irules();
    let mut reg = CommandRegistry::build_default();
    for &layer in profile.base_layers {
        reg.load_surface(layer);
    }
    let mut covered: Vec<&str> = Vec::new();
    for &(command, words, want, reads) in VECTORS {
        let script = call_script(command, words);
        let simulated = session.eval(&script).expect(&script);
        let routed = route(&reg, command, words)
            .unwrap_or_else(|| panic!("the route declines `{script}`, whose answer is published"));
        assert_eq!(
            simulated, routed,
            "simulator and route differ on `{script}`"
        );
        let seen = match reads {
            Reads::Text => routed,
            Reads::Hex => hex(&routed),
        };
        assert_eq!(seen, want, "`{script}`");
        covered.push(command);
    }
    for command in tcl_cmd_core::irules::COMMANDS {
        assert!(
            covered.contains(command),
            "`{command}` has no published vector"
        );
    }
    for &(command, words) in UNMODELLED {
        let script = call_script(command, words);
        assert_eq!(
            route(&reg, command, words),
            None,
            "`{script}` is unmodelled"
        );
        session.eval("::itest::reset_decisions").expect("reset");
        assert_eq!(session.eval(&script).expect(&script), "", "`{script}`");
    }

    let samples = [
        "",
        "a",
        "abc",
        "123456789",
        "foobar",
        "The quick brown fox jumps over the lazy dog",
        "~!@#$%^&*()_+`-={}|[]\\:\";'<>?,./",
    ];
    let mut compared = 0usize;
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
            continue;
        };
        for sample in samples {
            let script = format!(
                "puts b64=[binary encode base64 {word}]\nputs crc=[zlib crc32 {word}]\n",
                word = list_element(sample)
            );
            let outcome =
                tcl_test_support::run_script(&tclsh.path, script.as_bytes()).expect("tclsh");
            let text = outcome.strict_text().expect("tclsh answers");
            let answer = |prefix: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(prefix))
                    .map(str::to_owned)
            };
            let base64 = route(&reg, "b64encode", &[sample]).expect("b64encode");
            assert_eq!(Some(base64), answer("b64="), "b64encode {sample:?}");
            let crc = route(&reg, "crc32", &[sample]).expect("crc32");
            let unsigned = crc.parse::<i64>().expect("an integer") & 0xffff_ffff;
            assert_eq!(
                Some(unsigned.to_string()),
                answer("crc="),
                "crc32 {sample:?}"
            );
            compared += 1;
        }
    }
    eprintln!("compared {compared} samples against tclsh");
}

#[test]
fn ip_class_mock_matches_the_measured_cidrs() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    let vm = session.vm_mut();
    for (value, expected) in [
        ("192.0.2.53%2", "1"),
        ("198.51.100.53%3", "1"),
        ("2001:db8::53%0", "1"),
        ("192.0.2.53/24", "1"),
        ("192.0.3.53/16", "0"),
    ] {
        let result = vm
            .try_eval_source(&format!(
                "::tmm::_ip_class_match {{192.0.2.0%0/24 {{}} 198.51.100.0%2/24 {{}} 2001:db8::%0/64 {{}}}} {value}",
            ))
            .unwrap();
        assert_eq!(result.code, Code::Ok, "{value}");
        assert_eq!(
            result.result.string_bytes().as_ref(),
            expected.as_bytes(),
            "{value}"
        );
    }
    let result = vm
        .try_eval_source("::tmm::_ip_class_match {} invalid")
        .unwrap();
    assert_eq!(result.code, Code::Error);
}

struct CountStub(Rc<Cell<usize>>);
impl NativeCommand for CountStub {
    fn invoke(&self, _: &mut Vm, _: &[Value]) -> Completion<Value> {
        self.0.set(self.0.get() + 1);
        Completion::new(Code::Ok, Value::string("ACTION"), Value::empty())
    }
}

struct RefuseRead;
impl NativeCommand for RefuseRead {
    fn invoke(&self, vm: &mut Vm, _: &[Value]) -> Completion<Value> {
        vm.set_var("::reached", Value::string("BEFORE")).unwrap();
        vm.refuse_host_command("original stub-table trace refusal".into())
    }
}

/// A session whose generated stub is replaced by a counting native command,
/// and the address, stub-table key and an input `b64decode` does not model.
fn stub_fixture() -> (LiveSession, Rc<Cell<usize>>, String, String) {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    let (address, mock) = publication("b64decode");
    let calls = Rc::new(Cell::new(0));
    let vm = session.vm_mut();
    vm.try_eval_source("set prior BEFORE").unwrap();
    vm.register_native_command("::itest::cmd::_stub", Rc::new(CountStub(Rc::clone(&calls))));
    (session, calls, address, mock)
}

/// TMM raises `conversion error` for this, which the reference does not
/// word, so the core declines it and the simulator falls back to the stub.
const UNMODELLED_INPUT: &str = "{\\a b c d}";

#[test]
fn optional_stub_lookup_preserves_host_failure_before_any_fallback_or_dispatch() {
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let (mut session, calls, address, mock) = stub_fixture();
    let vm = session.vm_mut();
    vm.register_native_command("refuse_read", Rc::new(RefuseRead));
    vm.try_eval_source(&format!(
        "set ::itest::cmd::_stub_actions({mock}) ACTION; trace variable ::itest::cmd::_stub_actions({mock}) r refuse_read"
    ))
    .unwrap();
    let error = vm
        .try_eval_source(&format!(
            "catch {{{address} {UNMODELLED_INPUT}}} captured; set after YES"
        ))
        .unwrap_err();
    let NativeExecutionError::HostCommandRefusal(original) = error else {
        panic!("a reached host table refusal cannot supply a fallback answer");
    };
    assert_eq!(original.reason, "original stub-table trace refusal");
    assert_eq!(calls.get(), 0);
    assert_eq!(
        vm.get_var("prior").unwrap().string_bytes().as_ref(),
        b"BEFORE"
    );
    assert_eq!(
        vm.get_var("reached").unwrap().string_bytes().as_ref(),
        b"BEFORE"
    );
    assert!(vm.get_var("captured").is_none());
    assert!(vm.get_var("after").is_none());
}

#[test]
fn optional_stub_lookup_accepts_only_actual_selected_action_members() {
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let (mut session, calls, address, mock) = stub_fixture();
    let vm = session.vm_mut();
    let call = format!("{address} {UNMODELLED_INPUT}");
    let table = format!("::itest::cmd::_stub_actions({mock})");
    vm.unset_variable(&table).unwrap();
    let absent = vm.try_eval_source(&call).unwrap();
    assert_eq!(absent.code, Code::Ok);
    assert!(absent.result.string_bytes().is_empty());
    assert_eq!(calls.get(), 0);
    vm.write_variable(&table, Value::string("{")).unwrap();
    let malformed = vm.try_eval_source(&call).unwrap();
    assert_eq!(malformed.code, Code::Ok);
    assert!(malformed.result.string_bytes().is_empty());
    assert_eq!(calls.get(), 0);
    vm.write_variable(&table, Value::string("ACTION")).unwrap();
    let selected = vm.try_eval_source(&call).unwrap();
    assert_eq!(selected.result.string_bytes().as_ref(), b"ACTION");
    assert_eq!(calls.get(), 1);
}

#[test]
fn reference_binary_output_retains_counted_payload_and_authored_constructor_origin() {
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    use tcl_native_model::native_string_materialization::LogicalStringProvider;
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    let (address, _) = publication("b64decode");
    let answer = session
        .vm_mut()
        .try_invoke_command(&address, &[Value::string("/wBB")])
        .unwrap();
    assert_eq!(answer.code, Code::Ok);
    assert_eq!(
        answer.result.byte_array_representation().unwrap().as_ref(),
        b"\xff\0A"
    );
    assert!(answer.result.resident_string_bytes().is_none());
    let origin = answer.result.byte_array_origin().unwrap();
    assert_eq!(
        origin.logical_provider(),
        Some(LogicalStringProvider::Tcl84CoreSimulation)
    );
    assert_eq!(
        answer
            .result
            .native_string_bytes(origin.protocol())
            .unwrap()
            .as_ref(),
        b"\xc3\xbf\xc0\x80A"
    );
    assert_eq!(answer.result.byte_array_origin(), Some(origin));
    assert_eq!(
        answer.result.byte_array_representation().unwrap().as_ref(),
        b"\xff\0A"
    );
}

#[test]
fn opaque_reference_input_keeps_typed_host_refusal_outside_guest_catch() {
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    let (address, _) = publication("b64encode");
    let vm = session.vm_mut();
    vm.set_var("opaque", Value::from_string_bytes(b"\xff".as_slice()))
        .unwrap();
    let error = vm
        .try_eval_source(&format!(
            "set before BEFORE; catch {{{address} $opaque}} captured; set after AFTER"
        ))
        .unwrap_err();
    assert!(matches!(
        error,
        NativeExecutionError::ValueAccessRefusal(
            tcl_syntax::raw_string::NativeValueAccessRefusal::Unicode(
                tcl_syntax::raw_string::UnicodeAccessError {
                    valid_up_to: 0,
                    error_len: Some(1)
                }
            )
        )
    ));
    assert_eq!(
        vm.get_var("before")
            .unwrap()
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"BEFORE"
    );
    assert!(vm.get_var("captured").is_none());
    assert!(vm.get_var("after").is_none());
    assert_eq!(
        vm.get_var("opaque")
            .unwrap()
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"\xff"
    );
}

#[test]
fn original_pure_callback_refuses_first_utf8_word_before_later_string_getter() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    let (address, _) = publication("b64encode");
    let values = [
        Value::new_native_string_bytes(b"\xff".as_slice()),
        Value::int(i64::MIN),
    ];
    let counts = values
        .iter()
        .map(Value::native_object_reference_count)
        .collect::<Vec<_>>();
    assert!(values[1].resident_string_bytes().is_none());
    let error = session
        .vm_mut()
        .try_invoke_command(&address, &values)
        .expect_err("strict callback input refuses before Core dispatch");
    assert!(matches!(
        error,
        NativeExecutionError::ValueAccessRefusal(
            tcl_syntax::raw_string::NativeValueAccessRefusal::Unicode(
                tcl_syntax::raw_string::UnicodeAccessError {
                    valid_up_to: 0,
                    error_len: Some(1)
                }
            )
        )
    ));
    assert!(values[1].resident_string_bytes().is_none());
    assert_eq!(
        values
            .iter()
            .map(Value::native_object_reference_count)
            .collect::<Vec<_>>(),
        counts
    );
}

#[test]
fn original_pure_callback_preserves_strict_nul_words_and_actual_argument_roles() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    let (address, _) = publication("b64encode");
    let values = [Value::string("A\0B")];
    let counts = values
        .iter()
        .map(Value::native_object_reference_count)
        .collect::<Vec<_>>();
    let result = session
        .vm_mut()
        .try_invoke_command(&address, &values)
        .unwrap();
    assert_eq!(result.code, Code::Ok);
    assert_eq!(
        result.result.resident_string_bytes().unwrap().as_ref(),
        b"QQBC"
    );
    assert_eq!(
        values
            .iter()
            .map(Value::native_object_reference_count)
            .collect::<Vec<_>>(),
        counts
    );
    assert_eq!(values[0].resident_string_bytes().unwrap().as_ref(), b"A\0B");
}
