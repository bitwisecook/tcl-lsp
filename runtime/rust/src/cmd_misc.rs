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

/// Register the misc bootstrap commands.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"encoding", encoding_cmd);
    // init.tcl calls this clock configuration helper during startup. The
    // runtime has no clock configuration state, so the helper is a no-op.
    interp.register_builtin(b"::tcl::unsupported::clock::configure", noop);
    // `tcl::build-info` — build metadata; the tcltest helper (`tcltests.tcl`)
    // queries it for the `debug`/`purify`/`memdebug`/`deprecated` constraints.
    interp.register_builtin(b"::tcl::build-info", build_info_cmd);
    // `pid ?channelId?` — the process id (a channel argument would list the pids
    // of the pipeline behind it, which the WASM runtime has none of).
    interp.register_builtin(b"pid", pid_cmd);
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

/// `pid ?channel?`.
fn pid_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let words: Vec<String> = argv[1..]
        .iter()
        .map(|&word| String::from_utf8_lossy(&obj_bytes(word)).into_owned())
        .collect();
    let children = |name: &str| {
        let channels = interp.channels.borrow();
        channels.config(name.as_bytes()).map(|_| Vec::new())
    };
    let host = interp.host();
    match tcl_cmd_core::channel::process_id(&*host, &words, interp.runtime_version(), children) {
        Ok(id) => {
            interp.set_result_bytes(id.as_bytes());
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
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
/// `dirs` arrives in 8.5, `profiles` and `user` in 9.0, so the table is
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

pub(crate) fn encoding_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"encoding subcommand ?arg ...?");
    }
    let word = obj_bytes(argv[1]);
    let subs = crate::environment::release_subcommands(
        interp.dialect_profile(),
        interp.runtime_version(),
        "encoding",
        ENCODING_SUBS,
    );
    let Some(index) = tcl_cmd_core::ensemble::resolve_subcommand(subs, &word, true) else {
        return {
            let release = interp.runtime_version();
            interp.report_cmd_error(tcl_cmd_core::ensemble::shipped_subcommand_error(
                "encoding", subs, &word, release,
            ))
        };
    };
    match subs[index] {
        b"dirs" if argv.len() > 3 => interp.wrong_args(b"encoding dirs ?dirList?"),
        b"names" if argv.len() > 2 => interp.wrong_args(b"encoding names"),
        b"profiles" if argv.len() > 2 => interp.wrong_args(b"encoding profiles"),
        b"dirs" => {
            let release = interp.runtime_version();
            match tcl_cmd_core::encoding::directories(interp, argv.get(2), release) {
                Ok(dirs) => {
                    interp.set_result(dirs);
                    Code::Ok
                }
                Err(error) => interp.report_cmd_error(error),
            }
        }
        b"system" => match argv {
            [_, _] => {
                interp.set_result_bytes(interp.system_encoding().name().as_bytes());
                Code::Ok
            }
            [_, _, value] => {
                let value = obj_bytes(*value);
                let value = String::from_utf8_lossy(&value);
                match tcl_cmd_core::channel::resolve_system_encoding(
                    interp.runtime_version(),
                    &value,
                ) {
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
        // C declares an empty argument name here.
        b"user" if argv.len() != 2 => interp.wrong_args(b"encoding user "),
        b"profiles" => {
            interp.set_result_bytes(tcl_cmd_core::encoding::PROFILES.as_bytes());
            Code::Ok
        }
        b"user" => {
            let user =
                tcl_cmd_core::encoding::user_encoding(interp.runtime_version(), &*interp.host());
            interp.set_result_bytes(user.name().as_bytes());
            Code::Ok
        }
        b"names" => {
            let names = tcl_cmd_core::encoding::names(interp.runtime_version());
            interp.set_result_bytes(names.as_bytes());
            Code::Ok
        }
        b"convertfrom" => {
            encoding_convert(interp, tcl_cmd_core::encoding::Direction::From, &argv[2..])
        }
        b"convertto" => encoding_convert(interp, tcl_cmd_core::encoding::Direction::To, &argv[2..]),
        other => {
            let release = interp.runtime_version();
            interp.report_cmd_error(tcl_cmd_core::ensemble::shipped_subcommand_error(
                "encoding", subs, other, release,
            ))
        }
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
        Text(tcl_syntax::text::TclText),
        Bytes(Vec<u8>),
    }
    let (result, failure) = match direction {
        encoding::Direction::From => {
            let data = match interp.binary_bytes(args[parsed.data]) {
                Ok(data) => data,
                Err(code) => return code,
            };
            let converted = encoding::convert_text_from(&data, name, version, parsed.profile);
            (Output::Text(converted.value), converted.failure)
        }
        encoding::Direction::To => {
            let text = tcl_syntax::value::ValueOps::as_text(interp, &args[parsed.data]);
            let converted = encoding::convert_text_to(&text, name, version, parsed.profile);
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
        Output::Text(text) => interp.set_result_bytes(text.as_bytes()),
        Output::Bytes(bytes) => interp.set_result_byte_array(&bytes),
    }
    Code::Ok
}

#[cfg(test)]
mod tests {
    use crate::interp::{Code, Interp};

    /// `encoding` is a `TclMakeEnsemble` command, so its
    /// exact-then-unique-prefix scan and its miss sentence belong to
    /// `tcl_cmd_core::ensemble` rather than an exact match with the sentence
    /// spelled out by hand.
    ///
    /// tclsh 8.6.16 / 9.0.4 (the verdicts, not the shortened list):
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
        let names = tcl_cmd_core::encoding::names(i.runtime_version());
        assert_eq!(i.result_bytes(), names.as_bytes());
        assert!(names.starts_with("utf-8 unicode ascii iso8859-1 cesu-8 "));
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
