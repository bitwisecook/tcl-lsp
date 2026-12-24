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

//! `regexp` / `regsub` — a thin adapter over the shared
//! [`tcl_cmd_core::regex`] plumbing, driven by the pure-Rust Tcl 9 ARE engine
//! ([`tcl_regex`]).
//!
//! The command logic (option parsing, the match/advance loop, `-indices`/
//! `-inline`/`-start`/`-all`, submatch assignment, the `regsub` spec expansion)
//! is shared with `runtime/rust`; only the **engine** is provided here. The
//! approximate `regex` crate has no full ARE syntax — `\m`/`\M`/
//! `[[:<:]]` word edges, POSIX longest-match submatches, etc. — so the VM
//! uses the faithful [`tcl_regex`] engine instead, matching `tclsh` 9.0
//! behaviour.

use tcl_cmd_core::regex::{
    self as core_re, RegexEngine, RegexFlags, RegexpResult, RegsubError, RegsubResult,
};
use tcl_dialect::TclVersion;
use tcl_runtime_api::{Code, Commands, Completion};
use tcl_syntax::text::TclText;

use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// The `errorInfo` frame C appends when a `regsub -command` prefix fails
/// (`Tcl_RegsubObjCmd`'s `Tcl_AppendObjToErrorInfo`). tclsh 9.0.4 / 9.1b0,
/// `regsub -command {.x.} {abcxdef} error`:
///
/// ```text
/// cxd
///     while executing
/// "error cxd"
///     (-command substitution computation script)
///     invoked from within
/// "regsub -command {.x.} {abcxdef} error"
/// ```
const COMMAND_SUBST_FRAME: &str = "\n    (-command substitution computation script)";

/// The ARE engine as the shared plumbing's provider. Reused by `lsearch
/// -regexp` (`cmd_list`) and `switch -regexp` (`cmd_switch`).
pub(crate) use tcl_regex::cmd_core::AreEngine as CrateEngine;

/// Does `pattern` match anywhere in `subject` (ARE under `version`, optional
/// `-nocase`)? A small boolean helper for the bytecode `MatchesRegex`-style
/// opcode in `exec`. A search that established neither answer is an error,
/// never a `false`. A compile failure is the engine's bare detail; the caller
/// adds whatever prefix its C counterpart reports.
pub(crate) fn regexp_matches(
    pattern: &str,
    subject: &str,
    nocase: bool,
    version: TclVersion,
) -> Result<bool, String> {
    let flags = RegexFlags {
        nocase,
        ..RegexFlags::for_release(version)
    };
    let mut re = CrateEngine::compile(pattern.as_bytes(), flags)
        .map_err(|e| String::from_utf8_lossy(&e).into_owned())?;
    let cps: Vec<i32> = subject.chars().map(|c| c as i32).collect();
    match_regex(&mut re, &cps)
}

/// BIG-IP's expression operator returns false for a malformed pattern. A
/// resource stop still carries an error because no result was established.
pub(crate) fn irules_regexp_matches(pattern: &str, subject: &str) -> Result<bool, String> {
    let version = TclVersion::V8_4;
    let model = version.string_character_model();
    let pattern = TclText::from(pattern).index_units(model);
    let mut re = match CrateEngine::compile_located(&pattern, RegexFlags::for_release(version)) {
        Ok(re) => re,
        Err(error) if error.code.is_pattern_error() => return Ok(false),
        Err(error) => return Err(error.code.message().to_owned()),
    };
    let subject = TclText::from(subject)
        .index_units(model)
        .into_iter()
        .map(|unit| i32::try_from(unit).expect("Tcl text units fit i32"))
        .collect::<Vec<_>>();
    match_regex(&mut re, &subject)
}

fn match_regex(re: &mut tcl_regex::Regex, subject: &[i32]) -> Result<bool, String> {
    match CrateEngine::exec(re, subject, 0, false) {
        core_re::RegexpPrecision::Exact { .. } => Ok(true),
        core_re::RegexpPrecision::NoMatch => Ok(false),
        core_re::RegexpPrecision::Declined(decline) => {
            Err(String::from_utf8_lossy(&decline.into_error().message).into_owned())
        }
    }
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register("regexp", cmd_regexp);
    vm.register("regsub", cmd_regsub);
}

fn cmd_regexp(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let texts: Vec<_> = args.iter().map(Value::to_text).collect();
    let refs: Vec<&[u8]> = texts
        .iter()
        .map(tcl_syntax::text::TclText::as_bytes)
        .collect();
    let version = vm.runtime_version();
    let result = core_re::regexp::<Vm, CrateEngine>(vm, &refs, version);
    if result.is_ok() {
        convert_regexp_operands(args);
    }
    match result {
        Ok(RegexpResult::Inline(v)) => ok(v),
        Ok(RegexpResult::Count { assign, count }) => {
            if let Some(pairs) = assign {
                for (name, val) in pairs {
                    if let Err(c) = store_regex_variable(vm, &name, val) {
                        return c;
                    }
                }
            }
            ok(Value::int(count))
        }
        Err(e) => regex_err(&e),
    }
}

/// `Tcl_RegexpObjCmd` converts its pattern to a regexp and reads its string
/// by character: past the switches (`-start` taking a word, `--` ending
/// them), a canonical list in either place is one no longer.
fn convert_regexp_operands(args: &[Value]) {
    let mut i = 0;
    while let Some(word) = args.get(i).map(Value::to_str) {
        if !word.starts_with('-') {
            break;
        }
        i += 1;
        if &*word == "--" {
            break;
        }
        if word.len() > 1 && "-start".starts_with(&*word) {
            i += 1;
        }
    }
    if let [pattern, string, ..] = args.get(i..).unwrap_or_default() {
        pattern.to_pattern_str();
        string.to_char_str();
    }
}

/// A `regexp`/`regsub` failure with the code the core carries.
pub(crate) fn regex_err(error: &core_re::RegexError) -> Completion<Value> {
    let message = String::from_utf8_lossy(&error.message).into_owned();
    match &error.code {
        Some(code) => crate::command::err_with_code(message, code),
        None => err(message),
    }
}

fn cmd_regsub(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // C reads every word as a pattern or by character, converting it to a
    // string or a regexp: a canonical list among them is one no longer.
    let bytes: Vec<_> = args.iter().map(Value::to_char_text).collect();
    let refs: Vec<&[u8]> = bytes.iter().map(TclText::as_bytes).collect();
    // The core owns `-command` (option table, prefix split, per-match word
    // list); the VM supplies only the evaluator and the release it is pinned
    // to, which is what decides whether `-command` is an option at all.
    let version = vm.runtime_version();
    let outcome = core_re::regsub_eval::<CrateEngine, Completion<Value>>(&refs, version, |words| {
        regsub_command_call(vm, words)
    });
    let RegsubResult { text, count, var } = match outcome {
        Ok(r) => r,
        Err(RegsubError::Regex(e)) => return regex_err(&e),
        Err(RegsubError::Eval(completion)) => {
            // C adds the context frame only for a genuine error; a
            // `break`/`continue`/custom code from the prefix propagates
            // untouched (tclsh 9.0.4: `proc q args {return -code continue}`,
            // `catch {regsub -command {.x.} abcxdef q}` → 4, `::errorInfo`
            // never set).
            if completion.code == Code::Error {
                vm.seed_error_info_frame(&completion.result.to_str(), COMMAND_SUBST_FRAME);
            }
            return completion;
        }
    };
    let result = Value::characters(TclText::from_bytes(text));
    match var {
        Some(name) => {
            if let Err(c) = store_regex_variable(vm, &name, result) {
                return c;
            }
            ok(Value::int(count))
        }
        None => ok(result),
    }
}

fn store_regex_variable(vm: &mut Vm, name: &[u8], value: Value) -> Result<(), Completion<Value>> {
    let version = vm.runtime_version();
    let variable = String::from_utf8_lossy(name);
    // The host's refusal is raised before any variable write or trace.
    // Keep the store's completion, including its spelling of an array name.
    let confined = version.regex_store_error_names_variable()
        && vm.store_confined(&variable, vm.current_level());
    let Err(error) = vm.var_set(&variable, value) else {
        return Ok(());
    };
    if confined {
        return Err(error);
    }
    let Some(message) = tcl_cmd_core::CmdError::regex_variable_store_message(version, name) else {
        return Err(error);
    };
    vm.take_error_info();
    Err(Completion::new(
        Code::Error,
        Value::text(TclText::from_bytes(message)),
        Value::empty(),
    ))
}

/// Evaluate one `regsub -command` substitution: `words` is the whole command —
/// the prefix's own words followed by the matched text and each submatch — and
/// its result is the replacement text. Argv-based (`Vm::dispatch`), so a word
/// containing `$`/`[` is passed literally, exactly as C's `Tcl_EvalObjv` does.
fn regsub_command_call(vm: &mut Vm, words: &[Vec<u8>]) -> Result<Vec<u8>, Completion<Value>> {
    let argv: Vec<Value> = words
        .iter()
        .map(|w| Value::string(String::from_utf8_lossy(w).into_owned()))
        .collect();
    let Some((name, rest)) = argv.split_first() else {
        // Unreachable: the core rejects an empty prefix before the match loop.
        return Err(err("command prefix must be a list of at least one element"));
    };
    let comp = vm.dispatch(&name.to_str(), rest);
    if comp.code.is_ok() {
        Ok(comp.result.to_str().as_bytes().to_vec())
    } else {
        if comp.code == Code::Error {
            vm.log_callback_command(&argv, &comp.result.to_str());
        }
        Err(comp)
    }
}
