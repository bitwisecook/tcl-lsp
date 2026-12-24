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
use tcl_cmd_core::files::{Attributes, FileTime, Files};
use tcl_cmd_core::path::{self, PathReading};
use tcl_platform::{Access, Filesystem};
use tcl_runtime_api::Completion;

use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("pwd", cmd_pwd);
    vm.register("cd", cmd_cd);
    vm.register("file", cmd_file);
    vm.register("glob", cmd_glob);
    vm.register("exec", cmd_exec);
}

/// `exec ?switches? arg ?arg ...?` — run a subprocess via the shared
/// [`tcl_cmd_core::platform::exec`] body over `host.process()`. On a host
/// without subprocess support (every WASM target, a sandbox) it yields the
/// faithful "unsupported" Tcl error rather than running — the capability model
/// in action. The host handle is cloned (`host_rc`) so it can be passed
/// alongside the `&mut Vm` the shared helper takes as its `ValueOps`.
fn cmd_exec(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let host = vm.host_rc();
    let release = vm.runtime_version();
    let encoding = vm.system_encoding();
    match tcl_cmd_core::platform::exec(vm, &*host, args, release, encoding) {
        Ok(v) => ok(v),
        Err(e) => vm.cmd_error(e),
    }
}

fn cmd_pwd(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !args.is_empty() {
        return err("wrong # args: should be \"pwd\"");
    }
    match vm.host().env().cwd() {
        Ok(p) => ok(Value::string(p)),
        Err(e) => err(format!("error getting working directory name: {e}")),
    }
}

fn cmd_cd(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let env = vm.host().env();
    let dir = match args {
        [] => env.get("HOME").unwrap_or_else(|| "/".to_string()),
        [d] => d.to_str().to_string(),
        _ => return err("wrong # args: should be \"cd ?dirName?\""),
    };
    match env.chdir(&dir) {
        Ok(()) => ok(Value::empty()),
        Err(e) => err(format!(
            "couldn't change working directory to \"{dir}\": {e}"
        )),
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
fn canonical_file_sub<'a>(subs: &[&'a str], sub: &str) -> Option<&'a str> {
    tcl_cmd_core::ensemble::resolve_subcommand(subs, sub.as_bytes(), true).map(|index| subs[index])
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
    let reading = PathReading::of_release(release);
    Some(match canon {
        "join" if rest.is_empty() => err_wrong_args("file join name ?name ...?"),
        "separator" if rest.len() > 1 => err_wrong_args("file separator ?name?"),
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
            _ => err(format!("wrong # args: should be \"file {canon} name\"")),
        },
        "extension" => match rest {
            [p] => path_str(path::extension(p.to_str().as_bytes())),
            _ => err("wrong # args: should be \"file extension name\""),
        },
        "rootname" => match rest {
            [p] => path_str(path::rootname(p.to_str().as_bytes())),
            _ => err("wrong # args: should be \"file rootname name\""),
        },
        "split" => match rest {
            [p] => ok(Value::list(
                path::split(p.to_str().as_bytes(), reading)
                    .iter()
                    .map(|element| Value::string(std::str::from_utf8(element).unwrap_or("")))
                    .collect(),
            )),
            _ => err("wrong # args: should be \"file split name\""),
        },
        "normalize" | "nativename" => match rest {
            [p] => {
                let name = p.to_str();
                let host = vm.host_rc();
                let built = if canon == "normalize" {
                    path::normalize(name.as_bytes(), release, host.env(), host.filesystem())
                } else {
                    path::translate(name.as_bytes(), release, host.env()).map(Cow::into_owned)
                };
                match built {
                    Ok(built) => path_str(&built),
                    Err(error) => vm.cmd_error(error),
                }
            }
            _ => err(format!("wrong # args: should be \"file {canon} name\"")),
        },
        "pathtype" => match rest {
            [p] => ok(Value::string(
                path::path_type(p.to_str().as_bytes(), reading).name(),
            )),
            _ => err("wrong # args: should be \"file pathtype name\""),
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
                ("home", _) => return Some(err("wrong # args: should be \"file home ?user?\"")),
                _ => return Some(err("wrong # args: should be \"file tildeexpand path\"")),
            };
            match built {
                Ok(built) => path_str(&built),
                Err(error) => vm.cmd_error(error),
            }
        }
        "separator" => ok(Value::string("/")),
        _ => return None,
    })
}

fn cmd_file(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"file subcommand ?arg ...?\"");
    };
    let sub_str = sub.to_str();
    let subs = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "file",
        FILE_SUBS,
    );
    // A miss reports here rather than falling through with the raw word: the
    // arms below match on the canonical name, so a word the *pinned release*
    // does not have would otherwise still dispatch.
    let Some(canon) = canonical_file_sub(subs, &sub_str) else {
        return crate::command::completion_from_cmd_error(
            tcl_cmd_core::ensemble::shipped_subcommand_error(
                "file",
                subs,
                sub_str.as_bytes(),
                vm.runtime_version(),
            ),
        );
    };
    // Pure path-text subcommands (no filesystem access) are handled first; the
    // rest fall through to the filesystem-backed ops below.
    if let Some(c) = file_path_op(vm, canon, rest) {
        return c;
    }
    match canon {
        "exists" => bool_query(vm, canon, rest, |fs, p| fs.exists(p)),
        "isdirectory" => bool_query(vm, canon, rest, |fs, p| {
            fs.metadata(p).is_ok_and(|m| m.is_dir)
        }),
        "isfile" => bool_query(vm, canon, rest, |fs, p| {
            fs.metadata(p).is_ok_and(|m| m.is_file)
        }),
        "channels" => match rest {
            [] => ok(vm.channel_names(None)),
            [pattern] => ok(vm.channel_names(Some(&pattern.to_str()))),
            _ => err_wrong_args("file channels ?pattern?"),
        },
        "delete" => {
            let words: Vec<_> = rest.iter().map(Value::to_str).collect();
            let release = vm.runtime_version();
            match tcl_cmd_core::platform::delete_paths(vm.host(), &words, release) {
                Ok(()) => ok(Value::empty()),
                Err(error) => vm.cmd_error(error),
            }
        }
        _ => {
            let words: Vec<_> = rest.iter().map(Value::to_str).collect();
            let host = vm.host_rc();
            Files::new(&*host, vm.runtime_version())
                .and_then(|files| file_on_disk(vm, files, canon, &words))
                .unwrap_or_else(|error| vm.cmd_error(error))
        }
    }
}

/// The subcommands whose semantics are the shared [`Files`]'s.
fn file_on_disk<W: AsRef<str>>(
    vm: &mut Vm,
    files: Files<'_>,
    canon: &str,
    words: &[W],
) -> Result<Completion<Value>, CmdError> {
    Ok(ok(match canon {
        "atime" => Value::int(files.time(words, FileTime::Access)?),
        "mtime" => Value::int(files.time(words, FileTime::Modification)?),
        "size" => Value::int(i64::try_from(files.size(words)?).unwrap_or(i64::MAX)),
        "type" => Value::string(files.type_of(words)?),
        "owned" => Value::bool(files.owned(words)?),
        "readable" => Value::bool(files.accessible(words, Access::Read)?),
        "writable" => Value::bool(files.accessible(words, Access::Write)?),
        "executable" => Value::bool(files.accessible(words, Access::Execute)?),
        "readlink" => Value::string(files.readlink(words)?),
        "link" => Value::string(files.link(words)?),
        "system" => Value::string(files.system(words)?),
        "volumes" => Value::string(files.volumes(words)?),
        "tempdir" => Value::string(files.temporary_directory(words)?),
        "copy" => {
            files.copy(words)?;
            Value::empty()
        }
        "rename" => {
            files.rename(words)?;
            Value::empty()
        }
        "mkdir" => {
            files.make_directories(words)?;
            Value::empty()
        }
        "attributes" => match files.attributes(words)? {
            Attributes::All(options) => pairs(options),
            Attributes::One(value) => Value::string(value),
            Attributes::Set => Value::empty(),
        },
        "stat" | "lstat" => {
            let (fields, variable) = files.stat(words, canon == "stat")?;
            let Some(array) = variable else {
                return Ok(ok(pairs(fields)));
            };
            for (field, value) in fields {
                let stored =
                    vm.store_var_result(&format!("{array}({field})"), Value::string(value));
                if let Err(error) = stored {
                    return Ok(error);
                }
            }
            Value::empty()
        }
        "tempfile" => {
            let (path, variable) = files.temporary_file(words)?;
            return Ok(crate::cmd_chan::open_temporary(vm, &path, variable));
        }
        _ => unreachable!("every other `file` subcommand is dispatched before this"),
    }))
}

fn pairs(options: Vec<(&'static str, String)>) -> Value {
    Value::list(
        options
            .into_iter()
            .flat_map(|(name, value)| [Value::string(name), Value::string(value)])
            .collect(),
    )
}

/// A boolean `file` query through the host filesystem. A host without a
/// filesystem (`None`) answers `false` — nothing exists where there is no fs —
/// and so does the `~user` of no user.
fn bool_query(
    vm: &Vm,
    canon: &str,
    rest: &[Value],
    pred: impl Fn(&dyn Filesystem, &str) -> bool,
) -> Completion<Value> {
    match rest {
        [p] => {
            let (name, host) = (p.to_str(), vm.host());
            let path = path::translate(name.as_bytes(), vm.runtime_version(), host.env());
            ok(Value::bool(host.filesystem().is_some_and(|fs| {
                path.is_ok_and(|path| pred(fs, &String::from_utf8_lossy(&path)))
            })))
        }
        _ => err_wrong_args(&format!("file {canon} name")),
    }
}

/// A directory and one of its entries joined on the shared path core, the
/// entry read as the literal name it is (a `~` in it names no home).
fn file_join(base: &str, name: &str) -> String {
    String::from_utf8(path::join(&[base, name], PathReading::Tcl9)).unwrap_or_default()
}

/// `glob`'s option words, in C table order (`globOptions[]`, `tclFileName.c`),
/// resolved with `Tcl_GetIndexFromObj(…, "option", 0)`: `-n`/`-d`/`-j`
/// abbreviate, `-t` prefixes both `-tails` and `-types` and so is
/// `ambiguous option "-t"`, and the lone `-` prefixes every entry. Only a word
/// starting with `-` reaches the table, so an empty word is a pattern
/// (tclsh: `glob {}` → `.`), never a miss.
///
/// Silently skipping an unrecognised `-word` here would let
/// `glob -x a` run and `-types d` leak its value into the pattern list.
/// Rejecting an unknown option is a deliberate behaviour choice; every name
/// the table advertises is honoured below.
const GLOB_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating(
        "option",
        &[
            "-directory",
            "-join",
            "-nocomplain",
            "-path",
            "-tails",
            "-types",
            "--",
        ],
    );

/// Whether the entry at `path` satisfies every `-types` specifier — the same
/// portable rule the WASM runtime applies (`cmd_fs::entry_matches_types`):
/// file-kind `d f l` and permission `r w x` over the [`Filesystem`] seam, with
/// the Unix special-device kinds `p s b c` never matching because the seam
/// cannot express them. An empty list matches everything.
fn glob_types_match(filesystem: &dyn Filesystem, path: &str, types: &[char]) -> bool {
    if types.is_empty() {
        return true;
    }
    // `symlink_metadata` so `l` (and the kind tests) see the link itself.
    let Ok(meta) = filesystem.symlink_metadata(path) else {
        return false;
    };
    types.iter().all(|&t| match t {
        'd' => meta.is_dir,
        'f' => meta.is_file,
        'l' => meta.is_symlink,
        'x' => meta.executable,
        'p' | 's' | 'b' | 'c' => false, // special devices: not portable
        _ => true, // `r`/`w` are best-effort; an unknown letter does not exclude
    })
}

/// `glob ?-nocomplain? ?-directory dir? ?-tails? ?-types list? ?-join? ?--?
/// pattern ...` — minimal matching against the directory's entries.
fn cmd_glob(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // We never error on no match (effectively always `-nocomplain`).
    let mut dir: Option<String> = None;
    let mut join = false;
    let mut tails = false;
    let mut types: Vec<char> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let word = args[i].to_str();
        // Only a `-`-leading word reaches the table, as in C — a bare word
        // (the empty one included) is the first pattern.
        if !word.starts_with('-') {
            break;
        }
        match GLOB_OPTIONS.index_of_str(&word) {
            // `-directory dir` and `-path prefix` are distinct in C; this
            // engine models both as the search root.
            Ok(0 | 3) => {
                dir = args.get(i + 1).map(|v| v.to_str().to_string());
                i += 2;
            }
            Ok(1) => {
                join = true;
                i += 1;
            }
            Ok(2) => i += 1,
            Ok(4) => {
                tails = true;
                i += 1;
            }
            Ok(5) => {
                // A list of one-letter type specifiers (`d`, `f`, `r`, …); a
                // name must satisfy every requested test.
                types = args
                    .get(i + 1)
                    .and_then(|v| v.as_list().ok())
                    .map_or_default(|items| {
                        items
                            .iter()
                            .filter_map(|s| {
                                let s = s.to_str();
                                let mut cs = s.chars();
                                cs.next().filter(|_| cs.next().is_none())
                            })
                            .collect()
                    });
                i += 2;
            }
            // `--` ends the option scan.
            Ok(_) => {
                i += 1;
                break;
            }
            Err(e) => return err(e.into_message()),
        }
    }
    if tails && dir.is_none() {
        return err("\"-tails\" must be used with either \"-directory\" or \"-path\"");
    }
    let patterns = &args[i..];
    let base = dir.clone().unwrap_or_else(|| ".".to_string());
    let mut results: Vec<String> = Vec::new();
    let Some(filesystem) = vm.host().filesystem() else {
        return ok(Value::list(Vec::new()));
    };
    let nocase =
        filesystem.macos_glob_nocase() && vm.runtime_version() >= tcl_dialect::TclVersion::V9_1;
    if join {
        glob_join(filesystem, &base, patterns, &mut results, nocase);
    } else if let Ok(entries) = filesystem.read_dir(&base) {
        for name in entries {
            let matches = patterns.is_empty()
                || patterns
                    .iter()
                    .any(|p| glob_name_match(&p.to_str(), &name, nocase));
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
    // `-types` filters on the entry's real path; `-tails` then reports each hit
    // relative to the `-directory`/`-path` root, as C does.
    let prefix = format!("{}/", base.trim_end_matches('/'));
    results.retain(|r| {
        let probe = if dir.is_some() {
            r.clone()
        } else {
            file_join(&base, r)
        };
        glob_types_match(filesystem, &probe, &types)
    });
    if tails {
        for r in &mut results {
            if let Some(rest) = r.strip_prefix(&prefix) {
                *r = rest.to_owned();
            }
        }
    }
    results.sort();
    ok(Value::list(
        results.into_iter().map(Value::string).collect(),
    ))
}

fn glob_join(
    filesystem: &dyn Filesystem,
    directory: &str,
    patterns: &[Value],
    results: &mut Vec<String>,
    nocase: bool,
) {
    let Some((pattern, remaining)) = patterns.split_first() else {
        results.push(directory.to_owned());
        return;
    };
    let Ok(entries) = filesystem.read_dir(directory) else {
        return;
    };
    for entry in entries {
        if glob_name_match(&pattern.to_str(), &entry, nocase) {
            let path = file_join(directory, &entry);
            if remaining.is_empty() {
                results.push(path);
            } else {
                glob_join(filesystem, &path, remaining, results, nocase);
            }
        }
    }
}

fn glob_name_match(pattern: &str, name: &str, nocase: bool) -> bool {
    let wildcard = pattern.bytes().any(|c| matches!(c, b'*' | b'?' | b'['));
    tcl_syntax::glob::string_case_match(pattern, name, nocase && wildcard)
}

#[cfg(test)]
mod tests {
    use tcl_dialect::TclVersion;
    use tcl_runtime_api::Code;

    use super::cmd_file;
    use crate::interp::Vm;
    use crate::value::Value;

    #[test]
    fn macos_glob_matching_is_case_insensitive_only_for_wildcards() {
        assert!(super::glob_name_match("mixed.*", "Mixed.TCL", true));
        assert!(!super::glob_name_match("mixed.*", "Mixed.TCL", false));
        assert!(!super::glob_name_match("mixed.tcl", "Mixed.TCL", true));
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
            let mut vm = Vm::new();
            vm.set_runtime_version(release);
            for &(call, answers) in RELEASE_PATHS {
                let words: Vec<Value> = call.split(' ').map(Value::string).collect();
                let done = cmd_file(&mut vm, &words);
                let got = match done.code {
                    Code::Ok => done.result.to_str().to_string(),
                    _ => format!("ERR: {}", done.result.to_str()),
                };
                assert_eq!(got, answers[column], "{release:?} file {call}");
            }
        }
    }
}
