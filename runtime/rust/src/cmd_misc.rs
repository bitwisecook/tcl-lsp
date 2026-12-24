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

//! Small host/misc commands needed to bootstrap the real library.
//!
//! `encoding` keeps UTF-8 as the internal string representation while its
//! mutable `system` value seeds new channel conversions. `dirs` is a no-op
//! store because this runtime does not load encoding files. C ref
//! `tclEncoding.c`.

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// Register `encoding`, alone, so a restored stock family reinstalls it.
pub(crate) fn install_encoding(interp: &mut Interp) {
    interp.register_stock_builtin(b"encoding", encoding_cmd);
}

/// Register the misc bootstrap commands.
pub fn install(interp: &mut Interp) {
    install_encoding(interp);
    // init.tcl calls this clock configuration helper during startup. The
    // runtime has no clock configuration state, so the helper is a no-op.
    interp.register_stock_builtin(b"::tcl::unsupported::clock::configure", noop);
    // `tcl::build-info` — build metadata; the tcltest helper (`tcltests.tcl`)
    // queries it for the `debug`/`purify`/`memdebug`/`deprecated` constraints.
    interp.register_stock_builtin(b"::tcl::build-info", build_info_cmd);
    // `pid ?channelId?` — the process id (a channel argument would list the pids
    // of the pipeline behind it, which the WASM runtime has none of).
    interp.register_stock_builtin(b"pid", pid_cmd);
    // Commands with a registry spec but no portable WASM backing: report an
    // explicit "not supported under the WASM runtime" error rather than the
    // generic `invalid command name` an unregistered command yields.
    // Each needs an OS process, sockets, native loading, or the
    // event loop, none of which the single-threaded WASM tier provides.
    for name in [
        b"exec".as_slice(),
        b"socket",
        b"load",
        b"fileevent",
        b"fcopy",
    ] {
        interp.register_unsupported(name, unsupported_cmd);
    }
}

/// `pid ?channelId?` — the current process id, or the empty list for a channel
/// argument (the WASM tier runs no external pipelines).
fn pid_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match argv.len() {
        1 => {
            interp.set_result_bytes(std::process::id().to_string().as_bytes());
            Code::Ok
        }
        2 => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        _ => interp.wrong_args(b"pid ?channel?"),
    }
}

/// A command that is genuinely not portable to the single-threaded WASM runtime
/// (external process, socket, native load, or event loop). A clear error keeps
/// it distinct from an unimplemented or mistyped command.
fn unsupported_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = obj_bytes(argv[0]);
    let mut m = b"\"".to_vec();
    m.extend_from_slice(&name);
    m.extend_from_slice(b"\" is not supported under the WASM runtime");
    interp.set_error(&m)
}

/// `tcl::build-info ?option?` — mirrors C's `BuildInfoObjCmd` (`tclBasic.c`):
/// no arg → the full string; `patchlevel` → up to `+`; `version` → up to the
/// second `.`; `commit` → the `+`..`.` segment; any other identifier → its
/// `name-value` suffix value, or boolean 1/0 for its presence.
///
/// The string is composed from the *pinned* release rather than a constant,
/// and both the composition and the field split live in `tcl_dialect`, so
/// this cannot answer differently from `tcl-vm` for the same pin (ledger
/// row B4).
fn build_info_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 2 {
        return interp.wrong_args(b"tcl::build-info ?option?");
    }
    let data = crate::version::build_info(interp.runtime_version());
    if argv.len() < 2 {
        interp.set_result_bytes(data.as_bytes());
        return Code::Ok;
    }
    // A non-UTF-8 option word cannot name a build field; the ordinary
    // "no such suffix word" answer covers it, exactly as a mistyped one.
    let option = obj_bytes(argv[1]);
    let result = match core::str::from_utf8(&option) {
        Ok(option) => tcl_dialect::build_info::query(&data, option),
        Err(_) => "0",
    };
    interp.set_result_bytes(result.as_bytes());
    Code::Ok
}

/// A no-op command (returns the empty string) — a placeholder for a C subsystem
/// hook the bootstrap invokes but doesn't depend on the result of.
fn noop(interp: &mut Interp, _argv: &[*mut TclObj]) -> Code {
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `encoding`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it.
/// `dirs` arrives in 8.5 and `profiles` and `user` in 9.0, so the table is
/// filtered to the emulated release before the scan.
const ENCODING_SUBS: &[&[u8]] = &[
    b"convertfrom",
    b"convertto",
    b"dirs",
    b"names",
    b"profiles",
    b"system",
    b"user",
];

fn encoding_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    use crate::interp::{
        native_arguments::OriginalArguments, native_operation_currency::NativeOperationScope,
    };
    let operation = match NativeOperationScope::enter(interp) {
        Ok(operation) => operation,
        Err(error) => {
            return interp.report_cmd_error(tcl_cmd_core::CmdError::from_execution_refusal(error));
        }
    };
    let arguments = match OriginalArguments::enter(interp, argv) {
        Ok(arguments) => arguments,
        Err(error) => return interp.report_cmd_error(error),
    };
    let reached = encoding_in_scope(interp, argv, &arguments);
    let reached = arguments.finish(reached);
    drop(arguments);
    if operation.currency().ensure_current_or_refuse().is_err() {
        return Code::Error;
    }
    reached
}

fn encoding_in_scope(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    arguments: &crate::interp::native_arguments::OriginalArguments,
) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"encoding subcommand ?arg ...?");
    }
    let word = match arguments.bytes(1) {
        Ok(bytes) => bytes,
        Err(error) => return interp.report_cmd_error(error),
    };
    let subs = crate::environment::release_subcommands(
        interp.native_ensemble_profile_name(),
        "encoding",
        ENCODING_SUBS,
    );
    // `encoding` became an ensemble in 8.6; before it, `Tcl_EncodingObjCmd`
    // reads its option with `Tcl_GetIndexFromObj` (`bad option "d": ...`).
    let index = if interp.runtime_version() < tcl_dialect::TclVersion::V8_6 {
        match interp.native_static_option_index(argv[1], subs, false, "option") {
            Ok(index) => index,
            Err(error) => return interp.report_cmd_error(error),
        }
    } else {
        let Some(index) = tcl_cmd_core::ensemble::resolve_subcommand(subs, &word, true) else {
            return interp.set_error(&tcl_cmd_core::ensemble::unknown_subcommand_message(
                subs,
                &word,
                true,
                b"::tcl::encoding",
            ));
        };
        index
    };
    match subs[index] {
        // `encoding dirs ?list?` — we don't search encoding files; accept + ignore.
        b"dirs" => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        b"system" => match argv {
            [_, _] => {
                interp.set_result_bytes(interp.system_encoding().as_str().as_bytes());
                Code::Ok
            }
            [_, _, _value] => {
                let Some(protocol) = interp
                    .native_invocation_dialect()
                    .native_encoding_name_protocol()
                else {
                    return interp.report_cmd_error(
                        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "original encoding system protocol",
                        )
                        .into(),
                    );
                };
                let bytes = match arguments.bytes(2) {
                    Ok(bytes) => bytes,
                    Err(error) => return interp.report_cmd_error(error),
                };
                let default = interp.default_system_encoding();
                let encoding = crate::interp::native_encoding_source::lookup(
                    interp,
                    arguments,
                    2,
                    protocol,
                    tcl_cmd_core::encoding::NativeEncodingNamePurpose::System(default),
                    &bytes,
                )
                .and_then(|encoding| {
                    encoding.system_encoding().ok_or_else(|| {
                        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "system encoding representation",
                        )
                        .into()
                    })
                });
                match encoding {
                    Ok(encoding) => {
                        interp.set_system_encoding(encoding);
                        interp.set_result_bytes(b"");
                        Code::Ok
                    }
                    Err(error) => interp.report_cmd_error(error),
                }
            }
            _ => interp.wrong_args(b"encoding system ?encoding?"),
        },
        b"names" if argv.len() != 2 => interp.wrong_args(b"encoding names"),
        b"names" => {
            let names = tcl_cmd_core::encoding::names(interp.runtime_version());
            interp.set_result_bytes(names.as_bytes());
            Code::Ok
        }
        // TIP 656's profiles, as `EncodingProfilesObjCmd` lists them.
        b"profiles" => match argv {
            [_, _] => {
                interp.set_result_bytes(b"replace strict tcl8");
                Code::Ok
            }
            _ => interp.wrong_args(b"encoding profiles"),
        },
        // Away from Windows the user encoding is the system encoding.
        b"user" => match argv {
            [_, _] => {
                interp.set_result_bytes(interp.system_encoding().as_str().as_bytes());
                Code::Ok
            }
            _ => interp.set_error(b"wrong # args: should be \"encoding user \""),
        },
        b"convertto" => {
            // naming.encoding.original-utf8-convertto-object-storage
            // docs/design/analysis/name-resolution-proofs/encoding-original-utf8-convertto-object-storage.md
            let data = match argv {
                [_, _, data] if interp.system_encoding() == tcl_platform::SystemEncoding::Utf8 => {
                    *data
                }
                [_, _, encoding, data] => {
                    let encoding = match interp.native_object_string_bytes(*encoding) {
                        Ok(bytes) => bytes,
                        Err(error) => return interp.report_cmd_error(error.into()),
                    };
                    if encoding.as_ref() != b"utf-8" {
                        // Another target converts through the shared owner.
                        return encoding_convert(
                            interp,
                            tcl_cmd_core::encoding::Direction::To,
                            &argv[2..],
                        );
                    }
                    *data
                }
                // The system target, `-profile`/`-failindex` and the usage
                // error follow the shared grammar and conversions.
                _ => {
                    return encoding_convert(
                        interp,
                        tcl_cmd_core::encoding::Direction::To,
                        &argv[2..],
                    );
                }
            };
            match tcl_cmd_core::encoding::convert_to_utf8(interp, &data) {
                Ok(result) => {
                    interp.set_result(result);
                    Code::Ok
                }
                Err(error) => interp.report_cmd_error(error),
            }
        }
        b"convertfrom" => {
            encoding_convert(interp, tcl_cmd_core::encoding::Direction::From, &argv[2..])
        }
        other => interp.set_error(&tcl_cmd_core::ensemble::unknown_subcommand_message(
            subs,
            other,
            true,
            b"::tcl::encoding",
        )),
    }
}

/// `encoding convertfrom|convertto ?options? ?encoding? data`, converted by
/// `tcl_cmd_core::encoding`.
fn encoding_convert(
    interp: &mut Interp,
    direction: tcl_cmd_core::encoding::Direction,
    args: &[*mut TclObj],
) -> Code {
    use tcl_cmd_core::encoding;
    let version = interp.runtime_version();
    let words: Vec<String> = args
        .iter()
        .map(|&arg| String::from_utf8_lossy(&obj_bytes(arg)).into_owned())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let parsed = match encoding::parse_convert_args(version, direction, &words) {
        Ok(parsed) => parsed,
        Err(error) => return interp.report_cmd_error(error),
    };
    let name = parsed.encoding.unwrap_or_else(|| interp.system_encoding());
    // The result is set only after `-failindex` is written, as C does.
    enum Output {
        Text(String),
        Bytes(Vec<u8>),
    }
    let (result, failure) = match direction {
        encoding::Direction::From => {
            let data = match interp.binary_bytes(args[parsed.data]) {
                Ok(data) => data,
                Err(code) => return code,
            };
            let converted = encoding::convert_from(&data, name, version, parsed.profile);
            (Output::Text(converted.value), converted.failure)
        }
        encoding::Direction::To => {
            let converted = encoding::convert_to(words[parsed.data], name, version, parsed.profile);
            (Output::Bytes(converted.value), converted.failure)
        }
    };
    match (parsed.fail_var, failure) {
        (None, Some(failure)) => return interp.report_cmd_error(failure.error),
        (None, None) => {}
        (Some(var), failure) => {
            let index = failure.map_or(-1, |failure| {
                i64::try_from(failure.index).unwrap_or(i64::MAX)
            });
            let var = obj_bytes(args[var]);
            let (base, elem) = crate::frame::split_array_ref(&var);
            let o = crate::obj::new_wide_int_obj(index);
            let stored = match &elem {
                Some(key) => interp.var_set_elem(&base, key, o),
                None => interp.var_set(&base, o),
            };
            if let Err(e) = stored {
                crate::interp::drop_fresh(o);
                return crate::builtins::var_error(interp, &var, e);
            }
        }
    }
    match result {
        Output::Text(text) => {
            let value = interp.new_host_text(&text);
            interp.set_result(value);
            Code::Ok
        }
        Output::Bytes(bytes) => interp.set_result_byte_array(&bytes),
    }
}

#[cfg(test)]
mod tests {
    use crate::interp::{Code, Interp};

    /// `encoding` is a `TclMakeEnsemble` command, so its
    /// exact-then-unique-prefix scan and its miss sentence belong to
    /// `tcl_cmd_core::ensemble` rather than an exact match with the sentence
    /// spelled out by hand. The default interpreter emulates 9.0.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   encoding s  -> the system encoding
    ///   encoding c  -> unknown or ambiguous subcommand "c": must be …
    ///                  (convertfrom/convertto)
    ///   encoding {} -> unknown or ambiguous subcommand "": must be …
    #[test]
    fn encoding_ensemble_resolves_like_tclsh() {
        const MUST: &str = "must be convertfrom, convertto, dirs, names, profiles, system, or user";
        let mut i = Interp::new();
        // The default system encoding is locale-dependent; pin it so the prefix
        // lookup is what is measured.
        assert_eq!(i.eval_str(b"encoding system utf-8"), Code::Ok);
        assert_eq!(i.eval_str(b"encoding s"), Code::Ok);
        assert_eq!(i.result_bytes(), b"utf-8");
        assert_eq!(i.eval_str(b"encoding c"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"c\": {MUST}").as_bytes()
        );
        assert_eq!(i.eval_str(b"encoding {}"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"\": {MUST}").as_bytes()
        );
        // A unique prefix resolves.
        assert_eq!(i.eval_str(b"encoding na"), Code::Ok);
        assert!(i
            .result_bytes()
            .starts_with(b"utf-8 unicode ascii iso8859-1 "));
    }

    /// `encoding profiles` and `encoding user` exist from 9.0 only.
    ///
    /// tclsh 8.6.18 / 9.0.4 / 9.1.0:
    ///   encoding profiles          -> replace strict tcl8 (9.x), unknown subcommand (8.6)
    ///   encoding profiles x        -> wrong # args: should be "encoding profiles"
    ///   encoding user x            -> wrong # args: should be "encoding user "
    #[test]
    fn encoding_profiles_and_user_exist_from_9_0() {
        for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let mut interp = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(engine),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            if engine == "tcl8.6" {
                for script in [&b"encoding profiles"[..], b"encoding user"] {
                    assert_eq!(interp.eval_str(script), Code::Error, "{engine}");
                    assert!(
                        interp
                            .result_bytes()
                            .starts_with(b"unknown or ambiguous subcommand"),
                        "{engine}"
                    );
                }
                continue;
            }
            assert_eq!(interp.eval_str(b"encoding profiles"), Code::Ok, "{engine}");
            assert_eq!(interp.result_bytes(), b"replace strict tcl8", "{engine}");
            assert_eq!(
                interp.eval_str(b"encoding system utf-8"),
                Code::Ok,
                "{engine}"
            );
            assert_eq!(interp.eval_str(b"encoding user"), Code::Ok, "{engine}");
            assert_eq!(interp.result_bytes(), b"utf-8", "{engine}");
            assert_eq!(
                interp.eval_str(b"encoding profiles x"),
                Code::Error,
                "{engine}"
            );
            assert_eq!(
                interp.result_bytes(),
                b"wrong # args: should be \"encoding profiles\"",
                "{engine}"
            );
            assert_eq!(interp.eval_str(b"encoding user x"), Code::Error, "{engine}");
            assert_eq!(
                interp.result_bytes(),
                b"wrong # args: should be \"encoding user \"",
                "{engine}"
            );
            assert_eq!(interp.eval_str(b"encoding bogus"), Code::Error, "{engine}");
            assert!(
                interp.result_bytes().ends_with(
                    b"must be convertfrom, convertto, dirs, names, profiles, system, or user"
                ),
                "{engine}"
            );
        }
    }

    /// `encoding convertfrom` decodes: a byte array's raw bytes, and a string
    /// as the bytes its characters stand for. The second script is the
    /// report's (tclsh 8.4.20 / 8.6.18 / 9.0.4: `4 240` / `2` / `1 119070`).
    #[test]
    fn encoding_convertfrom_decodes_per_release() {
        use tcl_dialect::TclVersion;
        let decode = b"set h [encoding convertfrom utf-8 \"\\xf0\\x9d\\x84\\x9e\"]";
        for (version, expected) in [
            (TclVersion::V8_4, "4 240"),
            (TclVersion::V8_6, "2"),
            (TclVersion::V9_0, "1 119070"),
        ] {
            let mut i = Interp::new();
            i.set_runtime_version(version);
            assert_eq!(
                i.eval_str(b"scan [encoding convertfrom utf-8 [binary format H* e282ac]] %c"),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"8364");
            assert_eq!(i.eval_str(decode), Code::Ok);
            let probe: &[u8] = if version == TclVersion::V8_6 {
                b"string length $h"
            } else {
                b"list [string length $h] [scan [string index $h 0] %c]"
            };
            assert_eq!(i.eval_str(probe), Code::Ok);
            assert_eq!(i.result_bytes(), expected.as_bytes(), "Tcl {version:?}");
        }
        let mut i = Interp::new();
        i.set_runtime_version(TclVersion::V9_0);
        assert_eq!(
            i.eval_str(b"encoding convertfrom -failindex at utf-8 [binary format H* 41ff]"),
            Code::Ok
        );
        assert_eq!(i.result_bytes(), b"A");
        assert_eq!(i.eval_str(b"set at"), Code::Ok);
        assert_eq!(i.result_bytes(), b"1");
        assert_eq!(i.eval_str(b"encoding convertfrom utf-8 \\xff"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"unexpected byte sequence starting at index 0: '\\xFF'"
        );
    }

    /// `clock` is an ensemble too, resolved by unambiguous prefix, so
    /// `clock se` resolves to `clock seconds`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   clock se -> the seconds count
    ///   clock m  -> unknown or ambiguous subcommand "m": must be add, clicks,
    ///               format, microseconds, milliseconds, scan, or seconds
    ///   clock {} -> unknown or ambiguous subcommand "": must be <same>
    #[test]
    fn clock_ensemble_resolves_like_tclsh() {
        const MUST: &str = "must be add, clicks, format, microseconds, milliseconds, scan, \
                            or seconds";
        let mut i = Interp::new();
        assert_eq!(i.eval_str(b"clock se"), Code::Ok);
        assert_eq!(i.eval_str(b"clock m"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"m\": {MUST}").as_bytes()
        );
        assert_eq!(i.eval_str(b"clock {}"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"\": {MUST}").as_bytes()
        );
    }
}

#[cfg(test)]
mod native_encoding_tests;
