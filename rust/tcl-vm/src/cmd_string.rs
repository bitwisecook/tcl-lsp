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
use tcl_syntax::glob::string_case_match_in;

use crate::command::resolve_index;
use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("append", cmd_append);
    // The compiler lowers `string <sub>` to a direct `::tcl::string::<sub>`
    // invocation (the ensemble-rewrite path); register those as forwarders onto
    // the `string` dispatcher. `BuiltinFn` is a plain `fn`, so each closure must
    // be non-capturing (a literal subcommand name).
    vm.register("::tcl::string::cat", |vm, a| string_op(vm, "cat", a));
    vm.register("::tcl::string::compare", |vm, a| {
        string_op(vm, "compare", a)
    });
    vm.register("::tcl::string::equal", |vm, a| string_op(vm, "equal", a));
    vm.register("::tcl::string::first", |vm, a| string_op(vm, "first", a));
    vm.register("::tcl::string::index", |vm, a| string_op(vm, "index", a));
    vm.register("::tcl::string::insert", |vm, a| string_op(vm, "insert", a));
    vm.register("::tcl::string::is", |vm, a| string_op(vm, "is", a));
    vm.register("::tcl::string::last", |vm, a| string_op(vm, "last", a));
    vm.register("::tcl::string::length", |vm, a| string_op(vm, "length", a));
    vm.register("::tcl::string::map", |vm, a| string_op(vm, "map", a));
    vm.register("::tcl::string::match", |vm, a| string_op(vm, "match", a));
    vm.register("::tcl::string::range", |vm, a| string_op(vm, "range", a));
    vm.register("::tcl::string::repeat", |vm, a| string_op(vm, "repeat", a));
    vm.register("::tcl::string::replace", |vm, a| {
        string_op(vm, "replace", a)
    });
    vm.register("::tcl::string::reverse", |vm, a| {
        string_op(vm, "reverse", a)
    });
    vm.register("::tcl::string::tolower", |vm, a| {
        string_op(vm, "tolower", a)
    });
    vm.register("::tcl::string::totitle", |vm, a| {
        string_op(vm, "totitle", a)
    });
    vm.register("::tcl::string::toupper", |vm, a| {
        string_op(vm, "toupper", a)
    });
    vm.register("::tcl::string::trim", |vm, a| string_op(vm, "trim", a));
    vm.register("::tcl::string::trimleft", |vm, a| {
        string_op(vm, "trimleft", a)
    });
    vm.register("::tcl::string::trimright", |vm, a| {
        string_op(vm, "trimright", a)
    });
    vm.register("string", cmd_string);
}

/// Dispatch a `::tcl::string::<sub>` forwarder by prepending the subcommand and
/// running the normal `string` handler.
fn string_op(vm: &mut Vm, sub: &str, args: &[Value]) -> Completion<Value> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push(Value::string(sub));
    full.extend_from_slice(args);
    cmd_string(vm, &full)
}

/// Resolve a (possibly abbreviated) `string` subcommand among `subs`, the
/// release's, as `release`'s `string` does
/// ([`tcl_cmd_core::string::select_subcommand`]).
fn resolve_string_sub<'a>(
    subs: &[&'a str],
    input: &str,
    release: tcl_dialect::TclVersion,
) -> Result<&'a str, tcl_cmd_core::CmdError> {
    tcl_cmd_core::string::select_subcommand(subs, input.as_bytes(), release).map(|i| subs[i])
}

/// The result of a `string trim` of `value`: the value itself where the release
/// compiled the command and nothing is trimmed (`INST_STR_TRIM`).
fn kept_by_trim(vm: &Vm, value: &Value, trimmed: Value) -> Value {
    let compiled = vm.runtime_version() >= tcl_dialect::TclVersion::V8_6
        && vm
            .command_frame
            .as_ref()
            .is_some_and(|frame| frame.runs_compiled_command());
    if compiled && trimmed.to_text() == value.to_text() {
        value.clone()
    } else {
        trimmed
    }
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
        vm.command_surface_profile(),
        release,
        "string",
        tcl_cmd_core::string::SUBCOMMANDS,
    );
    let canon = match resolve_string_sub(subs, &sub.to_str(), release) {
        Ok(c) => c,
        Err(e) => return vm.cmd_error(e),
    };
    // Portable subcommands now live in the shared command core (`tcl-cmd-core`);
    // the VM is a thin adapter that maps `Result<Value, CmdError>` onto its
    // `Completion`. Subcommands not yet in the core fall through to the legacy arms.
    if let Some(result) = tcl_cmd_core::string::dispatch_canon_in(vm, canon, rest, release) {
        return match result {
            Ok(trimmed) if canon.starts_with("trim") => ok(kept_by_trim(vm, &rest[0], trimmed)),
            Ok(v) => ok(v),
            Err(e) => vm.cmd_error(e),
        };
    }
    match canon {
        "match" => string_match(rest, release.string_character_model()),
        "tolower" => case_convert(rest, "tolower"),
        "toupper" => case_convert(rest, "toupper"),
        "totitle" => case_convert(rest, "totitle"),
        "trim" => trim_str(rest, "trim", true, true),
        "trimleft" => trim_str(rest, "trimleft", true, false),
        "trimright" => trim_str(rest, "trimright", false, true),
        "map" => match rest {
            [pairs, s] => string_map(pairs, &s.to_str(), false),
            [opt, pairs, s] if is_nocase(&opt.to_str()) => string_map(pairs, &s.to_str(), true),
            [opt, _, _] => err(format!("bad option \"{}\": must be -nocase", opt.to_str())),
            _ => err_wrong_args("string map ?-nocase? charMap string"),
        },
        "cat" => ok(Value::concatenate(rest, vm.runtime_version())),
        "is" => crate::cmd_string_is::string_is(vm, rest),
        "insert" => string_insert(rest),
        // Resolved to a valid-but-unimplemented subcommand.
        other => err(format!("string {other} is not yet implemented in this VM")),
    }
}

/// `string insert string index insertString` — insert before char `index`.
/// Unlike most string ops, `end` denotes the position *after* the last
/// character (so `end` appends).
fn string_insert(rest: &[Value]) -> Completion<Value> {
    let [s, idx, ins] = rest else {
        return err_wrong_args("string insert string index insertString");
    };
    let chars: Vec<char> = s.to_str().chars().collect();
    let len = chars.len();
    let at = resolve_index(&idx.to_str(), len + 1).unwrap_or(0);
    let at = if at < 0 {
        0
    } else {
        usize::try_from(at).unwrap_or(len).min(len)
    };
    let mut out: String = chars[..at].iter().collect();
    out.push_str(&ins.to_str());
    out.extend(chars[at..].iter());
    ok(Value::string(out))
}

/// Whether `opt` is `-nocase` (or a non-empty unique abbreviation of it).
fn is_nocase(opt: &str) -> bool {
    opt.len() >= 2 && "-nocase".starts_with(opt)
}

/// `string match ?-nocase? pattern string`, over `model`'s character units.
fn string_match(rest: &[Value], model: tcl_dialect::StringCharacterModel) -> Completion<Value> {
    match rest {
        [pat, s] => ok(Value::bool(string_case_match_in(
            &pat.to_str(),
            &s.to_str(),
            false,
            model,
        ))),
        [opt, pat, s] if is_nocase(&opt.to_str()) => ok(Value::bool(string_case_match_in(
            &pat.to_str(),
            &s.to_str(),
            true,
            model,
        ))),
        [opt, _, _] => err(format!("bad option \"{}\": must be -nocase", opt.to_str())),
        _ => err_wrong_args("string match ?-nocase? pattern string"),
    }
}

/// `string toupper|tolower|totitle string ?first? ?last?` — convert the
/// characters in `[first, last]` (default the whole string).
fn case_convert(rest: &[Value], op: &str) -> Completion<Value> {
    let (s, first_spec, last_spec) = match rest {
        [s] => (s, None, None),
        [s, f] => (s, Some(f), None),
        [s, f, l] => (s, Some(f), Some(l)),
        _ => {
            return err_wrong_args(&format!("string {op} string ?first? ?last?"));
        }
    };
    let chars: Vec<char> = s.to_str().chars().collect();
    let len = chars.len();
    if len == 0 {
        return ok(Value::empty());
    }
    let first = match first_spec {
        None => 0,
        Some(f) => match resolve_index(&f.to_str(), len) {
            Some(i) => i.max(0),
            None => return bad_index(&f.to_str()),
        },
    };
    let last = match last_spec {
        Some(l) => match resolve_index(&l.to_str(), len) {
            Some(i) => i,
            None => return bad_index(&l.to_str()),
        },
        // With only a `first` index, just that one character is converted; with
        // no indices at all, the whole string.
        None if first_spec.is_some() => first,
        None => isize::try_from(len).unwrap_or(isize::MAX) - 1,
    };
    let mut out = String::with_capacity(s.to_str().len());
    for (idx, &c) in chars.iter().enumerate() {
        let i = isize::try_from(idx).unwrap_or(isize::MAX);
        if i < first || i > last {
            out.push(c);
            continue;
        }
        // Per-character Unicode *simple* case mapping, shared with the
        // `STR_UPPER`/`STR_LOWER`/`STR_TITLE` opcodes and the portable
        // `tcl_cmd_core::string::case_convert`, so command and bytecode agree
        // with C's `Tcl_UtfTo{Upper,Lower,Title}` (`string toupper ß` → `ß`,
        // not Rust's full-mapping `SS`). `totitle` titlecases the first
        // character of the range and lowercases the remainder.
        out.push(match op {
            "toupper" => tcl_cmd_core::string::simple_upper(c),
            "tolower" => tcl_cmd_core::string::simple_lower(c),
            _ if i == first => tcl_cmd_core::string::simple_title(c),
            _ => tcl_cmd_core::string::simple_title_rest(c),
        });
    }
    ok(Value::string(out))
}

fn bad_index(spec: &str) -> Completion<Value> {
    err(format!(
        "bad index \"{spec}\": must be integer?[+-]integer? or end?[+-]integer?"
    ))
}

fn trim_str(rest: &[Value], op: &str, left: bool, right: bool) -> Completion<Value> {
    let (s, chars) = match rest {
        [s] => (s.to_str(), None),
        [s, c] => (s.to_str(), Some(c.to_str())),
        _ => {
            return err_wrong_args(&format!("string {op} string ?chars?"));
        }
    };
    let custom: Option<Vec<char>> = chars.as_deref().map(|c| c.chars().collect());
    let pred = |c: char| match &custom {
        Some(set) => set.contains(&c),
        None => tcl_cmd_core::string::runtime_trim_set().contains(c),
    };
    let trimmed = match (left, right) {
        (true, true) => s.trim_matches(pred),
        (true, false) => s.trim_start_matches(pred),
        (false, true) => s.trim_end_matches(pred),
        (false, false) => &s,
    };
    ok(Value::string(trimmed))
}

fn string_map(pairs: &Value, s: &str, nocase: bool) -> Completion<Value> {
    let items = match pairs.as_list() {
        Ok(i) => i,
        Err(e) => return err(e.message),
    };
    if items.len() % 2 != 0 {
        return err("char map list unbalanced");
    }
    let map: Vec<(String, String)> = items
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| (c[0].to_str().to_string(), c[1].to_str().to_string()))
        .collect();
    ok(Value::string(
        map_apply(&map, s, nocase, None).unwrap_or_default(),
    ))
}

/// Apply a `string map` char-map to `s`, left to right: at each position the
/// first pair whose key matches wins and the scan resumes after it.
///
/// Shared by the `string map` command and the `strmap` opcode (which passes a
/// single, always case-sensitive pair — C `INST_STR_MAP`), so the two cannot
/// drift. An empty key never matches (it would not advance).
///
/// Building stops, answering `None`, once the result is over `limit` bytes.
pub(crate) fn map_apply(
    map: &[(String, String)],
    s: &str,
    nocase: bool,
    limit: Option<u64>,
) -> Option<String> {
    // Case-insensitive matching compares lower-cased keys against a lower-cased
    // view of the remaining input, advancing by the (original) key length.
    let starts = |rest: &str, from: &str| -> bool {
        if nocase {
            rest.chars()
                .zip(from.chars())
                .all(|(a, b)| a.eq_ignore_ascii_case(&b))
                && rest.chars().count() >= from.chars().count()
        } else {
            rest.starts_with(from)
        }
    };
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    'outer: while !rest.is_empty() {
        for (from, to) in map {
            if !from.is_empty() && rest.len() >= from.len() && starts(rest, from) {
                out.push_str(to);
                if limit.is_some_and(|limit| out.len() as u64 > limit) {
                    return None;
                }
                rest = &rest[from.len()..];
                continue 'outer;
            }
        }
        let ch = rest.chars().next().expect("rest non-empty");
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    Some(out)
}

fn cmd_append(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((name, vals)) = args.split_first() else {
        return err_wrong_args("append varName ?value ...?");
    };
    let n = name.to_str();
    if vals.is_empty() {
        // `append x` with no values is a read: it fires the read trace, whose
        // error aborts the command exactly as for `set x`, and returns the
        // current value, erroring if the variable is unset (matching tclsh;
        // creating an empty variable here instead would be wrong). `var_get` parses
        // `a(k)`.
        return match vm.read_var_traced(&n) {
            Err(c) => c,
            Ok(Some(v)) => ok(v),
            Ok(None) => vm.read_miss(&n),
        };
    }
    if vm.var_trace_may_fire(&n) {
        return append_traced(vm, &n, vals);
    }
    // The byte-exact concatenation is shared with the WASM runtime via
    // `tcl_cmd_core::var::append_bytes`. Text that the variable alone holds grows in place.
    if let Some(stored) = vm.extend_held_text(&n, None, vals) {
        return ok(stored);
    }
    let cur = vm.var_get(&n);
    let result = tcl_cmd_core::var::append_bytes(vm, cur, vals);
    match vm.store_var_result(&n, result) {
        Ok(stored) => ok(stored),
        Err(e) => e,
    }
}

/// `append` where a trace may run: a store for each value, as C makes. A trace
/// that leaves the variable without a value ends an `append` of several with an
/// error that has no message. C ends one of a single value so only where it
/// doesn't compile it, which is rare.
fn append_traced(vm: &mut Vm, name: &str, values: &[Value]) -> Completion<Value> {
    let mut stored = Value::empty();
    for value in values {
        let current = vm.var_get(name);
        let grown = tcl_cmd_core::var::append_bytes(vm, current, std::slice::from_ref(value));
        stored = match vm.store_var_result(name, grown) {
            Ok(stored) => stored,
            Err(e) => return e,
        };
        if values.len() > 1 && vm.var_get(name).is_none() {
            return err("");
        }
    }
    ok(stored)
}

#[cfg(test)]
mod tests {
    use super::is_nocase;

    /// The unit tests below exercise the resolver over every release's
    /// subcommands; the release filter that narrows it per pin is covered
    /// end-to-end in `tests/cmd_info_prefix_e2e.rs`.
    fn resolve_string_sub(input: &str) -> Result<&'static str, String> {
        super::resolve_string_sub(
            tcl_cmd_core::string::SUBCOMMANDS,
            input,
            tcl_dialect::TclVersion::V9_0,
        )
        .map_err(tcl_cmd_core::CmdError::into_message)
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

    #[test]
    fn is_nocase_accepts_unique_abbreviations() {
        // `-nocase` abbreviates to any prefix of length >= 2 (a bare "-" is too
        // short to disambiguate); non-prefixes and the empty string are not.
        assert!(is_nocase("-nocase"));
        assert!(is_nocase("-n"));
        assert!(is_nocase("-noc"));
        assert!(!is_nocase("-"));
        assert!(!is_nocase("-x"));
        assert!(!is_nocase(""));
        assert!(!is_nocase("-nocasex"));
    }
}
