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
use tcl_cmd_core::file_info::{FileAnswer, FileTime, Files, StatField};
use tcl_cmd_core::path::{self, PathReading};
use tcl_dialect::model::{surface_admits, SurfaceQuery};
use tcl_dialect::TclVersion;
use tcl_platform::{Filesystem, HostError};

use crate::interp::{new_string, obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// Register `source`, `file`, `glob`, `pwd`, `cd`.
pub fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"source", source_cmd);
    install_file(interp);
    interp.register_stock_builtin(b"glob", glob_cmd);
    interp.register_stock_builtin(b"pwd", pwd_cmd);
    interp.register_stock_builtin(b"cd", cd_cmd);
}

pub(crate) fn install_file(interp: &mut Interp) {
    const NAMES: &[&[u8]] = &[
        b"atime",
        b"attributes",
        b"channels",
        b"copy",
        b"delete",
        b"dirname",
        b"executable",
        b"exists",
        b"extension",
        b"home",
        b"isdirectory",
        b"isfile",
        b"join",
        b"link",
        b"lstat",
        b"mkdir",
        b"mtime",
        b"nativename",
        b"normalize",
        b"owned",
        b"pathtype",
        b"readable",
        b"readlink",
        b"rename",
        b"rootname",
        b"separator",
        b"size",
        b"split",
        b"stat",
        b"system",
        b"tail",
        b"tempdir",
        b"tempfile",
        b"tildeexpand",
        b"type",
        b"volumes",
        b"writable",
    ];
    let admitted = crate::environment::release_subcommands(
        interp.native_ensemble_profile_name(),
        "file",
        NAMES,
    );
    interp.register_stock_ensemble(
        tcl_native_model::EnsembleImplementationFamily::File,
        b"file",
        file_cmd,
        FILE_MEMBERS,
        admitted,
    );
}

macro_rules! file_members {
    ($($function:ident => $member:literal),+ $(,)?) => {
        const FILE_MEMBERS: &[(&[u8], crate::interp::BuiltinFn)] = &[
            $(($member, $function)),+
        ];
        $(fn $function(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
            interp.invoke_stock_worker(argv, &[b"file", $member], file_cmd)
        })+
    };
}

file_members! {
    stock_file_atime => b"atime",
    stock_file_attributes => b"attributes",
    stock_file_channels => b"channels",
    stock_file_copy => b"copy",
    stock_file_delete => b"delete",
    stock_file_dirname => b"dirname",
    stock_file_executable => b"executable",
    stock_file_exists => b"exists",
    stock_file_extension => b"extension",
    stock_file_home => b"home",
    stock_file_isdirectory => b"isdirectory",
    stock_file_isfile => b"isfile",
    stock_file_join => b"join",
    stock_file_link => b"link",
    stock_file_lstat => b"lstat",
    stock_file_mkdir => b"mkdir",
    stock_file_mtime => b"mtime",
    stock_file_nativename => b"nativename",
    stock_file_normalize => b"normalize",
    stock_file_owned => b"owned",
    stock_file_pathtype => b"pathtype",
    stock_file_readable => b"readable",
    stock_file_readlink => b"readlink",
    stock_file_rename => b"rename",
    stock_file_rootname => b"rootname",
    stock_file_separator => b"separator",
    stock_file_size => b"size",
    stock_file_split => b"split",
    stock_file_stat => b"stat",
    stock_file_system => b"system",
    stock_file_tail => b"tail",
    stock_file_tempdir => b"tempdir",
    stock_file_tempfile => b"tempfile",
    stock_file_tildeexpand => b"tildeexpand",
    stock_file_type => b"type",
    stock_file_volumes => b"volumes",
    stock_file_writable => b"writable",
}

fn as_str(b: &[u8]) -> &str {
    core::str::from_utf8(b).unwrap_or("")
}

// source

/// Read a file after the actual native source grammar selects its operands.
fn source_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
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
    let reached = source_in_scope(interp, argv, &arguments);
    let reached = arguments.finish(reached);
    drop(arguments);
    if operation.currency().ensure_current_or_refuse().is_err() {
        return Code::Error;
    }
    reached
}

fn source_in_scope(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    arguments: &crate::interp::native_arguments::OriginalArguments,
) -> Code {
    use tcl_native_model::source_file::{SourceFileGrammar, SourceFileSelection};
    let dialect = interp.native_invocation_dialect();
    let Some(grammar) = dialect.source_file_grammar() else {
        return interp.report_cmd_error(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("native source grammar")
                .into(),
        );
    };
    let Some(protocol) = dialect.native_source_file_protocol() else {
        return interp.report_cmd_error(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "native source file protocol",
            )
            .into(),
        );
    };
    let count = argv.len().saturating_sub(1);
    let selector = if count > 1 && grammar != SourceFileGrammar::Filename {
        match arguments.bytes(1) {
            Ok(bytes) => Some(bytes),
            Err(error) => return interp.report_cmd_error(error),
        }
    } else {
        None
    };
    let SourceFileSelection::Selected(selected) =
        grammar.select_original(count, selector.as_deref())
    else {
        return interp.wrong_args_for_invocation(argv, grammar.usage_suffix().as_bytes());
    };
    let prepared = tcl_cmd_core::encoding::prepare_source_file(
        &mut crate::interp::native_encoding_source::SourceOps {
            interpreter: interp,
            arguments,
            encoding_at: selected.encoding_at,
            reached: Vec::new(),
        },
        protocol,
        selected.path_at,
        selected.encoding_at,
    );
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(error) => return interp.report_cmd_error(arguments.retain_refusal(error)),
    };
    if let Err(error) = arguments.check_for(interp) {
        return interp.report_cmd_error(error);
    }
    let package_scope = selected
        .no_package
        .then(|| interp.take_package_file_scope());
    let code = interp.eval_sourced(&prepared.script, &prepared.path);
    if let Some(scope) = package_scope {
        interp.restore_package_file_scope(scope);
    }
    arguments.finish(code)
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

/// The argument-count error of the `file` subcommand `member`.
fn file_usage_error(interp: &mut Interp, member: &str) -> Code {
    let version = interp.runtime_version();
    let usage = tcl_cmd_core::file_usage::usage(member, version).unwrap_or_default();
    interp.wrong_args(usage.as_bytes())
}

fn file_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(
            if interp.runtime_version() < tcl_dialect::TclVersion::V8_6 {
                b"file option ?arg ...?"
            } else {
                b"file subcommand ?arg ...?"
            },
        );
    }
    let raw = obj_bytes(argv[1]);
    // The registry owns both the ensemble names and their release gates.
    // Resolve against the one environment selected for this interpreter so,
    // for example, Tcl 8.6 neither exposes Tcl 9's `tempdir` nor lets it
    // affect abbreviation uniqueness. The release name is a dialect *name*,
    // so it goes through the one ingress seam (`crate::environment`); the
    // ensemble is read off that environment's registry generation and gated
    // on its document authoring mask.
    let profile =
        crate::environment::profile_for_dialect(interp.runtime_version().dialect_profile_name());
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
        let option_count = match as_str(&sub) {
            "copy" | "rename" => argv
                .get(2)
                .is_some_and(|a| matches!(obj_bytes(*a).as_slice(), b"-force" | b"--")),
            "link" => argv.len() == 5,
            _ => false,
        };
        let argc = (argv.len().saturating_sub(2) - usize::from(option_count)) as u16;
        let no_paths = argc == 0
            && !tcl_cmd_core::file_usage::admits_no_paths(as_str(&sub), interp.runtime_version());
        if argc < *min || argc > *max || no_paths {
            return file_usage_error(interp, as_str(&sub));
        }
    }
    let arg = |n: usize| argv.get(n).map(|&a| obj_bytes(a));
    match sub.as_slice() {
        b"channels" => file_channels(interp, argv),
        // The `/`-based path text ops are the shared `tcl_cmd_core::path` core,
        // read as the emulated release reads a leading `//` and a `~`.
        b"dirname" | b"tail" => {
            let name = arg(2).unwrap_or_default();
            let release = interp.runtime_version();
            let host = interp.host();
            let part = path::part_name(&name, release, host.env(), host.filesystem()).map(|part| {
                let reading = PathReading::of_host(release);
                if sub.as_slice() == b"dirname" {
                    path::dirname(&part, reading).into_owned()
                } else {
                    path::tail(&part, reading).into_owned()
                }
            });
            path_result(interp, part)
        }
        b"rootname" => str_result(
            interp,
            path::rootname(&arg(2).unwrap_or_default(), reading(interp)),
        ),
        b"extension" => str_result(
            interp,
            path::extension(&arg(2).unwrap_or_default(), reading(interp)),
        ),
        b"home" => file_home(interp, argv),
        b"join" => {
            let parts: Vec<Vec<u8>> = argv[2..].iter().map(|&a| obj_bytes(a)).collect();
            str_result(interp, &path::join(&parts, reading(interp)))
        }
        b"split" => {
            let name = arg(2).unwrap_or_default();
            let elems: Vec<*mut TclObj> = path::split(&name, reading(interp))
                .iter()
                .map(|element| new_string(element))
                .collect();
            interp.set_result(interp.new_list_object(&elems));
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
        b"separator" => str_result(interp, reading(interp).separator().as_bytes()),
        b"nativename" => {
            let name = arg(2).unwrap_or_default();
            let release = interp.runtime_version();
            let host = interp.host();
            let native = path::native_name(&name, release, host.env()).map(Cow::into_owned);
            path_result(interp, native)
        }
        // `file pathtype name` — pure-syntax classification.
        b"pathtype" => {
            let kind = path::path_type(&arg(2).unwrap_or_default(), reading(interp));
            str_result(interp, kind.name().as_bytes())
        }
        b"tildeexpand" => file_tildeexpand(interp, argv),
        b"atime" | b"attributes" | b"copy" | b"delete" | b"executable" | b"exists"
        | b"isdirectory" | b"isfile" | b"link" | b"lstat" | b"mkdir" | b"mtime" | b"owned"
        | b"readable" | b"readlink" | b"rename" | b"size" | b"stat" | b"system" | b"tempdir"
        | b"tempfile" | b"type" | b"volumes" | b"writable" => {
            file_on_host(interp, as_str(&sub), &argv[2..])
        }
        _ => unreachable!("the registry admits only the subcommands above"),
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
    let version = interp.runtime_version();
    interp.report_cmd_error(tcl_cmd_core::file_usage::unknown_member(
        &visible, raw, version,
    ))
}

/// Runs the `file` subcommand `member`, which works on the host's files, on the
/// words after it.
fn file_on_host(interp: &mut Interp, member: &str, args: &[*mut TclObj]) -> Code {
    let words: Vec<Vec<u8>> = args.iter().map(|&word| obj_bytes(word)).collect();
    let words: Vec<&str> = words.iter().map(|word| as_str(word)).collect();
    let host = interp.host();
    let Some(files) = Files::new(&*host, interp.runtime_version()) else {
        return file_without_filesystem(interp, member, &words);
    };
    let which = if member == "atime" {
        FileTime::Access
    } else {
        FileTime::Modification
    };
    match (member, args) {
        ("stat" | "lstat", _) => file_stat(interp, &files, member, &words),
        ("tempfile", _) => file_tempfile(interp, &files, &words),
        ("atime" | "mtime", [_, seconds]) => {
            if let Err(error) = files.time(words[0], which) {
                return interp.report_cmd_error(error);
            }
            let seconds = match crate::typed_value::wide_int(*seconds) {
                Ok(seconds) => seconds,
                Err(error) => return interp.report_typed_error(&error),
            };
            let set = files.set_time(words[0], which, seconds);
            file_answer(interp, set.map(FileAnswer::Integer))
        }
        _ => match files.run(member, &words) {
            Some(answer) => file_answer(interp, answer),
            None => file_usage_error(interp, member),
        },
    }
}

fn file_answer(interp: &mut Interp, answer: Result<FileAnswer, CmdError>) -> Code {
    match answer {
        Ok(FileAnswer::Nothing) => str_result(interp, b""),
        Ok(FileAnswer::Truth(truth)) => bool_result(interp, truth),
        Ok(FileAnswer::Integer(integer)) => {
            interp.set_result(crate::obj::new_wide_int_obj(integer));
            Code::Ok
        }
        Ok(FileAnswer::Text(text)) => str_result(interp, text.as_bytes()),
        Ok(FileAnswer::List(items)) => {
            let items: Vec<*mut TclObj> = items
                .iter()
                .map(|item| new_string(item.as_bytes()))
                .collect();
            interp.set_result(interp.new_list_object(&items));
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

/// `file` on a host with no filesystem, where nothing exists.
fn file_without_filesystem(interp: &mut Interp, member: &str, words: &[&str]) -> Code {
    match (member, words) {
        (
            "exists" | "readable" | "writable" | "executable" | "isdirectory" | "isfile" | "owned",
            _,
        ) => bool_result(interp, false),
        ("size" | "atime" | "mtime" | "stat" | "lstat" | "type", [name, ..]) => {
            let release = interp.runtime_version();
            let context = format!("could not read \"{name}\"");
            interp.report_cmd_error(CmdError::host(context, &HostError::NotFound, release))
        }
        _ => interp.set_error(b"filesystem not available"),
    }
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
    PathReading::of_host(interp.runtime_version())
}

/// A path the shared core built, or the error it raised.
fn path_result(interp: &mut Interp, path: Result<Vec<u8>, CmdError>) -> Code {
    match path {
        Ok(path) => str_result(interp, &path),
        Err(error) => interp.report_cmd_error(error),
    }
}

fn one_path(interp: &mut Interp, argv: &[*mut TclObj], member: &str) -> Option<Vec<u8>> {
    if argv.len() != 3 {
        file_usage_error(interp, member);
        None
    } else {
        Some(obj_bytes(argv[2]))
    }
}

fn file_channels(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 3 {
        return file_usage_error(interp, "channels");
    }
    crate::cmd_chan::list_channels(interp, argv.get(2).copied())
}

fn file_home(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 3 {
        return file_usage_error(interp, "home");
    }
    let user = argv.get(2).map(|&a| obj_bytes(a)).unwrap_or_default();
    let release = interp.runtime_version();
    let host = interp.host();
    let home = path::home_directory(host.env(), &user, release);
    path_result(interp, home)
}

/// `file stat name ?varName?` and `file lstat name ?varName?`.
fn file_stat(interp: &mut Interp, files: &Files<'_>, member: &str, words: &[&str]) -> Code {
    let (name, variable) = match words {
        [name] if interp.runtime_version() >= TclVersion::V9_0 => (name, None),
        [name, variable] => (name, Some(variable.as_bytes())),
        _ => return file_usage_error(interp, member),
    };
    let fields = match files.stat_fields(name, member == "stat") {
        Ok(fields) => fields,
        Err(error) => return interp.report_cmd_error(error),
    };
    let object = |value| match value {
        StatField::Integer(value) => crate::obj::new_wide_int_obj(value),
        StatField::Kind(kind) => new_string(kind.as_bytes()),
    };
    let Some(variable) = variable else {
        let items: Vec<*mut TclObj> = fields
            .into_iter()
            .flat_map(|(field, value)| [new_string(field.as_bytes()), object(value)])
            .collect();
        interp.set_result(interp.new_list_object(&items));
        return Code::Ok;
    };
    if let Err(error) = tcl_cmd_core::file_info::check_stat_variable(variable) {
        return interp.report_cmd_error(error);
    }
    for (field, value) in fields {
        let value = object(value);
        if let Err(error) = interp.var_set_elem(variable, field.as_bytes(), value) {
            crate::interp::drop_fresh(value);
            let name = [variable, b"(", field.as_bytes(), b")"].concat();
            return crate::builtins::var_error(interp, &name, error);
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `file tempfile ?nameVar? ?template?`: a channel on a new file, which has no
/// name left where no variable takes it.
fn file_tempfile(interp: &mut Interp, files: &Files<'_>, words: &[&str]) -> Code {
    let version = interp.runtime_version();
    let name = match files.temporary_file(words.get(1).copied().unwrap_or_default()) {
        Ok(name) => name,
        Err(error) => return interp.report_cmd_error(error),
    };
    let access = tcl_cmd_core::channel::resolve_open_access_mode(version, "r+")
        .expect("`r+` is an access mode");
    let opened = interp.channels.borrow_mut().open(&name, access, version);
    let channel = match opened {
        Ok(channel) => channel,
        Err(error) => {
            files.forget_temporary_file(&name);
            let error = HostError::from_io(&error);
            return interp.report_cmd_error(CmdError::host(
                "can't create temporary file",
                &error,
                version,
            ));
        }
    };
    if let Some(variable) = words.first() {
        let value = new_string(name.as_bytes());
        if let Err(error) = crate::cmd_error::set_var_or_elem(interp, variable.as_bytes(), value) {
            crate::interp::drop_fresh(value);
            interp.channels.borrow_mut().forget(&channel);
            return crate::builtins::var_error(interp, variable.as_bytes(), error);
        }
    } else {
        files.forget_temporary_file(&name);
    }
    interp.set_result_bytes(&channel);
    Code::Ok
}

fn file_tildeexpand(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(name) = one_path(interp, argv, "tildeexpand") else {
        return Code::Error;
    };
    let release = interp.runtime_version();
    let host = interp.host();
    let expanded = path::tilde_expand(&name, release, host.env()).map(Cow::into_owned);
    path_result(interp, expanded)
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

/// `glob ?-nocomplain? ?-directory dir? ?-tails? ?-join? ?--? pattern ...` —
/// filesystem name matching.
fn glob_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let version = interp.runtime_version();
    let jim = interp.native_invocation_dialect().family() == Some(tcl_dialect::model::Family::Jim);
    let args = &argv[1..];
    let options =
        match tcl_cmd_core::filesystem_glob::GlobOptions::parse(interp, args, version, jim) {
            Ok(options) => options,
            Err(error) => return interp.report_cmd_error(error),
        };
    let directory = options.base.map(|base| obj_bytes(args[base.index()]));
    // Patterns: each remaining arg, or (with -join) all joined into one.
    let pats: Vec<Vec<u8>> = args[options.patterns_start..]
        .iter()
        .map(|&a| obj_bytes(a))
        .collect();
    let patterns: Vec<Vec<u8>> = if options.join {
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
    if let (false, Some(fs)) = (jim, fs) {
        let system = tcl_cmd_core::filesystem_glob::GlobSystem::host();
        let base = base.as_deref();
        hits = match options.c_matches(fs, host.env(), system, base, &patterns, version) {
            Ok(hits) => hits,
            Err(error) => return interp.report_cmd_error(error),
        };
    } else {
        for pat in &patterns {
            glob_one(
                fs,
                base.as_deref(),
                pat,
                options.tails,
                &options.types,
                &mut hits,
            );
        }
        hits.sort();
        hits.dedup();
        if hits.is_empty() {
            if let Some(error) = options.no_match(&patterns, version, jim) {
                return interp.report_cmd_error(error);
            }
        }
    }
    let objs: Vec<*mut TclObj> = hits.iter().map(|h| new_string(h)).collect();
    interp.set_result(interp.new_list_object(&objs));
    Code::Ok
}

/// Match one glob pattern against the filesystem, pushing results (full paths,
/// or just the tail when `tails`) onto `hits`. `fs` is the host filesystem
/// (`None` ⇒ no VFS ⇒ no matches).
fn glob_one(
    fs: Option<&dyn Filesystem>,
    directory: Option<&[u8]>,
    pattern: &[u8],
    tails: bool,
    types: &tcl_cmd_core::filesystem_glob::GlobTypes,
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
    fs: Option<&dyn Filesystem>,
    dir: &[u8],
    prefix: &[u8],
    segs: &[&[u8]],
    idx: usize,
    types: &tcl_cmd_core::filesystem_glob::GlobTypes,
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
    let Some(names) = fs.and_then(|fs| fs.read_dir(as_str(dir)).ok()) else {
        return;
    };
    for name in names {
        let name_b = name.as_bytes();
        if !glob_seg_match(seg, name_b) {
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
            // Apply file-kind and permission filters.
            if !fs.is_some_and(|fs| types.matches(fs, as_str(&child_path))) {
                continue;
            }
            hits.push(child_prefix);
        } else {
            walk(fs, &child_path, &child_prefix, segs, idx + 1, types, hits);
        }
    }
}

/// Whether a single path segment matches a glob segment. A literal segment (no
/// glob metacharacters) matches by equality; otherwise by `string match`.
fn glob_seg_match(pat: &[u8], name: &[u8]) -> bool {
    if pat.iter().any(|&c| matches!(c, b'*' | b'?' | b'[' | b'\\')) {
        // Hidden files (leading `.`) only match an explicit leading `.` (Unix).
        if name.starts_with(b".") && !pat.starts_with(b".") {
            return false;
        }
        tcl_syntax::glob::string_match(as_str(pat), as_str(name))
    } else {
        pat == name
    }
}

#[cfg(test)]
mod tests;
