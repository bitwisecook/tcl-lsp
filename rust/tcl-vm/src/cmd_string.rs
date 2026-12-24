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

//! The `string` ensemble and `append`.

use tcl_runtime_api::Completion;

use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("append", cmd_append);
    register_string(vm);
}

fn register_string(vm: &mut Vm) {
    let Some(namespace) = vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::String)
    else {
        vm.register_stock_builtin("string", cmd_string);
        return;
    };
    let subs = crate::environment::release_subcommands(
        vm.actual_native_execution_profile().name,
        "string",
        tcl_cmd_core::string::SUBCOMMANDS,
    );
    vm.register_stock_namespace_ensemble("string", namespace, STRING_MEMBERS, subs);
}

/// Repinning retains user replacements and selects the actual private surface.
pub(crate) fn refresh_profile(vm: &mut Vm) {
    if vm.stock_native_identity("string").as_deref() != Some("string") {
        return;
    }
    for &(member, _) in STRING_MEMBERS {
        let target = tcl_syntax::naming::rooted_member_key("::tcl::string", member);
        if vm.stock_native_identity(&target).as_deref()
            == tcl_syntax::naming::unroot_rooted_key(&target)
        {
            vm.remove_registered_command(
                tcl_syntax::naming::unroot_rooted_key(&target).unwrap_or(&target),
            );
        }
    }
    register_string(vm);
    if vm
        .actual_native_invocation_dialect()
        .ensemble_implementation_namespace(tcl_native_model::EnsembleImplementationFamily::String)
        .is_none()
    {
        vm.retire_unused_stock_ensemble_namespace("string");
    }
}

const STRING_MEMBERS: &[(&str, crate::command::BuiltinFn)] = &[
    ("bytelength", |vm, args| string_op(vm, "bytelength", args)),
    ("cat", |vm, args| string_op(vm, "cat", args)),
    ("compare", |vm, args| string_op(vm, "compare", args)),
    ("equal", |vm, args| string_op(vm, "equal", args)),
    ("first", |vm, args| string_op(vm, "first", args)),
    ("index", |vm, args| string_op(vm, "index", args)),
    ("insert", |vm, args| string_op(vm, "insert", args)),
    ("is", |vm, args| string_op(vm, "is", args)),
    ("last", |vm, args| string_op(vm, "last", args)),
    ("length", |vm, args| string_op(vm, "length", args)),
    ("map", |vm, args| string_op(vm, "map", args)),
    ("match", |vm, args| string_op(vm, "match", args)),
    ("range", |vm, args| string_op(vm, "range", args)),
    ("repeat", |vm, args| string_op(vm, "repeat", args)),
    ("replace", |vm, args| string_op(vm, "replace", args)),
    ("reverse", |vm, args| string_op(vm, "reverse", args)),
    ("tolower", |vm, args| string_op(vm, "tolower", args)),
    ("totitle", |vm, args| string_op(vm, "totitle", args)),
    ("toupper", |vm, args| string_op(vm, "toupper", args)),
    ("trim", |vm, args| string_op(vm, "trim", args)),
    ("trimleft", |vm, args| string_op(vm, "trimleft", args)),
    ("trimright", |vm, args| string_op(vm, "trimright", args)),
    ("wordend", |vm, args| string_op(vm, "wordend", args)),
    ("wordstart", |vm, args| string_op(vm, "wordstart", args)),
];

/// Dispatch a `::tcl::string::<sub>` forwarder by prepending the subcommand and
/// running the normal `string` handler.
fn string_op(vm: &mut Vm, sub: &str, args: &[Value]) -> Completion<Value> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push(Value::string(sub));
    full.extend_from_slice(args);
    cmd_string(vm, &full)
}

/// Reach the actual host length handler independently of authored TMM policy.
pub(crate) fn physical_string_length(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    string_op(vm, "length", args)
}

/// Resolve a (possibly abbreviated) `string` subcommand among `subs`, the
/// release's, as `release`'s `string` does
/// ([`tcl_cmd_core::string::select_subcommand`]), over the original word bytes.
fn resolve_string_sub<'a>(
    subs: &[&'a str],
    input: &[u8],
    release: tcl_dialect::TclVersion,
) -> Result<&'a str, tcl_cmd_core::CmdError> {
    tcl_cmd_core::string::select_subcommand(subs, input, release).map(|i| subs[i])
}

fn cmd_string(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    let Some((sub, rest)) = args.split_first() else {
        return vm.cmd_error(tcl_cmd_core::string::usage_error(release));
    };
    // `insert` arrives in Tcl 9 and `bytelength` leaves with it, so the table
    // is the emulated release's: on 8.6 `string in` is `index`, on 9.0 it is
    // ambiguous with `insert`.
    let subs = crate::environment::release_subcommands(
        vm.actual_native_execution_profile().name,
        "string",
        tcl_cmd_core::string::SUBCOMMANDS,
    );
    let sub_bytes = match vm.native_name_operand_bytes_checked(sub) {
        Ok(bytes) => bytes,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let canon = match resolve_string_sub(subs, &sub_bytes, release) {
        Ok(c) => c,
        Err(e) => return vm.cmd_error(e),
    };
    // `string repeat` is the one subcommand that can allocate without bound in
    // a single command, so it is charged against the value-size limit before
    // the core builds anything. Guarded here rather than in `tcl-cmd-core`
    // because the limit belongs to the interp, and guarded *in addition to*
    // `Op::STR_REPEAT` because the compiled opcode and this command funnel are
    // two paths to the same allocation — the same reason `charge_command`
    // guards both dispatch funnels.
    if canon == "repeat"
        && let [s, count] = rest
    {
        return string_repeat(vm, s, count);
    }
    // Portable subcommands now live in the shared command core (`tcl-cmd-core`);
    // the VM is a thin adapter that maps `Result<Value, CmdError>` onto its
    // `Completion`. `is` is the one the core leaves to its host.
    if let Some(result) = tcl_cmd_core::string::dispatch_canon_in(vm, canon, rest, release) {
        return match result {
            Ok(v) => ok(v),
            Err(e) => vm.cmd_error(e),
        };
    }
    match canon {
        "is" => crate::cmd_string_is::string_is(vm, rest),
        // Resolved to a valid-but-unimplemented subcommand.
        other => err(format!("string {other} is not yet implemented in this VM")),
    }
}

/// Tcl 8.6's `string repeat` uses `Tcl_GetIntFromObj`, while the other
/// releases use the wider integer conversion modelled by command core.
pub(crate) fn prepare_repeat_count(
    vm: &mut Vm,
    count: &Value,
) -> Result<i64, tcl_cmd_core::CmdError> {
    if vm.authored_numeric_context().is_none()
        && vm.native_invocation_dialect().tcl_version == Some(tcl_dialect::TclVersion::V8_6)
    {
        let ops = crate::interp::native_numeric_ops::OriginalNumericOps::entered(vm)?;
        return match ops.getter_value(
            count,
            tcl_syntax::scalar_getter::NativeScalarGetterKind::Int,
        )? {
            tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(value) => Ok(value),
            _ => Err(tcl_syntax::value::ValueError::ScalarNumericInputUnavailable.into()),
        };
    }
    tcl_cmd_core::string::prepare_repeat_count(vm, count)
}

/// Normalize once before charging the actual byte allocation. In particular,
/// Jim's expression count cannot bypass the budget with an integer parse miss.
fn string_repeat(vm: &mut Vm, s: &Value, count: &Value) -> Completion<Value> {
    let n = match prepare_repeat_count(vm, count) {
        Ok(n) => n,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let wanted = u64::try_from(s.string_bytes().len())
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::try_from(n.max(0)).unwrap_or(u64::MAX));
    if let Some(refusal) = vm.charge_allocation(wanted) {
        return refusal;
    }
    match tcl_cmd_core::string::repeat_with_count(vm, s, n) {
        Ok(value) => ok(value),
        Err(error) => crate::command::completion_from_cmd_error(vm, error),
    }
}

fn cmd_append(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((name, vals)) = args.split_first() else {
        return err_wrong_args(vm, "append varName ?value ...?");
    };
    let name = match vm.native_name_operand_bytes_checked(name) {
        Ok(name) => name,
        Err(error) => {
            return crate::command::completion_from_cmd_error(vm, error);
        }
    };
    if vals.is_empty() {
        return match vm.read_variable_result_bytes(&name, None) {
            Ok(value) => ok(value),
            Err(completion) => completion,
        };
    }
    match vm.append_captured_bytes(&name, None, vals) {
        Ok(stored) => ok(stored),
        Err(completion) => completion,
    }
}

#[cfg(test)]
mod tests {
    /// The unit tests below exercise the resolver over every release's
    /// subcommands; the release filter that narrows it per pin is covered
    /// end-to-end in `tests/cmd_info_prefix_e2e.rs`.
    fn resolve_string_sub(input: &str) -> Result<&'static str, String> {
        super::resolve_string_sub(
            tcl_cmd_core::string::SUBCOMMANDS,
            input.as_bytes(),
            tcl_dialect::TclVersion::V9_0,
        )
        .map_err(|error| {
            error
                .into_message()
                .expect("ASCII test operand and descriptors")
        })
    }

    #[test]
    fn resolve_string_sub_prefers_exact_over_prefix() {
        // An exact subcommand wins even when it is itself a prefix of others:
        // `trim` resolves to `trim`, never ambiguous against
        // `trimleft`/`trimright` (Tcl's `Tcl_GetIndexFromObj` exact-match
        // short-circuit). Likewise plain `is`.
        assert_eq!(resolve_string_sub("trim"), Ok("trim"));
        assert_eq!(resolve_string_sub("is"), Ok("is"));
        assert_eq!(resolve_string_sub("length"), Ok("length"));
    }

    #[test]
    fn resolve_string_sub_accepts_unique_prefix() {
        // Unique non-empty prefixes resolve to their one canonical sub.
        assert_eq!(resolve_string_sub("le"), Ok("length"));
        assert_eq!(resolve_string_sub("eq"), Ok("equal"));
        assert_eq!(resolve_string_sub("rev"), Ok("reverse"));
        assert_eq!(resolve_string_sub("words"), Ok("wordstart"));
    }

    #[test]
    fn resolve_string_sub_rejects_ambiguous_prefix() {
        // `l` is ambiguous (last, length); `to` (tolower, totitle, toupper);
        // `wor` (wordend, wordstart). All error rather than guessing.
        assert!(resolve_string_sub("l").is_err());
        assert!(resolve_string_sub("to").is_err());
        assert!(resolve_string_sub("wor").is_err());
    }

    #[test]
    fn resolve_string_sub_rejects_empty_and_unknown() {
        // The empty string is not treated as a prefix of the first sub, and a
        // non-matching token is unknown.
        assert!(resolve_string_sub("").is_err());
        assert!(resolve_string_sub("nope").is_err());
    }

    #[test]
    fn resolve_string_sub_error_lists_canonical_subcommands() {
        let err = resolve_string_sub("zzz").unwrap_err();
        assert!(err.starts_with("unknown or ambiguous subcommand \"zzz\": must be "));
        assert!(err.contains("cat, compare, equal,"));
        // Oxford "or" before the final entry, matching Tcl's option-list error.
        assert!(err.contains("trimright, wordend, or wordstart"));
    }
}
