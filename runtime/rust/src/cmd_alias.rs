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

//! `rename` + `interp alias`.
//!
//! Both layer on the one command resolver in [`crate::namespace`]: `rename`
//! moves/deletes a binding in the table; `interp alias` installs a
//! [`Command::Alias`](crate::interp::Command) redirect that the dispatch
//! trampoline re-resolves *by name, anchored at global, on every call*. See
//! `docs/design/runtime/rename-alias.md` for the as-built contract and
//! `docs/design/contracts/command-alias-resolution.md` for the binding rules.
//!
//! An alias whose source and target interpreter paths are both `{}` binds
//! within one interpreter; a child-side alias naming the parent binds as
//! `Command::ParentAlias`, dispatched through the parent `Weak` under
//! `CROSS_INTERP_DEPTH`. The target path is empty for both forms. Alias
//! descriptions and listings use the source interpreter's registration table.
//!
//! See `list.rs` for the module-level `not_unsafe_ptr_arg_deref` rationale.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use tcl_cmd_core::interp::UnsafeOperation;
use tcl_cmd_core::interp_limit::{self, LimitRequest, LimitType};
use tcl_cmd_core::prefix::OptionTable;
use tcl_cmd_core::CmdError;
use tcl_registry::commands::tcl::interp_invokehidden_option_names;
use tcl_registry::usage::ArityError;

use crate::interp::{drop_fresh, obj_bytes, Code, CommandVisibilityOp, Interp};
use crate::list;
use crate::namespace::RenameOutcome;
use crate::obj::{self, Owned, TclObj};

/// Register `rename` and `interp`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"rename", rename);
    interp.register_builtin(b"interp", interp_cmd);
    // `update` is registered by `cmd_event` (the real event loop).
}

// rename

/// `rename oldName newName` — move a command, or delete it when `newName` is the
/// empty string. Any command may be renamed, builtins included — C Tcl has no
/// protected list here (`rename ::return ::myreturn` succeeds on tclsh
/// 8.6.16 / 9.0.4).
fn rename(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args(b"rename oldName newName");
    }
    let old = obj_bytes(argv[1]);
    let new = obj_bytes(argv[2]);
    match interp.rename_command(&old, &new) {
        RenameOutcome::Renamed | RenameOutcome::Deleted => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        RenameOutcome::NoSuchCommand => {
            // TclRenameCommand chooses the verb from the requested operation:
            // an empty destination is a deletion, while a non-empty
            // destination is a rename (tclNamesp.c).
            let verb = if new.is_empty() {
                b"can't delete \"".as_slice()
            } else {
                b"can't rename \"".as_slice()
            };
            let mut m = verb.to_vec();
            m.extend_from_slice(&old);
            m.extend_from_slice(b"\": command doesn't exist");
            let code = crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"COMMAND", &old]);
            interp.error_with_code(&m, &code)
        }
        // C names the refused alias by the simple command name it would have
        // been bound under (`Tcl_GetCommandName`), not by the written path.
        RenameOutcome::AliasLoop => alias_loop_error(interp, &simple_tail(&new)),
        RenameOutcome::TargetExists => {
            let mut m = b"can't rename to \"".to_vec();
            m.extend_from_slice(&new);
            m.extend_from_slice(b"\": command already exists");
            interp.error_with_code(&m, b"TCL OPERATION RENAME TARGET_EXISTS")
        }
    }
}

/// The simple (unqualified) tail of a written command name — `::a::b` → `b`,
/// and the empty-string `{}` command for a name ending in a separator run,
/// matching where the command table binds it.
fn simple_tail(name: &[u8]) -> Vec<u8> {
    if tcl_syntax::naming::ends_with_separator(name) {
        return Vec::new();
    }
    tcl_syntax::naming::qualifier_segments(name)
        .last()
        .map_or_else(Vec::new, |tail| (*tail).to_vec())
}

/// C's `TclPreventAliasLoop` refusal (`tclInterp.c`), shared by the `interp
/// alias` and `rename` gates.
fn alias_loop_error(interp: &mut Interp, simple: &[u8]) -> Code {
    let mut m = b"cannot define or rename alias \"".to_vec();
    m.extend_from_slice(simple);
    m.extend_from_slice(b"\": would create a loop");
    interp.error_with_code(&m, b"TCL OPERATION INTERP ALIASLOOP")
}

// interp

/// `interp`'s subcommand words, in C table order (`options[]`, `tclInterp.c`).
/// C resolves them with `Tcl_GetIndexFromObj(…, "option", 0)`, so `cr`
/// abbreviates `create` and the empty word — a prefix of every entry — is
/// `ambiguous option ""`.
///
/// The table names the subcommands this runtime dispatches. `slaves` is
/// 8.x's deprecated spelling of `children`: it still resolves
/// (as it does in C, whose `options[]` keeps it) but
/// [`interp_option_choices`] drops it from the 9.0 enumeration, exactly as C
/// reports its misses against `optionsNoSlaves[]`.
const INTERP_OPTIONS: &[&[u8]] = &[
    b"alias",
    b"aliases",
    b"bgerror",
    b"cancel",
    b"children",
    b"create",
    b"debug",
    b"delete",
    b"eval",
    b"exists",
    b"expose",
    b"hide",
    b"hidden",
    b"issafe",
    b"invokehidden",
    b"limit",
    b"marktrusted",
    b"recursionlimit",
    b"set",
    b"slaves",
    b"share",
    b"target",
    b"transfer",
];

/// The `interp` subcommands the miss message enumerates for the emulated
/// release: 9.0 retired `slaves` from the advertised list while still
/// dispatching it.
fn interp_option_choices(interp: &Interp, dispatch: &[&'static [u8]]) -> Vec<&'static [u8]> {
    dispatch
        .iter()
        .copied()
        .filter(|name| {
            *name != b"slaves" || interp.runtime_version() < tcl_dialect::TclVersion::V9_0
        })
        .collect()
}

pub(crate) fn interp_options(
    interp: &Interp,
    options: &'static [&'static [u8]],
) -> &'static [&'static [u8]] {
    crate::environment::release_subcommands(
        interp.dialect_profile(),
        interp.runtime_version(),
        "interp",
        options,
    )
}

/// Resolve an `interp`-family subcommand word through the shared owner:
/// `dispatch` is the table the word may resolve against, `advertised` the
/// (possibly shorter) table the miss message enumerates — C splits the two the
/// same way for `slaves`.
pub(crate) fn resolve_interp_option(
    dispatch: &[&'static [u8]],
    advertised: &[&'static [u8]],
    word: &[u8],
) -> Result<&'static [u8], CmdError> {
    match tcl_cmd_core::prefix::scan(dispatch, word, false) {
        tcl_cmd_core::prefix::Resolution::Exact(i)
        | tcl_cmd_core::prefix::Resolution::UniquePrefix(i) => Ok(dispatch[i]),
        miss => {
            let message = tcl_cmd_core::prefix::bad_key_message(
                advertised,
                b"option",
                word,
                matches!(miss, tcl_cmd_core::prefix::Resolution::Ambiguous),
            );
            Err(CmdError::lookup_index(
                String::from_utf8_lossy(&message).into_owned(),
                "option",
                &String::from_utf8_lossy(word),
            ))
        }
    }
}

/// Dispatch the `interp` ensemble using the selected release's subcommands.
fn interp_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"interp cmd ?arg ...?");
    }
    let dispatch = interp_options(interp, INTERP_OPTIONS);
    let choices = interp_option_choices(interp, dispatch);
    let sub = match resolve_interp_option(dispatch, &choices, &obj_bytes(argv[1])) {
        Ok(name) => name,
        Err(error) => return interp.report_cmd_error(error),
    };
    match sub {
        b"alias" => interp_alias(interp, argv),
        b"aliases" => interp_aliases(interp, argv),
        b"cancel" => interp_cancel(interp, &argv[2..]),
        b"create" => interp_create(interp, argv),
        b"eval" => interp_eval(interp, argv),
        b"set" if matches!(argv.len(), 4 | 5) => match resolve_path(interp, argv[2]) {
            Ok(path) => interp_set(interp, &path, &argv[2..]),
            Err(code) => code,
        },
        b"set" => interp.wrong_args(b"interp set path varName ?value?"),
        b"delete" => interp_delete(interp, argv),
        b"exists" => {
            if argv.len() > 3 {
                return interp.wrong_args(b"interp exists ?path?");
            }
            let exists = argv.get(2).is_none_or(|&path| {
                crate::parse::split_list(&obj_bytes(path))
                    .is_ok_and(|path| interp.at_path(&path).is_some())
            });
            interp.set_result_bytes(if exists { b"1" } else { b"0" });
            Code::Ok
        }
        b"children" | b"slaves" => at_optional_path(interp, argv, sub, |interp, target| {
            set_name_list(interp, &target.child_names());
        }),
        b"bgerror" => {
            // `interp bgerror path ?cmdPrefix?` — get/set the (possibly nested)
            // interp's background-error handler.
            if argv.len() < 3 || argv.len() > 4 {
                return interp.wrong_args(b"interp bgerror path ?cmdPrefix?");
            }
            match resolve_path(interp, argv[2]) {
                Ok(path) => bgerror_in(interp, &path, argv.get(3).copied()),
                Err(code) => code,
            }
        }
        b"hide" => interp_hidectl(interp, argv, CommandVisibilityOp::Hide),
        b"expose" => interp_hidectl(interp, argv, CommandVisibilityOp::Expose),
        b"invokehidden" => interp_invokehidden(interp, argv),
        b"limit" => interp_limit(interp, argv),
        b"share" | b"transfer" => interp_pass_channel(interp, sub, argv),
        b"marktrusted" => {
            if argv.len() != 3 {
                return interp.wrong_args(b"interp marktrusted path");
            }
            match resolve_path(interp, argv[2]) {
                Ok(path) => marktrusted_in(interp, &path),
                Err(code) => code,
            }
        }
        b"debug" => {
            const USAGE: &[u8] = b"interp debug path ?-frame ?bool??";
            if argv.len() < 3 || argv.len() > 5 {
                return interp.wrong_args(USAGE);
            }
            match resolve_path(interp, argv[2]) {
                Ok(path) => debug_in(interp, &path, &argv[3..], USAGE),
                Err(code) => code,
            }
        }
        b"hidden" => at_optional_path(interp, argv, sub, |interp, target| {
            set_name_list(interp, &target.hidden_names());
        }),
        b"issafe" => at_optional_path(interp, argv, sub, |interp, target| {
            interp.set_result_bytes(if target.is_safe() { b"1" } else { b"0" });
        }),
        b"recursionlimit" => {
            if argv.len() < 3 || argv.len() > 4 {
                return interp.wrong_args(b"interp recursionlimit path ?newlimit?");
            }
            match resolve_path(interp, argv[2]) {
                Ok(path) => recursionlimit_in(interp, &path, argv.get(3).copied()),
                Err(code) => code,
            }
        }
        b"target" => interp_target(interp, argv),
        // Unreachable: every name in `INTERP_OPTIONS` has an arm above.
        other => {
            let mut m = b"bad option \"".to_vec();
            m.extend_from_slice(other);
            m.extend_from_slice(b"\": must be ");
            m.extend_from_slice(&tcl_cmd_core::prefix::choice_list_bytes(&choices));
            interp.set_error(&m)
        }
    }
}

fn interp_cancel(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let words: Vec<_> = argv.iter().map(|&word| obj_bytes(word)).collect();
    let (unwind, args) = match tcl_cmd_core::interp::cancel_arguments(&words, Vec::as_slice) {
        Ok(parsed) => parsed,
        Err(error) => return interp.report_cmd_error(error),
    };
    let path = match resolve_written_path(interp, args.first().map_or(b"", Vec::as_slice)) {
        Ok(path) => path,
        Err(code) => return code,
    };
    let message = args.get(1).cloned().unwrap_or_default();
    interp.with_child_path(&path, |target| target.request_cancellation(unwind, message));
    Code::Ok
}

/// `interp target path alias` — the interp-path (from this interp) to the
/// target interpreter of `alias`, as installed in the interpreter addressed
/// by `path`.
fn interp_target(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args(b"interp target path alias");
    }
    let path = match resolve_path(interp, argv[2]) {
        Ok(path) => path,
        Err(code) => return code,
    };
    let alias = obj_bytes(argv[3]);
    let refusal = match interp.alias_target_path(&path, &alias) {
        Ok(target) => {
            set_name_list(interp, &target);
            return Code::Ok;
        }
        Err(true) => tcl_cmd_core::interp::target_alias_not_found,
        Err(false) => tcl_cmd_core::interp::target_not_descendant,
    };
    interp.report_cmd_error(refusal(
        &String::from_utf8_lossy(&alias),
        &String::from_utf8_lossy(&obj_bytes(argv[2])),
    ))
}

/// `interp share|transfer srcPath channel destPath`.
fn interp_pass_channel(interp: &mut Interp, sub: &[u8], argv: &[*mut TclObj]) -> Code {
    let &[_, _, from, channel, to] = argv else {
        let operands = tcl_cmd_core::interp::pass_channel_operands(interp.runtime_version());
        let usage = [b"interp ", sub, b" ", operands.as_bytes()].concat();
        return interp.wrong_args(&usage);
    };
    let from = match resolve_path(interp, from) {
        Ok(path) => path,
        Err(code) => return code,
    };
    let channel = obj_bytes(channel);
    let from = interp.at_path(&from);
    let Some(from) = from.filter(|from| from.channels.borrow().contains(&channel)) else {
        return interp.report_cmd_error(tcl_cmd_core::channel::channel_not_found(
            &String::from_utf8_lossy(&channel),
        ));
    };
    let to = match resolve_path(interp, to) {
        Ok(path) => path,
        Err(code) => return code,
    };
    if let Some(to) = interp.at_path(&to).filter(|to| !to.is_same_interp(&from)) {
        to.channels
            .borrow_mut()
            .share_from(&from.channels.borrow(), &channel);
        if sub == b"transfer" {
            from.channels.borrow_mut().release(&channel);
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `interp create`'s option words (`createOptions[]`, `tclInterp.c`), resolved
/// with `Tcl_GetIndexFromObj(…, "option", 0)`: `-s` abbreviates `-safe` and the
/// lone `-` — a prefix of both entries — is `ambiguous option "-"`. Only a word
/// starting with `-` reaches the table, so an empty word is a path, not a miss.
const CREATE_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &[b"-safe", b"--"]);

/// `interp create ?-safe? ?--? ?path?` — create a child interpreter, returning
/// its name (auto-generated `interpN` when omitted). `-safe` hides the
/// host-touching commands; it does not re-alias `source`/`load`/`file`
/// through the Safe Base.
fn interp_create(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // C's "weird historical rule": `-safe` is accepted anywhere before `--`
    // (`interp create a -safe` is valid), and the path is the lone non-option
    // word — so scan all args rather than stopping at the first non-flag.
    let mut name_obj: Option<*mut TclObj> = None;
    let mut safe = false;
    let mut last = false;
    let mut i = 2;
    while i < argv.len() {
        let a = obj_bytes(argv[i]);
        if !last && a.first() == Some(&b'-') {
            match CREATE_OPTIONS.index_of_cmd(&a) {
                Ok(0) => {
                    safe = true;
                    i += 1;
                    continue;
                }
                Ok(_) => {
                    i += 1;
                    last = true;
                }
                Err(error) => return interp.report_cmd_error(error),
            }
        }
        if name_obj.is_some() {
            return interp.wrong_args(b"interp create ?-safe? ?--? ?path?");
        }
        if i < argv.len() {
            name_obj = Some(argv[i]);
        }
        i += 1;
    }
    let Some(path) = name_obj else {
        let created = interp.create_child(None);
        if interp.start_child(&created, safe) == Code::Error {
            return Code::Error;
        }
        interp.set_result(obj::new_string_bytes(&created));
        return Code::Ok;
    };
    // C (`ChildCreate`, `tclInterp.c`) creates the last path element beneath
    // the interpreter its leading elements name, but a one-element path names
    // the child by the whole word, so `[list {a b}]` creates `{a b}`.
    let written = obj_bytes(path);
    let mut parent = match crate::parse::split_list(&written) {
        Ok(elements) => elements,
        Err(error) => return interp.report_list_error(&written, error),
    };
    let leaf = parent.pop().filter(|_| !parent.is_empty());
    let leaf = leaf.unwrap_or_else(|| written.clone());
    let created = interp.with_child_path(&parent, |a| {
        if a.child_exists(&leaf) {
            return Err(None);
        }
        a.create_child(Some(leaf.clone()));
        match a.start_child(&leaf, safe) {
            Code::Error => Err(Some(Box::new(a.error_transfer()))),
            _ => Ok(()),
        }
    });
    match created {
        Some(Ok(())) => {
            interp.set_result(path);
            Code::Ok
        }
        Some(Err(Some(error))) => {
            interp.adopt_error(*error);
            Code::Error
        }
        Some(Err(None)) => {
            let mut m = b"interpreter named \"".to_vec();
            m.extend_from_slice(&leaf);
            m.extend_from_slice(b"\" already exists, cannot create");
            interp.set_error(&m)
        }
        None => not_found_path(interp, &parent),
    }
}

/// The names in an interpreter path, once it is known to lead to a live
/// interpreter; otherwise the error is already set.
pub(crate) fn resolve_path(interp: &mut Interp, path: *mut TclObj) -> Result<Vec<Vec<u8>>, Code> {
    resolve_written_path(interp, &obj_bytes(path))
}

fn resolve_written_path(interp: &mut Interp, written: &[u8]) -> Result<Vec<Vec<u8>>, Code> {
    let path = crate::parse::split_list(written)
        .map_err(|error| interp.report_list_error(written, error))?;
    if interp.at_path(&path).is_none() {
        return Err(not_found_written_path(interp, written));
    }
    Ok(path)
}

/// The `interp <sub> ?path?` queries: `query` sets the result from the
/// addressed interpreter.
fn at_optional_path(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    sub: &[u8],
    query: impl FnOnce(&mut Interp, &Interp),
) -> Code {
    if argv.len() > 3 {
        return interp.wrong_args(&[b"interp ", sub, b" ?path?"].concat());
    }
    let path = match argv.get(2).map(|&path| resolve_path(interp, path)) {
        None => Vec::new(),
        Some(Ok(path)) => path,
        Some(Err(code)) => return code,
    };
    if let Some(target) = interp.at_path(&path) {
        query(interp, &target);
    }
    Code::Ok
}

fn set_name_list(interp: &mut Interp, names: &[Vec<u8>]) {
    let elems: Vec<*mut TclObj> = names.iter().map(|n| obj::new_string_bytes(n)).collect();
    interp.set_result(list::new_list_obj(&elems));
    for e in elems {
        drop_fresh(e);
    }
}

/// The `could not find interpreter "a b"` error for a path that failed to
/// resolve, rendering the path as a Tcl list.
pub(crate) fn not_found_path(interp: &mut Interp, path: &[Vec<u8>]) -> Code {
    let elems: Vec<*mut TclObj> = path.iter().map(|n| obj::new_string_bytes(n)).collect();
    let joined = crate::list::new_list_obj(&elems);
    let rendered = obj_bytes(joined);
    for e in elems {
        drop_fresh(e);
    }
    drop_fresh(joined);
    not_found_written_path(interp, &rendered)
}

fn not_found_written_path(interp: &mut Interp, path: &[u8]) -> Code {
    let mut m = b"could not find interpreter \"".to_vec();
    m.extend_from_slice(path);
    m.push(b'"');
    let code = crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"INTERP", path]);
    interp.error_with_code(&m, &code)
}

/// `interp limit path limitType ?-option value …?` — query/configure the
/// `commands` or `time` limit on a child interp.
fn interp_limit(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 4 {
        let operands = tcl_cmd_core::interp::limit_operands(interp.runtime_version());
        return interp.wrong_args(&[b"interp limit path ", operands.as_bytes()].concat());
    }
    let path = match resolve_path(interp, argv[2]) {
        Ok(path) => path,
        Err(code) => return code,
    };
    limit_in(interp, &path, &argv[..3], &argv[3..])
}

/// `interp limit path …` and `$child limit …`: `words` is `[limitType
/// ?-option value …?]` and `invoked` the words before it.
pub(crate) fn limit_in(
    interp: &mut Interp,
    path: &[Vec<u8>],
    invoked: &[*mut TclObj],
    words: &[*mut TclObj],
) -> Code {
    let ltype = obj_bytes(words[0]);
    let limit = match LimitType::from_word(&ltype) {
        Ok(limit) => limit,
        Err(error) => return interp.report_cmd_error(error),
    };
    if path.is_empty() {
        return interp.report_cmd_error(tcl_cmd_core::interp::limits_inaccessible());
    }
    let caller = interp.event_owner();
    let Some(view) = interp.with_child_path(path, |c| c.limit_view(&caller, limit)) else {
        return not_found_path(interp, path);
    };
    let release = interp.runtime_version();
    let view = view.map_command(Owned::as_ptr);
    match interp_limit::read_request(interp, release, limit, &view, &words[1..]) {
        Ok(LimitRequest::Answer(value)) => interp.set_result(value),
        Ok(LimitRequest::Change(change)) => {
            interp.with_child_path(path, |c| c.adopt_limits(&caller, limit, change));
            interp.set_result_bytes(b"");
        }
        Ok(LimitRequest::MissingValue) => {
            let called = invoked.iter().map(|&word| obj_bytes(word)).chain([ltype]);
            let called = called.map(|word| String::from_utf8_lossy(&word).into_owned());
            return interp.raise_arity_error(ArityError::new(
                called.collect(),
                tcl_cmd_core::interp::limit_option_operands(release),
            ));
        }
        Err(error) => return interp.report_cmd_error(error),
    }
    Code::Ok
}

/// `interp marktrusted path` and `$child marktrusted`.
pub(crate) fn marktrusted_in(interp: &mut Interp, path: &[Vec<u8>]) -> Code {
    if interp.is_safe() {
        return interp.report_cmd_error(UnsafeOperation::MarkTrusted.refusal());
    }
    interp.with_child_path(path, |c| c.mark_trusted());
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `interp debug path ?-frame ?bool??` and `$child debug …` — the per-interp
/// frame-debug switch.
pub(crate) fn debug_in(
    interp: &mut Interp,
    path: &[Vec<u8>],
    opts: &[*mut TclObj],
    usage: &[u8],
) -> Code {
    if opts.len() > 2 {
        return interp.wrong_args(usage);
    }
    match interp.with_child_path(path, |c| c.debug_apply(opts)) {
        Some(Ok(o)) => {
            interp.set_result(o);
            Code::Ok
        }
        Some(Err(error)) => interp.report_cmd_error(error),
        None => not_found_path(interp, path),
    }
}

/// `interp bgerror path ?cmdPrefix?` and `$child bgerror ?cmdPrefix?`.
pub(crate) fn bgerror_in(
    interp: &mut Interp,
    path: &[Vec<u8>],
    prefix: Option<*mut TclObj>,
) -> Code {
    match interp.with_child_path(path, |c| c.bgerror_apply(prefix)) {
        Some(Ok(h)) => {
            interp.set_result_bytes(&h);
            Code::Ok
        }
        Some(Err(error)) => interp.report_cmd_error(error),
        None => not_found_path(interp, path),
    }
}

/// `interp recursionlimit path ?newlimit?` and `$child recursionlimit
/// ?newlimit?`.
pub(crate) fn recursionlimit_in(
    interp: &mut Interp,
    path: &[Vec<u8>],
    newlimit: Option<*mut TclObj>,
) -> Code {
    if newlimit.is_some() && interp.is_safe() {
        return interp.report_cmd_error(UnsafeOperation::RecursionLimit.refusal());
    }
    match interp.with_child_path(path, |c| c.recursion_limit_apply(newlimit)) {
        // C answers a new limit with the word it was given.
        Some(Ok(n)) => {
            match newlimit {
                Some(word) => interp.set_result(word),
                None => interp.set_result_bytes(n.to_string().as_bytes()),
            }
            Code::Ok
        }
        Some(Err(e)) => interp.report_cmd_error(e),
        None => not_found_path(interp, path),
    }
}

/// The shared owner of `interp hide|expose path cmdName ?other?` and the
/// `$child hide|expose cmdName ?other?` shorthand — C's `ChildHide` /
/// `ChildExpose`, which `NRInterpCmd` and `NRChildCmd` both call rather than
/// each re-deriving the argument rules.
///
/// `words` is `[cmdName ?hiddenCmdName?]`, already arity-checked by the caller
/// (the two entry points word their `wrong # args` differently, and only they
/// know the noun). `cmd` is the source — the visible command when hiding, the
/// hidden token when exposing — and `token` the destination, defaulting to
/// `cmd` in the one-word form.
///
/// Only the destination test lives here; the rest of C's order is inside
/// [`Interp::hide_command`] / [`Interp::expose_command`], where the lookups
/// happen. The two directions are **not** mirror images:
///
/// - hiding refuses a qualified *token* — `Tcl_HideCommand` runs
///   `strstr(hiddenCmdToken, "::")` first (`tclBasic.c:2314`) — but accepts a
///   qualified-looking source, because that lookup is global-anchored anyway;
/// - exposing refuses a *destination* containing `::` anywhere, a leading one
///   included, because C tests it with the same raw `strstr`
///   (`Tcl_ExposeCommand`, `:2469`) — and has no token check at all, so a
///   qualified token is simply a token that is not in the hidden table.
pub(crate) fn hidectl_in(
    interp: &mut Interp,
    path: &[Vec<u8>],
    op: CommandVisibilityOp,
    words: &[*mut TclObj],
) -> Code {
    // The check is on the *executing* interpreter.
    if interp.is_safe() {
        let operation = match op {
            CommandVisibilityOp::Hide => UnsafeOperation::Hide,
            CommandVisibilityOp::Expose => UnsafeOperation::Expose,
        };
        return interp.report_cmd_error(operation.refusal());
    }
    let cmd = obj_bytes(words[0]);
    let token = words.get(1).map_or_else(|| cmd.clone(), |&w| obj_bytes(w));
    if tcl_syntax::naming::is_qualified(&token) {
        return match op {
            CommandVisibilityOp::Hide => interp.error_with_code(
                b"cannot use namespace qualifiers in hidden command token (rename)",
                b"TCL VALUE HIDDENTOKEN",
            ),
            CommandVisibilityOp::Expose => {
                let release = interp.runtime_version();
                interp.report_cmd_error(tcl_cmd_core::interp::expose_to_namespace(release))
            }
        };
    }
    let moved = interp.with_child_path(path, |c| match op {
        CommandVisibilityOp::Hide => c.hide_command(&cmd, &token),
        CommandVisibilityOp::Expose => c.expose_command(&cmd, &token),
    });
    let Some(moved) = moved else {
        return not_found_path(interp, path);
    };
    interp.finish_command_visibility(op, &cmd, &token, moved)
}

/// `interp hide|expose path cmdName` — move a command into/out of the hidden
/// table of the named (or current, when path is `{}`) interpreter. The
/// argument rules are [`hidectl_in`]'s; this arm owns only the arity message.
fn interp_hidectl(interp: &mut Interp, argv: &[*mut TclObj], op: CommandVisibilityOp) -> Code {
    // `interp hide   path cmdName     ?hiddenCmdName?`
    // `interp expose path hiddenName  ?cmdName?`
    if argv.len() != 4 && argv.len() != 5 {
        return match op {
            CommandVisibilityOp::Hide => {
                interp.wrong_args(b"interp hide path cmdName ?hiddenCmdName?")
            }
            CommandVisibilityOp::Expose => {
                interp.wrong_args(b"interp expose path hiddenCmdName ?cmdName?")
            }
        };
    }
    match resolve_path(interp, argv[2]) {
        Ok(path) => hidectl_in(interp, &path, op, &argv[3..]),
        Err(code) => code,
    }
}

/// `interp invokehidden path ?-namespace ns? ?-global? ?--? cmdName ?arg
/// ...?` — invoke a hidden command in the named (or current) interpreter, in
/// the `-namespace`/`-global` evaluation context when given.
///
/// C's `ChildInvokeHidden` (`tclInterp.c`) takes the *last* of `-global`
/// (`::`) / `-namespace ns` given, not a mutual-exclusion refusal — passing
/// both is legal on tclsh 8.6.16/9.0.4, the last one simply wins; no
/// `cannot use -global option and -namespace option together` error exists
/// on either release. An unrecognised option is a hard `bad option` error.
/// `-namespace`'s namespace is resolved from the **global**
/// namespace regardless of the caller's current one, matching
/// `TCL_GLOBAL_ONLY` (tclsh-pinned: `-namespace bar` from inside `::foo`
/// still names `::bar`, not `::foo::bar`).
///
fn interp_invokehidden(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let operands = tcl_cmd_core::interp::invokehidden_operands(interp.runtime_version());
    let usage = [b"interp invokehidden path ", operands.as_bytes()].concat();
    if argv.len() < 4 {
        return interp.wrong_args(&usage);
    }
    invokehidden_in(interp, &argv[3..], &usage, |interp| {
        resolve_path(interp, argv[2])
    })
}

/// The shared owner of `interp invokehidden path …` and the `$child
/// invokehidden …` shorthand — C's `ChildInvokeHidden`, reached from both
/// `NRInterpCmd` and `NRChildCmd`.
///
/// `words` is everything after the path: the option words, the command word,
/// and its arguments. `usage` is the caller's own `wrong # args` text, which is
/// all that differs between the two entry points (`interp invokehidden path …`
/// versus `<child> invokehidden …`).
///
/// C reads the options, then looks up the path (`path` here), then refuses a
/// safe interpreter, so `interp invokehidden {} -bogus …` from one reports the
/// bad option rather than the permission denial.
pub(crate) fn invokehidden_in(
    interp: &mut Interp,
    words: &[*mut TclObj],
    usage: &[u8],
    path: impl FnOnce(&mut Interp) -> Result<Vec<Vec<u8>>, Code>,
) -> Code {
    let names = interp_invokehidden_option_names(interp.runtime_version());
    let options = OptionTable::abbreviating("option", names);
    let mut ns_name: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < words.len() {
        let opt = obj_bytes(words[i]);
        if opt.first() != Some(&b'-') {
            break;
        }
        let opt = String::from_utf8_lossy(&opt);
        match options.index_of_str(&opt).map(|index| names[index]) {
            Ok("-global") => {
                ns_name = Some(b"::".to_vec());
                i += 1;
            }
            Ok("-namespace") => {
                i += 1;
                if i == words.len() {
                    // C: "there must be more arguments" — stop scanning
                    // options and fall through to the arg-count check below.
                    break;
                }
                ns_name = Some(obj_bytes(words[i]));
                i += 1;
            }
            Ok(_) => {
                i += 1;
                break;
            }
            Err(error) => return interp.report_cmd_error(error),
        }
    }
    if i >= words.len() {
        return interp.wrong_args(usage);
    }
    let path = match path(interp) {
        Ok(path) => path,
        Err(code) => return code,
    };
    if interp.is_safe() {
        return interp.report_cmd_error(UnsafeOperation::InvokeHidden.refusal());
    }
    let cmd = obj_bytes(words[i]);
    // Build the hidden command's argv (cmd + remaining args).
    let mut hidden_argv: Vec<*mut TclObj> = Vec::with_capacity(words.len() - i);
    for &a in &words[i..] {
        unsafe { obj::incr_ref_count(a) };
        hidden_argv.push(a);
    }
    // Run in the addressed interp (the current one for an empty path), in the
    // requested namespace context if any, copying its result back up the path.
    let code = match interp.with_child_path(&path, |child| {
        let code = if let Some(name) = &ns_name {
            let target = child.ensure_global_namespace(name);
            child.with_namespace_frame(target, |child| child.invoke_hidden(&cmd, &hidden_argv))
        } else {
            child.invoke_hidden(&cmd, &hidden_argv)
        };
        let error = (code == Code::Error).then(|| {
            if path.is_empty() {
                child.error_transfer()
            } else {
                child.publish_leaving_error()
            }
        });
        (code, child.result_bytes(), error)
    }) {
        Some((code, result, error)) => {
            if let Some(snapshot) = error {
                interp.adopt_error(snapshot);
            }
            interp.set_result_bytes(&result);
            code
        }
        None => not_found_path(interp, &path),
    };
    for a in hidden_argv {
        unsafe { obj::decr_ref_count(a) };
    }
    code
}

/// `interp eval path arg ?arg ...?` — evaluate a script in a child interpreter.
fn interp_eval(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 4 {
        return interp.wrong_args(b"interp eval path arg ?arg ...?");
    }
    let path = match resolve_path(interp, argv[2]) {
        Ok(path) => path,
        Err(code) => return code,
    };
    let mut script = Vec::new();
    for (k, &a) in argv[3..].iter().enumerate() {
        if k > 0 {
            script.push(b' ');
        }
        script.extend_from_slice(&obj_bytes(a));
    }
    let code = crate::cmd_coro::without_yield(|| interp.eval_in_child(&path, &script));
    interp.clear_error_logged();
    code
}

/// Variable access uses the set implementation directly, so replacing or
/// hiding the target interpreter's set command does not affect this operation.
pub(crate) fn interp_set(interp: &mut Interp, path: &[Vec<u8>], args: &[*mut TclObj]) -> Code {
    if path.is_empty() {
        return crate::builtins::set(interp, args);
    }
    let Some((code, result, error)) = interp.with_child_path(path, |target| {
        let code = crate::builtins::set(target, args);
        let result = target.result_obj();
        // The target can be deleted by a trace. Keep its result alive until
        // this interpreter has taken ownership.
        unsafe { obj::incr_ref_count(result) };
        let error = (code == Code::Error).then(|| target.error_transfer());
        (code, result, error)
    }) else {
        return not_found_path(interp, path);
    };
    if let Some(snapshot) = error {
        interp.adopt_error(snapshot);
    }
    interp.set_result(result);
    unsafe { obj::decr_ref_count(result) };
    code
}

/// `interp delete ?path ...?` — delete each named child interpreter.
fn interp_delete(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    for &a in &argv[2..] {
        let path = match resolve_path(interp, a) {
            Ok(path) => path,
            Err(code) => return code,
        };
        let Some((leaf, parent)) = path.split_last() else {
            return interp.report_cmd_error(tcl_cmd_core::interp::delete_self());
        };
        interp.with_child_path(parent, |p| p.delete_child(leaf));
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// The top-level alias operation, with explicit source and target paths.
fn interp_alias(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let usage = tcl_cmd_core::alias::interp_alias_usage(interp.runtime_version());
    let [_, _, source, token, rest @ ..] = argv else {
        return interp.wrong_args(usage.as_bytes());
    };
    let path = match resolve_path(interp, *source) {
        Ok(path) => path,
        Err(code) => return code,
    };
    let name = obj_bytes(*token);
    let (target_path, target, args) = match rest {
        [] => return alias_describe(interp, &path, &name),
        [target_path] if obj_bytes(*target_path).is_empty() => {
            return alias_delete(interp, &path, &name);
        }
        [target_path, target, args @ ..] => (*target_path, obj_bytes(*target), args),
        _ => return interp.wrong_args(usage.as_bytes()),
    };
    if interp.runtime_version() < tcl_dialect::TclVersion::V8_6 && target.is_empty() {
        return if args.is_empty() {
            alias_delete(interp, &path, &name)
        } else {
            interp.wrong_args(usage.as_bytes())
        };
    }
    let target_path = match resolve_path(interp, target_path) {
        Ok(path) => path,
        Err(code) => return code,
    };
    alias_create(interp, &path, &name, &target_path, target, args)
}

/// Create the alias `name` in the interpreter at `source`, running `target`
/// in the one at `target_path`.
pub(crate) fn alias_create(
    interp: &mut Interp,
    source: &[Vec<u8>],
    name: &[u8],
    target_path: &[Vec<u8>],
    target: Vec<u8>,
    args: &[*mut TclObj],
) -> Code {
    let prefix = args.iter().map(|&a| obj_bytes(a)).collect();
    match interp.install_interp_alias(source, name, target_path, target, prefix) {
        Some(Ok(token)) => {
            interp.set_result_bytes(&token);
            Code::Ok
        }
        Some(Err(simple)) => alias_loop_error(interp, &simple),
        None => not_found_path(interp, source),
    }
}

/// Describe an alias by its registration token in the addressed interpreter.
pub(crate) fn alias_describe(interp: &mut Interp, path: &[Vec<u8>], token: &[u8]) -> Code {
    match interp.with_child_path(path, |child| child.alias_info(token)) {
        Some(Some((target, prefix))) => {
            set_alias_list(interp, &target, &prefix);
            Code::Ok
        }
        Some(None) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        None => not_found_path(interp, path),
    }
}

/// Delete the command which owns the exact alias registration.
pub(crate) fn alias_delete(interp: &mut Interp, path: &[Vec<u8>], token: &[u8]) -> Code {
    let found = interp.with_child_path(path, |child| {
        let Some(generation) = child.alias_generation(token) else {
            return false;
        };
        child.retire_alias_generation(generation);
        true
    });
    match found {
        Some(true) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Some(false) => {
            let mut message = b"alias \"".to_vec();
            message.extend_from_slice(token);
            message.extend_from_slice(b"\" not found");
            let code = crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"ALIAS", token]);
            interp.error_with_code(&message, &code)
        }
        None => not_found_path(interp, path),
    }
}

/// `interp aliases ?path?` — the alias-registration tokens in an interpreter.
fn interp_aliases(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    at_optional_path(interp, argv, b"aliases", |interp, target| {
        set_name_list(interp, &target.alias_names());
    })
}

pub(crate) fn alias_list(interp: &mut Interp, path: &[Vec<u8>]) -> Code {
    let Some(names) = interp.with_child_path(path, |child| child.alias_names()) else {
        return not_found_path(interp, path);
    };
    set_name_list(interp, &names);
    Code::Ok
}

// helpers

/// Set the result to the `target ?arg ...?` list (the alias query form).
fn set_alias_list(interp: &mut Interp, target: &[u8], prefix: &[Vec<u8>]) {
    let mut elems: Vec<*mut TclObj> = Vec::with_capacity(prefix.len() + 1);
    elems.push(obj::new_string_bytes(target));
    for p in prefix {
        elems.push(obj::new_string_bytes(p));
    }
    interp.set_result(list::new_list_obj(&elems));
    for e in elems {
        drop_fresh(e);
    }
}

#[cfg(test)]
mod tests {
    use crate::counters;
    use crate::interp::{Code, Interp};

    fn leak_free(body: impl FnOnce(&mut Interp)) {
        counters::reset();
        {
            let mut interp = Interp::new();
            body(&mut interp);
        }
        assert_eq!(
            counters::finalize(),
            0,
            "residual: {} objs, {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
    }

    #[test]
    fn invokehidden_option_table_follows_the_selected_release() {
        use tcl_dialect::TclVersion;

        for release in TclVersion::ALL {
            leak_free(|i| {
                i.set_runtime_version(release);
                assert_eq!(
                    i.eval_str(
                        b"interp create child; child eval {proc value {} {return ok}}; \
                          child hide value"
                    ),
                    Code::Ok
                );
                for head in ["child invokehidden", "interp invokehidden child"] {
                    assert_eq!(i.eval_str(format!("{head} -- value").as_bytes()), Code::Ok);
                    assert_eq!(i.result_bytes(), b"ok");
                    let status = i.eval_str(format!("{head} -namespace :: value").as_bytes());
                    if release == TclVersion::V8_4 {
                        assert_eq!(status, Code::Error);
                        assert_eq!(
                            i.result_bytes(),
                            b"bad option \"-namespace\": must be -global or --"
                        );
                    } else {
                        assert_eq!(status, Code::Ok);
                        assert_eq!(i.result_bytes(), b"ok");
                    }
                }
            });
        }
    }

    /// The `interp` ensemble and the child-as-command dispatch
    /// are `Tcl_GetIndexFromObj(…, "option", 0)` tables (`options[]` in
    /// `Tcl_InterpObjCmd` and `NRChildCmd`, `tclInterp.c`), so subcommands
    /// abbreviate and the empty word — a prefix of every entry — is
    /// `ambiguous option ""`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   interp {}       -> ambiguous option "": must be …
    ///   interp c j      -> ambiguous option "c": must be …
    ///   interp cr j     -> j
    ///   interp e {}     -> ambiguous option "e": must be …
    ///   interp sl       -> the children list (8.x's deprecated spelling)
    ///   kid ev {set x 1} -> 1   ;  kid h / kid hi -> ambiguous option "h" / "hi"
    ///   kid x           -> bad option "x": must be alias, aliases, bgerror,
    ///                      debug, eval, expose, hide, hidden, issafe,
    ///                      invokehidden, limit, marktrusted, or recursionlimit
    #[test]
    fn interp_subcommand_words_resolve_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be alias, aliases, bgerror, cancel, children, create, debug, \
                            delete, eval, exists, expose, hide, hidden, issafe, \
                            invokehidden, limit, marktrusted, recursionlimit, share, \
                            target, or transfer";
        const CHILD_MUST: &str = "must be alias, aliases, bgerror, debug, eval, expose, \
                                  hide, hidden, issafe, invokehidden, limit, marktrusted, \
                                  or recursionlimit";
        leak_free(|i| {
            let err = |i: &mut Interp, script: &[u8]| {
                assert_eq!(i.eval_str(script), Code::Error, "expected an error");
                String::from_utf8_lossy(&i.result_bytes()).into_owned()
            };
            assert_eq!(
                err(i, b"interp {}"),
                format!("ambiguous option \"\": {MUST}")
            );
            assert_eq!(err(i, b"interp x"), format!("bad option \"x\": {MUST}"));
            assert_eq!(
                err(i, b"interp c j"),
                format!("ambiguous option \"c\": {MUST}")
            );
            assert_eq!(i.eval_str(b"interp cr j"), Code::Ok);
            assert_eq!(i.result_bytes(), b"j");
            assert_eq!(
                err(i, b"interp e {set x 1}"),
                format!("ambiguous option \"e\": {MUST}")
            );
            assert_eq!(i.eval_str(b"interp ev {} {set x 1}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // 8.x's deprecated `slaves` spelling still resolves and dispatches.
            assert_eq!(i.eval_str(b"llength [interp sl]"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // The child-as-command table.
            assert_eq!(i.eval_str(b"interp create kid"), Code::Ok);
            assert_eq!(err(i, b"kid x"), format!("bad option \"x\": {CHILD_MUST}"));
            assert_eq!(
                err(i, b"kid {}"),
                format!("ambiguous option \"\": {CHILD_MUST}")
            );
            assert_eq!(
                err(i, b"kid h"),
                format!("ambiguous option \"h\": {CHILD_MUST}")
            );
            assert_eq!(
                err(i, b"kid hi"),
                format!("ambiguous option \"hi\": {CHILD_MUST}")
            );
            assert_eq!(i.eval_str(b"kid ev {set x 1}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
        });
    }

    /// `interp create`'s and `interp invokehidden`'s leading
    /// options are `Tcl_GetIndexFromObj(…, "option", 0)` tables
    /// (`createOptions[]` / `hiddenOptions[]`, `tclInterp.c`), so they
    /// abbreviate and the lone `-` — a prefix of every entry — is `ambiguous`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   interp create -x k         -> bad option "-x": must be -safe or --
    ///   interp create - k          -> ambiguous option "-": must be -safe or --
    ///   interp create -s k         -> k
    ///   interp invokehidden i -x f -> bad option "-x": must be -global, -namespace, or --
    ///   interp invokehidden i - f  -> ambiguous option "-": must be -global, -namespace, or --
    #[test]
    fn interp_create_and_invokehidden_options_resolve_like_tcl_get_index_from_obj() {
        const CREATE_MUST: &str = "must be -safe or --";
        const HIDDEN_MUST: &str = "must be -global, -namespace, or --";
        leak_free(|i| {
            let err = |i: &mut Interp, script: &[u8]| {
                assert_eq!(i.eval_str(script), Code::Error, "expected an error");
                String::from_utf8_lossy(&i.result_bytes()).into_owned()
            };
            assert_eq!(
                err(i, b"interp create -x k"),
                format!("bad option \"-x\": {CREATE_MUST}")
            );
            assert_eq!(
                err(i, b"interp create - k"),
                format!("ambiguous option \"-\": {CREATE_MUST}")
            );
            assert_eq!(i.eval_str(b"interp create -s k"), Code::Ok);
            assert_eq!(i.result_bytes(), b"k");
            assert_eq!(i.eval_str(b"interp create -- k2"), Code::Ok);
            assert_eq!(i.result_bytes(), b"k2");
            assert_eq!(i.eval_str(b"interp create kid"), Code::Ok);
            assert_eq!(
                err(i, b"interp invokehidden kid -x foo"),
                format!("bad option \"-x\": {HIDDEN_MUST}")
            );
            assert_eq!(
                err(i, b"interp invokehidden kid - foo"),
                format!("ambiguous option \"-\": {HIDDEN_MUST}")
            );
        });
    }

    // Needs the numeric tower: the child's `dbl` proc computes via `expr`.
    #[cfg(have_tommath)]
    #[test]
    fn child_interpreters() {
        // `interp create`/`eval`/`exists`/`children`/`delete` + the child as a
        // command (`$child eval …`). Verified vs tclsh 9.0.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp create kid"), Code::Ok);
            assert_eq!(i.result_bytes(), b"kid");
            assert_eq!(i.eval_str(b"interp exists kid"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // The child is isolated and addressable as a command.
            i.eval_str(b"kid eval {set x 42; proc dbl n {expr {$n*2}}}");
            assert_eq!(i.eval_str(b"kid eval {dbl $x}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"84");
            // ... and via `interp eval`.
            assert_eq!(i.eval_str(b"interp eval kid {set x}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            // The parent doesn't see the child's variable.
            assert_eq!(i.eval_str(b"info exists x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0");
            assert_eq!(i.eval_str(b"interp children"), Code::Ok);
            assert_eq!(i.result_bytes(), b"kid");
            // Children get the predefined globals.
            assert_eq!(
                i.eval_str(b"kid eval {set ::tcl_platform(platform)}"),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"unix");
            // Delete removes the child and its command.
            assert_eq!(i.eval_str(b"interp delete kid"), Code::Ok);
            assert_eq!(i.eval_str(b"interp exists kid"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0");
            assert_eq!(i.eval_str(b"kid eval {set x}"), Code::Error);
        });
    }

    // Needs the numeric tower: alias targets are `expr`-backed (`padd`) and `::tcl::mathop::*`.
    #[cfg(have_tommath)]
    #[test]
    fn cross_interp_aliases() {
        // A child alias delegating to a parent command (both syntaxes), and
        // re-entrancy (a parent alias re-entering the *same* child mid-eval —
        // the Safe Base pattern — now recurses correctly, bounded not forbidden).
        leak_free(|i| {
            i.eval_str(b"proc padd {a b} {expr {$a+$b}}");
            i.eval_str(b"set c [interp create]");
            // `interp alias $c name {} target prefix...`
            i.eval_str(b"interp alias $c add {} padd 100");
            assert_eq!(i.eval_str(b"$c eval {add 5}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"105");
            // `$c alias name target prefix...`
            i.eval_str(b"$c alias mul ::tcl::mathop::* 3");
            assert_eq!(i.eval_str(b"$c eval {mul 4}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"12");
            // Re-entrancy: a parent alias target that evals back into the same
            // child while its outer eval is still on the stack. This recurses
            // (the child's `x` ends up set), it does not error.
            i.eval_str(b"proc reenter {} { $::c eval {set x 42} }");
            i.eval_str(b"interp alias $c cb {} reenter");
            assert_eq!(i.eval_str(b"$c eval {cb}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            assert_eq!(i.eval_str(b"$c eval {set x}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            i.eval_str(b"interp delete $c; unset -nocomplain c");
        });
    }

    #[test]
    fn child_creation_preserves_the_shared_system_encoding() {
        leak_free(|interp| {
            assert_eq!(
                interp.eval_str(b"encoding system iso8859-1; interp create child; list [encoding system] [child eval {encoding system}]"),
                Code::Ok
            );
            assert_eq!(interp.result_bytes(), b"iso8859-1 iso8859-1");
        });
    }

    #[test]
    fn safe_child_alias_keeps_error_code_and_discards_trusted_traceback() {
        leak_free(|interp| {
            assert_eq!(
                interp.eval_str(
                    br#"
                    proc fail {secret} {
                        return -code error -errorcode {MY ERROR} msg
                    }
                    proc parentAlias args {
                        fail "some secret"
                    }
                    interp create -safe child
                    interp alias child test {} parentAlias
                    child eval {
                        catch {test arg} msg opts
                        list $msg [dict get $opts -errorcode] [dict get $opts -errorstack] \
                            [dict get $opts -errorline] [dict get $opts -errorinfo]
                    }
                "#
                ),
                Code::Ok
            );
            assert_eq!(
                interp.result_bytes(),
                b"msg {MY ERROR} {INNER {test arg}} 1 {msg\n    while executing\n\"test arg\"}"
            );
        });
    }

    // Needs the numeric tower: the `-safe` hidden-list assert compares via `expr`.
    #[cfg(have_tommath)]
    #[test]
    fn hidden_commands_and_safe() {
        // `interp hide`/`expose`/`invokehidden` + `interp create -safe`.
        leak_free(|i| {
            i.eval_str(b"set c [interp create]");
            i.eval_str(b"$c hide set");
            // hidden `set` is gone from the child but invocable via invokehidden.
            assert_eq!(i.eval_str(b"$c eval {set x 1}"), Code::Error);
            assert_eq!(i.eval_str(b"$c hidden"), Code::Ok);
            assert_eq!(i.result_bytes(), b"set");
            assert_eq!(i.eval_str(b"$c invokehidden set y 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            i.eval_str(b"$c expose set");
            assert_eq!(i.eval_str(b"$c eval {set z 9}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9");
            // `-safe` hides the host-touching commands it has.
            i.eval_str(b"set s [interp create -safe]");
            assert_eq!(
                i.eval_str(b"expr {[lsearch [$s hidden] file] >= 0}"),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"1");
            i.eval_str(b"interp delete $c; interp delete $s");
        });
    }

    #[test]
    fn rename_moves_a_command() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"rename set put"), Code::Ok);
            assert_eq!(i.result_bytes(), b"");
            // `put` now works …
            assert_eq!(i.eval_str(b"put x 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            // … and `set` no longer resolves.
            assert_eq!(i.eval_str(b"set y 1"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"set\"");
        });
    }

    #[test]
    fn rename_to_empty_deletes() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"rename incr {}"), Code::Ok);
            assert_eq!(i.eval_str(b"incr n"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"incr\"");
        });
    }

    #[test]
    fn rename_missing_is_an_error() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"rename nope gone"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't rename \"nope\": command doesn't exist"
            );
            assert_eq!(i.eval_str(b"rename nope {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't delete \"nope\": command doesn't exist"
            );
        });
    }

    #[test]
    fn rename_and_hide_error_shapes_and_lifecycle() {
        leak_free(|i| {
            // The verb is selected by the empty destination, including for a
            // qualified missing name (TclRenameCommand / tclNamesp.c).
            assert_eq!(i.eval_str(b"rename ::missing {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't delete \"::missing\": command doesn't exist"
            );

            // Qualified moves preserve the command and resolve from the new
            // namespace; deletion uses the same canonical rename seam.
            assert_eq!(
                i.eval_str(
                    b"namespace eval ::rename_ns {proc p {} {return qualified}}; rename ::rename_ns::p ::rename_ns::q"
                ),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"::rename_ns::q"), Code::Ok);
            assert_eq!(i.result_bytes(), b"qualified");
            assert_eq!(i.eval_str(b"rename ::rename_ns::q {}"), Code::Ok);
            assert_eq!(i.eval_str(b"::rename_ns::q"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"::rename_ns::q\"");

            // Hiding an absent command is an error, so repeated hide cannot
            // silently swallow a typo in a security-sensitive setup.
            assert_eq!(i.eval_str(b"interp hide {} nosuchcmd"), Code::Error);
            assert_eq!(i.result_bytes(), b"unknown command \"nosuchcmd\"");
            assert_eq!(
                i.eval_str(b"proc visible {} {return visible}; interp hide {} visible"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"interp hidden {}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"visible");
            // Hiding again once the source has moved into the hidden table is a
            // *lookup* miss, not a token collision: `Tcl_HideCommand` resolves
            // the source before it consults the hidden table, and the source is
            // no longer there to resolve (tclsh 8.6.16 / 9.0.4-pinned). Reaching
            // the collision needs a live source *and* a taken token, so the
            // command has to be re-created first.
            assert_eq!(i.eval_str(b"interp hide {} visible"), Code::Error);
            assert_eq!(i.result_bytes(), b"unknown command \"visible\"");
            assert_eq!(i.eval_str(b"proc visible {} {return shadow}"), Code::Ok);
            assert_eq!(i.eval_str(b"interp hide {} visible"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"hidden command named \"visible\" already exists"
            );
            assert_eq!(i.eval_str(b"rename visible {}"), Code::Ok);
            assert_eq!(i.eval_str(b"interp invokehidden {} visible"), Code::Ok);
            assert_eq!(i.result_bytes(), b"visible");
            assert_eq!(i.eval_str(b"interp expose {} visible"), Code::Ok);
            assert_eq!(i.eval_str(b"visible"), Code::Ok);
            assert_eq!(i.result_bytes(), b"visible");

            // Destination conflicts are diagnosed before either table is
            // mutated. Both the source command and existing destination keep
            // their identities and remain callable.
            assert_eq!(
                i.eval_str(
                    b"proc p {} {return P}
                      interp hide {} p held
                      proc q {} {return Q}
                      set c [catch {interp hide {} q held} m o]
                      list $c $m [dict get $o -errorcode] [q] \
                           [interp invokehidden {} held] [interp hidden {}]"
                ),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"1 {hidden command named \"held\" already exists} \
                  {TCL HIDE ALREADY_HIDDEN} Q P held"
            );

            assert_eq!(
                i.eval_str(
                    b"proc E {} {return E}
                      set c [catch {interp expose {} held E} m o]
                      list $c $m [dict get $o -errorcode] [E] \
                           [interp invokehidden {} held] [interp hidden {}]"
                ),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"1 {exposed command \"E\" already exists} \
                  {TCL EXPOSE COMMAND_EXISTS} E P held"
            );

            // Release-hidden builtins are absent from both rename and hide;
            // neither operation may make an 8.5+ command callable in 8.4.
            i.set_runtime_version(tcl_dialect::TclVersion::V8_4);
            assert_eq!(i.eval_str(b"rename lassign {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't delete \"lassign\": command doesn't exist"
            );
            assert_eq!(i.eval_str(b"interp hide {} lassign"), Code::Error);
            assert_eq!(i.result_bytes(), b"unknown command \"lassign\"");
        });
    }

    /// The `$child` shorthand now routes through `hidectl_in` /
    /// `invokehidden_in`, and the latter moved the manual
    /// `incr_ref_count`/`decr_ref_count` bracketing around the hidden argv out
    /// of two call sites into one. The counter harness is the guard on that
    /// move: a dropped `+1` or a missing `-1` shows up here and nowhere else.
    #[test]
    fn child_shorthand_visibility_ops_are_leak_free() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set c [interp create]"), Code::Ok);
            assert_eq!(i.eval_str(b"$c eval {proc lst {} {return L}}"), Code::Ok);
            assert_eq!(i.eval_str(b"$c hide lst mylst"), Code::Ok);
            assert_eq!(i.eval_str(b"$c hidden"), Code::Ok);
            assert_eq!(i.result_bytes(), b"mylst");
            assert_eq!(i.eval_str(b"$c invokehidden mylst"), Code::Ok);
            assert_eq!(i.result_bytes(), b"L");
            assert_eq!(i.eval_str(b"$c expose mylst lst2"), Code::Ok);
            assert_eq!(i.eval_str(b"$c hide set"), Code::Ok);
            assert_eq!(i.eval_str(b"$c invokehidden -global set g 1"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            assert_eq!(
                i.eval_str(b"$c invokehidden -namespace foo set q 2"),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"2");
            assert_eq!(
                i.eval_str(b"catch {$c invokehidden -bogus set x 1} m; set m"),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"bad option \"-bogus\": must be -global, -namespace, or --"
            );
            assert_eq!(i.eval_str(b"catch {$c hide ::foo::bar} m; set m"), Code::Ok);
            assert_eq!(
                i.result_bytes(),
                b"cannot use namespace qualifiers in hidden command token (rename)"
            );
            assert_eq!(i.eval_str(b"interp delete $c"), Code::Ok);
        });
    }

    #[test]
    fn visibility_failures_match_direct_and_child_oracles() {
        leak_free(|i| {
            assert_eq!(
                i.eval_str(
                    b"set out {}
                      foreach script {
                          {interp hide {} nosuch}
                          {interp expose {} nosuch}
                      } {
                          catch $script m o
                          lappend out $m [dict get $o -errorcode]
                      }
                      proc held {} {return OLD}
                      interp hide {} held
                      proc held {} {return NEW}
                      catch {interp hide {} held} m o
                      lappend out $m [dict get $o -errorcode]
                      proc E {} {return OLD}
                      interp hide {} E
                      proc E {} {return NEW}
                      catch {interp expose {} E} m o
                      lappend out $m [dict get $o -errorcode]
                      set out"
                ),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"{unknown command \"nosuch\"} {TCL LOOKUP COMMAND nosuch} \
                  {unknown hidden command \"nosuch\"} \
                  {TCL LOOKUP HIDDENTOKEN nosuch} \
                  {hidden command named \"held\" already exists} \
                  {TCL HIDE ALREADY_HIDDEN} \
                  {exposed command \"E\" already exists} \
                  {TCL EXPOSE COMMAND_EXISTS}"
            );
        });

        leak_free(|i| {
            assert_eq!(
                i.eval_str(
                    b"set c [interp create]
                      set out {}
                      foreach subcommand {hide expose} {
                          catch [list $c $subcommand nosuch] m o
                          lappend out $m [dict get $o -errorcode]
                      }
                      $c eval {proc held {} {return OLD}}
                      $c hide held
                      $c eval {proc held {} {return NEW}}
                      catch [list $c hide held] m o
                      lappend out $m [dict get $o -errorcode]
                      $c eval {proc E {} {return OLD}}
                      $c hide E
                      $c eval {proc E {} {return NEW}}
                      catch [list $c expose E] m o
                      lappend out $m [dict get $o -errorcode]
                      set out"
                ),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"{unknown command \"nosuch\"} {TCL LOOKUP COMMAND nosuch} \
                  {unknown hidden command \"nosuch\"} \
                  {TCL LOOKUP HIDDENTOKEN nosuch} \
                  {hidden command named \"held\" already exists} \
                  {TCL HIDE ALREADY_HIDDEN} \
                  {exposed command \"E\" already exists} \
                  {TCL EXPOSE COMMAND_EXISTS}"
            );
        });
    }

    /// C Tcl has no protected-command list for `rename`: even `return` may
    /// be renamed and used under its new name (tclsh 8.6.16 / 9.0.4:
    /// `rename ::return ::myreturn` succeeds).
    #[test]
    fn rename_builtin_return_is_allowed() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"rename return myreturn"), Code::Ok);
            assert_eq!(i.eval_str(b"proc p {} { myreturn done }"), Code::Ok);
            assert_eq!(i.eval_str(b"p"), Code::Ok);
            assert_eq!(i.result_bytes(), b"done");
            // Restore for any later tests in this interp.
            assert_eq!(i.eval_str(b"rename myreturn return"), Code::Ok);
        });
    }

    #[test]
    fn alias_create_and_dispatch() {
        leak_free(|i| {
            // `=` is an alias for `set`.
            assert_eq!(i.eval_str(b"interp alias {} = {} set"), Code::Ok);
            assert_eq!(i.result_bytes(), b"=");
            assert_eq!(i.eval_str(b"= x 42"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            assert_eq!(i.eval_str(b"set y $x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
        });
    }

    #[test]
    fn alias_prepends_frozen_prefix() {
        leak_free(|i| {
            // `store` aliases `set k`, so `store v` runs `set k v`.
            assert_eq!(i.eval_str(b"interp alias {} store {} set k"), Code::Ok);
            assert_eq!(i.eval_str(b"store hello"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hello");
            assert_eq!(i.eval_str(b"set out $k"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hello");
        });
    }

    #[test]
    fn alias_query_returns_target_and_prefix() {
        leak_free(|i| {
            i.eval_str(b"interp alias {} store {} set k");
            assert_eq!(i.eval_str(b"interp alias {} store"), Code::Ok);
            assert_eq!(i.result_bytes(), b"set k");
        });
    }

    #[test]
    fn alias_delete_unbinds() {
        leak_free(|i| {
            i.eval_str(b"interp alias {} = {} set");
            assert_eq!(i.eval_str(b"interp alias {} = {}"), Code::Ok);
            assert_eq!(i.eval_str(b"= x 1"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"=\"");
        });
    }

    #[test]
    fn aliases_lists_every_alias() {
        leak_free(|i| {
            i.eval_str(b"interp alias {} = {} set");
            i.eval_str(b"interp alias {} store {} set k");
            assert_eq!(i.eval_str(b"interp aliases {}"), Code::Ok);
            // The pinned Tcl shells enumerate these tokens in hash-table order.
            assert_eq!(i.result_bytes(), b"store =");
        });
    }

    #[test]
    fn alias_to_deleted_target_errors_lazily() {
        leak_free(|i| {
            i.eval_str(b"interp alias {} = {} set");
            // Deleting the target makes the alias fail at *its* next dispatch,
            // attributing the miss to the target name.
            assert_eq!(i.eval_str(b"rename set {}"), Code::Ok);
            assert_eq!(i.eval_str(b"= x 1"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"set\"");
        });
    }

    #[test]
    fn alias_does_not_follow_target_rename() {
        leak_free(|i| {
            i.eval_str(b"interp alias {} = {} set");
            // Renaming the target out from under the alias: the stored name stops
            // resolving (C Tcl semantics — alias binds by name, not by command).
            assert_eq!(i.eval_str(b"rename set put"), Code::Ok);
            assert_eq!(i.eval_str(b"= x 1"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"set\"");
        });
    }

    /// C's `TclPreventAliasLoop` (`tclInterp.c`) refuses the alias that closes
    /// a cycle at *definition* time — the pair installs fine in neither order
    /// (tclsh 8.6.16 / 9.0.4-pinned wording, shared with the VM's
    /// `cross_interp_alias_e2e` vectors).
    #[test]
    fn a_mutual_alias_pair_is_refused_at_the_closing_alias() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} a {} b"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} b {} a"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"b\": would create a loop"
            );
            // The refused alias is not left behind …
            assert_eq!(i.eval_str(b"info commands b"), Code::Ok);
            assert_eq!(i.result_bytes(), b"");
            // … so the surviving one still just misses its (absent) target
            // instead of recursing without bound.
            assert_eq!(i.eval_str(b"a"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"b\"");
        });
    }

    /// A self-alias is refused too — and, as in C, the command it displaced is
    /// *not* restored (the alias is created first, then unbound on the loop).
    #[test]
    fn a_self_alias_is_refused_and_destroys_the_command_it_displaced() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"proc x {} {return REAL}"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} x {} x"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"x\": would create a loop"
            );
            assert_eq!(i.eval_str(b"x"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"x\"");
            // A qualified self-spelling is caught by *resolution*, not by a
            // string compare of the two names.
            assert_eq!(i.eval_str(b"interp alias {} q {} ::q"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"q\": would create a loop"
            );
        });
    }

    /// The walk follows the whole chain, not just one hop, and a frozen prefix
    /// on the closing alias does not hide the cycle.
    #[test]
    fn a_longer_alias_cycle_is_refused_at_its_closing_hop() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} c {} d"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} d {} e"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} e {} c extra"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"e\": would create a loop"
            );
            // A namespaced cycle is refused the same way, named by the alias's
            // simple command name (C's `Tcl_GetCommandName`), not its path.
            assert_eq!(i.eval_str(b"namespace eval ns {}"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} ns::p {} ns::q"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} ns::q {} ns::p"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"q\": would create a loop"
            );
        });
    }

    /// C guards `rename` with the same check: moving an alias onto a name its
    /// own target chain resolves back to is refused, and the table is left
    /// exactly as it was.
    #[test]
    fn a_rename_that_would_close_a_loop_is_refused_and_rolled_back() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} a {} b"), Code::Ok);
            assert_eq!(i.eval_str(b"rename a b"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"cannot define or rename alias \"b\": would create a loop"
            );
            assert_eq!(i.eval_str(b"info commands a"), Code::Ok);
            assert_eq!(i.result_bytes(), b"a");
            assert_eq!(i.eval_str(b"info commands b"), Code::Ok);
            assert_eq!(i.result_bytes(), b"");
        });
    }

    /// The refused rename must not damage the command sitting at the
    /// destination either: the tentative move the gate makes is undone
    /// completely. (tclsh refuses this one earlier still, with `can't rename
    /// to "bb": command already exists` — this runtime's `rename` has no
    /// destination-exists check, so it reports the loop instead; the surviving
    /// table state is the same either way.)
    #[test]
    fn a_refused_rename_leaves_the_destination_command_intact() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"proc bb {} {return REAL}"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} aa {} bb"), Code::Ok);
            assert_eq!(i.eval_str(b"rename aa bb"), Code::Error);
            assert_eq!(i.eval_str(b"bb"), Code::Ok);
            assert_eq!(i.result_bytes(), b"REAL");
            assert_eq!(i.eval_str(b"aa"), Code::Ok);
            assert_eq!(i.result_bytes(), b"REAL");
        });
    }

    /// The gate refuses cycles only: a legitimate alias-of-alias chain still
    /// dispatches, and an alias to a target that does not exist yet is legal
    /// (aliases late-bind).
    #[test]
    fn legitimate_alias_chains_and_late_binding_still_work() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} = {} set"), Code::Ok);
            assert_eq!(i.eval_str(b"interp alias {} := {} ="), Code::Ok);
            assert_eq!(i.eval_str(b":= zz 42"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            assert_eq!(i.eval_str(b"set out $zz"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            assert_eq!(i.eval_str(b"interp alias {} lb {} no_such_yet"), Code::Ok);
            assert_eq!(i.eval_str(b"proc no_such_yet {} {return LATE}"), Code::Ok);
            assert_eq!(i.eval_str(b"lb"), Code::Ok);
            assert_eq!(i.result_bytes(), b"LATE");
            // Renaming a non-alias, and renaming an alias somewhere harmless,
            // are both unaffected by the gate.
            assert_eq!(i.eval_str(b"rename := assign"), Code::Ok);
            assert_eq!(i.eval_str(b"assign zz 7"), Code::Ok);
            assert_eq!(i.result_bytes(), b"7");
        });
    }

    /// Definition-direction parity: a written trailing separator names
    /// the empty-string `{}` command inside its full qualifier chain — for
    /// `proc`, `rename`'s NEW name, and dispatch alike (`proc x:: {} {…}`
    /// defines `::x::` and `x::` invokes it; `rename foo x::` / `rename bar
    /// ::` rebind the `{}` command — all tclsh 8.6.16/9.0.4-pinned). The
    /// definition split must keep the empty tail, or the proc just defined
    /// could not be invoked.
    #[test]
    fn trailing_separator_definitions_match_resolution() {
        leak_free(|i| {
            // proc with a trailing separator: defined AND callable.
            assert_eq!(
                i.eval_str(b"namespace eval x {}; proc x:: {} { return EMPTYTAIL }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"x::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"EMPTYTAIL");
            // … and reachable via any separator-run spelling.
            assert_eq!(i.eval_str(b"::x::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"EMPTYTAIL");
            // rename TO a trailing-separator name binds the `{}` command.
            assert_eq!(
                i.eval_str(b"proc foo {} { return F }; rename foo y::"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"y::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"F");
            // rename to `::` binds the GLOBAL `{}` command.
            assert_eq!(
                i.eval_str(b"proc bar {} { return B }; rename bar ::"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"B");
            // The `{}` command can be renamed AWAY from its spelling too.
            assert_eq!(i.eval_str(b"rename y:: plain"), Code::Ok);
            assert_eq!(i.eval_str(b"plain"), Code::Ok);
            assert_eq!(i.result_bytes(), b"F");
            assert_eq!(i.eval_str(b"y::"), Code::Error);
            // Variables share the rule: `set vx:: V` writes the `{}` variable
            // in `::vx` (tclsh: `info vars ::vx::*` lists `::vx::`).
            assert_eq!(i.eval_str(b"namespace eval vx {}; set vx:: V"), Code::Ok);
            assert_eq!(i.eval_str(b"set vx::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"V");
            // And ensembles: `namespace ensemble create -command ::e::` binds
            // the `{}` command in `::e` (tclsh-pinned: `e:: go` dispatches).
            assert_eq!(
                i.eval_str(
                    b"namespace eval e { proc go {} {return GO}; namespace export go; \
                       namespace ensemble create -command ::e:: }"
                ),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"e:: go"), Code::Ok);
            assert_eq!(i.result_bytes(), b"GO");
            // A proc named `:` inside a namespace named `:` has NO absolute
            // spelling (W314's case) but IS reachable by relative dispatch
            // from inside its namespace — `namespace eval : { : }` and
            // `namespace inscope : :` both invoke it, while every absolute
            // spelling misses (tclsh 8.6.16/9.0.4-pinned).
            assert_eq!(
                i.eval_str(b"namespace eval : { proc : args { return hello } }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"namespace eval : { : }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hello");
            assert_eq!(i.eval_str(b"namespace inscope : :"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hello");
            // Every all-colon spelling is separator runs around an empty
            // tail — it can only ever reach the GLOBAL `{}` command (bound
            // above by `rename bar ::`), never the `:`-named proc
            // (tclsh-pinned: prints B here, and errors once no global `{}`
            // exists).
            assert_eq!(i.eval_str(b":::::"), Code::Ok);
            assert_eq!(i.result_bytes(), b"B");
        });
    }
}
