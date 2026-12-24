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

//! Filesystem commands — `source`, `file`, `glob`, `pwd`, `cd`.
//!
//! All filesystem and working-directory access goes through the capability host
//! ([`Interp::host`](crate::interp::Interp)) — the [`tcl_platform`]
//! `Filesystem`/`Env` traits — rather than direct `std::fs`/`std::env`. A native
//! build gets the std-backed `NativeHost`; the WASM targets get a restricted
//! host (a no-VFS browser answers `false`/"unsupported"). C refs:
//! `tclIOUtil.c`/`tclFileName.c` (`source`/`glob`), `tclFCmd.c`/`tclFileName.c`
//! (`file`). This groundwork is required to load the real
//! `init.tcl`/`tcltest.tcl`.
//!
//! Path handling is `/`-separated (Tcl's portable convention); fine on Unix /
//! WASI.

use std::borrow::Cow;

use tcl_cmd_core::error::CmdError;
use tcl_cmd_core::path::{self, PathReading};
use tcl_dialect::model::{surface_admits, SurfaceQuery};
use tcl_platform::{Filesystem, HostError};

use crate::interp::{new_string, obj_bytes, Code, Interp};
use crate::list;
use crate::obj::{Owned, TclObj};

/// Register `source`, `file`, `glob`, `pwd`, `cd`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"source", source_cmd);
    interp.register_builtin(b"file", file_cmd);
    interp.register_builtin(b"glob", glob_cmd);
    interp.register_builtin(b"pwd", pwd_cmd);
    interp.register_builtin(b"cd", cd_cmd);
}

fn as_str(b: &[u8]) -> &str {
    core::str::from_utf8(b).unwrap_or("")
}

// source

/// Read and evaluate a file in the current frame. A file read inside a
/// selected package loader is recorded for `package files` before it is
/// decoded, unless Tcl 9's `-nopkg` is given.
fn source_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let words = &argv[1..];
    let version = interp.runtime_version();
    let parsed = match tcl_registry::commands::tcl::parse_source_args(version, words.len(), || {
        obj_bytes(words[0])
    }) {
        Ok(parsed) => parsed,
        Err(error) => return interp.report_cmd_error(error),
    };
    let filename = words[parsed.file];
    let path = obj_bytes(filename);
    // C converts the filename object before opening the file.
    let _ = interp.normalise_filename(filename);
    let path_text = as_str(&path);
    let read = interp
        .host()
        .filesystem()
        .map_or(Err(HostError::NotFound), |fs| fs.read(path_text));
    match read {
        Ok(bytes) => {
            if !parsed.nopkg {
                crate::cmd_package::note_package_file(interp, &path);
            }
            let name = parsed.encoding.map(|at| obj_bytes(words[at]));
            let name = name.as_deref().map(String::from_utf8_lossy);
            let text = match tcl_cmd_core::channel::decode_source_text(
                &bytes,
                path_text,
                version,
                interp.system_encoding(),
                name.as_deref(),
            ) {
                Ok(text) => text,
                Err(error) => return interp.report_cmd_error(error),
            };
            // SAFETY: The command's argv holds the filename through dispatch.
            let filename = unsafe { Owned::retain_live(filename) };
            match text {
                tcl_cmd_core::channel::SourceText::Borrowed(text) => {
                    interp.eval_sourced_utf8(text, filename)
                }
                tcl_cmd_core::channel::SourceText::Converted(text) => match text.as_utf8() {
                    Some(text) => interp.eval_sourced_utf8(text, filename),
                    None => interp.eval_sourced_obj(text.as_bytes(), filename),
                },
            }
        }
        Err(error) => {
            let reason = error.reason();
            let mut message = b"couldn't read file \"".to_vec();
            message.extend_from_slice(&path);
            message.extend_from_slice(b"\": ");
            message.extend_from_slice(reason.as_bytes());
            if let Some(code) = tcl_cmd_core::platform::host_posix_error_code(&error, &reason) {
                interp.error_with_code(&message, code.as_bytes())
            } else {
                interp.set_error(&message)
            }
        }
    }
}

// file

/// Runtime arity declarations (arguments after the `file` subcommand). The
/// command-backing gate parses this table and compares it with the registry;
/// keeping it next to the dispatch table prevents a present-but-partial
/// ensemble from reporting green.
const FILE_RUNTIME_ARITIES: &[(&str, u16, u16)] = &[
    ("atime", 1, 2),
    ("attributes", 1, 65535),
    ("channels", 0, 1),
    ("copy", 2, 65535),
    ("delete", 0, 65535),
    ("dirname", 1, 1),
    ("executable", 1, 1),
    ("exists", 1, 1),
    ("extension", 1, 1),
    ("home", 0, 1),
    ("isdirectory", 1, 1),
    ("isfile", 1, 1),
    ("join", 1, 65535),
    ("link", 1, 2),
    ("lstat", 1, 2),
    ("mkdir", 0, 65535),
    ("mtime", 1, 2),
    ("nativename", 1, 1),
    ("normalize", 1, 1),
    ("owned", 1, 1),
    ("pathtype", 1, 1),
    ("readable", 1, 1),
    ("readlink", 1, 1),
    ("rename", 2, 65535),
    ("rootname", 1, 1),
    ("separator", 0, 1),
    ("size", 1, 1),
    ("split", 1, 1),
    ("stat", 1, 2),
    ("system", 1, 1),
    ("tail", 1, 1),
    ("tempdir", 0, 1),
    ("tempfile", 0, 2),
    ("tildeexpand", 1, 1),
    ("type", 1, 1),
    ("volumes", 0, 0),
    ("writable", 1, 1),
];

pub(crate) fn file_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"file subcommand ?arg ...?");
    }
    let raw = obj_bytes(argv[1]);
    // The registry owns both the ensemble names and their release gates.
    // Resolve against the one gate profile selected for this interpreter so,
    // for example, Tcl 8.6 neither exposes Tcl 9's `tempdir` nor lets it
    // affect abbreviation uniqueness. The ensemble is read off that profile's
    // registry generation and gated on its document authoring mask.
    let profile =
        crate::environment::gate_profile(interp.dialect_profile(), interp.runtime_version());
    let dialect = Some(crate::environment::surface_point(profile));
    let file_spec = crate::environment::store_for_profile(profile)
        .get("file")
        .expect("the Tcl registry contains file");
    let sub = match file_spec.resolve_subcommand_word(as_str(&raw), dialect, None, None) {
        tcl_registry::abbrev::KeywordMatch::Unique(name) => name.as_bytes().to_vec(),
        tcl_registry::abbrev::KeywordMatch::Ambiguous(_)
        | tcl_registry::abbrev::KeywordMatch::Unknown => {
            return file_unknown_subcommand(interp, &raw, file_spec, dialect);
        }
    };
    if let Some((_, min, max)) = FILE_RUNTIME_ARITIES
        .iter()
        .find(|(name, _, _)| *name == as_str(&sub))
    {
        // The registry arities count operands, while these four subcommands
        // accept one leading option.  Consume that option for the generic
        // fidelity guard before comparing the declared operand bounds.
        let option_count = matches!(sub.as_slice(), b"copy" | b"link" | b"rename")
            && argv.get(2).is_some_and(|a| {
                matches!(
                    obj_bytes(*a).as_slice(),
                    b"-force" | b"-hard" | b"-symbolic" | b"--"
                )
            });
        let argc = (argv.len().saturating_sub(2) - usize::from(option_count)) as u16;
        if argc < *min || argc > *max {
            let mut usage = b"file ".to_vec();
            usage.extend_from_slice(&sub);
            usage.extend_from_slice(b" ?arg ...?");
            return interp.wrong_args(&usage);
        }
    }
    let arg = |n: usize| argv.get(n).map(|&a| obj_bytes(a));
    match sub.as_slice() {
        b"atime" => file_time(interp, argv, true),
        b"attributes" => file_attributes(interp, argv),
        b"channels" => file_channels(interp, argv),
        b"copy" => file_copy(interp, argv),
        // The `/`-based path text ops are the shared `tcl_cmd_core::path` core,
        // read as the emulated release reads a leading `//` and a `~`.
        b"dirname" | b"tail" => {
            let name = arg(2).unwrap_or_default();
            let release = interp.runtime_version();
            let host = interp.host();
            let part = path::part_name(&name, release, host.env(), host.filesystem()).map(|part| {
                let reading = PathReading::of_release(release);
                if sub.as_slice() == b"dirname" {
                    path::dirname(&part, reading).into_owned()
                } else {
                    path::tail(&part, reading).into_owned()
                }
            });
            path_result(interp, part)
        }
        b"rootname" => str_result(interp, path::rootname(&arg(2).unwrap_or_default())),
        b"extension" => str_result(interp, path::extension(&arg(2).unwrap_or_default())),
        b"home" => file_home(interp, argv),
        b"join" => {
            let parts: Vec<Vec<u8>> = argv[2..].iter().map(|&a| obj_bytes(a)).collect();
            str_result(interp, &path::join(&parts, reading(interp)))
        }
        b"link" => file_link(interp, argv),
        b"lstat" => file_stat(interp, argv, true),
        b"split" => {
            let name = arg(2).unwrap_or_default();
            let objs: Vec<*mut TclObj> = path::split(&name, reading(interp))
                .iter()
                .map(|element| new_string(element))
                .collect();
            interp.set_result(list::new_list_obj(&objs));
            Code::Ok
        }
        b"normalize" => {
            let release = interp.runtime_version();
            let host = interp.host();
            let normal = path::normalize(
                &arg(2).unwrap_or_default(),
                release,
                host.env(),
                host.filesystem(),
            );
            path_result(interp, normal)
        }
        b"owned" => file_owned(interp, argv),
        b"separator" => str_result(interp, b"/"),
        b"nativename" => {
            let name = arg(2).unwrap_or_default();
            let release = interp.runtime_version();
            let host = interp.host();
            let native = path::translate(&name, release, host.env()).map(Cow::into_owned);
            path_result(interp, native)
        }
        b"exists" => {
            let e = fs_exists(interp, &arg(2).unwrap_or_default());
            bool_result(interp, e)
        }
        b"isdirectory" => {
            let d = fs_meta(interp, &arg(2).unwrap_or_default()).is_some_and(|m| m.is_dir);
            bool_result(interp, d)
        }
        b"isfile" => {
            let f = fs_meta(interp, &arg(2).unwrap_or_default()).is_some_and(|m| m.is_file);
            bool_result(interp, f)
        }
        b"readable" => {
            let e =
                fs_meta(interp, &arg(2).unwrap_or_default()).is_some_and(|m| m.mode & 0o444 != 0);
            bool_result(interp, e)
        }
        b"writable" => {
            let e =
                fs_meta(interp, &arg(2).unwrap_or_default()).is_some_and(|m| m.mode & 0o222 != 0);
            bool_result(interp, e)
        }
        b"executable" => {
            let e = fs_meta(interp, &arg(2).unwrap_or_default()).is_some_and(|m| m.executable);
            bool_result(interp, e)
        }
        b"readlink" => file_readlink(interp, argv),
        b"rename" => file_rename(interp, argv),
        // `file pathtype name` — pure-syntax classification.
        b"pathtype" => {
            let kind = path::path_type(&arg(2).unwrap_or_default(), reading(interp));
            str_result(interp, kind.name().as_bytes())
        }
        b"delete" => file_delete(interp, argv),
        b"mkdir" => {
            for &a in &argv[2..] {
                let p = obj_bytes(a);
                if p.is_empty() {
                    continue;
                }
                let res = interp
                    .host()
                    .filesystem()
                    .map_or(Err(HostError::Unsupported), |fs| {
                        fs.create_dir_all(as_str(&p))
                    });
                if let Err(e) = res {
                    return host_fs_error(interp, b"can't create directory", &p, &e.reason());
                }
            }
            interp.set_result_bytes(b"");
            Code::Ok
        }
        b"mtime" => file_time(interp, argv, false),
        b"size" => {
            let p = arg(2).unwrap_or_default();
            let meta = interp
                .host()
                .filesystem()
                .map_or(Err(HostError::NotFound), |fs| fs.metadata(as_str(&p)));
            match meta {
                Ok(m) => {
                    interp.set_result(crate::obj::new_wide_int_obj(m.len as i64));
                    Code::Ok
                }
                Err(e) => host_fs_error(interp, b"could not read", &p, &e.reason()),
            }
        }
        b"stat" => file_stat(interp, argv, false),
        b"system" => file_system(interp, argv),
        b"tempdir" => file_tempdir(interp, argv),
        b"tempfile" => file_tempfile(interp, argv),
        b"tildeexpand" => file_tildeexpand(interp, argv),
        b"type" => {
            let p = arg(2).unwrap_or_default();
            let meta = interp
                .host()
                .filesystem()
                .map_or(Err(HostError::NotFound), |fs| {
                    fs.symlink_metadata(as_str(&p))
                });
            match meta {
                Ok(m) => str_result(
                    interp,
                    if m.is_symlink {
                        b"link"
                    } else if m.is_dir {
                        b"directory"
                    } else {
                        b"file"
                    },
                ),
                Err(e) => host_fs_error(interp, b"could not read", &p, &e.reason()),
            }
        }
        b"volumes" => file_volumes(interp, argv),
        _ => unreachable!("the registry and runtime file surface are drift-gated"),
    }
}

fn file_unknown_subcommand(
    interp: &mut Interp,
    raw: &[u8],
    spec: &tcl_registry::CommandSpec,
    dialect: Option<SurfaceQuery<'_>>,
) -> Code {
    let visible: Vec<&str> = spec
        .subcommands
        .iter()
        .filter(|sub| {
            sub.surface
                .or(spec.surface)
                .is_none_or(|gate| surface_admits(gate, dialect.as_ref()))
        })
        .map(|sub| sub.name)
        .collect();
    // The join — including the ensemble's comma before `or`, even for two
    // entries — belongs to `tcl_cmd_core::ensemble`, not to this module.
    {
        let release = interp.runtime_version();
        interp.report_cmd_error(tcl_cmd_core::ensemble::shipped_subcommand_error(
            "file", &visible, raw, release,
        ))
    }
}

/// `file delete ?-force? ?--? ?pathname ...?` — delete files / directories.
/// A non-existent path is silently ignored; `-force` removes non-empty
/// directories recursively. Returns the empty string.
fn file_delete(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let mut force = false;
    let mut i = 2;
    while i < argv.len() {
        match obj_bytes(argv[i]).as_slice() {
            b"-force" => force = true,
            b"--" => {
                i += 1;
                break;
            }
            _ => break,
        }
        i += 1;
    }
    for &a in &argv[i..] {
        let p = obj_bytes(a);
        // The host's `remove` already takes its own (non-following)
        // `symlink_metadata` to decide file-vs-recursive-dir, so a symlink to a
        // directory is unlinked rather than recursed — matching the prior
        // inline logic. A missing path yields `NotFound`, which we swallow
        // (`file delete` ignores absent targets).
        let res = interp
            .host()
            .filesystem()
            .map_or(Ok(()), |fs| fs.remove(as_str(&p), force));
        match res {
            Ok(()) | Err(HostError::NotFound) => {}
            Err(e) => return host_fs_error(interp, b"error deleting", &p, &e.reason()),
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// A `file` I/O error in Tcl's shape, with the reason already rendered from a
/// [`HostError`] (the [`Filesystem`](tcl_platform::Filesystem)-routed twin of
/// [`fs_error`], which renders from a `std::io::Error`).
fn host_fs_error(interp: &mut Interp, prefix: &[u8], path: &[u8], reason: &str) -> Code {
    let mut m = prefix.to_vec();
    m.extend_from_slice(b" \"");
    m.extend_from_slice(path);
    m.extend_from_slice(b"\": ");
    m.extend_from_slice(reason.as_bytes());
    interp.set_error(&m)
}

/// Existence via the host filesystem (`false` when the host provides none, e.g.
/// a no-VFS browser — nothing exists where there is no filesystem).
fn fs_exists(interp: &Interp, path: &[u8]) -> bool {
    interp
        .host()
        .filesystem()
        .is_some_and(|fs| fs.exists(as_str(path)))
}

/// Metadata via the host filesystem (`None` when the host provides none, or on
/// any error — callers needing the failure reason call `metadata` directly).
fn fs_meta(interp: &Interp, path: &[u8]) -> Option<tcl_platform::Metadata> {
    interp
        .host()
        .filesystem()
        .and_then(|fs| fs.metadata(as_str(path)).ok())
}

fn str_result(interp: &mut Interp, s: &[u8]) -> Code {
    interp.set_result_bytes(s);
    Code::Ok
}

fn bool_result(interp: &mut Interp, b: bool) -> Code {
    interp.set_result_bytes(if b { b"1" } else { b"0" });
    Code::Ok
}

/// How the emulated release reads a leading `//` and a `~` in a path.
fn reading(interp: &Interp) -> PathReading {
    PathReading::of_release(interp.runtime_version())
}

/// Where `file copy` and `file rename` put `source` in the directory
/// `target`: `target` joined with the source's tail as `file tail` reads it.
fn into_directory(interp: &Interp, target: &[u8], source: &[u8]) -> Result<Vec<u8>, CmdError> {
    let release = interp.runtime_version();
    let reading = PathReading::of_release(release);
    let host = interp.host();
    let part = path::part_name(source, release, host.env(), host.filesystem())?;
    Ok(path::join(&[target, &path::tail(&part, reading)], reading))
}

/// A path the shared core built, or the error it raised.
fn path_result(interp: &mut Interp, path: Result<Vec<u8>, CmdError>) -> Code {
    match path {
        Ok(path) => str_result(interp, &path),
        Err(error) => match error.into_parts() {
            (message, Some(code)) => interp.error_with_code(message.as_bytes(), code.as_bytes()),
            (message, None) => interp.set_error(message.as_bytes()),
        },
    }
}

fn one_path(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Option<Vec<u8>> {
    if argv.len() != 3 {
        interp.wrong_args(usage);
        None
    } else {
        Some(obj_bytes(argv[2]))
    }
}

fn file_time(interp: &mut Interp, argv: &[*mut TclObj], access: bool) -> Code {
    if argv.len() != 3 && argv.len() != 4 {
        return interp.wrong_args(if access {
            b"file atime name ?time?"
        } else {
            b"file mtime name ?time?"
        });
    }
    let path = obj_bytes(argv[2]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    if let Some(value) = argv.get(3) {
        let secs = match crate::typed_value::wide_int(*value) {
            Ok(secs) => secs,
            Err(error) => return interp.report_typed_error(&error),
        };
        return match fs.set_times(
            as_str(&path),
            access.then_some(secs),
            (!access).then_some(secs),
        ) {
            Ok(()) => {
                interp.set_result_bytes(b"");
                Code::Ok
            }
            Err(e) => host_fs_error(interp, b"could not set file time for", &path, &e.reason()),
        };
    }
    match fs.metadata(as_str(&path)) {
        Ok(m) => {
            let value = if access { m.atime_secs } else { m.mtime_secs };
            interp.set_result_bytes(value.to_string().as_bytes());
            Code::Ok
        }
        Err(e) => host_fs_error(interp, b"could not read", &path, &e.reason()),
    }
}

fn file_attributes(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 3 {
        return interp.wrong_args(b"file attributes name ?option? ?value ...?");
    }
    let path = obj_bytes(argv[2]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    let meta = match fs.symlink_metadata(as_str(&path)) {
        Ok(m) => m,
        Err(e) => return host_fs_error(interp, b"could not read", &path, &e.reason()),
    };
    if argv.len() == 3 {
        // The entry's own name: a `~` in it names no home.
        let tail = path::tail(&path, PathReading::Tcl9).into_owned();
        let entries = [
            (b"-group".as_slice(), meta.gid.to_string().into_bytes()),
            (b"-owner".as_slice(), meta.uid.to_string().into_bytes()),
            (
                b"-permissions".as_slice(),
                file_permissions(interp, meta.mode),
            ),
            (
                b"-readonly".as_slice(),
                if meta.mode & 0o222 == 0 {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                },
            ),
            (
                b"-hidden".as_slice(),
                if tail.starts_with(b".") {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                },
            ),
        ];
        let objs: Vec<*mut TclObj> = entries
            .iter()
            .flat_map(|(k, v)| [new_string(k), new_string(v)])
            .collect();
        interp.set_result(list::new_list_obj(&objs));
        return Code::Ok;
    }
    if argv.len() == 4 && obj_bytes(argv[3]) == b"-permissions" {
        interp.set_result_bytes(&file_permissions(interp, meta.mode));
        return Code::Ok;
    }
    interp.set_error(b"bad attribute option")
}

/// Tcl renders Unix `-permissions` as the complete mode word, using the
/// release's own octal spelling (`0NNN` through 8.6, `0oNNN` from 9.0).
fn file_permissions(interp: &Interp, mode: u32) -> Vec<u8> {
    let syntax = interp.runtime_version().number_syntax();
    let prefix = if syntax.has_decimal_prefix() {
        "0o"
    } else {
        "0"
    };
    format!("{prefix}{mode:o}").into_bytes()
}

fn file_channels(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 3 {
        return interp.wrong_args(b"file channels ?pattern?");
    }
    let pattern = argv.get(2).map(|a| obj_bytes(*a));
    let names: Vec<Vec<u8>> = interp
        .channels
        .borrow()
        .names()
        .into_iter()
        .filter(|n| {
            pattern
                .as_ref()
                .is_none_or(|p| tcl_syntax::glob::string_match(as_str(p), as_str(n)))
        })
        .collect();
    let objs: Vec<*mut TclObj> = names.iter().map(|n| new_string(n)).collect();
    interp.set_result(list::new_list_obj(&objs));
    Code::Ok
}

fn file_copy(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let mut force = false;
    let mut i = 2;
    while i < argv.len() {
        match obj_bytes(argv[i]).as_slice() {
            b"-force" => force = true,
            b"--" => {
                i += 1;
                break;
            }
            _ => break,
        }
        i += 1;
    }
    if argv.len() - i < 2 {
        return interp.wrong_args(b"file copy ?-force? ?--? source ?source ...? target");
    }
    let target = obj_bytes(argv[argv.len() - 1]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    let target_is_dir = fs.symlink_metadata(as_str(&target)).is_ok_and(|m| m.is_dir);
    let sources = &argv[i..argv.len() - 1];
    if sources.len() > 1 && !target_is_dir {
        return interp.set_error(b"target must be a directory");
    }
    for &source_obj in sources {
        let source = obj_bytes(source_obj);
        let destination = if target_is_dir {
            match into_directory(interp, &target, &source) {
                Ok(destination) => destination,
                Err(error) => return path_result(interp, Err(error)),
            }
        } else {
            target.clone()
        };
        let recursive = fs.symlink_metadata(as_str(&source)).is_ok_and(|m| m.is_dir);
        if let Err(e) = fs.copy(as_str(&source), as_str(&destination), recursive, force) {
            return host_fs_error(interp, b"error copying", &source, &e.reason());
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

fn file_home(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 3 {
        return interp.wrong_args(b"file home ?user?");
    }
    let user = argv.get(2).map(|&a| obj_bytes(a)).unwrap_or_default();
    let release = interp.runtime_version();
    let host = interp.host();
    let home = path::home_directory(host.env(), &user, release);
    path_result(interp, home)
}

fn file_link(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let mut hard = false;
    let mut i = 2;
    while i < argv.len() {
        match obj_bytes(argv[i]).as_slice() {
            b"-hard" => hard = true,
            b"-symbolic" => hard = false,
            _ => break,
        }
        i += 1;
    }
    let n = argv.len() - i;
    if n == 1 {
        return file_readlink_at(interp, &obj_bytes(argv[i]));
    }
    if n != 2 {
        return interp.wrong_args(b"file link ?-linktype? linkName ?target?");
    }
    let link = obj_bytes(argv[i]);
    let target = obj_bytes(argv[i + 1]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    match fs.link(as_str(&link), as_str(&target), hard) {
        Ok(()) => str_result(interp, &target),
        Err(e) => host_fs_error(interp, b"couldn't create link", &link, &e.reason()),
    }
}

fn file_owned(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(path) = one_path(interp, argv, b"file owned name") else {
        return Code::Error;
    };
    bool_result(interp, fs_exists(interp, &path))
}

fn file_readlink_at(interp: &mut Interp, path: &[u8]) -> Code {
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    match fs.readlink(as_str(path)) {
        Ok(target) => str_result(interp, target.as_bytes()),
        Err(e) => host_fs_error(interp, b"couldn't read link", path, &e.reason()),
    }
}

fn file_readlink(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(path) = one_path(interp, argv, b"file readlink name") else {
        return Code::Error;
    };
    file_readlink_at(interp, &path)
}

fn file_rename(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let mut force = false;
    let mut i = 2;
    while i < argv.len() {
        match obj_bytes(argv[i]).as_slice() {
            b"-force" => force = true,
            b"--" => {
                i += 1;
                break;
            }
            _ => break,
        }
        i += 1;
    }
    if argv.len() - i < 2 {
        return interp.wrong_args(b"file rename ?-force? ?--? source ?source ...? target");
    }
    let target = obj_bytes(argv[argv.len() - 1]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    let target_is_dir = fs.symlink_metadata(as_str(&target)).is_ok_and(|m| m.is_dir);
    let sources = &argv[i..argv.len() - 1];
    if sources.len() > 1 && !target_is_dir {
        return interp.set_error(b"target must be a directory");
    }
    for &source_obj in sources {
        let source = obj_bytes(source_obj);
        let destination = if target_is_dir {
            match into_directory(interp, &target, &source) {
                Ok(destination) => destination,
                Err(error) => return path_result(interp, Err(error)),
            }
        } else {
            target.clone()
        };
        if let Err(e) = fs.rename(as_str(&source), as_str(&destination), force) {
            return host_fs_error(interp, b"error renaming", &source, &e.reason());
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

fn file_stat(interp: &mut Interp, argv: &[*mut TclObj], no_follow: bool) -> Code {
    if argv.len() != 3 && argv.len() != 4 {
        return interp.wrong_args(if no_follow {
            b"file lstat name ?varName?"
        } else {
            b"file stat name ?varName?"
        });
    }
    let path = obj_bytes(argv[2]);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    let meta = match if no_follow {
        fs.symlink_metadata(as_str(&path))
    } else {
        fs.metadata(as_str(&path))
    } {
        Ok(m) => m,
        Err(e) => return host_fs_error(interp, b"could not read", &path, &e.reason()),
    };
    let fields = stat_fields(meta);
    if let Some(var) = argv.get(3) {
        for (key, value) in &fields {
            let obj = new_string(value);
            if interp.var_set_elem(&obj_bytes(*var), key, obj).is_err() {
                crate::interp::drop_fresh(obj);
                return interp.set_error(b"can't set stat variable");
            }
        }
        interp.set_result_bytes(b"");
    } else {
        let objs: Vec<*mut TclObj> = fields
            .iter()
            .flat_map(|(k, v)| [new_string(k), new_string(v)])
            .collect();
        interp.set_result(list::new_list_obj(&objs));
    }
    Code::Ok
}

fn stat_fields(meta: tcl_platform::Metadata) -> Vec<(&'static [u8], Vec<u8>)> {
    vec![
        (b"dev", meta.dev.to_string().into_bytes()),
        (b"ino", meta.ino.to_string().into_bytes()),
        (b"mode", meta.mode.to_string().into_bytes()),
        (b"nlink", meta.nlink.to_string().into_bytes()),
        (b"uid", meta.uid.to_string().into_bytes()),
        (b"gid", meta.gid.to_string().into_bytes()),
        (b"size", meta.len.to_string().into_bytes()),
        (b"atime", meta.atime_secs.to_string().into_bytes()),
        (b"mtime", meta.mtime_secs.to_string().into_bytes()),
        (b"ctime", meta.ctime_secs.to_string().into_bytes()),
        (b"blocks", meta.blocks.to_string().into_bytes()),
        (b"blksize", meta.blksize.to_string().into_bytes()),
        (
            b"type",
            if meta.is_dir {
                b"directory".to_vec()
            } else if meta.is_symlink {
                b"link".to_vec()
            } else {
                b"file".to_vec()
            },
        ),
    ]
}

fn file_system(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(_path) = one_path(interp, argv, b"file system name") else {
        return Code::Error;
    };
    if interp.host().filesystem().is_none() {
        return interp.set_error(b"could not determine filesystem");
    }
    str_result(interp, b"native")
}

fn file_tempdir(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 3 {
        return interp.wrong_args(b"file tempdir ?template?");
    }
    let template = argv
        .get(2)
        .map(|a| obj_bytes(*a))
        .unwrap_or_else(|| b"tcl".to_vec());
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    let path = temporary_path(interp, &template, "tcl", false);
    match fs.create_dir(&path) {
        Ok(()) => str_result(interp, path.as_bytes()),
        Err(e) => {
            let mut message = b"can't create temporary directory: ".to_vec();
            message.extend_from_slice(e.reason().as_bytes());
            interp.set_error(&message)
        }
    }
}

fn file_tempfile(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 4 {
        return interp.wrong_args(b"file tempfile ?nameVar? ?template?");
    }
    let var = argv.get(2).map(|a| obj_bytes(*a));
    let template = argv
        .get(3)
        .map(|a| obj_bytes(*a))
        .unwrap_or_else(|| b"tcl".to_vec());
    let path = temporary_path(interp, &template, "tcl", true);
    let host = interp.host();
    let Some(fs) = host.filesystem() else {
        return interp.set_error(b"filesystem not available");
    };
    if let Err(e) = fs.write(&path, &[]) {
        return host_fs_error(
            interp,
            b"couldn't create temporary file",
            path.as_bytes(),
            &e.reason(),
        );
    }
    if let Some(var) = var {
        let obj = new_string(path.as_bytes());
        if interp.var_set(&var, obj).is_err() {
            crate::interp::drop_fresh(obj);
            return interp.set_error(b"can't set temporary file name");
        }
    }
    // Native channels are backed by the same path; a VFS host can still use
    // the created path for subsequent file queries even if streaming is absent.
    let version = interp.runtime_version();
    let access = tcl_cmd_core::channel::resolve_open_access_mode(version, "w+")
        .expect("the literal w+ access mode is valid");
    let opened = interp.channels.borrow_mut().open(&path, access, version);
    match opened {
        Ok(id) => {
            interp.set_result_bytes(&id);
            Code::Ok
        }
        Err(_) => str_result(interp, path.as_bytes()),
    }
}

/// Resolve Tcl's temporary-file template into a fresh-looking path. A
/// directory component is honoured verbatim; a bare template lives under the
/// host temporary directory. For files, the random part precedes the suffix
/// (`foo.bar` becomes `foo_<nonce>.bar`), matching `mkstemps`.
fn temporary_path(
    interp: &Interp,
    template: &[u8],
    default: &str,
    preserve_suffix: bool,
) -> String {
    let text = as_str(template);
    let (parent, leaf) = if text.ends_with('/') {
        (text.trim_end_matches('/').to_owned(), default)
    } else if let Some(slash) = text.rfind('/') {
        let parent = if slash == 0 { "/" } else { &text[..slash] };
        let leaf = text
            .get(slash + 1..)
            .filter(|s| !s.is_empty())
            .unwrap_or(default);
        (parent.to_owned(), leaf)
    } else {
        let parent = interp
            .host()
            .env()
            .get("TMPDIR")
            .or_else(|| interp.host().env().get("TEMP"))
            .or_else(|| interp.host().env().get("TMP"))
            .unwrap_or_else(|| "/tmp".to_owned());
        (parent, if text.is_empty() { default } else { text })
    };
    let (stem, suffix) = if preserve_suffix {
        let ext = tcl_cmd_core::path::extension(leaf.as_bytes());
        (&leaf[..leaf.len() - ext.len()], as_str(ext))
    } else {
        (leaf, "")
    };
    let nonce = interp.host().clock().now_millis();
    for attempt in 0..u16::MAX {
        let disambiguator = if attempt == 0 {
            String::new()
        } else {
            format!("_{attempt}")
        };
        let candidate = format!(
            "{}/{stem}_{nonce}{disambiguator}{suffix}",
            parent.trim_end_matches('/')
        );
        if !fs_exists(interp, candidate.as_bytes()) {
            return candidate;
        }
    }
    unreachable!("temporary path nonce space exhausted")
}

fn file_tildeexpand(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(name) = one_path(interp, argv, b"file tildeexpand path") else {
        return Code::Error;
    };
    let release = interp.runtime_version();
    let host = interp.host();
    let expanded = path::tilde_expand(&name, release, host.env()).map(Cow::into_owned);
    path_result(interp, expanded)
}

fn file_volumes(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"file volumes");
    }
    if interp.host().filesystem().is_none() {
        return interp.set_error(b"filesystem not available");
    }
    let root = new_string(b"/");
    interp.set_result(list::new_list_obj(&[root]));
    Code::Ok
}

// pwd / cd

fn pwd_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 1 {
        return interp.wrong_args(b"pwd");
    }
    let cwd = interp.host().env().cwd();
    match cwd {
        Ok(d) => str_result(interp, d.as_bytes()),
        Err(_) => interp.set_error(b"error getting working directory name"),
    }
}

fn cd_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 2 {
        return interp.wrong_args(b"cd ?dirName?");
    }
    let dir = argv
        .get(1)
        .map(|&a| obj_bytes(a))
        .unwrap_or_else(|| b"/".to_vec());
    let res = interp.host().env().chdir(as_str(&dir));
    match res {
        Ok(()) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Err(e) => {
            let mut m = b"couldn't change working directory to \"".to_vec();
            m.extend_from_slice(&dir);
            m.extend_from_slice(b"\": ");
            m.extend_from_slice(e.reason().as_bytes());
            interp.set_error(&m)
        }
    }
}

// glob

/// `glob`'s option words, in C table order (`globOptions[]`, `tclFileName.c`),
/// resolved with `Tcl_GetIndexFromObj(…, "option", 0)`: `-n`/`-d`/`-j`
/// abbreviate, `-t` prefixes both `-tails` and `-types` and so is
/// `ambiguous option "-t"`, and the lone `-` prefixes every entry. Only a word
/// starting with `-` reaches the table, so the empty word is a pattern
/// (tclsh: `glob {}` → `.`), never a miss.
///
/// This scan already rejected an unknown option exactly as C does, so routing
/// it through the owner changes no accept/reject decision — it only makes the
/// words abbreviate, and turns the lone `-` from `bad` into `ambiguous`. The
/// bytecode VM's `glob` is a separate, deliberately non-erroring
/// simplification and is *not* converted (see the contract's "Known
/// deliberate exceptions").
const GLOB_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating(
        "option",
        &[
            b"-directory",
            b"-join",
            b"-nocomplain",
            b"-path",
            b"-tails",
            b"-types",
            b"--",
        ],
    );

/// `glob ?-nocomplain? ?-directory dir? ?-tails? ?-join? ?--? pattern ...` —
/// filesystem name matching.
fn glob_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let mut nocomplain = false;
    let mut tails = false;
    let mut join_mode = false;
    let mut directory: Option<Vec<u8>> = None;
    let mut types: Vec<u8> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let word = obj_bytes(argv[i]);
        // Only a `-`-leading word reaches the table, as in C — a bare word
        // (the empty one included) is the first pattern.
        if !word.starts_with(b"-") {
            break;
        }
        match GLOB_OPTIONS.index_of(&word) {
            // `-directory dir` and `-path prefix` are distinct in C; this
            // runtime models both as the search root.
            Ok(0 | 3) => {
                i += 1;
                directory = argv.get(i).map(|&a| obj_bytes(a));
            }
            Ok(1) => join_mode = true,
            Ok(2) => nocomplain = true,
            Ok(4) => tails = true,
            Ok(5) => {
                i += 1;
                // The value is a list of type specifiers (`d`, `f`, `r`, …); a
                // name must satisfy every requested test (`tclFileName.c`).
                if let Some(&a) = argv.get(i) {
                    types = crate::parse::split_list(&obj_bytes(a))
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|s| (s.len() == 1).then_some(s[0]))
                        .collect();
                }
            }
            // `--` ends the option scan.
            Ok(_) => {
                i += 1;
                break;
            }
            Err(m) => return interp.set_error(&m),
        }
        i += 1;
    }
    // Patterns: each remaining arg, or (with -join) all joined into one.
    let pats: Vec<Vec<u8>> = argv[i..].iter().map(|&a| obj_bytes(a)).collect();
    let patterns: Vec<Vec<u8>> = if join_mode {
        vec![path::join(&pats, reading(interp))]
    } else {
        pats
    };

    let base = directory.clone();
    let mut hits: Vec<Vec<u8>> = Vec::new();
    // The host filesystem drives directory listing + the `-types` stats. An
    // independent `Rc` handle (`host`) keeps the borrow off `interp`, which the
    // result/error tail still needs mutably.
    let host = interp.host();
    let fs = host.filesystem();
    let nocase = fs.is_some_and(Filesystem::macos_glob_nocase)
        && interp.runtime_version() >= tcl_dialect::TclVersion::V9_1;
    for pat in &patterns {
        glob_one((fs, nocase), base.as_deref(), pat, tails, &types, &mut hits);
    }
    hits.sort();
    hits.dedup();
    if hits.is_empty() && !nocomplain && patterns.iter().any(|p| !p.is_empty()) {
        let mut m = b"no files matched glob pattern".to_vec();
        if patterns.len() == 1 {
            m.extend_from_slice(b" \"");
            m.extend_from_slice(&patterns[0]);
            m.push(b'"');
        } else {
            m.extend_from_slice(b"s");
        }
        return interp.set_error(&m);
    }
    let objs: Vec<*mut TclObj> = hits.iter().map(|h| new_string(h)).collect();
    interp.set_result(list::new_list_obj(&objs));
    Code::Ok
}

/// Match one glob pattern against the filesystem, pushing results (full paths,
/// or just the tail when `tails`) onto `hits`. `fs` is the host filesystem
/// (`None` ⇒ no VFS ⇒ no matches).
fn glob_one(
    fs: (Option<&dyn Filesystem>, bool),
    directory: Option<&[u8]>,
    pattern: &[u8],
    tails: bool,
    types: &[u8],
    hits: &mut Vec<Vec<u8>>,
) {
    // Starting directory + whether results are absolute.
    let (start, abs_prefix): (Vec<u8>, Vec<u8>) = if pattern.starts_with(b"/") {
        (b"/".to_vec(), b"/".to_vec())
    } else if let Some(d) = directory {
        (d.to_vec(), if tails { Vec::new() } else { d.to_vec() })
    } else {
        (b".".to_vec(), Vec::new())
    };
    let segs: Vec<&[u8]> = pattern
        .split(|&c| c == b'/')
        .filter(|s| !s.is_empty())
        .collect();
    walk(fs, &start, &abs_prefix, &segs, 0, types, hits);
}

/// Recursively match path segments `segs[idx..]` under `dir`, accumulating the
/// display path (`prefix`).
fn walk(
    fs: (Option<&dyn Filesystem>, bool),
    dir: &[u8],
    prefix: &[u8],
    segs: &[&[u8]],
    idx: usize,
    types: &[u8],
    hits: &mut Vec<Vec<u8>>,
) {
    if idx >= segs.len() {
        if !prefix.is_empty() {
            hits.push(prefix.to_vec());
        }
        return;
    }
    let seg = segs[idx];
    let last = idx + 1 == segs.len();
    let Some(names) = fs.0.and_then(|fs| fs.read_dir(as_str(dir)).ok()) else {
        return;
    };
    for name in names {
        let name_b = name.as_bytes();
        if !glob_seg_match(seg, name_b, fs.1) {
            continue;
        }
        let mut child_prefix = prefix.to_vec();
        if !child_prefix.is_empty() && child_prefix.last() != Some(&b'/') {
            child_prefix.push(b'/');
        }
        child_prefix.extend_from_slice(name_b);
        // Full path of the entry (for the `-types` stat and for recursion).
        let mut child_path = dir.to_vec();
        if child_path.last() != Some(&b'/') {
            child_path.push(b'/');
        }
        child_path.extend_from_slice(name_b);
        if last {
            // `-types`: keep only entries that satisfy every requested test.
            if !entry_matches_types(fs.0, &child_path, types) {
                continue;
            }
            hits.push(child_prefix);
        } else {
            walk(fs, &child_path, &child_prefix, segs, idx + 1, types, hits);
        }
    }
}

/// Whether the entry at `path` satisfies every `-types` specifier. An empty list
/// matches everything. Recognised portably: file-kind `d f l` and permission
/// `r w x` (mirrors `tclFileName.c`'s `GLOB_TYPE_*`). A name passes only if it
/// matches every requested test.
///
/// The Unix special-device kinds `p s b c` (fifo/socket/block/char) are **not**
/// expressible through the portable [`Filesystem`] seam — a WASI/browser host
/// has none — so they never match here (the maturity-asymmetry tax: the prior
/// native-only path could match them via `std::os::unix`). `r`/`w` stay
/// best-effort `true`; `x` reads the host's executable bit.
fn entry_matches_types(fs: Option<&dyn Filesystem>, path: &[u8], types: &[u8]) -> bool {
    if types.is_empty() {
        return true;
    }
    // `symlink_metadata` so `l` (and the kind tests) see the link itself, like C.
    let Some(meta) = fs.and_then(|fs| fs.symlink_metadata(as_str(path)).ok()) else {
        return false;
    };
    for &t in types {
        let ok = match t {
            b'd' => meta.is_dir,
            b'f' => meta.is_file,
            b'l' => meta.is_symlink,
            b'r' | b'w' => true, // permission probes — best-effort (assume yes)
            b'x' => meta.executable,
            b'p' | b's' | b'b' | b'c' => false, // special devices: not portable
            _ => true,                          // unknown specifier: don't exclude
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Whether a single path segment matches a glob segment. A literal segment (no
/// glob metacharacters) matches by equality; otherwise by `string match`.
fn glob_seg_match(pat: &[u8], name: &[u8], nocase: bool) -> bool {
    if pat.iter().any(|&c| matches!(c, b'*' | b'?' | b'[')) {
        // Hidden files (leading `.`) only match an explicit leading `.` (Unix).
        if name.starts_with(b".") && !pat.starts_with(b".") {
            return false;
        }
        tcl_syntax::glob::string_case_match(as_str(pat), as_str(name), nocase)
    } else {
        pat == name
    }
}

#[cfg(test)]
mod tests {
    use super::file_permissions;
    use crate::interp::{Code, Interp};
    use tcl_dialect::TclVersion;

    struct GlobHost {
        base: std::rc::Rc<dyn tcl_platform::Host>,
        fs: GlobFilesystem,
    }

    struct GlobFilesystem(bool);

    impl tcl_platform::Filesystem for GlobFilesystem {
        fn macos_glob_nocase(&self) -> bool {
            self.0
        }
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn metadata(&self, _: &str) -> Result<tcl_platform::Metadata, tcl_platform::HostError> {
            Err(tcl_platform::HostError::Unsupported)
        }
        fn read(&self, _: &str) -> Result<Vec<u8>, tcl_platform::HostError> {
            Err(tcl_platform::HostError::Unsupported)
        }
        fn write(&self, _: &str, _: &[u8]) -> Result<(), tcl_platform::HostError> {
            Err(tcl_platform::HostError::Unsupported)
        }
        fn read_dir(&self, _: &str) -> Result<Vec<String>, tcl_platform::HostError> {
            Ok(vec!["Mixed.TCL".to_owned()])
        }
        fn create_dir_all(&self, _: &str) -> Result<(), tcl_platform::HostError> {
            Err(tcl_platform::HostError::Unsupported)
        }
        fn remove(&self, _: &str, _: bool) -> Result<(), tcl_platform::HostError> {
            Err(tcl_platform::HostError::Unsupported)
        }
    }

    impl tcl_platform::Host for GlobHost {
        fn capabilities(&self) -> tcl_platform::Capabilities {
            tcl_platform::Capabilities::FILESYSTEM
        }
        fn clock(&self) -> &dyn tcl_platform::Clock {
            self.base.clock()
        }
        fn stdio(&self) -> &dyn tcl_platform::StdIo {
            self.base.stdio()
        }
        fn env(&self) -> &dyn tcl_platform::Env {
            self.base.env()
        }
        fn filesystem(&self) -> Option<&dyn tcl_platform::Filesystem> {
            Some(&self.fs)
        }
    }

    #[test]
    fn glob_uses_macos_matching_only_for_tcl91_and_macos_hosts() {
        for (is_macos, version, expected) in [
            (true, TclVersion::V9_1, &b"Mixed.TCL"[..]),
            (true, TclVersion::V9_0, &b""[..]),
            (false, TclVersion::V9_1, &b""[..]),
        ] {
            let host = GlobHost {
                base: Interp::new().host(),
                fs: GlobFilesystem(is_macos),
            };
            let mut interp = Interp::with_host(std::rc::Rc::new(host));
            interp.set_runtime_version(version);
            assert_eq!(
                ok(
                    &mut interp,
                    b"glob -nocomplain -tails -directory /tmp mixed.*"
                ),
                expected
            );
        }
    }

    /// `file` on names the releases read apart, as tclsh 8.4.20, 8.5.19,
    /// 8.6.18 and 9.0.4 (9.1.0 as 9.0.4) answer: a leading `//` (#2420), a
    /// `~` (#2421), the zipfs volume and 8.5's as-given `join`. An error
    /// reads `ERR: message`.
    const RELEASE_PATHS: &[(&str, [&str; 4])] = &[
        ("split //a", ["/ a", "/ a", "/ a", "//a"]),
        ("dirname //a", ["/", "/", "/", "//a"]),
        ("tail //a", ["a", "a", "a", ""]),
        ("join //h b", ["/h/b", "/h/b", "/h/b", "//h/b"]),
        ("join a //b", ["/b", "//b", "/b", "//b"]),
        ("split a/~b", ["a ./~b", "a ./~b", "a ./~b", "a ~b"]),
        ("join a ~b", ["~b", "~b", "~b", "a/~b"]),
        ("tail a/~b", ["./~b", "./~b", "./~b", "~b"]),
        ("dirname ~b/c", ["~b", "~b", "~b", "~b"]),
        (
            "pathtype ~b",
            ["absolute", "absolute", "absolute", "relative"],
        ),
        ("join /./~b", ["/~b", "/./~b", "/./~b", "/./~b"]),
        (
            "split //zipfs:/x/y",
            [
                "/ zipfs: x y",
                "/ zipfs: x y",
                "/ zipfs: x y",
                "//zipfs:/ x y",
            ],
        ),
        (
            "pathtype //zipfsxy",
            ["absolute", "absolute", "absolute", "volumerelative"],
        ),
        (
            "nativename //zipfsxy",
            ["/zipfsxy", "//zipfsxy", "/zipfsxy", "//zipfs:y"],
        ),
        (
            "normalize /./no_such_dir_x",
            [
                "/no_such_dir_x",
                "//no_such_dir_x",
                "//no_such_dir_x",
                "//no_such_dir_x",
            ],
        ),
        (
            "normalize //no_such_dir_x/b/..",
            [
                "/no_such_dir_x",
                "//no_such_dir_x",
                "/no_such_dir_x",
                "//no_such_dir_x",
            ],
        ),
        (
            "dirname ~no_such_user_x",
            [
                "ERR: user \"no_such_user_x\" doesn't exist",
                "ERR: user \"no_such_user_x\" doesn't exist",
                "ERR: user \"no_such_user_x\" doesn't exist",
                ".",
            ],
        ),
    ];

    #[test]
    fn path_names_read_as_the_emulated_release_reads_them() {
        for (column, release) in TclVersion::ALL.into_iter().enumerate() {
            let column = column.min(3);
            let mut i = Interp::new();
            i.set_runtime_version(release);
            for &(call, answers) in RELEASE_PATHS {
                let script = format!("file {call}");
                let got = match i.eval_str(script.as_bytes()) {
                    Code::Ok => String::from_utf8_lossy(&i.result_bytes()).into_owned(),
                    _ => format!("ERR: {}", String::from_utf8_lossy(&i.result_bytes())),
                };
                assert_eq!(got, answers[column], "{release:?} {script}");
            }
        }
    }

    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}: {}",
            String::from_utf8_lossy(src),
            String::from_utf8_lossy(&i.result_bytes())
        );
        i.result_bytes()
    }

    /// `file`'s ensemble miss sentence — the
    /// `unknown or ambiguous subcommand "` prefix and the comma-before-`or`
    /// join — is `tcl_cmd_core::ensemble`'s, not this module's. The visible
    /// name set still comes from the registry, so it stays release-gated.
    ///
    /// tclsh 9.0.4:
    ///   file {}   -> unknown or ambiguous subcommand "": must be atime,
    ///                attributes, channels, copy, delete, dirname, executable,
    ///                exists, extension, home, isdirectory, isfile, join,
    ///                link, lstat, mkdir, mtime, nativename, normalize, owned,
    ///                pathtype, readable, readlink, rename, rootname,
    ///                separator, size, split, stat, system, tail, tempdir,
    ///                tempfile, tildeexpand, type, volumes, or writable
    ///   file ex / -> unknown or ambiguous subcommand "ex": must be <same>
    ///                (exists/executable/extension all start with `ex`)
    ///   file ext /a.b -> .b   (a unique prefix still resolves)
    #[test]
    fn file_ensemble_miss_carries_the_full_option_list() {
        const MUST: &str = "must be atime, attributes, channels, copy, delete, dirname, \
                            executable, exists, extension, home, isdirectory, isfile, join, \
                            link, lstat, mkdir, mtime, nativename, normalize, owned, pathtype, \
                            readable, readlink, rename, rootname, separator, size, split, \
                            stat, system, tail, tempdir, tempfile, tildeexpand, type, volumes, \
                            or writable";
        let mut i = Interp::new();
        assert_eq!(i.eval_str(b"file {}"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"\": {MUST}").as_bytes()
        );
        assert_eq!(i.eval_str(b"file ex /"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            format!("unknown or ambiguous subcommand \"ex\": {MUST}").as_bytes()
        );
        assert_eq!(ok(&mut i, b"file ext /a.b"), b".b");
    }

    #[test]
    fn file_mkdir_size_type_delete() {
        let mut i = Interp::new();
        let d = format!("/tmp/rtfs_{}", std::process::id());
        ok(&mut i, format!("file delete -force {d}").as_bytes());
        ok(&mut i, format!("file mkdir {d}/sub").as_bytes());
        assert_eq!(
            ok(&mut i, format!("file isdirectory {d}/sub").as_bytes()),
            b"1"
        );
        assert_eq!(
            ok(&mut i, format!("file type {d}").as_bytes()),
            b"directory"
        );
        assert_eq!(ok(&mut i, b"file pathtype /x"), b"absolute");
        assert_eq!(ok(&mut i, b"file pathtype rel"), b"relative");
        // Deleting a missing path is a silent no-op; size of a missing path errors.
        ok(&mut i, format!("file delete {d}/nope").as_bytes());
        assert_eq!(
            i.eval_str(format!("file size {d}/nope").as_bytes()),
            Code::Error
        );
        ok(&mut i, format!("file delete -force {d}").as_bytes());
        assert_eq!(ok(&mut i, format!("file exists {d}").as_bytes()), b"0");
    }

    #[test]
    fn file_path_ops() {
        let mut i = Interp::new();
        assert_eq!(ok(&mut i, b"file dirname /a/b/c"), b"/a/b");
        assert_eq!(ok(&mut i, b"file dirname a"), b".");
        assert_eq!(ok(&mut i, b"file dirname /a"), b"/");
        assert_eq!(ok(&mut i, b"file tail /a/b/c"), b"c");
        assert_eq!(ok(&mut i, b"file tail c"), b"c");
        assert_eq!(ok(&mut i, b"file join /a b c"), b"/a/b/c");
        assert_eq!(ok(&mut i, b"file join a /b"), b"/b");
        assert_eq!(ok(&mut i, b"file extension foo.tcl"), b".tcl");
        assert_eq!(ok(&mut i, b"file rootname /x/foo.tcl"), b"/x/foo");
        assert_eq!(ok(&mut i, b"file split /a/b/c"), b"/ a b c");
        assert_eq!(ok(&mut i, b"file normalize /a/./b/../c"), b"/a/c");
    }

    #[test]
    fn file_surface_and_permissions_follow_the_runtime_profile() {
        let mut i = Interp::new();
        i.set_runtime_version(TclVersion::V8_6);
        assert_eq!(i.eval_str(b"file tempdir"), Code::Error);
        let old_error = i.result_bytes();
        assert_eq!(
            old_error
                .windows(b"tempdir".len())
                .filter(|w| *w == b"tempdir")
                .count(),
            1,
            "8.6 visible subcommands must exclude tempdir: {}",
            String::from_utf8_lossy(&old_error)
        );
        assert_eq!(file_permissions(&i, 0o100755), b"0100755");

        i.set_runtime_version(TclVersion::V9_0);
        assert_eq!(file_permissions(&i, 0o100755), b"0o100755");
    }

    #[test]
    fn tempdir_template_honours_its_parent_and_requires_it_to_exist() {
        let mut i = Interp::new();
        let root = std::env::temp_dir().join(format!("tclrt_tempdir_{}", std::process::id()));
        let missing = root.join("missing").join("prefix");
        assert_eq!(
            i.eval_str(format!("file tempdir {}/", missing.display()).as_bytes()),
            Code::Error
        );
        assert_eq!(
            i.result_bytes(),
            b"can't create temporary directory: no such file or directory"
        );

        std::fs::create_dir_all(&root).unwrap();
        let created = ok(
            &mut i,
            format!("file tempdir {}/gorp", root.display()).as_bytes(),
        );
        let created = std::path::PathBuf::from(String::from_utf8(created).unwrap());
        assert_eq!(created.parent(), Some(root.as_path()));
        assert!(created
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("gorp_"));
        std::fs::remove_dir(&created).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn file_extended_subcommands_cover_native_host_surface() {
        let mut i = Interp::new();
        // These pure arms otherwise default a missing operand to an empty
        // path; the runtime arity guard must reject them like Tcl does.
        assert_eq!(i.eval_str(b"file join"), Code::Error);
        assert_eq!(i.eval_str(b"file dirname"), Code::Error);
        let root = std::env::temp_dir().join(format!("tclrt_file_{}", std::process::id()));
        let src = root.join("src.txt");
        let copy = root.join("copy.txt");
        let moved = root.join("moved.txt");
        let src2 = root.join("src2.txt");
        let copied_dir = root.join("copied");
        let moved_dir = root.join("moved_dir");
        let link = root.join("link.txt");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&src, b"hello").unwrap();
        std::fs::write(&src2, b"world").unwrap();
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let src_s = s(&src);
        let copy_s = s(&copy);
        let moved_s = s(&moved);
        let link_s = s(&link);
        assert_eq!(
            ok(&mut i, format!("file system {src_s}").as_bytes()),
            b"native"
        );
        assert_eq!(ok(&mut i, format!("file owned {src_s}").as_bytes()), b"1");
        assert!(
            String::from_utf8(ok(&mut i, format!("file atime {src_s}").as_bytes()))
                .unwrap()
                .parse::<i64>()
                .is_ok()
        );
        assert!(
            String::from_utf8(ok(&mut i, format!("file mtime {src_s}").as_bytes()))
                .unwrap()
                .parse::<i64>()
                .is_ok()
        );
        assert!(ok(&mut i, format!("file attributes {src_s}").as_bytes()).contains(&b'-'));
        assert_eq!(
            ok(&mut i, format!("file copy {src_s} {copy_s}").as_bytes()),
            b""
        );
        assert_eq!(
            ok(&mut i, format!("file rename {copy_s} {moved_s}").as_bytes()),
            b""
        );
        ok(
            &mut i,
            format!("file mkdir {}", copied_dir.display()).as_bytes(),
        );
        ok(
            &mut i,
            format!(
                "file copy {src_s} {} {}",
                src2.display(),
                copied_dir.display()
            )
            .as_bytes(),
        );
        assert_eq!(
            ok(
                &mut i,
                format!("file exists {}/src2.txt", copied_dir.display()).as_bytes()
            ),
            b"1"
        );
        ok(
            &mut i,
            format!("file mkdir {}", moved_dir.display()).as_bytes(),
        );
        ok(
            &mut i,
            format!(
                "file rename {}/src.txt {}/",
                copied_dir.display(),
                moved_dir.display()
            )
            .as_bytes(),
        );
        assert_eq!(
            ok(
                &mut i,
                format!("file exists {}/src.txt", moved_dir.display()).as_bytes()
            ),
            b"1"
        );
        assert_eq!(
            ok(
                &mut i,
                format!("file link -symbolic {link_s} {src_s}").as_bytes()
            ),
            src_s.as_bytes()
        );
        assert_eq!(
            ok(&mut i, format!("file readlink {link_s}").as_bytes()),
            src_s.as_bytes()
        );
        assert_eq!(
            ok(
                &mut i,
                format!("file stat {src_s} st; set st(size)").as_bytes()
            ),
            b"5"
        );
        assert_eq!(
            ok(
                &mut i,
                format!("file lstat {link_s} lst; set lst(type)").as_bytes()
            ),
            b"link"
        );
        assert_eq!(ok(&mut i, b"file tildeexpand plain"), b"plain");
        let home = ok(&mut i, b"file home");
        assert!(!home.is_empty());
        let tempdir = ok(&mut i, b"file tempdir tclrt-test");
        assert_eq!(
            ok(
                &mut i,
                format!("file isdirectory {}", String::from_utf8_lossy(&tempdir)).as_bytes()
            ),
            b"1"
        );
        let tempfile = ok(&mut i, b"file tempfile tmpname tclrt-test");
        assert!(String::from_utf8_lossy(&tempfile).starts_with("file"));
        assert!(!ok(&mut i, b"file channels").is_empty());
        ok(
            &mut i,
            format!("close {}", String::from_utf8_lossy(&tempfile)).as_bytes(),
        );
        assert!(!ok(&mut i, b"file volumes").is_empty());
        ok(
            &mut i,
            format!("file delete -force {}", root.display()).as_bytes(),
        );
        ok(
            &mut i,
            format!("file delete -force {}", String::from_utf8_lossy(&tempdir)).as_bytes(),
        );
    }

    #[test]
    fn source_evaluates_a_file() {
        let mut i = Interp::new();
        let dir = std::env::temp_dir();
        let path = dir.join(format!("tclrt_src_{}.tcl", std::process::id()));
        std::fs::write(&path, b"set sourced 42\nreturn done\n").unwrap();
        let cmd = format!("source {}", path.display());
        assert_eq!(ok(&mut i, cmd.as_bytes()), b"done"); // top-level return → ok
        assert_eq!(ok(&mut i, b"set sourced"), b"42");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn source_decodes_the_selected_encoding_at_the_file_boundary() {
        let root =
            std::env::temp_dir().join(format!("tclrt_source_encoding_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let write = |name, bytes: &[u8]| {
            let path = root.join(name);
            std::fs::write(&path, bytes).unwrap();
            tcl_syntax::list::join_list([path.to_str().unwrap()])
        };
        let latin1 = write(
            "latin1.tcl",
            b"set specimen caf\xe9\nset path_seen [info script]\nreturn $specimen\nerror unreachable\n",
        );
        let utf8 = write("utf8.tcl", "set specimen café\n".as_bytes());
        let bad = write("error.tcl", b"error caf\xe9\n");
        let missing = root.join("missing.tcl");
        let missing_word = tcl_syntax::list::join_list([missing.to_str().unwrap()]);
        let probe = b"proc read_encoded {path} {
            set prior [info script]
            set returned [source -encoding iso8859-1 $path]
            list $returned $specimen [string equal $path $path_seen] [string equal [info script] $prior]
        }";
        for release in TclVersion::ALL {
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            ok(&mut interp, b"encoding system iso8859-1");
            if release == TclVersion::V8_4 {
                let script = format!("source -encoding iso8859-1 {latin1}");
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                assert_eq!(
                    interp.result_bytes(),
                    br#"wrong # args: should be "source fileName""#
                );
                assert_eq!(ok(&mut interp, b"info exists specimen"), b"0");
            } else {
                ok(&mut interp, probe);
                let read = format!("read_encoded {latin1}");
                assert_eq!(interp.eval_sourced(read.as_bytes(), b"outer.tcl"), Code::Ok);
                assert_eq!(interp.result_bytes(), "café café 1 1".as_bytes());
                assert!(ok(&mut interp, b"info script").is_empty());
                assert_eq!(ok(&mut interp, b"info exists specimen"), b"0");
                let script = format!("source -encoding utf-8 {utf8}");
                assert_eq!(ok(&mut interp, script.as_bytes()), "café".as_bytes());
                let script = format!("catch {{source -encoding iso8859-1 {bad}}} message");
                assert_eq!(ok(&mut interp, script.as_bytes()), b"1");
                assert_eq!(ok(&mut interp, b"set message"), "café".as_bytes());
                let error_info = ok(&mut interp, b"set errorInfo");
                let path = root.join("error.tcl");
                let frame = tcl_cmd_core::error::file_frame_text(
                    path.to_str().unwrap().as_bytes(),
                    release,
                );
                assert!(error_info.windows(frame.len()).any(|part| part == frame));
                assert!(ok(&mut interp, b"info script").is_empty());
                let script = format!("source -encoding bogus {utf8}");
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                assert_eq!(interp.result_bytes(), br#"unknown encoding "bogus""#);
                assert_eq!(
                    ok(&mut interp, b"set errorCode"),
                    b"TCL LOOKUP ENCODING bogus"
                );
                let script = format!("source -encoding bogus {missing_word}");
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                assert_eq!(
                    interp.result_bytes(),
                    format!(
                        "couldn't read file \"{}\": no such file or directory",
                        missing.display()
                    )
                    .as_bytes()
                );
            }
            let default = format!("source {utf8}");
            let expected = if release < TclVersion::V9_0 {
                "cafÃ©"
            } else {
                "café"
            };
            assert_eq!(ok(&mut interp, default.as_bytes()), expected.as_bytes());
            let nopkg = format!("source -nopkg {utf8}");
            if release >= TclVersion::V9_0 {
                assert_eq!(ok(&mut interp, nopkg.as_bytes()), "café".as_bytes());
            } else {
                assert_eq!(interp.eval_str(nopkg.as_bytes()), Code::Error);
            }
            assert_eq!(ok(&mut interp, b"encoding system"), b"iso8859-1");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A single-byte table from C Tcl's catalogue reads a sourced file and
    /// writes a channel, as pinned tclsh 8.5.19 to 9.1.0 do (#2330): 9.0 leaves
    /// cp1252's 0x81 undefined, so strict reading fails there.
    #[test]
    fn source_and_channels_read_the_single_byte_tables() {
        let root = std::env::temp_dir().join(format!("tclrt_source_table_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let word = |name: &str| tcl_syntax::list::join_list([root.join(name).to_str().unwrap()]);
        std::fs::write(root.join("cp1252.tcl"), b"set s \"\x80\x8a\xe9\"\n").unwrap();
        std::fs::write(root.join("undefined.tcl"), b"set s \"\x81\"\n").unwrap();
        // `set s "a\u009cb"`, then EBCDIC's EOF byte 0x3f, then `error`.
        std::fs::write(
            root.join("ebcdic.tcl"),
            b"\xa2\x85\xa3\x40\xa2\x40\x7f\x81\x1a\x82\x7f\x3f\x85\x99\x99\x96\x99",
        )
        .unwrap();
        for release in TclVersion::ALL {
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            let out = word(&format!("out-{}.txt", release.version_string()));
            let script = format!(
                "set f [open {out} w]; fconfigure $f -encoding cp1252; \
                 puts -nonewline $f \"\u{20ac}\u{e9}\"; set e [fconfigure $f -encoding]; close $f; set e"
            );
            assert_eq!(ok(&mut interp, script.as_bytes()), b"cp1252");
            let written = std::fs::read(root.join(format!("out-{}.txt", release.version_string())));
            assert_eq!(written.unwrap(), [0x80, 0xe9]);
            if release == TclVersion::V8_4 {
                continue;
            }
            let script = format!("source -encoding cp1252 {}", word("cp1252.tcl"));
            assert_eq!(
                ok(&mut interp, script.as_bytes()),
                "\u{20ac}\u{160}\u{e9}".as_bytes()
            );
            let script = format!("source -encoding ebcdic {}", word("ebcdic.tcl"));
            assert_eq!(ok(&mut interp, script.as_bytes()), "a\u{9c}b".as_bytes());
            let script = format!("source -encoding cp1252 {}", word("undefined.tcl"));
            if release < TclVersion::V9_0 {
                assert_eq!(ok(&mut interp, script.as_bytes()), "\u{81}".as_bytes());
            } else {
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                let path = root.join("undefined.tcl");
                let message = format!(
                    "couldn't read file \"{}\": invalid or incomplete multibyte or wide character",
                    path.display()
                );
                assert_eq!(interp.result_bytes(), message.as_bytes());
                assert_eq!(
                    ok(&mut interp, b"set errorCode"),
                    b"POSIX EILSEQ {invalid or incomplete multibyte or wide character}"
                );
            }
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn source_decodes_in_channel_text_mode() {
        let root =
            std::env::temp_dir().join(format!("tclrt_source_text_mode_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let write = |name, bytes: &[u8]| {
            let path = root.join(name);
            std::fs::write(&path, bytes).unwrap();
            tcl_syntax::list::join_list([path.to_str().unwrap()])
        };
        let malformed = write(
            "malformed.tcl",
            b"set evaluated 1\nset answer {a\xe9\x80\xffz}",
        );
        let mode = write(
            "mode.tcl",
            b"\xef\xbb\xbfset text {a\rb\r\nc\nd}\x1aerror unreachable\xff",
        );
        let wide = "set text {a\u{11a}b}\u{1a}"
            .encode_utf16()
            .flat_map(u16::to_ne_bytes)
            .chain([0xff])
            .collect::<Vec<_>>();
        let wide = write("wide.tcl", &wide);

        for release in TclVersion::ALL {
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            ok(&mut interp, b"encoding system utf-8");
            let script = format!("source {mode}");
            assert_eq!(ok(&mut interp, script.as_bytes()), b"a\nb\nc\nd");
            assert!(ok(&mut interp, b"info script").is_empty());

            for encoding in ["utf-8", "ascii"] {
                let script = if release == TclVersion::V8_4 {
                    ok(
                        &mut interp,
                        format!("encoding system {encoding}").as_bytes(),
                    );
                    format!("source {malformed}")
                } else {
                    format!("source -encoding {encoding} {malformed}")
                };
                if release < TclVersion::V9_0 {
                    assert_eq!(ok(&mut interp, script.as_bytes()), "aé\u{80}ÿz".as_bytes());
                    assert_eq!(ok(&mut interp, b"set evaluated"), b"1");
                    ok(&mut interp, b"unset evaluated");
                } else {
                    assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                    let path = root.join("malformed.tcl");
                    assert_eq!(
                        interp.result_bytes(),
                        format!(
                            "couldn't read file \"{}\": invalid or incomplete multibyte or wide character",
                            path.display()
                        ).as_bytes()
                    );
                    assert_eq!(
                        ok(&mut interp, b"set errorCode"),
                        b"POSIX EILSEQ {invalid or incomplete multibyte or wide character}"
                    );
                    assert_eq!(ok(&mut interp, b"info exists evaluated"), b"0");
                    assert!(ok(&mut interp, b"info script").is_empty());
                }
            }

            if release > TclVersion::V8_4 {
                let script = format!("source -encoding unicode {wide}");
                assert_eq!(ok(&mut interp, script.as_bytes()), "aĚb".as_bytes());
                let script = format!("source -enc utf-8 {mode}");
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                assert_eq!(
                    interp.result_bytes(),
                    br#"bad option "-enc": must be -encoding"#
                );
                let script = format!("source -encoding utf-8 -nopkg {mode}");
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Error);
                let usage = if release < TclVersion::V9_0 {
                    br#"wrong # args: should be "source ?-encoding name? fileName""#.as_slice()
                } else {
                    br#"wrong # args: should be "source ?-encoding encoding? fileName""#.as_slice()
                };
                assert_eq!(interp.result_bytes(), usage);
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn source_strips_bom_only_for_unicode_encodings() {
        let root = std::env::temp_dir().join(format!("tclrt_source_bom_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let byte_bom = root.join("byte-bom.tcl");
        std::fs::write(&byte_bom, b"\xef\xbb\xbfset sample ok").unwrap();
        let unicode_bom = root.join("unicode-bom.tcl");
        let contents = "\u{feff}set sample ok"
            .encode_utf16()
            .flat_map(u16::to_ne_bytes)
            .collect::<Vec<_>>();
        std::fs::write(&unicode_bom, contents).unwrap();

        for version in [TclVersion::V8_5, TclVersion::V8_6] {
            let mut interp = Interp::new();
            interp.set_runtime_version(version);
            let path = tcl_syntax::list::join_list([byte_bom.to_str().unwrap()]);
            for encoding in ["binary", "iso8859-1", "ascii"] {
                let script = format!("source -encoding {encoding} {path}");
                assert_eq!(
                    interp.eval_str(script.as_bytes()),
                    Code::Error,
                    "{version:?} {encoding}"
                );
                assert_eq!(
                    interp.result_bytes(),
                    "invalid command name \"ï»¿set\"".as_bytes(),
                    "{version:?} {encoding} must retain the decoded BOM"
                );
            }
            let path = tcl_syntax::list::join_list([unicode_bom.to_str().unwrap()]);
            let script = format!("source -encoding unicode {path}");
            assert_eq!(ok(&mut interp, script.as_bytes()), b"ok");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn glob_finds_files() {
        let mut i = Interp::new();
        let dir = std::env::temp_dir().join(format!("tclrt_glob_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.tcl"), b"").unwrap();
        std::fs::write(dir.join("b.txt"), b"").unwrap();
        let cmd = format!("glob -nocomplain -tails -directory {} *.tcl", dir.display());
        assert_eq!(ok(&mut i, cmd.as_bytes()), b"a.tcl");
        let none = format!("glob -nocomplain -directory {} *.zzz", dir.display());
        assert_eq!(ok(&mut i, none.as_bytes()), b"");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `glob`'s option words are a
    /// `Tcl_GetIndexFromObj(…, "option", 0)` table (`globOptions[]`,
    /// `tclFileName.c`). This scan already rejected an unknown option exactly
    /// as C does — it just matched every name exactly, so nothing abbreviated
    /// and the lone `-` was `bad` rather than `ambiguous`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   glob -x a  -> bad option "-x": must be -directory, -join, -nocomplain,
    ///                 -path, -tails, -types, or --
    ///   glob - a   -> ambiguous option "-": must be <same>
    ///   glob -t …  -> ambiguous option "-t": must be <same>  (-tails/-types)
    ///   glob {}    -> .    (the empty word is a pattern, not an option)
    ///   glob -n /nonexistent* -> {}      (`-n` → -nocomplain)
    ///   glob -nocomplain -d <dir> -ta *.tcl -> the tails    (-d, -ta)
    #[test]
    fn glob_option_words_resolve_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be -directory, -join, -nocomplain, -path, -tails, -types, or --";
        let mut i = Interp::new();
        let err_of = |i: &mut Interp, src: &[u8]| {
            assert_eq!(i.eval_str(src), Code::Error, "expected an error");
            String::from_utf8_lossy(&i.result_bytes()).into_owned()
        };
        // Only a `-`-leading word reaches the table.
        assert_eq!(ok(&mut i, b"glob -nocomplain {}"), b"");
        // Unique prefixes resolve: `-n` is `-nocomplain`.
        assert_eq!(ok(&mut i, b"glob -n /nonexistent-zz/*"), b"");
        let dir = std::env::temp_dir().join(format!("tclrt_globopt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.tcl"), b"").unwrap();
        // `-d` is `-directory`, `-ta` is `-tails`, `-ty` is `-types`.
        let cmd = format!("glob -n -d {} -ta -ty f *.tcl", dir.display());
        assert_eq!(ok(&mut i, cmd.as_bytes()), b"a.tcl");
        assert_eq!(
            err_of(&mut i, b"glob -x a"),
            format!("bad option \"-x\": {MUST}")
        );
        assert_eq!(
            err_of(&mut i, b"glob - a"),
            format!("ambiguous option \"-\": {MUST}")
        );
        // `-t` prefixes both `-tails` and `-types`.
        assert_eq!(
            err_of(&mut i, b"glob -t d a"),
            format!("ambiguous option \"-t\": {MUST}")
        );
        // `-j` is `-join`, and `--` still ends the scan.
        let joined = format!("glob -n -d {} -j -- *.tcl", dir.display());
        assert_eq!(
            ok(&mut i, joined.as_bytes()),
            dir.join("a.tcl").display().to_string().as_bytes()
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
