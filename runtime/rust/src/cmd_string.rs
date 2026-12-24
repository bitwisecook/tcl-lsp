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

//! Physical append and String ensemble adapters.
//!
//! Indexed String operations use the shared original-operand Index owner.
//! Release-selected ensemble registration and stateful variable publication
//! remain in this interpreter adapter.
//!
//! See `list.rs` for the module-level `not_unsafe_ptr_arg_deref` rationale.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use tcl_cmd_core::index::IndexCompiler;
use tcl_cmd_core::prefix::Resolution;
use tcl_registry::hooks::InlineCodegenHookId;
use tcl_syntax::value::ValueOps;

use crate::interp::{new_string, obj_bytes, Code, Interp};
use crate::obj::{self, TclObj};

/// Register `append` + the `string` ensemble.
pub fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"append", append);
    install_prefix(interp);
    install_ensemble(interp);
}

/// `tcl::prefix`, a separate command with its own token: Tcl's from 8.6,
/// and Jim's.
pub(crate) fn install_prefix(interp: &mut Interp) {
    let dialect = interp.native_invocation_dialect();
    if dialect.tcl_version.is_none()
        || dialect
            .ensemble_implementation_namespace(
                tcl_native_model::EnsembleImplementationFamily::Prefix,
            )
            .is_some()
    {
        interp.register_stock_builtin(b"::tcl::prefix", tcl_prefix);
    }
}

pub(crate) fn install_ensemble(interp: &mut Interp) {
    let admitted = crate::environment::release_subcommands(
        interp.native_ensemble_profile_name(),
        "string",
        STRING_SUBCOMMANDS,
    );
    interp.register_stock_ensemble(
        tcl_native_model::EnsembleImplementationFamily::String,
        b"string",
        string_cmd,
        STOCK_MEMBERS,
        admitted,
    );
}

// append

/// `append varName ?value ...?` — append to the string in `varName` (creating
/// it if unset), growing the buffer in place (amortised O(1)) when the value is
/// an unshared plain string, else copy-on-write. Returns the new value.
pub(crate) fn append(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"append varName ?value ...?");
    }
    let Some(issued) = interp
        .native_invocation_dialect()
        .native_object_append_protocol(Some(
            tcl_native_model::native_object_append::LogicalAppendProvider::Tcl84CoreSimulation,
        ))
    else {
        return interp.refuse_native_access(
            tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                "native object append",
            ),
        );
    };
    if issued.logical_provider().is_some() {
        append_logical(interp, argv)
    } else {
        interp.append_original_native_operands(argv, issued.recipe())
    }
}

fn append_logical(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"append varName ?value ...?");
    }
    let name = match tcl_syntax::value::ValueOps::native_string_bytes(interp, &argv[1]) {
        Ok(name) => name,
        Err(error) => return interp.report_cmd_error(error.into()),
    };
    let values = &argv[2..];
    let (base, elem) = match interp.variable_name_parts(&name) {
        Ok(parts) => parts,
        Err(error) => return crate::builtins::var_error(interp, &name, error),
    };
    let read_cur = |interp: &mut Interp| match &elem {
        Some(k) => interp.var_get_elem(&base, k),
        None => interp.var_get(&base),
    };

    if values.is_empty() {
        // `append x` with no values is a pure read and fires a read trace (the
        // *with-values* form does not, unlike `lappend` — append-7.2/7.3).
        if let Some(c) = interp.fire_read_trace(&base, elem.as_deref()) {
            return c;
        }
        return match read_cur(interp) {
            Some(o) => {
                interp.set_result(o);
                Code::Ok
            }
            None => {
                let msg = interp.read_miss_msg(&base, elem.as_deref());
                interp.set_error(&msg)
            }
        };
    }

    // A constant can't be appended to; reject before the update would bypass the
    // store-time constant check (var-26.2/27.2).
    if let Some(c) = interp.const_write_check(&name) {
        return c;
    }

    interp.append_native_operands(&name, &base, elem.as_deref(), values)
}

// string ensemble

const STOCK_MEMBERS: &[(&[u8], crate::interp::BuiltinFn)] = &[
    (b"bytelength", stock_bytelength),
    (b"cat", stock_cat),
    (b"compare", stock_compare),
    (b"equal", stock_equal),
    (b"first", stock_first),
    (b"index", stock_index),
    (b"insert", stock_insert),
    (b"is", stock_is),
    (b"last", stock_last),
    (b"length", stock_length),
    (b"map", stock_map),
    (b"match", stock_match),
    (b"range", stock_range),
    (b"repeat", stock_repeat),
    (b"replace", stock_replace),
    (b"reverse", stock_reverse),
    (b"tolower", stock_tolower),
    (b"totitle", stock_totitle),
    (b"toupper", stock_toupper),
    (b"trim", stock_trim),
    (b"trimleft", stock_trimleft),
    (b"trimright", stock_trimright),
    (b"wordend", stock_wordend),
    (b"wordstart", stock_wordstart),
];

fn stock_bytelength(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"bytelength"], string_cmd)
}

fn stock_cat(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"cat"], string_cmd)
}

fn stock_compare(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"compare"], string_cmd)
}

fn stock_equal(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"equal"], string_cmd)
}

fn stock_first(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"first"], string_cmd)
}

fn stock_index(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"index"], string_cmd)
}

fn stock_insert(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"insert"], string_cmd)
}

fn stock_is(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"is"], string_cmd)
}

fn stock_last(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"last"], string_cmd)
}

fn stock_length(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"length"], string_cmd)
}

fn stock_map(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"map"], string_cmd)
}

fn stock_match(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"match"], string_cmd)
}

fn stock_range(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"range"], string_cmd)
}

fn stock_repeat(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"repeat"], string_cmd)
}

fn stock_replace(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"replace"], string_cmd)
}

fn stock_reverse(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"reverse"], string_cmd)
}

fn stock_tolower(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"tolower"], string_cmd)
}

fn stock_totitle(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"totitle"], string_cmd)
}

fn stock_toupper(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"toupper"], string_cmd)
}

fn stock_trim(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"trim"], string_cmd)
}

fn stock_trimleft(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"trimleft"], string_cmd)
}

fn stock_trimright(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"trimright"], string_cmd)
}

fn stock_wordend(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"wordend"], string_cmd)
}

fn stock_wordstart(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    interp.invoke_stock_worker(argv, &[b"string", b"wordstart"], string_cmd)
}

/// Every release's `string` subcommands ([`tcl_cmd_core::string::SUBCOMMANDS`])
/// as the bytes this runtime's words are.
fn string_subcommands() -> Vec<&'static [u8]> {
    tcl_cmd_core::string::SUBCOMMANDS
        .iter()
        .map(|sub| sub.as_bytes())
        .collect()
}

fn string_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let release = interp.runtime_version();
    if argv.len() < 2 {
        // 8.4's `Tcl_StringObjCmd`, 8.5's ensemble, and 8.6's
        // (`tcl_cmd_core::string::usage_error`).
        let usage: &[u8] = match release {
            tcl_dialect::TclVersion::V8_4 => b"option arg ?arg ...?",
            tcl_dialect::TclVersion::V8_5 => b"subcommand ?argument ...?",
            _ => b"subcommand ?arg ...?",
        };
        return interp.wrong_args_for_invocation(argv, usage);
    }
    // The `string` ensemble resolves its subcommand by unambiguous prefix
    // (`Tcl_GetIndexFromObj`): `string fir` → `first`, `string trim` wins over
    // its `trimleft`/`trimright` prefixes via the exact-match rule.
    let sub = obj_bytes(argv[1]);
    // `insert` arrives in Tcl 9, so under an earlier pin it must not resolve
    // and must not make `string in` ambiguous with `index`.
    let subs = crate::environment::release_subcommands(
        interp.native_ensemble_profile_name(),
        "string",
        &string_subcommands(),
    );
    let canonical: &[u8] = match tcl_cmd_core::string::select_subcommand(subs, &sub, release) {
        Ok(index) => subs[index],
        Err(error) => return interp.report_cmd_error(error),
    };
    // `string repeat` is the one subcommand that can allocate without bound in
    // one command, so it is charged against an embedder's value-size limit
    // before the shared core builds anything; the limit is the interpreter's,
    // which is why the guard is here and not in the core.
    if canonical == b"repeat" && argv.len() == 4 && interp.has_value_limit() {
        if let Some(count) = crate::typed_value::wide_int(argv[3])
            .ok()
            .filter(|&count| count > 0)
        {
            let wanted = (obj_bytes(argv[2]).len() as u64).saturating_mul(count as u64);
            if let Some(code) = interp.charge_allocation(wanted) {
                return code;
            }
        }
    }
    // Portable subcommands now live in the shared command core (`tcl-cmd-core`),
    // driven over this runtime's `*mut TclObj` `ValueOps`. The runtime is a thin
    // adapter: map `Result<*mut TclObj, CmdError>` onto set_result/set_error.
    // Not-yet-ported subcommands fall through to the legacy arms below.
    // A subcommand the release compiles reads and returns its words as its
    // compiled form does, where that differs from the command.
    if let Some(code) = interp
        .release_compiled_hook(argv)
        .and_then(|(hook, literal)| compiled_string(interp, hook, &literal, argv))
    {
        return code;
    }
    // `range` and `replace` read their literal indices as the release
    // compiles them in a command it compiles.
    let compiler = match (canonical, argv.len()) {
        (b"range", 5) => Some(IndexCompiler::StringRange),
        (b"replace", 5 | 6) => Some(IndexCompiler::StringReplace {
            replacing: argv.len() == 6,
        }),
        _ => None,
    };
    let compiled =
        compiler.and_then(|compiler| interp.compiled_index_argv(compiler, argv, &[3, 4]));
    let argv = compiled.as_ref().map_or(argv, |c| c.argv.as_slice());
    if let Ok(canon_str) = std::str::from_utf8(canonical) {
        if let Some(result) =
            tcl_cmd_core::string::dispatch_canon_in(interp, canon_str, &argv[2..], release)
        {
            return match result {
                Ok(v) => {
                    interp.set_result(v);
                    Code::Ok
                }
                Err(e) => interp.report_cmd_error(e),
            };
        }
    }
    match canonical {
        b"length" => str_length(interp, argv),
        b"index" => str_index(interp, argv),
        b"range" => str_range(interp, argv),
        b"cat" => str_cat(interp, argv),
        b"repeat" => str_repeat(interp, argv),
        b"reverse" => str_reverse(interp, argv),
        b"toupper" => str_case(interp, argv, CaseMode::Upper),
        b"tolower" => str_case(interp, argv, CaseMode::Lower),
        b"totitle" => str_case(interp, argv, CaseMode::Title),
        b"trim" => str_trim(interp, argv, true, true),
        b"trimleft" => str_trim(interp, argv, true, false),
        b"trimright" => str_trim(interp, argv, false, true),
        b"first" => str_first_last(interp, argv, true),
        b"last" => str_first_last(interp, argv, false),
        b"match" => str_match(interp, argv),
        b"map" => str_map(interp, argv),
        b"is" => str_is(interp, argv),
        b"replace" => str_replace(interp, argv),
        b"insert" => str_insert(interp, argv),
        // `wordstart`/`wordend` are handled by the shared core above.
        _ => unreachable!("index_lookup only yields a known subcommand"),
    }
}

/// The `string` ensemble subcommands, in the order used by the
/// "unknown or ambiguous subcommand" diagnostic.
const STRING_SUBCOMMANDS: &[&[u8]] = &[
    b"bytelength",
    b"cat",
    b"compare",
    b"equal",
    b"first",
    b"index",
    b"insert",
    b"is",
    b"last",
    b"length",
    b"map",
    b"match",
    b"range",
    b"repeat",
    b"replace",
    b"reverse",
    b"tolower",
    b"totitle",
    b"toupper",
    b"trim",
    b"trimleft",
    b"trimright",
    b"wordend",
    b"wordstart",
];
/// `string`'s subcommand `argv`, as the release compiles it through `hook`
/// with the words `literal` marks literal, where its compiled form reads or
/// returns its words apart from the command; `None` where it runs as the
/// command, after any read the compiled form makes first.
fn compiled_string(
    interp: &mut Interp,
    hook: InlineCodegenHookId,
    literal: &[bool],
    argv: &[*mut TclObj],
) -> Option<Code> {
    let is_option = |index: usize, option: &[u8]| {
        literal[index] && {
            let word = obj_bytes(argv[index]);
            word.len() > 1 && option.starts_with(&word)
        }
    };
    match hook {
        // `TclCompileStringIsCmd` reads a character class's value by
        // character (`INST_STR_CLASS`).
        InlineCodegenHookId::StringIs => {
            let compiles = argv.len() == 4 || (argv.len() == 5 && is_option(3, b"-strict"));
            let class = (compiles && literal[2])
                .then(|| obj_bytes(argv[2]))
                .and_then(|class| String::from_utf8(class).ok())
                .and_then(|class| {
                    tcl_cmd_core::string_is::resolve_class(&class, interp.runtime_version()).ok()
                });
            let class = class.filter(|class| tcl_cmd_core::string_is::is_character_class(class))?;
            let value = argv[argv.len() - 1];
            crate::list::read_as_string(value);
            let bytes = obj_bytes(value);
            if bytes.is_ascii() {
                return None;
            }
            let member = tcl_cmd_core::string_is::compiled_class_check(
                class,
                &bytes,
                interp.runtime_version(),
            );
            interp.set_result_bytes(if member { b"1" } else { b"0" });
            Some(Code::Ok)
        }
        // `INST_STR_EQ` for a literal pattern with no glob character, else
        // `INST_STR_MATCH`, which reads both by character only where either
        // already is a string.
        InlineCodegenHookId::StringMatch => {
            let nocase = match argv.len() {
                4 => false,
                5 if is_option(2, b"-nocase") => true,
                _ => return None,
            };
            let (pattern, string) = (argv[argv.len() - 2], argv[argv.len() - 1]);
            let exact = !nocase
                && literal[argv.len() - 2]
                && !obj_bytes(pattern)
                    .iter()
                    .any(|b| matches!(b, b'*' | b'?' | b'[' | b'\\'));
            if !exact
                && (crate::list::is_string_typed(pattern) || crate::list::is_string_typed(string))
            {
                crate::list::read_as_string(pattern);
                crate::list::read_as_string(string);
            }
            let pattern = String::from_utf8_lossy(&obj_bytes(pattern)).into_owned();
            let string = String::from_utf8_lossy(&obj_bytes(string)).into_owned();
            let matched = tcl_syntax::glob::string_case_match(&pattern, &string, nocase);
            interp.set_result(obj::new_boolean_obj(i32::from(matched)));
            Some(Code::Ok)
        }
        // The compiled trims leave the value itself where they trim nothing.
        InlineCodegenHookId::StringTrim
        | InlineCodegenHookId::StringTrimLeft
        | InlineCodegenHookId::StringTrimRight
            if matches!(argv.len(), 3 | 4) =>
        {
            let (left, right) = match hook {
                InlineCodegenHookId::StringTrimLeft => (true, false),
                InlineCodegenHookId::StringTrimRight => (false, true),
                _ => (true, true),
            };
            let trimmed =
                match tcl_cmd_core::string::trim(interp, &argv[2], argv.get(3), left, right) {
                    Ok(trimmed) => trimmed,
                    Err(error) => return Some(interp.report_cmd_error(error)),
                };
            if obj_bytes(trimmed) == obj_bytes(argv[2]) {
                crate::interp::drop_fresh(trimmed);
                interp.set_result(argv[2]);
            } else {
                interp.set_result(trimmed);
            }
            Some(Code::Ok)
        }
        InlineCodegenHookId::StringReplace if matches!(argv.len(), 5 | 6) => {
            compiled_string_replace(interp, literal, argv)
        }
        _ => None,
    }
}

/// `string replace` as `TclCompileStringReplaceCmd` settles it on its
/// literal indices (`tcl_cmd_core::index::settle_string_replace`): a no-op
/// leaves the string unread, a whole replacement is the replacement itself,
/// and `INST_STR_REPLACE` reads the replacement by character where it keeps
/// part of the string; `None` where it reads as the command.
fn compiled_string_replace(
    interp: &mut Interp,
    literal: &[bool],
    argv: &[*mut TclObj],
) -> Option<Code> {
    use tcl_cmd_core::index::StringReplaceSettlement as Settlement;
    let release = interp.runtime_version();
    let encoded = |index: usize| {
        literal[index]
            .then(|| String::from_utf8_lossy(&obj_bytes(argv[index])).into_owned())
            .and_then(|word| tcl_cmd_core::index::encode(&word, release, true))
    };
    let replacement = argv.get(5).copied();
    match tcl_cmd_core::index::settle_string_replace(encoded(3), encoded(4), replacement.is_some())
    {
        Settlement::Unchanged => interp.set_result(argv[2]),
        Settlement::Replacement => interp.set_result(replacement?),
        Settlement::Empty => interp.set_result_bytes(b""),
        Settlement::Ranges => return None,
        Settlement::Runtime => {
            let chars = if interp
                .invocation_string_protocol()
                .is_some_and(|protocol| protocol.tcl_version().is_some())
            {
                match tcl_cmd_core::index::NativeIndexOps::index_character_count(interp, &argv[2]) {
                    Ok(count) => count,
                    Err(error) => return Some(interp.report_cmd_error(error)),
                }
            } else {
                interp.as_chars(&argv[2]).ok()?.chars().count()
            };
            let numbers = release.number_syntax();
            let index = |word: *mut TclObj| {
                tcl_cmd_core::index::resolve_with(
                    &String::from_utf8_lossy(&obj_bytes(word)),
                    chars,
                    numbers,
                )
                .ok()
            };
            let (first, last) = (index(argv[3])?, index(argv[4])?);
            let end = i64::try_from(chars).unwrap_or(i64::MAX) - 1;
            if last < 0 || first > end || last < first {
                return None;
            }
            if first <= 0 && last >= end {
                match replacement {
                    Some(replacement) => interp.set_result(replacement),
                    None => interp.set_result_bytes(b""),
                }
                return Some(Code::Ok);
            }
            if let Some(replacement) = replacement {
                crate::list::read_as_string(replacement);
            }
            return None;
        }
    }
    Some(Code::Ok)
}

fn str_length(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args_for_prefix(argv, 2, b"string");
    }
    let n = char_count(&obj_bytes(argv[2]));
    interp.set_result(obj::new_wide_int_obj(n as i64));
    Code::Ok
}

fn str_index(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args_for_prefix(argv, 2, b"string charIndex");
    }
    let numbers = interp.runtime_version().number_syntax();
    let result = tcl_cmd_core::string::index(interp, &argv[2], &argv[3], numbers);
    adapt_string_result(interp, result)
}

fn str_range(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 5 {
        return interp.wrong_args_for_prefix(argv, 2, b"string first last");
    }
    let numbers = interp.runtime_version().number_syntax();
    let result = tcl_cmd_core::string::range(interp, &argv[2], &argv[3], &argv[4], numbers);
    adapt_string_result(interp, result)
}

/// `string replace string first last ?newstring?` — replace the character range
/// `[first,last]` with `newstring` (or delete it). Out-of-range / `first>last`
/// returns the string unchanged (`StringRplcCmd`).
fn str_replace(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if !(5..=6).contains(&argv.len()) {
        return interp.wrong_args_for_prefix(argv, 2, b"string first last ?string?");
    }
    let numbers = interp.runtime_version().number_syntax();
    let result = tcl_cmd_core::string::replace(interp, &argv[2..], numbers);
    adapt_string_result(interp, result)
}

/// `string insert string index insertString` — insert before character `index`
/// (`index == end`/`>= length` appends). `StringInsertCmd`.
fn str_insert(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 5 {
        return interp.wrong_args_for_prefix(argv, 2, b"string index insertString");
    }
    let numbers = interp.runtime_version().number_syntax();
    let result = tcl_cmd_core::string::insert(interp, &argv[2..], numbers);
    adapt_string_result(interp, result)
}

/// `tcl::prefix match|all|longest …` — prefix matching against a table
/// (`Tcl_PrefixMatchObjCmd` / `Tcl_PrefixAllObjCmd` / `Tcl_PrefixLongestObjCmd`).
fn tcl_prefix(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"tcl::prefix subcommand ?arg ...?");
    }
    let word = obj_bytes(argv[1]);
    let canon = match tcl_cmd_core::ensemble::resolve_subcommand(PREFIX_SUBS, &word, true) {
        Some(index) => PREFIX_SUBS[index],
        None => {
            return interp.set_error(&tcl_cmd_core::ensemble::unknown_subcommand_message(
                PREFIX_SUBS,
                &word,
                true,
                b"::tcl::prefix",
            ));
        }
    };
    match canon {
        b"all" => tcl_prefix_all(interp, argv),
        b"longest" => tcl_prefix_longest(interp, argv),
        _ => tcl_prefix_match(interp, argv),
    }
}

/// `tcl::prefix`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it.
const PREFIX_SUBS: &[&[u8]] = &[b"all", b"longest", b"match"];

/// Split `s` as a Tcl list, or set the full list-parse error and return the
/// failing `Code` (used by the `tcl::prefix` subcommands).
///
/// The message comes from [`crate::parse::list_error_message`], which builds it
/// out of the shared codec, rather than a local re-scan of the list here — a
/// third implementation of `TclFindElement` alongside the owner and
/// `parse.rs`'s copy — purely to recover the junk fragment.
fn split_list_or_error(interp: &mut Interp, s: &[u8]) -> Result<Vec<Vec<u8>>, Code> {
    match crate::parse::split_list(s) {
        Ok(t) => Ok(t),
        Err(e) => {
            let msg = crate::parse::list_error_message(s, e);
            Err(interp.set_error(&msg))
        }
    }
}

/// `tcl::prefix match`'s own option words, in C table order (`matchOptions[]`,
/// `tclIndexObj.c`): `Tcl_GetIndexFromObj(…, "option", 0)`, so `-m`
/// abbreviates `-message` while `-e` prefixes both `-error` and `-exact` and
/// is `ambiguous option "-e"`.
const PREFIX_MATCH_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &[b"-error", b"-exact", b"-message"]);

fn tcl_prefix_match(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // tcl::prefix match ?options? table string
    if argv.len() < 4 {
        return interp.wrong_args(b"tcl::prefix match ?options? table string");
    }
    let mut exact = false;
    let mut message: Vec<u8> = b"option".to_vec();
    // Some(opts) ⇒ -error given. Options precede the trailing `table string`;
    // `-error`/`-message` need a value that must not intrude into those last two
    // arguments.
    let mut error_opts: Option<Vec<u8>> = None;
    let opt_end = argv.len() - 2;
    let mut i = 2;
    while i < opt_end {
        match interp.native_static_option_index(
            argv[i],
            PREFIX_MATCH_OPTIONS.names(),
            false,
            "option",
        ) {
            Ok(1) => {
                exact = true;
                i += 1;
            }
            Ok(2) => {
                if i + 1 >= opt_end {
                    return interp.set_error(b"missing value for -message");
                }
                message = obj_bytes(argv[i + 1]);
                i += 2;
            }
            Ok(_) => {
                if i + 1 >= opt_end {
                    return interp.set_error(b"missing value for -error");
                }
                let val = obj_bytes(argv[i + 1]);
                let elems = match split_list_or_error(interp, &val) {
                    Ok(e) => e,
                    Err(c) => return c,
                };
                if elems.len() % 2 != 0 {
                    return interp.set_error(b"error options must have an even number of elements");
                }
                error_opts = Some(val);
                i += 2;
            }
            Err(m) => return interp.report_cmd_error(m),
        }
    }
    let table = match split_list_or_error(interp, &obj_bytes(argv[argv.len() - 2])) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let s = obj_bytes(argv[argv.len() - 1]);
    // The shared `Tcl_GetIndexFromObjStruct` matcher: an exact entry always
    // wins; otherwise a unique prefix (unless `-exact`); an empty string never
    // matches (the old local scan wrongly resolved `""` against a one-entry
    // table). `prefix::scan` (not an `OptionTable`) because the `-message`
    // noun here is caller bytes and `-error {}` returns between the scan and
    // the message build.
    let miss = match tcl_cmd_core::prefix::scan(&table, &s, exact) {
        Resolution::Exact(i) | Resolution::UniquePrefix(i) => {
            interp.set_result(new_string(&table[i]));
            return Code::Ok;
        }
        miss => miss,
    };
    // No unique match: error (or return "" if -error {} was given).
    if let Some(opts) = &error_opts {
        if opts.is_empty() {
            interp.set_result_bytes(b"");
            return Code::Ok;
        }
    }
    // The shared message builder — including C's literal `no valid options`
    // for an empty table (the old local builder pluralised the `-message`
    // noun instead; tclsh8.6: `tcl::prefix match -message thing {} foo` →
    // `bad thing "foo": no valid options`).
    let m = tcl_cmd_core::prefix::bad_key_message(
        &table,
        &message,
        &s,
        matches!(miss, Resolution::Ambiguous),
    );
    interp.set_error(&m)
}

fn tcl_prefix_all(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args(b"tcl::prefix all table string");
    }
    let table = match split_list_or_error(interp, &obj_bytes(argv[2])) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let s = obj_bytes(argv[3]);
    let objs: Vec<*mut TclObj> = table
        .iter()
        .filter(|e| e.starts_with(&s))
        .map(|e| new_string(e))
        .collect();
    interp.set_result(interp.new_list_object(&objs));
    for &o in &objs {
        drop_fresh(o);
    }
    Code::Ok
}

fn tcl_prefix_longest(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args(b"tcl::prefix longest table string");
    }
    let table = match split_list_or_error(interp, &obj_bytes(argv[2])) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let s = obj_bytes(argv[3]);
    let hits: Vec<&Vec<u8>> = table.iter().filter(|e| e.starts_with(&s)).collect();
    // Longest common prefix of all matching elements (at least `s`), compared by
    // character so a shared multi-byte lead byte never yields a partial char.
    let mut longest: Vec<char> = match hits.first() {
        Some(f) => String::from_utf8_lossy(f).chars().collect(),
        None => {
            interp.set_result_bytes(b"");
            return Code::Ok;
        }
    };
    for e in &hits[1..] {
        let ec: Vec<char> = String::from_utf8_lossy(e).chars().collect();
        let common = longest
            .iter()
            .zip(ec.iter())
            .take_while(|(a, b)| a == b)
            .count();
        longest.truncate(common);
    }
    let out: String = longest.iter().collect();
    interp.set_result_bytes(out.as_bytes());
    Code::Ok
}

fn str_cat(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match tcl_cmd_core::string::cat(interp, &argv[2..]) {
        Ok(original) => {
            interp.set_result(original);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn str_repeat(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 4 {
        return interp.wrong_args_for_prefix(argv, 2, b"string count");
    }
    let s = obj_bytes(argv[2]);
    let count = match crate::typed_value::wide_int(argv[3]) {
        Ok(c) => c,
        Err(error) => return interp.report_typed_error(&error),
    };
    if count <= 0 {
        interp.set_result_bytes(b"");
        return Code::Ok;
    }
    let mut out = Vec::with_capacity(s.len() * count as usize);
    for _ in 0..count {
        out.extend_from_slice(&s);
    }
    interp.set_result_bytes(&out);
    Code::Ok
}

fn str_reverse(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args_for_prefix(argv, 2, b"string");
    }
    let s = obj_bytes(argv[2]);
    let out = if s.is_ascii() {
        let mut v = s.clone();
        v.reverse();
        v
    } else {
        // reverse by character (collect UTF-8 chars, reverse)
        let mut chars: Vec<&[u8]> = Vec::new();
        let mut i = 0;
        while i < s.len() {
            let l = utf8_len(s[i]);
            chars.push(&s[i..(i + l).min(s.len())]);
            i += l;
        }
        let mut v = Vec::with_capacity(s.len());
        for c in chars.into_iter().rev() {
            v.extend_from_slice(c);
        }
        v
    };
    interp.set_result_bytes(&out);
    Code::Ok
}

/// `string toupper`/`tolower`/`totitle`: the case mapping to apply.
#[derive(Clone, Copy)]
enum CaseMode {
    Upper,
    Lower,
    /// First char of the range → upper, the rest → lower.
    Title,
}

/// `string toupper|tolower|totitle string ?first? ?last?` — case-map a character
/// range (the whole string when no range is given). With a single index, only
/// that one character is mapped (C's `last = first`); `totitle` title-cases the
/// first character of the range and lower-cases the rest. Case mapping is simple
/// (1:1) Unicode, matching `Tcl_UniCharTo{Upper,Lower,Title}`: a character whose
/// Unicode mapping is not a single code point (e.g. `ß`→`SS`) is left unchanged.
fn str_case(interp: &mut Interp, argv: &[*mut TclObj], mode: CaseMode) -> Code {
    let (mode, usage) = match mode {
        CaseMode::Upper => (
            tcl_cmd_core::string::CaseMode::Upper,
            "string toupper string ?first? ?last?",
        ),
        CaseMode::Lower => (
            tcl_cmd_core::string::CaseMode::Lower,
            "string tolower string ?first? ?last?",
        ),
        CaseMode::Title => (
            tcl_cmd_core::string::CaseMode::Title,
            "string totitle string ?first? ?last?",
        ),
    };
    let numbers = interp.runtime_version().number_syntax();
    let result = tcl_cmd_core::string::case_convert(interp, &argv[2..], mode, usage, numbers);
    adapt_string_result(interp, result)
}

/// Map an entire string with the given case mode (`totitle` title-cases the very
/// first character and lower-cases the rest, like `Tcl_UtfToTitle`).
///
/// Simple (1:1) Unicode case mapping helpers, matching `Tcl_UniCharTo*`: when the
/// full Unicode mapping is not a single code point, the character is unchanged.
///
/// Title-case equals upper-case except for the four Latin digraphs, whose
/// title form is the mixed-case middle code point (`Tcl_UniCharToTitle`).
/// (`char::to_titlecase` is still unstable, so these are hard-coded.)
///
/// `string trim|trimleft|trimright string ?chars?` — strip leading/trailing
/// characters that appear in `chars` (Tcl's default whitespace set otherwise).
/// Matching is character-based so multi-byte trim characters work.
fn str_trim(interp: &mut Interp, argv: &[*mut TclObj], left: bool, right: bool) -> Code {
    if argv.len() < 3 || argv.len() > 4 {
        let usage: &[u8] = match (left, right) {
            (true, true) => b"string trim string ?chars?",
            (true, false) => b"string trimleft string ?chars?",
            _ => b"string trimright string ?chars?",
        };
        return interp.wrong_args_for_prefix(
            argv,
            2,
            usage.splitn(3, |byte| *byte == b' ').nth(2).unwrap_or(b""),
        );
    }
    match tcl_cmd_core::string::trim(interp, &argv[2], argv.get(3), left, right) {
        Ok(result) => {
            interp.set_result(result);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn str_first_last(interp: &mut Interp, argv: &[*mut TclObj], first: bool) -> Code {
    if !(4..=5).contains(&argv.len()) {
        return interp.wrong_args(if first {
            b"string first needleString haystackString ?startIndex?"
        } else {
            b"string last needleString haystackString ?lastIndex?"
        });
    }
    let numbers = interp.runtime_version().number_syntax();
    let result = if first {
        tcl_cmd_core::string::first(interp, &argv[2], &argv[3], argv.get(4), numbers)
    } else {
        tcl_cmd_core::string::last(interp, &argv[2], &argv[3], argv.get(4), numbers)
    };
    adapt_string_result(interp, result)
}

/// `string match ?-nocase? pattern string` — glob match (the shared
/// `tcl_syntax::glob` engine, so the dialect never drifts from the compiler /
/// `switch -glob` / `lsearch -glob`).
fn str_match(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 4 || argv.len() > 5 {
        return interp.wrong_args_for_prefix(argv, 2, b"?-nocase? pattern string");
    }
    let mut nocase = false;
    if argv.len() == 5 {
        let opt = obj_bytes(argv[2]);
        if is_nocase_opt(&opt) {
            nocase = true;
        } else {
            return bad_nocase_option(interp, &opt);
        }
    }
    let pat = obj_bytes(argv[argv.len() - 2]);
    let s = obj_bytes(argv[argv.len() - 1]);
    let m = tcl_syntax::glob::string_case_match(
        &String::from_utf8_lossy(&pat),
        &String::from_utf8_lossy(&s),
        nocase,
    );
    interp.set_result_bytes(if m { b"1" } else { b"0" });
    Code::Ok
}

/// `string map ?-nocase? mapping string` — apply key→value replacements,
/// scanning left to right and trying the keys in list order (first match wins,
/// then skip past the replacement), per `tclCmdMZ.c` `StringMapCmd`.
fn str_map(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 4 || argv.len() > 5 {
        return interp.wrong_args_for_prefix(argv, 2, b"?-nocase? charMap string");
    }
    let mut nocase = false;
    if argv.len() == 5 {
        let opt = obj_bytes(argv[2]);
        if is_nocase_opt(&opt) {
            nocase = true;
        } else {
            return bad_nocase_option(interp, &opt);
        }
    }
    let mapping = obj_bytes(argv[argv.len() - 2]);
    let s = obj_bytes(argv[argv.len() - 1]);
    let pairs = match crate::parse::split_list(&mapping) {
        Ok(p) => p,
        Err(e) => return interp.set_error(e.message()),
    };
    if pairs.len() % 2 != 0 {
        return interp.set_error(b"char map list unbalanced");
    }

    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    'scan: while i < s.len() {
        let mut k = 0;
        while k < pairs.len() {
            let key = &pairs[k];
            if !key.is_empty() && i + key.len() <= s.len() {
                let region = &s[i..i + key.len()];
                let hit = if nocase {
                    region.eq_ignore_ascii_case(key)
                } else {
                    region == key.as_slice()
                };
                if hit {
                    out.extend_from_slice(&pairs[k + 1]);
                    i += key.len();
                    continue 'scan;
                }
            }
            k += 2;
        }
        // No key matched here: copy one whole UTF-8 character verbatim.
        let cl = utf8_len(s[i]).min(s.len() - i);
        out.extend_from_slice(&s[i..i + cl]);
        i += cl;
    }
    interp.set_result_bytes(&out);
    Code::Ok
}

/// The recognised `string is` classes, in C's declaration order (`tclCmdMZ.c`
/// `StringIsCmd`'s `isClasses[]`). The order is significant: it drives the
/// `bad class`/`ambiguous class` "must be …" diagnostic, and the class is
/// resolved against this table by exact name or unambiguous prefix. Each
/// release holds the classes it has (`tcl_cmd_core::string_is::classes`):
/// `list` and `wideinteger` from 8.5, `entier` from 8.6, `dict` from 9.0.
fn is_class_names(release: tcl_dialect::TclVersion) -> &'static [&'static [u8]] {
    use tcl_dialect::TclVersion;
    match release {
        TclVersion::V8_4 => IS_CLASS_NAMES_8_4,
        TclVersion::V8_5 => IS_CLASS_NAMES_8_5,
        TclVersion::V8_6 => IS_CLASS_NAMES_8_6,
        _ => IS_CLASS_NAMES,
    }
}

const IS_CLASS_NAMES: &[&[u8]] = &[
    b"alnum",
    b"alpha",
    b"ascii",
    b"control",
    b"boolean",
    b"dict",
    b"digit",
    b"double",
    b"entier",
    b"false",
    b"graph",
    b"integer",
    b"list",
    b"lower",
    b"print",
    b"punct",
    b"space",
    b"true",
    b"upper",
    b"wideinteger",
    b"wordchar",
    b"xdigit",
];

const IS_CLASS_NAMES_8_6: &[&[u8]] = &[
    b"alnum",
    b"alpha",
    b"ascii",
    b"control",
    b"boolean",
    b"digit",
    b"double",
    b"entier",
    b"false",
    b"graph",
    b"integer",
    b"list",
    b"lower",
    b"print",
    b"punct",
    b"space",
    b"true",
    b"upper",
    b"wideinteger",
    b"wordchar",
    b"xdigit",
];

const IS_CLASS_NAMES_8_5: &[&[u8]] = &[
    b"alnum",
    b"alpha",
    b"ascii",
    b"control",
    b"boolean",
    b"digit",
    b"double",
    b"false",
    b"graph",
    b"integer",
    b"list",
    b"lower",
    b"print",
    b"punct",
    b"space",
    b"true",
    b"upper",
    b"wideinteger",
    b"wordchar",
    b"xdigit",
];

const IS_CLASS_NAMES_8_4: &[&[u8]] = &[
    b"alnum",
    b"alpha",
    b"ascii",
    b"control",
    b"boolean",
    b"digit",
    b"double",
    b"false",
    b"graph",
    b"integer",
    b"lower",
    b"print",
    b"punct",
    b"space",
    b"true",
    b"upper",
    b"wordchar",
    b"xdigit",
];

const IS_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &[b"-strict", b"-failindex"]);

/// `string is class ?-strict? ?-failindex var? string`. Returns 1/0; with
/// `-failindex`, stores the first failing character index in `var` — but **only
/// when the result is 0** (`StringIsCmd`). Empty input is a class member unless
/// `-strict` (except `list`/`dict`, which ignore `-strict`).
fn str_is(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let release = interp.runtime_version();
    if let Some(error) = tcl_cmd_core::string_is::arity_error(argv.len() - 2) {
        return interp.report_cmd_error(error);
    }
    let class_names = is_class_names(release);
    let class: &[u8] = match interp.native_static_option_index(argv[2], class_names, false, "class")
    {
        Ok(i) => class_names[i],
        Err(m) => return interp.report_cmd_error(m),
    };

    // The last argument is always the string under test; the args between the
    // class and it are options (`Tcl_GetIndexFromObj` over IS_OPTIONS).
    let last = argv.len() - 1;
    let mut strict = false;
    let mut failvar: Option<Vec<u8>> = None;
    let mut k = 3;
    while k < last {
        match interp.native_static_option_index(argv[k], IS_OPTIONS.names(), false, "option") {
            Ok(0) => {
                strict = true;
                k += 1;
            }
            Ok(_) => {
                if k + 1 >= last {
                    // C names the resolved class here (`string is double …`), not
                    // the generic "class" the arg-count check uses.
                    let mut usage = b"string is ".to_vec();
                    usage.extend_from_slice(class);
                    usage.extend_from_slice(b" ?-strict? ?-failindex var? str");
                    return interp.wrong_args(&usage);
                }
                failvar = Some(obj_bytes(argv[k + 1]));
                k += 2;
            }
            Err(m) => return interp.report_cmd_error(m),
        }
    }

    let s = obj_bytes(argv[last]);
    let class_str = std::str::from_utf8(class).unwrap_or("");
    let (ok, fail_index) =
        tcl_cmd_core::string_is::class_check_bytes(class_str, &s, strict, interp.runtime_version());

    if !ok {
        if let Some(var) = failvar {
            let o = obj::new_wide_int_obj(fail_index);
            if interp.var_set(&var, o).is_err() {
                drop_fresh(o);
                return cant_set(interp, &var);
            }
        }
    }
    interp.set_result_bytes(if ok { b"1" } else { b"0" });
    Code::Ok
}

// `string is` classification now lives in the shared `tcl_cmd_core::string_is`
// (the per-class membership + fail-index logic). `str_is` above is the thin
// per-runtime wrapper (option parsing + `-failindex` var write) over it.

// char helpers (ASCII fast path)

#[inline]
fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b < 0xE0 {
        2
    } else if b < 0xF0 {
        3
    } else {
        4
    }
}

/// Number of characters. ASCII fast path: byte length == char length.
fn char_count(s: &[u8]) -> usize {
    if s.is_ascii() {
        return s.len();
    }
    let mut n = 0;
    let mut i = 0;
    while i < s.len() {
        i += utf8_len(s[i]);
        n += 1;
    }
    n
}

// error helpers
/// Whether `opt` abbreviates `-nocase` (`strncmp` with `length > 1`), the sole
/// option of `string map`/`string match`.
fn is_nocase_opt(opt: &[u8]) -> bool {
    opt.len() > 1 && b"-nocase".starts_with(opt)
}
fn bad_nocase_option(interp: &mut Interp, opt: &[u8]) -> Code {
    let mut m = b"bad option \"".to_vec();
    m.extend_from_slice(opt);
    m.extend_from_slice(b"\": must be -nocase");
    interp.set_error(&m)
}
fn cant_set(interp: &mut Interp, name: &[u8]) -> Code {
    let mut m = b"can't set \"".to_vec();
    m.extend_from_slice(name);
    m.extend_from_slice(b"\": variable is array");
    interp.set_error(&m)
}
fn drop_fresh(obj: *mut TclObj) {
    // SAFETY: `obj` is a live rc-0 object; retain-then-release frees it cleanly.
    unsafe {
        obj::incr_ref_count(obj);
        obj::decr_ref_count(obj);
    }
}

#[cfg(test)]
mod tests {
    use crate::counters;
    use crate::interp::{Code, Interp};

    #[test]
    fn selected_jim_string_ownership_and_byte_protocols_match_native() {
        let Some(reference) = tcl_test_support::locate_jimsh().expect("Jim oracle discovery")
        else {
            return;
        };
        let scripts = tcl_test_support::jim_strings::JIM_COMPARISON_AND_CASE_SCRIPTS
            .iter()
            .chain(tcl_test_support::jim_strings::JIM_SEARCH_AND_REPEAT_SCRIPTS)
            .chain(tcl_test_support::jim_strings::JIM_GLOB_SCRIPTS)
            .chain(tcl_test_support::jim_strings::JIM_TRIM_SCRIPTS);
        for script in scripts {
            let expected = tcl_test_support::run_script(
                &reference.path,
                format!("set c [catch {{{script}}} r]; puts [list $c $r]\n").as_bytes(),
            )
            .expect("native Jim execution");
            assert!(
                expected.success() && expected.stderr.is_empty(),
                "{script}: {expected:?}"
            );
            let expected = expected
                .stdout
                .strip_suffix(b"\n")
                .unwrap_or(&expected.stdout);
            counters::reset();
            {
                let mut interp = Interp::new();
                interp.set_dialect_profile(crate::environment::profile_for_dialect("jim"));
                let code = interp.eval_str(script.as_bytes());
                let mut observed = Vec::new();
                crate::list::append_list_element(
                    &mut observed,
                    code.as_int().to_string().as_bytes(),
                    true,
                );
                observed.push(b' ');
                crate::list::append_list_element(&mut observed, &interp.result_bytes(), false);
                assert_eq!(observed, expected, "{script}");
                assert!(!interp.host_refusal_pending(), "{script}");
            }
            assert_eq!(counters::finalize(), 0, "{script}");
            assert_eq!(counters::double_free_count(), 0, "{script}");
        }
    }

    fn run(src: &[u8]) -> (Code, Vec<u8>) {
        counters::reset();
        let (code, bytes);
        {
            let mut i = Interp::new();
            code = i.eval_str(src);
            bytes = i.result_bytes();
        }
        assert_eq!(
            counters::finalize(),
            0,
            "leak: {} objs {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
        (code, bytes)
    }
    fn ok(src: &[u8]) -> Vec<u8> {
        let (c, b) = run(src);
        assert_eq!(c, Code::Ok, "result={:?}", String::from_utf8_lossy(&b));
        b
    }

    fn err(src: &[u8]) -> Vec<u8> {
        let (c, b) = run(src);
        assert_eq!(c, Code::Error, "result={:?}", String::from_utf8_lossy(&b));
        b
    }

    #[test]
    fn string_match_map_is() {
        // match (glob, -nocase)
        assert_eq!(ok(b"string match {a*c} abxc"), b"1");
        assert_eq!(ok(b"string match {[a-z]*} Hello"), b"0");
        assert_eq!(ok(b"string match -nocase {A*C} abxc"), b"1");
        // map (ordered, -nocase)
        assert_eq!(ok(b"string map {a 1 b 2} abcab"), b"12c12");
        assert_eq!(ok(b"string map -nocase {AB X} aBcAb"), b"XcX");
        // is
        assert_eq!(ok(b"string is integer 123"), b"1");
        assert_eq!(ok(b"string is integer 12x"), b"0");
        assert_eq!(ok(b"string is integer {}"), b"1"); // empty is a member
        assert_eq!(ok(b"string is integer 0xff"), b"1");
        assert_eq!(ok(b"string is alpha abZ"), b"1");
        assert_eq!(ok(b"string is alpha ab2"), b"0");
        assert_eq!(ok(b"string is double 1.5"), b"1");
        // -failindex reports the first failing character index.
        assert_eq!(ok(b"string is alpha -failindex pos ab2c; set pos"), b"2");
        assert_eq!(ok(b"string is dict {a 1 b 2}"), b"1");
        assert_eq!(ok(b"string is dict {a 1 b}"), b"0");
        // Abbreviated class + option names resolve (Tcl_GetIndexFromObj).
        assert_eq!(ok(b"string is int 42"), b"1");
        assert_eq!(ok(b"string is bool yes"), b"1");
        // Numeric classes tolerate surrounding whitespace; fail index is where
        // parsing stops.
        assert_eq!(ok(b"string is double \"  +1.0e-1 \""), b"1");
        assert_eq!(ok(b"string is integer -fail v 123abc; set v"), b"3");
        // wideinteger overflow reports -1; integer accepts the bignum.
        assert_eq!(
            ok(b"string is wideinteger -fail v 9223372036854775808; set v"),
            b"-1"
        );
        assert_eq!(ok(b"string is integer 9223372036854775808"), b"1");
        // Boolean classes are strict about the keyword set (25 is not a bool).
        assert_eq!(ok(b"string is true 25"), b"0");
        assert_eq!(ok(b"string is bool 1.0"), b"0");
        // -failindex var is left untouched when the result is 1.
        assert_eq!(
            ok(b"catch {unset v}; string is alpha -failindex v abc; info exists v"),
            b"0"
        );
    }

    #[test]
    fn string_compare_equal_options() {
        assert_eq!(ok(b"string compare -nocase ABC abc"), b"0");
        assert_eq!(ok(b"string compare -length 2 abcx abcy"), b"0");
        assert_eq!(ok(b"string equal -nocase ABC abc"), b"1");
        assert_eq!(ok(b"string equal -length 2 abxx abyy"), b"1");
        assert_eq!(
            ok("string equal -nocase -length 1 \u{0130} i".as_bytes()),
            b"1"
        );
        assert_eq!(
            err(b"string equal -length 9223372036854775808 a b"),
            b"integer value too large to represent"
        );
        assert_eq!(
            err(b"string compare -length nope a b"),
            b"expected integer but got \"nope\""
        );
    }

    #[test]
    fn string_replace_insert_word() {
        assert_eq!(ok(b"string replace abcde 1 3 XY"), b"aXYe");
        assert_eq!(ok(b"string replace abcde 1 3"), b"ae");
        assert_eq!(ok(b"string replace abcde 2 1 X"), b"abcde"); // first>last → no-op
        assert_eq!(ok(b"string insert abcde 2 XY"), b"abXYcde");
        assert_eq!(ok(b"string insert abcde end X"), b"abcdeX"); // end == append
        assert_eq!(ok(b"tcl::string::insert 0123 2 _"), b"01_23");
        assert_eq!(ok(b"string wordstart {abc def} 5"), b"4");
        assert_eq!(ok(b"string wordend {abc def} 1"), b"3");
        assert_eq!(ok(b"string wordend ab.cd 2"), b"3"); // single non-word char
    }

    #[test]
    fn tcl_prefix() {
        assert_eq!(
            ok(b"tcl::prefix match {apple apricot banana} app"),
            b"apple"
        );
        assert_eq!(
            ok(b"tcl::prefix all {apple apricot banana} ap"),
            b"apple apricot"
        );
        assert_eq!(ok(b"tcl::prefix longest {apple apricot banana} ap"), b"ap");
        assert_eq!(ok(b"tcl::prefix match -error {} {apple apricot} xy"), b"");
    }

    /// `string` and `tcl::prefix` are `TclMakeEnsemble` commands, so both the
    /// scan and the whole miss sentence belong to `tcl_cmd_core::ensemble`,
    /// not `prefix::choice_list_bytes` — the two enumerations happen to
    /// produce the same bytes here only because this particular list has
    /// three entries, so relying on the latter for the ensemble miss
    /// sentence would be a latent bug masked by the current subcommand
    /// count.
    /// `tcl::prefix match`'s own options and `string is`'s class/option words
    /// are `Tcl_GetIndexFromObj` tables whose sentences were spelled by hand.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   tcl::prefix {} {a} a       -> unknown or ambiguous subcommand "":
    ///                                 must be all, longest, or match
    ///   tcl::prefix m {a} a        -> a
    ///   tcl::prefix match -e {a} a -> ambiguous option "-e": must be -error,
    ///                                 -exact, or -message
    ///   tcl::prefix match -x {a} a -> bad option "-x": must be <same>
    ///   string {} a                -> unknown or ambiguous subcommand "":
    ///                                 must be cat, compare, …, or wordstart
    ///   string is {} x             -> ambiguous class "": must be alnum, …
    ///   string is integer -z x     -> bad option "-z": must be -strict or -failindex
    #[test]
    fn string_and_prefix_ensembles_resolve_like_tclsh() {
        const OPT_MUST: &str = "must be -error, -exact, or -message";
        const STRING_MUST: &str = "must be cat, compare, equal, first, index, insert, is, last, \
                                   length, map, match, range, repeat, replace, reverse, tolower, \
                                   totitle, toupper, trim, trimleft, trimright, wordend, or \
                                   wordstart";
        assert_eq!(
            err(b"tcl::prefix {} {a} a"),
            b"unknown or ambiguous subcommand \"\": must be all, longest, or match"
        );
        assert_eq!(ok(b"tcl::prefix m {a} a"), b"a");
        assert_eq!(
            err(b"tcl::prefix match -e {a} a"),
            format!("ambiguous option \"-e\": {OPT_MUST}").as_bytes()
        );
        assert_eq!(
            err(b"tcl::prefix match -x {a} a"),
            format!("bad option \"-x\": {OPT_MUST}").as_bytes()
        );
        assert_eq!(
            err(b"string {} a"),
            format!("unknown or ambiguous subcommand \"\": {STRING_MUST}").as_bytes()
        );
        assert_eq!(
            err(b"string to abc"),
            format!("unknown or ambiguous subcommand \"to\": {STRING_MUST}").as_bytes()
        );
        assert_eq!(ok(b"string le hello"), b"5");
        // `string is`'s class and option words are plain option tables.
        assert!(err(b"string is {} x").starts_with(b"ambiguous class \"\": must be alnum, "));
        assert_eq!(
            err(b"string is integer -z x"),
            b"bad option \"-z\": must be -strict or -failindex"
        );
        assert_eq!(ok(b"string is int 12"), b"1");
    }

    #[test]
    fn append_builds_in_place() {
        assert_eq!(ok(b"append s a; append s b c; set s"), b"abc");
        // append onto an unset var creates it
        assert_eq!(ok(b"append fresh hello"), b"hello");
        // many appends stay correct (capacity-backed; no O(n^2))
        assert_eq!(
            ok(b"set i 0; append acc x; append acc y; append acc z"),
            b"xyz"
        );
    }

    /// `append` on an `arr(idx)` reference splits it like `set`/`lappend`
    /// (append-3.2): appending to an element of a *scalar* errors `variable
    /// isn't array` instead of silently creating a bogus `x(0)`-named scalar and
    /// corrupting the store; appending to a real / fresh element works. The
    /// `run` helper's leak + double-free assertions guard the memory safety.
    #[test]
    fn append_array_element() {
        // Element append on a scalar base errors (was: silent corrupt store).
        let (c, m) = run(b"set x {}; append x(0) 44");
        assert_eq!(c, Code::Error);
        assert_eq!(&m, b"can't set \"x(0)\": variable isn't array");
        // Append onto an existing array element grows it.
        assert_eq!(ok(b"array set a {p 1}; append a(p) X; set a(p)"), b"1X");
        // Append onto a fresh element auto-creates the array.
        assert_eq!(ok(b"append fresh(k) hi; set fresh(k)"), b"hi");
        // The no-values read of a missing element reports the element-aware miss.
        let (c, m) = run(b"array set a {p 1}; append a(q)");
        assert_eq!(c, Code::Error);
        assert_eq!(&m, b"can't read \"a(q)\": no such element in array");
    }

    /// A write trace that unsets the variable during `append` (append-7.x): the
    /// result is empty (the var's post-trace value), and the fresh string object
    /// is not freed mid-command — the `run` helper's leak / double-free counters
    /// guard against the former use-after-free.
    #[test]
    fn append_write_trace_unset() {
        assert_eq!(
            ok(b"proc foo args {global y; unset y}\ntrace add variable y write foo\nappend y abc"),
            b""
        );
    }

    /// `append` routed through the shared byte core: byte-exact (a high byte
    /// survives, where the lossy char seam would corrupt it to U+FFFD), the
    /// no-values read matches tclsh (returns the value, errors if unset — the VM
    /// shared the same fix), and the in-place growth now fires the write trace
    /// once (the old in-place path skipped the store and so fired no trace).
    #[test]
    fn append_shared_core_parity() {
        // byte-exact: 0x41 then 0xc8 → "41c8", not a corrupted multi-byte U+FFFD.
        assert_eq!(
            ok(b"set b [binary format H* 41]; append b [binary format H* c8]; binary scan $b H* h; set h"),
            b"41c8"
        );
        // no-values: read the value; error if unset (was a VM bug, now both fixed).
        assert_eq!(ok(b"set s hello; append s"), b"hello");
        let (c, m) = run(b"append nope");
        assert_eq!(c, Code::Error);
        assert_eq!(m, b"can't read \"nope\": no such variable");
        // the in-place growth path fires the write trace exactly once.
        assert_eq!(
            ok(b"set t abc; set n 0; trace add variable t write {incr ::n;#}; append t xyz; set n"),
            b"1"
        );
    }

    #[test]
    fn string_length_index_range() {
        assert_eq!(ok(b"string length hello"), b"5");
        assert_eq!(ok(b"string length {}"), b"0");
        assert_eq!(ok(b"string index hello 1"), b"e");
        assert_eq!(ok(b"string index hello end"), b"o");
        assert_eq!(ok(b"string index hello 9"), b"");
        assert_eq!(ok(b"string range hello 1 3"), b"ell");
        assert_eq!(ok(b"string range hello 2 end"), b"llo");
        // `integer±integer` arithmetic in an index spec (Tcl 9 / safe-base):
        // `string range $s 0 $last-1` with last=5 → indices 0..4.
        assert_eq!(ok(b"string range abcdefghij 0 5-1"), b"abcde");
        assert_eq!(
            ok(b"set last 5; string range abcdefghij 0 $last-1"),
            b"abcde"
        );
        assert_eq!(ok(b"string index abcdef 2+1"), b"d");
    }

    #[test]
    fn string_compare_equal_cat_repeat_reverse() {
        assert_eq!(ok(b"string equal abc abc"), b"1");
        assert_eq!(ok(b"string equal abc abd"), b"0");
        assert_eq!(ok(b"string compare abc abd"), b"-1");
        assert_eq!(ok(b"string compare abc abc"), b"0");
        assert_eq!(ok(b"string cat foo bar baz"), b"foobarbaz");
        assert_eq!(ok(b"string repeat ab 3"), b"ababab");
        assert_eq!(ok(b"string reverse abcd"), b"dcba");
    }

    #[test]
    fn string_case_trim_first_last() {
        assert_eq!(ok(b"string toupper Hello"), b"HELLO");
        assert_eq!(ok(b"string tolower Hello"), b"hello");
        // `totitle`: first char up, rest down (verified vs tclsh 9.0).
        assert_eq!(ok(b"string totitle hello"), b"Hello");
        assert_eq!(ok(b"string totitle {hello world}"), b"Hello world");
        assert_eq!(ok(b"string totitle ABC"), b"Abc");
        // `?first? ?last?` range form (Tcl 9): only the range is case-mapped.
        assert_eq!(ok(b"string totitle abcdef 2 3"), b"abCdef");
        assert_eq!(ok(b"string toupper abcdef 2 3"), b"abCDef");
        assert_eq!(ok(b"string tolower ABCDEF 0 1"), b"abCDEF");
        assert_eq!(ok(b"string trim {  hi  }"), b"hi");
        assert_eq!(ok(b"string trimleft xxhi x"), b"hi");
        assert_eq!(ok(b"string trimright hixx x"), b"hi");
        assert_eq!(ok(b"string first lo hello"), b"3");
        assert_eq!(ok(b"string first zz hello"), b"-1");
        assert_eq!(ok(b"string last l hello"), b"3");
    }

    #[test]
    fn string_first_last_honour_index() {
        // `string first` searches at or after startIndex.
        assert_eq!(ok(b"string first a abcabc"), b"0");
        assert_eq!(ok(b"string first a abcabc 2"), b"3");
        assert_eq!(ok(b"string first a abcabc 4"), b"-1");
        // `string last` finds the last match starting at or before lastIndex.
        assert_eq!(ok(b"string last a abcabc"), b"3");
        assert_eq!(ok(b"string last a abcabc 2"), b"0");
        assert_eq!(ok(b"string last a abcabc end-4"), b"0");
        // negative bound ⇒ nothing matches.
        assert_eq!(ok(b"string first a abc -1"), b"0"); // clamped to 0
    }

    #[test]
    fn utf8_char_indexing() {
        // "héllo" — 'é' is 2 bytes; char ops must count chars, not bytes
        assert_eq!(ok("string length héllo".as_bytes()), b"5");
        assert_eq!(ok("string index héllo 1".as_bytes()), "é".as_bytes());
        assert_eq!(ok("string range héllo 1 2".as_bytes()), "él".as_bytes());
    }

    #[test]
    fn append_shimmers_typed_var() {
        // appending to a list var shimmers it to a string
        assert_eq!(ok(b"set l {a b}; append l c; set l"), b"a bc");
    }
}

#[cfg(test)]
#[path = "native_append_tests.rs"]
mod native_append_tests;

fn adapt_string_result(
    interp: &mut Interp,
    result: Result<*mut TclObj, tcl_cmd_core::CmdError>,
) -> Code {
    match result {
        Ok(value) => {
            interp.set_result(value);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}
