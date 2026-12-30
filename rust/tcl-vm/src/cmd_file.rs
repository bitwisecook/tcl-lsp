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

//! Platform commands: `pwd`, `cd`, `file`, `glob`, `exec`.
//!
//! Path manipulation subcommands (`join`/`dirname`/`tail`/…) are pure string
//! operations; the query/mutation subcommands (`exists`/`mtime`/`mkdir`/…),
//! `pwd`/`cd`/`glob`, and `exec` reach the host through the [`tcl_platform`]
//! capability seam ([`Vm::host`](crate::interp::Vm)) — the filesystem/env on a
//! [`NativeHost`](crate::host_native::NativeHost), subprocess via
//! `host.process()` (absent → the faithful "unsupported" error).

use std::borrow::Cow;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::file_info::{FileAnswer, FileTime, Files, StatField};
use tcl_cmd_core::path::{self, PathReading};
use tcl_platform::{Filesystem, HostError};
use tcl_runtime_api::Completion;

use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("pwd", cmd_pwd);
    vm.register_stock_builtin("cd", cmd_cd);
    register_file(vm);
    vm.register_stock_builtin("glob", cmd_glob);
    vm.register_stock_builtin("exec", cmd_exec);
}

fn register_file(vm: &mut Vm) {
    use tcl_native_model::EnsembleImplementationFamily;
    let Some(namespace) = vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(EnsembleImplementationFamily::File)
    else {
        vm.register_stock_builtin("file", cmd_file);
        return;
    };
    let members = crate::environment::release_subcommands(
        vm.actual_native_execution_profile().name,
        "file",
        FILE_SUBS,
    );
    vm.register_stock_namespace_ensemble("file", namespace, FILE_MEMBERS, members);
}

pub(crate) fn refresh_profile(vm: &mut Vm) {
    if vm.stock_native_identity("file").as_deref() != Some("file") {
        return;
    }
    for &(member, _) in FILE_MEMBERS {
        let target = tcl_syntax::naming::rooted_member_key("::tcl::file", member);
        if vm.stock_native_identity(&target).as_deref()
            == tcl_syntax::naming::unroot_rooted_key(&target)
        {
            vm.remove_registered_command(
                tcl_syntax::naming::unroot_rooted_key(&target).unwrap_or(&target),
            );
        }
    }
    register_file(vm);
    if vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::File)
        .is_none()
    {
        vm.retire_unused_stock_ensemble_namespace("file");
    }
}

macro_rules! file_members {
    ($($function:ident => $member:literal),+ $(,)?) => {
        const FILE_MEMBERS: &[(&str, crate::command::BuiltinFn)] = &[
            $(($member, $function)),+
        ];
        $(fn $function(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
            let mut invocation = Vec::with_capacity(args.len() + 1);
            invocation.push(Value::string($member));
            invocation.extend_from_slice(args);
            cmd_file(vm, &invocation)
        })+
    };
}

file_members! {
    stock_file_atime => "atime",
    stock_file_attributes => "attributes",
    stock_file_channels => "channels",
    stock_file_copy => "copy",
    stock_file_delete => "delete",
    stock_file_dirname => "dirname",
    stock_file_executable => "executable",
    stock_file_exists => "exists",
    stock_file_extension => "extension",
    stock_file_home => "home",
    stock_file_isdirectory => "isdirectory",
    stock_file_isfile => "isfile",
    stock_file_join => "join",
    stock_file_link => "link",
    stock_file_lstat => "lstat",
    stock_file_mkdir => "mkdir",
    stock_file_mtime => "mtime",
    stock_file_nativename => "nativename",
    stock_file_normalize => "normalize",
    stock_file_owned => "owned",
    stock_file_pathtype => "pathtype",
    stock_file_readable => "readable",
    stock_file_readlink => "readlink",
    stock_file_rename => "rename",
    stock_file_rootname => "rootname",
    stock_file_separator => "separator",
    stock_file_size => "size",
    stock_file_split => "split",
    stock_file_stat => "stat",
    stock_file_system => "system",
    stock_file_tail => "tail",
    stock_file_tempdir => "tempdir",
    stock_file_tempfile => "tempfile",
    stock_file_tildeexpand => "tildeexpand",
    stock_file_type => "type",
    stock_file_volumes => "volumes",
    stock_file_writable => "writable",
}

/// `exec ?switches? arg ?arg ...?` — run a subprocess via the shared
/// [`tcl_cmd_core::platform::exec`] body over `host.process()`, with the
/// switch table the registry spec makes available under the active profile.
/// On a host
/// without subprocess support (every WASM target, a sandbox) it yields the
/// faithful "unsupported" Tcl error rather than running — the capability model
/// in action. The host handle is cloned (`host_rc`) so it can be passed
/// alongside the `&mut Vm` the shared helper takes as its `ValueOps`.
fn cmd_exec(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let host = vm.host_rc();
    let profile = vm.dialect_profile();
    let release = vm.runtime_version();
    let resolve = |word: &str| tcl_registry::resolve_exec_switch(profile, word);
    match tcl_cmd_core::platform::exec(vm, &*host, release, resolve, args) {
        Ok(v) => ok(v),
        Err(e) => crate::command::completion_from_cmd_error(vm, e),
    }
}

fn cmd_pwd(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !args.is_empty() {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"pwd\"",
        );
    }
    match vm.host().env().cwd() {
        Ok(p) => ok(Value::string(p)),
        Err(e) => host_error(vm, "error getting working directory name", &e),
    }
}

fn cmd_cd(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let env = vm.host().env();
    let dir = match args {
        [] => env.get("HOME").unwrap_or_else(|| "/".to_string()),
        [d] => d.to_str().to_string(),
        _ => {
            return crate::command::native_wrong_arguments_message(
                vm,
                "wrong # args: should be \"cd ?dirName?\"",
            );
        }
    };
    match env.chdir(&dir) {
        Ok(()) => ok(Value::empty()),
        Err(e) => host_error(
            vm,
            &format!("couldn't change working directory to \"{dir}\""),
            &e,
        ),
    }
}

/// Wrap a `tcl_cmd_core::path` op's byte-slice result as a `Value`. Paths come
/// from `Value`s (UTF-8), and the `/`/`.`-split slice stays valid UTF-8.
fn path_str(bytes: &[u8]) -> Completion<Value> {
    ok(Value::string(std::str::from_utf8(bytes).unwrap_or("")))
}

/// `file`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it — the
/// full Tcl 9 table.
///
/// It is filtered to the emulated release before use
/// ([`crate::environment::release_subcommands`]): `home`, `tempdir` and
/// `tildeexpand` are Tcl 9 additions, and under an 8.6 pin they must neither
/// resolve nor take part in the prefix scan — `file te` is a unique prefix of
/// `tempfile` on 8.6.16 and ambiguous on 9.0.4.
const FILE_SUBS: &[&str] = &[
    "atime",
    "attributes",
    "channels",
    "copy",
    "delete",
    "dirname",
    "executable",
    "exists",
    "extension",
    "home",
    "isdirectory",
    "isfile",
    "join",
    "link",
    "lstat",
    "mkdir",
    "mtime",
    "nativename",
    "normalize",
    "owned",
    "pathtype",
    "readable",
    "readlink",
    "rename",
    "rootname",
    "separator",
    "size",
    "split",
    "stat",
    "system",
    "tail",
    "tempdir",
    "tempfile",
    "tildeexpand",
    "type",
    "volumes",
    "writable",
];

/// Resolve a `file` subcommand word to its canonical name through the shared
/// ensemble owner: exact match wins, else a unique prefix — so `file ext`
/// resolves to `extension` (cmdAH.test). `subs` is the emulated release's
/// table ([`file_subcommands`]). `None` ⇒ no match or ambiguous.
fn canonical_file_sub<'a>(subs: &[&'a str], sub: &[u8]) -> Option<&'a str> {
    tcl_cmd_core::ensemble::resolve_subcommand(subs, sub, true).map(|index| subs[index])
}

/// The platform-independent path-text subcommands of `file` (no filesystem
/// access): `join`, `dirname`, `tail`, `extension`, `rootname`, `split`,
/// `normalize`, `nativename`, `pathtype`, `home`, `tildeexpand`,
/// `separator`. The `/`-based path text
/// ops are the shared `tcl_cmd_core::path` core (platform-independent, unlike
/// `std::path::Path`). Returns `None` for any other
/// subcommand so the caller falls through to the filesystem-backed ops.
fn file_path_op(vm: &mut Vm, canon: &str, rest: &[Value]) -> Option<Completion<Value>> {
    let release = vm.runtime_version();
    let reading = PathReading::of_host(release);
    Some(match canon {
        "join" if rest.is_empty() => file_usage_error(vm, canon),
        "separator" if rest.len() > 1 => file_usage_error(vm, canon),
        "join" => {
            let names: Vec<String> = rest.iter().map(|name| name.to_str().to_string()).collect();
            path_str(&path::join(&names, reading))
        }
        "dirname" | "tail" => match rest {
            [p] => {
                let name = p.to_str();
                let host = vm.host_rc();
                match path::part_name(name.as_bytes(), release, host.env(), host.filesystem()) {
                    Ok(part) if canon == "dirname" => path_str(&path::dirname(&part, reading)),
                    Ok(part) => path_str(&path::tail(&part, reading)),
                    Err(error) => vm.cmd_error(error),
                }
            }
            _ => file_usage_error(vm, canon),
        },
        "extension" => match rest {
            [p] => path_str(path::extension(p.to_str().as_bytes(), reading)),
            _ => file_usage_error(vm, "extension"),
        },
        "rootname" => match rest {
            [p] => path_str(path::rootname(p.to_str().as_bytes(), reading)),
            _ => file_usage_error(vm, "rootname"),
        },
        "split" => match rest {
            [p] => ok(Value::list(
                path::split(p.to_str().as_bytes(), reading)
                    .iter()
                    .map(|element| Value::string(std::str::from_utf8(element).unwrap_or("")))
                    .collect(),
            )),
            _ => file_usage_error(vm, "split"),
        },
        "normalize" | "nativename" => match rest {
            [p] => {
                let name = p.to_str();
                let host = vm.host_rc();
                let built = if canon == "normalize" {
                    path::normalize(name.as_bytes(), release, host.env(), host.filesystem())
                } else {
                    path::native_name(name.as_bytes(), release, host.env()).map(Cow::into_owned)
                };
                match built {
                    Ok(built) => path_str(&built),
                    Err(error) => vm.cmd_error(error),
                }
            }
            _ => file_usage_error(vm, canon),
        },
        "pathtype" => match rest {
            [p] => ok(Value::string(
                path::path_type(p.to_str().as_bytes(), reading).name(),
            )),
            _ => file_usage_error(vm, "pathtype"),
        },
        "home" | "tildeexpand" => {
            let host = vm.host_rc();
            let built = match (canon, rest) {
                ("home", []) => path::home_directory(host.env(), b"", release),
                ("home", [user]) => {
                    path::home_directory(host.env(), user.to_str().as_bytes(), release)
                }
                ("tildeexpand", [p]) => {
                    path::tilde_expand(p.to_str().as_bytes(), release, host.env())
                        .map(Cow::into_owned)
                }
                _ => return Some(file_usage_error(vm, canon)),
            };
            match built {
                Ok(built) => path_str(&built),
                Err(error) => vm.cmd_error(error),
            }
        }
        "separator" => ok(Value::string(reading.separator())),
        _ => return None,
    })
}

pub(crate) fn file_channels(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let pattern = match rest {
        [] => None,
        [pattern] => match vm.native_name_operand_bytes_checked(pattern) {
            Ok(bytes) => Some(bytes),
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        },
        _ => {
            return file_usage_error(vm, "channels");
        }
    };
    ok(Value::list(
        vm.channel_names()
            .filter(|name| {
                pattern.as_ref().is_none_or(|pattern| {
                    tcl_syntax::glob::string_match_bytes(pattern, name.as_bytes())
                })
            })
            .map(Value::string)
            .collect(),
    ))
}

fn cmd_file(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return crate::command::native_wrong_arguments_message(
            vm,
            if vm.runtime_version() < tcl_dialect::TclVersion::V8_6 {
                "wrong # args: should be \"file option ?arg ...?\""
            } else {
                "wrong # args: should be \"file subcommand ?arg ...?\""
            },
        );
    };
    let s = |v: &Value| v.to_str().to_string();
    let sub_bytes = match vm.native_name_operand_bytes_checked(sub) {
        Ok(bytes) => bytes,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let subs = crate::environment::release_subcommands(
        vm.actual_native_execution_profile().name,
        "file",
        FILE_SUBS,
    );
    // A miss reports here rather than falling through with the raw word: the
    // arms below match on the canonical name, so a word the *pinned release*
    // does not have would otherwise still dispatch.
    let Some(canon) = canonical_file_sub(subs, &sub_bytes) else {
        let version = vm.runtime_version();
        return vm.cmd_error(tcl_cmd_core::file_usage::unknown_member(
            subs, &sub_bytes, version,
        ));
    };
    // Pure path-text subcommands (no filesystem access) are handled first; the
    // rest fall through to the filesystem-backed ops below.
    if rest.is_empty() && !tcl_cmd_core::file_usage::admits_no_paths(canon, vm.runtime_version()) {
        return file_usage_error(vm, canon);
    }
    if let Some(c) = file_path_op(vm, canon, rest) {
        return c;
    }
    let words = rest.iter().map(s).collect::<Vec<_>>();
    let words = words.iter().map(String::as_str).collect::<Vec<_>>();
    let time = match canon {
        "atime" => Some(FileTime::Access),
        "mtime" => Some(FileTime::Modification),
        _ => None,
    };
    let host = vm.host_rc();
    let Some(files) = Files::new(&*host, vm.runtime_version()) else {
        return file_without_filesystem(vm, canon, rest);
    };
    match (canon, rest) {
        ("channels", _) => file_channels(vm, rest),
        ("stat" | "lstat", _) => file_stat(vm, &files, canon, &words),
        ("tempfile", _) => file_temporary(vm, &files, rest, &words),
        (_, [_, seconds]) if time.is_some() => {
            let which = time.unwrap_or(FileTime::Access);
            if let Err(error) = files.time(words[0], which) {
                return vm.cmd_error(error);
            }
            let seconds = match tcl_syntax::value::ValueOps::as_int(vm, seconds) {
                Ok(seconds) => seconds,
                Err(error) => {
                    return crate::command::completion_from_cmd_error(vm, error.into());
                }
            };
            match files.set_time(words[0], which, seconds) {
                Ok(seconds) => ok(Value::int(seconds)),
                Err(error) => vm.cmd_error(error),
            }
        }
        _ => match files.run(canon, &words) {
            Some(Ok(answer)) => ok(file_answer(answer)),
            Some(Err(error)) => vm.cmd_error(error),
            None => file_usage_error(vm, canon),
        },
    }
}

fn file_answer(answer: FileAnswer) -> Value {
    match answer {
        FileAnswer::Nothing => Value::empty(),
        FileAnswer::Truth(truth) => Value::bool(truth),
        FileAnswer::Integer(integer) => Value::int(integer),
        FileAnswer::Text(text) => Value::string(text),
        FileAnswer::List(items) => Value::list(items.into_iter().map(Value::string).collect()),
    }
}

/// `file` on a host with no filesystem: nothing exists, so nothing is deleted.
fn file_without_filesystem(vm: &mut Vm, member: &str, rest: &[Value]) -> Completion<Value> {
    match member {
        "channels" => file_channels(vm, rest),
        "exists" | "readable" | "writable" | "executable" | "isdirectory" | "isfile" | "owned" => {
            ok(Value::bool(false))
        }
        "delete" => ok(Value::empty()),
        "mkdir" => err("can't create directory: filesystem not available"),
        _ => match rest {
            [name, ..]
                if matches!(
                    member,
                    "size" | "atime" | "mtime" | "stat" | "lstat" | "type"
                ) =>
            {
                let context = format!("could not read \"{}\"", name.to_str());
                host_error(vm, &context, &HostError::NotFound)
            }
            _ => err("filesystem not available"),
        },
    }
}

/// `file stat name ?varName?` and `file lstat name ?varName?`.
fn file_stat(vm: &mut Vm, files: &Files<'_>, member: &str, words: &[&str]) -> Completion<Value> {
    let (name, variable) = match words {
        [name] if vm.runtime_version() >= tcl_dialect::TclVersion::V9_0 => (name, None),
        [name, variable] => (name, Some(variable)),
        _ => return file_usage_error(vm, member),
    };
    let fields = match files.stat_fields(name, member == "stat") {
        Ok(fields) => fields,
        Err(error) => return vm.cmd_error(error),
    };
    let fields = fields.into_iter().map(|(field, value)| {
        let value = match value {
            StatField::Integer(value) => Value::int(value),
            StatField::Kind(kind) => Value::string(kind),
        };
        (field, value)
    });
    let Some(variable) = variable else {
        return ok(Value::list(
            fields
                .flat_map(|(field, value)| [Value::string(field), value])
                .collect(),
        ));
    };
    if let Err(error) = tcl_cmd_core::file_info::check_stat_variable(variable.as_bytes()) {
        return vm.cmd_error(error);
    }
    for (field, value) in fields {
        if let Err(refused) =
            vm.store_elem_result_bytes(variable.as_bytes(), field.as_bytes(), value)
        {
            return refused;
        }
    }
    ok(Value::empty())
}

/// `file tempfile ?nameVar? ?template?`: a channel on a new file, which has no
/// name left where no variable takes it.
fn file_temporary(
    vm: &mut Vm,
    files: &Files<'_>,
    rest: &[Value],
    words: &[&str],
) -> Completion<Value> {
    if words.len() > 2 {
        return file_usage_error(vm, "tempfile");
    }
    let name = match files.temporary_file(words.get(1).copied().unwrap_or_default()) {
        Ok(name) => name,
        Err(error) => return vm.cmd_error(error),
    };
    let channel = match crate::cmd_chan::open_temporary(vm, &name) {
        Ok(channel) => channel,
        Err(error) => {
            files.forget_temporary_file(&name);
            return host_error(vm, "can't create temporary file", &error);
        }
    };
    let Some(variable) = rest.first() else {
        files.forget_temporary_file(&name);
        return ok(Value::string(channel));
    };
    if let Err(refused) = vm.store_var_result(&variable.to_str(), Value::string(name)) {
        vm.remove_channel(&channel);
        return refused;
    }
    ok(Value::string(channel))
}

/// The argument-count error of the `file` subcommand `member`.
fn file_usage_error(vm: &mut Vm, member: &str) -> Completion<Value> {
    let usage = tcl_cmd_core::file_usage::usage(member, vm.runtime_version()).unwrap_or_default();
    crate::command::native_wrong_args(vm, &usage)
}

/// `Tcl_PosixError` for a failed host call.
fn host_error(vm: &mut Vm, context: &str, error: &HostError) -> Completion<Value> {
    let release = vm.runtime_version();
    vm.cmd_error(CmdError::host(context, error, release))
}

/// A directory and one of its entries joined on the shared path core, the
/// entry read as the literal name it is (a `~` in it names no home).
fn file_join(base: &str, name: &str) -> String {
    String::from_utf8(path::join(&[base, name], PathReading::Tcl9)).unwrap_or_default()
}

/// `glob ?-nocomplain? ?-directory dir? ?-tails? ?-types list? ?-join? ?--?
/// pattern ...` — minimal matching against the directory's entries.
fn cmd_glob(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    let jim = vm.native_invocation_dialect().family() == Some(tcl_dialect::model::Family::Jim);
    let options = match tcl_cmd_core::filesystem_glob::GlobOptions::parse(vm, args, version, jim) {
        Ok(options) => options,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let dir = options
        .base
        .map(|base| args[base.index()].to_str().to_string());
    let patterns = &args[options.patterns_start..];
    if !jim {
        let mut words = Vec::with_capacity(patterns.len());
        for pattern in patterns {
            let bytes = match vm.native_name_operand_bytes_checked(pattern) {
                Ok(bytes) => bytes,
                Err(error) => return crate::command::completion_from_cmd_error(vm, error),
            };
            words.push(bytes.to_vec());
        }
        if options.join {
            words = vec![path::join(&words, PathReading::of_host(version))];
        }
        let directory = if let Some(base) = options.base {
            match vm.native_name_operand_bytes_checked(&args[base.index()]) {
                Ok(bytes) => Some(bytes),
                Err(error) => return crate::command::completion_from_cmd_error(vm, error),
            }
        } else {
            None
        };
        if let Some(filesystem) = vm.host().filesystem() {
            let system = tcl_cmd_core::filesystem_glob::GlobSystem::host();
            let env = vm.host().env();
            let base = directory.as_deref();
            return match options.c_matches(filesystem, env, system, base, &words, version) {
                Ok(hits) => ok(Value::list(
                    hits.into_iter().map(Value::from_string_bytes).collect(),
                )),
                Err(error) => crate::command::completion_from_cmd_error(vm, error),
            };
        }
    }
    let base = dir.clone().unwrap_or_else(|| ".".to_string());
    let mut results: Vec<String> = Vec::new();
    let Some(filesystem) = vm.host().filesystem() else {
        return ok(Value::list(Vec::new()));
    };
    if options.join {
        glob_join(filesystem, &base, patterns, &mut results);
    } else if let Ok(entries) = filesystem.read_dir(&base) {
        for name in entries {
            let matches = patterns
                .iter()
                .any(|p| tcl_syntax::glob::string_match(&p.to_str(), &name));
            if matches {
                let full = if dir.is_some() {
                    file_join(&base, &name)
                } else {
                    name
                };
                results.push(full);
            }
        }
    }
    let value = finish_glob_results(
        filesystem,
        &base,
        dir.is_some(),
        &options.types,
        options.tails,
        results,
    );
    if value.is_empty() {
        let mut words: Vec<_> = patterns
            .iter()
            .map(|p| p.to_str().as_bytes().to_vec())
            .collect();
        if options.join {
            words = vec![path::join(&words, PathReading::of_host(version))];
        }
        if let Some(error) = options.no_match(&words, version, jim) {
            return crate::command::completion_from_cmd_error(vm, error);
        }
    }
    ok(Value::list(value.into_iter().map(Value::string).collect()))
}

fn finish_glob_results(
    filesystem: &dyn Filesystem,
    base: &str,
    qualified: bool,
    types: &tcl_cmd_core::filesystem_glob::GlobTypes,
    tails: bool,
    mut results: Vec<String>,
) -> Vec<String> {
    // `-types` filters on the entry's real path; `-tails` then reports each hit
    // relative to the `-directory`/`-path` root, as C does.
    let prefix = format!("{}/", base.trim_end_matches('/'));
    results.retain(|r| {
        let probe = if qualified {
            r.clone()
        } else {
            file_join(base, r)
        };
        types.matches(filesystem, &probe)
    });
    if tails {
        for r in &mut results {
            if let Some(rest) = r.strip_prefix(&prefix) {
                *r = rest.to_owned();
            }
        }
    }
    results.sort();
    results
}

fn glob_join(
    filesystem: &dyn Filesystem,
    directory: &str,
    patterns: &[Value],
    results: &mut Vec<String>,
) {
    let Some((pattern, remaining)) = patterns.split_first() else {
        results.push(directory.to_owned());
        return;
    };
    let Ok(entries) = filesystem.read_dir(directory) else {
        return;
    };
    for entry in entries {
        if tcl_syntax::glob::string_match(&pattern.to_str(), &entry) {
            let path = file_join(directory, &entry);
            if remaining.is_empty() {
                results.push(path);
            } else {
                glob_join(filesystem, &path, remaining, results);
            }
        }
    }
}
