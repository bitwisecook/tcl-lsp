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

//! The `info` ensemble — introspection over the retained frame/proc metadata.
//!
//! Implemented against the data the frame deliberately keeps (per-frame proc name +
//! invocation argv, `ProcDef.body_src`/`params`, the command table) so the
//! answers are correct rather than faked — this metadata must be retained or
//! the introspection answers cannot be computed.

use tcl_runtime_api::Completion;

use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("info", cmd_info);
    vm.register("::tcl::unsupported::representation", cmd_representation);
}

/// `::tcl::unsupported::representation value` — the value's own rep, count
/// and address in C's sentence.
fn cmd_representation(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [value] = args else {
        let invoked = vm
            .invoked_name()
            .unwrap_or("tcl::unsupported::representation");
        return err(format!("wrong # args: should be \"{invoked} value\""));
    };
    ok(Value::string(value.representation(vm.runtime_version())))
}

/// `info`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it — the
/// full Tcl 9 table, so ambiguity matches C even for subcommands the VM does
/// not yet implement (those resolve, then fall through to the
/// unknown-subcommand arm).
const INFO_SUBS: &[&str] = &[
    "args",
    "body",
    "class",
    "cmdcount",
    "cmdtype",
    "commands",
    "complete",
    "constant",
    "consts",
    "coroutine",
    "default",
    "errorstack",
    "exists",
    "frame",
    "functions",
    "globals",
    "hostname",
    "level",
    "library",
    "loaded",
    "locals",
    "nameofexecutable",
    "object",
    "patchlevel",
    "procs",
    "script",
    "sharedlibextension",
    "tclversion",
    "vars",
];

/// Resolve an `info` subcommand word to its canonical Tcl 9 name through the
/// shared ensemble owner: an exact match wins, otherwise a unique prefix — so
/// `info command` resolves to `commands` (cmdAH.test). `None` when the word
/// matches nothing or prefixes several; the caller then reports the miss.
fn canonical_info_sub<'a>(subs: &[&'a str], sub: &str) -> Option<&'a str> {
    tcl_cmd_core::ensemble::resolve_subcommand(subs, sub.as_bytes(), true).map(|index| subs[index])
}

#[allow(clippy::too_many_lines)] // One subcommand-dispatch match; splitting obscures it.
fn cmd_info(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return vm.cmd_error(tcl_cmd_core::info::usage(vm.runtime_version()));
    };
    let sub_str = sub.to_str();
    // `cmdtype`, `constant` and `consts` are Tcl 9 (`class`, `coroutine`,
    // `errorstack` and `object` 8.6, `frame` 8.5), so the table is filtered to
    // the emulated release before the scan: on 8.6 `info cm` is `cmdcount`,
    // on 9.0 it is ambiguous with `cmdtype`.
    let subs = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "info",
        INFO_SUBS,
    );
    // A miss reports here rather than falling through with the raw word: the
    // arms below match on the canonical name, so a word the *pinned release*
    // does not have (`info cmdtype` under 8.6) would otherwise still dispatch.
    let Some(canon) = canonical_info_sub(subs, &sub_str) else {
        return crate::command::completion_from_cmd_error(
            tcl_cmd_core::ensemble::shipped_subcommand_error(
                "info",
                subs,
                sub_str.as_bytes(),
                vm.runtime_version(),
            ),
        );
    };
    if vm.refuses_member("info", canon) {
        return crate::command::completion_from_cmd_error(
            tcl_cmd_core::CmdError::unsafe_ensemble_member("info", canon),
        );
    }
    match canon {
        // `info exists varName` — the shared Family-B core over `VarStore::exists`.
        "exists" => match rest {
            [name] => {
                // `info exists` fires read traces first (a trace may create the
                // variable — tcltest's lazy `SafeFetch` constraint init relies
                // on this); a trace error does not abort the existence check.
                ok(Value::bool(vm.exists_var_traced(&name.to_str())))
            }
            _ => err("wrong # args: should be \"info exists varName\""),
        },
        "complete" => match rest {
            [script] => ok(Value::bool(tcl_lexer::script_is_complete_in(
                script.to_str().as_bytes(),
                &vm.lexer_config(),
            ))),
            _ => err("wrong # args: should be \"info complete command\""),
        },
        // `info level ?number?` — the shared Family-B core over `Introspect`
        // (`tcl_cmd_core::info::level`); the VM is a thin adapter mapping
        // `Result<Value, CmdError>` onto its completion ABI.
        "level" => {
            let number = match rest {
                [] => None,
                [n] => Some(n),
                _ => return err("wrong # args: should be \"info level ?number?\""),
            };
            let release = vm.runtime_version();
            match tcl_cmd_core::info::level(vm, number, release) {
                Ok(v) => ok(v),
                Err(e) => vm.cmd_error(e),
            }
        }
        "frame" => crate::cmd_frames::info_frame(vm, rest),
        // commands/procs route through the shared namespace-aware core (over the
        // `Namespaces` enumeration rungs), which gives the VM correct qualified
        // patterns + global-scope visibility.
        "commands" | "procs" | "vars" | "locals" | "globals" if rest.len() > 1 => {
            err_wrong_args(&format!("info {canon} ?pattern?"))
        }
        "commands" => ok(tcl_cmd_core::info::command_list(vm, rest.first(), false)),
        "procs" => ok(tcl_cmd_core::info::command_list(vm, rest.first(), true)),
        // vars/locals/globals route through the shared variable-listing cores
        // (namespace-aware over `Namespaces::vars_in` + the active-frame
        // `Frames::var_names`/`in_proc`). This splits `vars` from `locals` (aliasing
        // them would drop `info vars`'s links in a proc) and
        // gives `info globals` the global-namespace-only filter.
        "vars" => ok(tcl_cmd_core::info::vars(vm, rest.first())),
        "locals" => ok(tcl_cmd_core::info::locals(vm, rest.first())),
        "globals" => ok(tcl_cmd_core::info::globals(vm, rest.first())),
        // `info constant name` — whether `name` is a `const`; `info consts
        // ?pattern?` — the constant names in scope (glob-filtered).
        "constant" => match rest {
            [name] => ok(Value::bool(vm.is_constant(&name.to_str()))),
            _ => err("wrong # args: should be \"info constant varname\""),
        },
        "consts" => match rest {
            [] | [_] => ok(tcl_cmd_core::info::consts(vm, rest.first())),
            _ => err("wrong # args: should be \"info consts ?pattern?\""),
        },
        // body/args/default route through the shared `info` core over the `Procs`
        // role trait; the var-write for `default` stays here (it is trace-aware).
        "body" => match rest {
            [name] => match tcl_cmd_core::info::body(vm, name) {
                Ok(v) => ok(v),
                Err(e) => vm.cmd_error(e),
            },
            _ => err("wrong # args: should be \"info body procname\""),
        },
        "args" => match rest {
            [name] => match tcl_cmd_core::info::args(vm, name) {
                Ok(v) => ok(v),
                Err(e) => vm.cmd_error(e),
            },
            _ => err("wrong # args: should be \"info args procname\""),
        },
        "default" => match rest {
            [name, arg, var] => match tcl_cmd_core::info::default(vm, name, arg) {
                Ok((val, has)) => {
                    if let Err(e) = vm.set_var(&var.to_str(), val) {
                        return e;
                    }
                    ok(Value::bool(has))
                }
                Err(e) => vm.cmd_error(e),
            },
            _ => err("wrong # args: should be \"info default procname arg varname\""),
        },
        "tclversion" => info_global(vm, rest, "info tclversion", "tcl_version"),
        "patchlevel" => info_global(vm, rest, "info patchlevel", "tcl_patchLevel"),
        "sharedlibextension" => match rest {
            [] => ok(Value::string(
                tcl_platform::bootstrap::SHARED_LIBRARY_EXTENSION,
            )),
            _ => err("wrong # args: should be \"info sharedlibextension\""),
        },
        // `info functions ?pattern?` — the registered `tcl::mathfunc::*` names.
        "functions" => match rest {
            [] => ok(Value::list(
                vm.math_function_names()
                    .into_iter()
                    .map(Value::string)
                    .collect(),
            )),
            [pat] => {
                let p = pat.to_str();
                ok(Value::list(
                    vm.math_function_names()
                        .into_iter()
                        .filter(|n| tcl_syntax::glob::string_match(&p, n))
                        .map(Value::string)
                        .collect(),
                ))
            }
            _ => err("wrong # args: should be \"info functions ?pattern?\""),
        },
        // `info loaded ?interp? ?prefix?` — the libraries a host has loaded into
        // this interpreter (`Vm::library_loaded`): a list of `{file prefix}`, the
        // file empty for one linked into the program, or, with a prefix, the file
        // that prefix was loaded from (empty when it is not loaded). No other
        // interpreter is reachable, so a named one must not be asked for.
        "loaded" => {
            let (interp, prefix) = match rest {
                [] => (None, None),
                [i] => (Some(i.to_str()), None),
                [i, prefix] => (Some(i.to_str()), Some(prefix.to_str())),
                _ => return err("wrong # args: should be \"info loaded ?interp? ?prefix?\""),
            };
            if let Some(i) = interp.filter(|i| !i.is_empty()) {
                return crate::command::interp_not_found(&i);
            }
            let libraries = vm.loaded_libraries();
            match prefix {
                Some(prefix) => ok(libraries
                    .iter()
                    .find(|(_, loaded)| **loaded == *prefix)
                    .map_or_else(Value::empty, |(file, _)| Value::string(file.as_str()))),
                None => ok(Value::list(
                    libraries
                        .iter()
                        .map(|(file, prefix)| {
                            Value::list(vec![
                                Value::string(file.as_str()),
                                Value::string(prefix.as_str()),
                            ])
                        })
                        .collect(),
                )),
            }
        }
        // `info cmdtype commandName` — native / proc / alias (interp/object kinds
        // need those subsystems).
        "cmdtype" => match rest {
            [name] => {
                let n = name.to_str();
                match vm.command_kind(&n) {
                    Some(kind) => ok(Value::string(kind)),
                    None => crate::command::unknown_command(&n),
                }
            }
            _ => err("wrong # args: should be \"info cmdtype commandName\""),
        },
        "library" | "hostname" | "cmdcount" | "nameofexecutable" if !rest.is_empty() => {
            err_wrong_args(&format!("info {canon}"))
        }
        // `info library` is the script library directory — the `::tcl_library`
        // global the bootstrap seeds from `$env(TCL_LIBRARY)`. Read it as a
        // global (the `::` prefix): C's `info library` returns the global
        // regardless of the calling frame, so library procs (`::tcl::tm::path`,
        // the Safe Base) reach it from inside a namespace/proc.
        "library" => match vm.get_var("::tcl_library") {
            Some(v) if !v.to_str().is_empty() => ok(v),
            _ => err("no library has been specified for Tcl"),
        },
        "script" => match rest {
            [] => ok(vm.current_script()),
            [filename] => {
                vm.set_current_script(filename.clone());
                ok(filename.clone())
            }
            _ => err_wrong_args("info script ?filename?"),
        },
        "nameofexecutable" => ok(Value::string(
            vm.host().env().current_exe().unwrap_or_default(),
        )),
        "hostname" => ok(Value::string(
            vm.host().env().host_name().unwrap_or_default(),
        )),
        // TclOO introspection — dispatched into the object system.
        "object" => crate::cmd_oo::info_object(vm, rest),
        "class" => crate::cmd_oo::info_class(vm, rest),
        // `info coroutine` — the running coroutine's name, or "" at top level.
        "coroutine" => match rest {
            [] => ok(crate::cmd_coro::current_coroutine(vm)),
            _ => err("wrong # args: should be \"info coroutine\""),
        },
        // TIP 348 (Tcl 8.6+). Availability is already filtered through the
        // registry-derived release subcommand set above; the state lives on
        // the selected interpreter, so child access uses the ordinary arena.
        "errorstack" => {
            let id = match rest {
                [] => None,
                [path] => match vm.resolve_interp_path(&path.to_str()) {
                    Ok(id) => Some(id),
                    Err(error) => return error,
                },
                _ => return err("wrong # args: should be \"info errorstack ?interp?\""),
            };
            match id {
                Some(id) => ok(vm.in_interp(id, |target| target.error_stack_value())),
                None => ok(vm.error_stack_value()),
            }
        }
        // Reached by a word that matched nothing, prefixed several entries, or
        // resolved to a subcommand this engine does not implement.
        other => crate::command::completion_from_cmd_error(
            tcl_cmd_core::ensemble::shipped_subcommand_error(
                "info",
                subs,
                other.as_bytes(),
                vm.runtime_version(),
            ),
        ),
    }
}

/// `info tclversion`/`patchlevel` read their live global, as C does with
/// `TCL_GLOBAL_ONLY`. This keeps a selected release's startup values visible,
/// while still honouring user writes and unsets.
fn info_global(vm: &Vm, rest: &[Value], usage: &str, name: &str) -> Completion<Value> {
    if !rest.is_empty() {
        return err(format!("wrong # args: should be \"{usage}\""));
    }
    vm.get_var(&format!("::{name}")).map_or_else(
        || {
            vm.cmd_error(tcl_cmd_core::CmdError::variable(
                tcl_cmd_core::VarOp::Read,
                name,
                None,
                tcl_cmd_core::VarMiss::NoSuchVariable,
                tcl_cmd_core::VarLookup::Name,
            ))
        },
        ok,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::TclVersion;

    fn info(vm: &mut Vm, subcommand: &str) -> Completion<Value> {
        cmd_info(vm, &[Value::string(subcommand)])
    }

    #[test]
    fn release_info_reads_the_selected_runtime_globals() {
        for (version, expected_version, expected_patchlevel) in [
            (TclVersion::V8_4, "8.4", "8.4.20"),
            (TclVersion::V8_5, "8.5", "8.5.19"),
            (TclVersion::V8_6, "8.6", "8.6.18"),
            (TclVersion::V9_0, "9.0", "9.0.5"),
            (TclVersion::V9_1, "9.1", "9.1.0"),
        ] {
            let mut vm = Vm::new();
            vm.set_runtime_version(version);
            // TP: each runtime surface reports its own version table entry.
            assert_eq!(
                info(&mut vm, "tclversion").result.to_str().as_ref(),
                expected_version
            );
            assert_eq!(
                info(&mut vm, "patchlevel").result.to_str().as_ref(),
                expected_patchlevel
            );
        }

        let mut vm = Vm::new();
        vm.set_runtime_version(TclVersion::V8_6);
        vm.set_var("::tcl_version", Value::string("override"))
            .expect("set release global");
        // FP guard: the command reads Tcl's live global, rather than a second
        // hard-coded release value.
        assert_eq!(
            info(&mut vm, "tclversion").result.to_str().as_ref(),
            "override"
        );
        assert!(vm.unset_var("::tcl_patchLevel"));
        // FN: a missing release global has C Tcl's normal variable error.
        let missing = info(&mut vm, "patchlevel");
        assert!(!missing.code.is_ok());
        assert_eq!(
            missing.result.to_str().as_ref(),
            "can't read \"tcl_patchLevel\": no such variable"
        );
    }

    #[test]
    fn errorstack_surface_follows_the_selected_runtime_release() {
        let mut vm = Vm::new();
        vm.set_runtime_version(TclVersion::V8_5);
        assert!(!info(&mut vm, "errorstack").code.is_ok());

        vm.set_runtime_version(TclVersion::V8_6);
        let result = info(&mut vm, "errorstack");
        assert!(result.code.is_ok());
        assert!(result.result.as_list().expect("TIP 348 list").is_empty());
    }

    #[test]
    fn shared_library_extension_comes_from_the_platform_owner() {
        let mut vm = Vm::new();
        assert_eq!(
            info(&mut vm, "sharedlibextension").result.to_str().as_ref(),
            tcl_platform::bootstrap::SHARED_LIBRARY_EXTENSION
        );
    }

    #[test]
    fn math_enumeration_follows_the_registry_selected_surface() {
        let mut old = Vm::new();
        old.set_runtime_version(TclVersion::V8_6);
        // FN: a Tcl 9 builtin is hidden throughout both `info` enumeration
        // paths on the Tcl 8.6 surface.
        assert!(
            old.math_function_names()
                .iter()
                .all(|name| name != "isfinite")
        );
        assert!(
            old.names_directly_in("tcl::mathfunc", false)
                .iter()
                .all(|name| name != "isfinite")
        );
        // TN: an older builtin still remains visible.
        assert!(old.math_function_names().iter().any(|name| name == "sin"));

        let mut modern = Vm::new();
        modern.set_runtime_version(TclVersion::V9_0);
        // TP: its release floor exposes the builtin consistently in both lists.
        assert!(
            modern
                .math_function_names()
                .iter()
                .any(|name| name == "isfinite")
        );
        assert!(
            modern
                .names_directly_in("tcl::mathfunc", false)
                .iter()
                .any(|name| name == "isfinite")
        );

        let mut fixed = Vm::new();
        fixed.set_runtime_version(TclVersion::V8_4);
        // Tcl 8.4's `info functions` sees the registry's fixed table, although
        // the command wrappers themselves are not part of that release.
        assert!(fixed.math_function_names().iter().any(|name| name == "sin"));
        assert!(
            fixed
                .names_directly_in("tcl::mathfunc", false)
                .iter()
                .all(|name| name != "sin")
        );
    }
}

#[cfg(test)]
mod script_filename_tests {
    use super::*;
    use tcl_syntax::text::TclText;

    #[test]
    fn script_filename_round_trips_the_original_surrogate() {
        let mut vm = Vm::new();
        let filename = Value::text(TclText::from_bytes(vec![0xed, 0xa0, 0x80]));
        let set = vm.invoke_command("info", &[Value::string("script"), filename]);
        assert!(set.code.is_ok());
        let read = vm.invoke_command("info", &[Value::string("script")]);
        assert!(read.code.is_ok());
        assert_eq!(read.result.to_text().as_bytes(), [0xed, 0xa0, 0x80]);
    }
}
