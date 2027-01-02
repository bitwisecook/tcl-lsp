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
//! [`tcl_cmd_core::regex`] plumbing, driving it with the **pure-Rust Tcl 9 ARE
//! engine** ([`tcl_regex`]).
//!
//! The command logic — option parsing, the match/advance loop, `-indices`/
//! `-inline`/`-start`/`-all` handling, submatch-variable assignment, and the
//! `regsub` substitution-spec expansion — lives once in `tcl-cmd-core`; this
//! file wires in the engine via [`tcl_regex::cmd_core::AreEngine`] and supplies
//! the two per-runtime edges that stay Family-B state: the match-variable /
//! result-variable writes (with the const-variable check and refcount
//! discipline) and the result protocol.
//!
//! The engine is the safe-Rust `tcl-regex` crate, which works on every
//! target — unlike a linked-in C engine, which would need stubbing out on
//! wasm32 where the C FFI cannot link — and is validated against tclsh 9.0
//! (`reg.test`). The same engine is re-exported to C via the C-ABI shim in
//! [`crate::regex_capi`].

use crate::frame::VarError;
use crate::interp::{drop_fresh, new_string, obj_bytes, Code, Interp};
use crate::obj::{self, new_string_typed, new_wide_int_obj, TclObj};
use tcl_cmd_core::regex::{self as core_re, RegexpResult, RegsubError, RegsubResult};
use tcl_dialect::TclVersion;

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
const COMMAND_SUBST_FRAME: &[u8] = b"-command substitution computation script";

/// The pure-Rust Tcl 9 ARE engine as the shared plumbing's [`RegexEngine`]
/// provider. Reused by `lsearch -regexp` (`cmd_list`) and `switch -regexp`
/// (`cmd_switch`).
pub(crate) use tcl_regex::cmd_core::AreEngine;

/// Register `regexp` and `regsub`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"regexp", regexp_cmd);
    interp.register_builtin(b"regsub", regsub_cmd);
}

fn regexp_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let compiled = compiled_regexp(interp, argv);
    let mut args: Vec<Vec<u8>> = Vec::with_capacity(argv.len());
    let words = match &compiled {
        Some(compiled) => {
            if compiled.nocase {
                args.push(b"-nocase".to_vec());
            }
            args.push(b"--".to_vec());
            &argv[compiled.pattern..]
        }
        None => &argv[1..],
    };
    args.extend(words.iter().map(|&word| obj_bytes(word)));
    let refs: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
    let version = interp.runtime_version();
    let result = core_re::regexp::<Interp, AreEngine>(interp, &refs, version);
    if result.is_ok() {
        convert_regexp_operands(compiled.as_ref(), argv);
    }
    match result {
        Ok(RegexpResult::Inline(v)) => {
            interp.set_result(v);
            Code::Ok
        }
        Ok(RegexpResult::Count { assign, count }) => {
            if let Some(pairs) = assign {
                let mut it = pairs.into_iter();
                while let Some((name, val)) = it.next() {
                    // `arr(a)` writes the array *element*, not a literal
                    // scalar named `arr(a)` — the same `split_array_ref` +
                    // `var_set`/`var_set_elem` routing `set` uses, so this
                    // doesn't hand-roll a second name parser.
                    let (base, elem) = crate::frame::split_array_ref(&name);
                    let stored = match &elem {
                        Some(k) => interp.var_set_elem(&base, k, val),
                        None => interp.var_set(&base, val),
                    };
                    if let Err(error) = stored {
                        // `var_set`/`var_set_elem` do not consume on error;
                        // drop this value and every still-unconsumed one to
                        // stay leak-free.
                        drop_fresh(val);
                        for (_, v) in it {
                            drop_fresh(v);
                        }
                        return store_error(interp, &name, &base, elem.as_deref(), error);
                    }
                }
            }
            set_int(interp, count);
            Code::Ok
        }
        Err(e) => regex_error(interp, &e),
    }
}

fn store_error(
    interp: &mut Interp,
    name: &[u8],
    base: &[u8],
    element: Option<&[u8]>,
    error: VarError,
) -> Code {
    if error != VarError::Confined {
        if let Some(message) =
            tcl_cmd_core::CmdError::regex_variable_store_message(interp.runtime_version(), name)
        {
            if error == VarError::TraceError {
                interp.traces.borrow_mut().pending_err.take();
            }
            return interp.set_error(&message);
        }
    }
    crate::builtins::split_store_error(
        interp,
        tcl_cmd_core::VarLookup::Name,
        name,
        base,
        element,
        error,
    )
}

/// The words past `argv`'s switches (`-start` taking a word, `--` ending
/// them): the pattern, the string, and the rest.
fn regex_operands(argv: &[*mut TclObj]) -> &[*mut TclObj] {
    let mut i = 1;
    while let Some(word) = argv.get(i).map(|&word| obj_bytes(word)) {
        if !word.starts_with(b"-") {
            break;
        }
        i += 1;
        if word == b"--" {
            break;
        }
        if word.len() > 1 && b"-start".starts_with(&word) {
            i += 1;
        }
    }
    argv.get(i..).unwrap_or_default()
}

/// Leave `regexp`'s pattern a regular expression and its string read by
/// character, as `Tcl_RegexpObjCmd` and `INST_REGEXP` do; a canonical list
/// in either place is one no longer. Where the release compiles a literal
/// pattern `TclReToGlob` converts, it compares the glob instead: exactly,
/// reading nothing, or as `INST_STR_MATCH`, reading the string by character
/// only where it already is a string.
fn convert_regexp_operands(compiled: Option<&CompiledRegexp>, argv: &[*mut TclObj]) {
    let [pattern, string, ..] = regex_operands(argv) else {
        return;
    };
    if let Some(exact) = compiled.and_then(|compiled| compiled.exact_glob) {
        let glob = !exact || compiled.is_some_and(|compiled| compiled.nocase);
        if !glob && crate::list::is_string_typed(*string) {
            crate::list::read_as_string(*string);
        }
        return;
    }
    crate::list::read_as_other_type(*pattern);
    crate::list::read_as_string(*string);
}

/// A `regexp` the release compiles (`TclCompileRegexpCmd`).
struct CompiledRegexp {
    nocase: bool,
    /// Where the pattern is, the string following it.
    pattern: usize,
    /// Whether the comparison with the glob the pattern became is exact
    /// (`INST_STR_EQ` rather than `INST_STR_MATCH`); `None` where it stays a
    /// regular expression.
    exact_glob: Option<bool>,
}

/// How the release compiles this `regexp`, `None` where the command runs it:
/// only literal words that begin `-nocase`, and `--`, stand before the two
/// words, and a pattern known to be a switch goes to the command.
fn compiled_regexp(interp: &Interp, argv: &[*mut TclObj]) -> Option<CompiledRegexp> {
    let (hook, literal) = interp.release_compiled_hook(argv)?;
    if hook != tcl_registry::hooks::InlineCodegenHookId::Regexp {
        return None;
    }
    let release = interp.runtime_version();
    let mut nocase = false;
    let mut ended = false;
    let mut i = 1;
    while i + 2 < argv.len() && !ended {
        let word = obj_bytes(argv[i]);
        if !literal[i] {
            return None;
        }
        i += 1;
        if word == b"--" {
            ended = true;
        } else if word.len() > 1 && b"-nocase".starts_with(&word) {
            nocase = true;
        } else {
            return None;
        }
    }
    if argv.len() != i + 2 {
        return None;
    }
    let pattern = obj_bytes(argv[i]);
    // 8.6 and 9.0 check the value of a word they do not know, and 8.4 leaves a dash
    // to the command even after `--`.
    if pattern.starts_with(b"-")
        && match release {
            TclVersion::V8_4 => true,
            _ if release.compiled_regexp_checks_switches() => !ended,
            _ => !ended && literal[i],
        }
    {
        return None;
    }
    let exact_glob = literal[i]
        .then(|| tcl_syntax::glob::compiled_re_glob(&pattern, release))
        .flatten()
        .map(|(_, exact)| exact);
    // 8.4 has no `INST_REGEXP`.
    (release != TclVersion::V8_4 || exact_glob.is_some()).then_some(CompiledRegexp {
        nocase,
        pattern: i,
        exact_glob,
    })
}

/// Raise a `regexp`/`regsub` failure with the code the core carries.
fn regex_error(interp: &mut Interp, error: &core_re::RegexError) -> Code {
    match &error.code {
        Some(code) => interp.error_with_code(&error.message, code.as_bytes()),
        None => interp.set_error(&error.message),
    }
}

fn regsub_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // `Tcl_RegsubObjCmd` reads its pattern as a regular expression and its
    // string and substitution by character: a canonical list among them is
    // one no longer.
    if let [pattern, string, subspec, ..] = regex_operands(argv) {
        crate::list::read_as_other_type(*pattern);
        crate::list::read_as_string(*string);
        crate::list::read_as_string(*subspec);
    }
    let args: Vec<Vec<u8>> = argv[1..].iter().map(|&a| obj_bytes(a)).collect();
    let refs: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
    // The core owns `-command` (option table, prefix split, per-match word
    // list); this adapter supplies only the evaluator and the release the
    // interpreter is pinned to, which is what decides whether `-command` is an
    // option at all (a `bad switch` through 8.5, `bad option` on 8.6, served
    // from 9.0).
    let version = interp.runtime_version();
    let outcome = core_re::regsub_eval::<AreEngine, Code>(&refs, version, |words| {
        regsub_command_call(interp, words)
    });
    let RegsubResult { text, count, var } = match outcome {
        Ok(r) => r,
        Err(RegsubError::Regex(e)) => return regex_error(interp, &e),
        Err(RegsubError::Eval(code)) => {
            // C adds the context frame only for a genuine error; a
            // `break`/`continue`/custom code from the prefix propagates
            // untouched (tclsh 9.0.4: `proc q args {return -code continue}`,
            // `catch {regsub -command {.x.} abcxdef q}` → 4, `::errorInfo`
            // never set).
            if code == Code::Error {
                interp.append_frame_noline(COMMAND_SUBST_FRAME);
            }
            return code;
        }
    };

    match var {
        Some(name) => {
            // A constant target is rejected with the standard message (a write
            // trace / array mismatch is reported by `var_error`).
            if let Some(c) = interp.const_write_check(&name) {
                return c;
            }
            // `arr(k)` writes the array *element*, not a literal scalar named
            // `arr(k)` — the same `split_array_ref` +
            // `var_set`/`var_set_elem` routing `set` and `regexp`'s
            // match-var loop use, so this doesn't hand-roll a second name
            // parser.
            let (base, elem) = crate::frame::split_array_ref(&name);
            let o = new_string_typed(&text);
            let stored = match &elem {
                Some(k) => interp.var_set_elem(&base, k, o),
                None => interp.var_set(&base, o),
            };
            match stored {
                Ok(()) => {
                    set_int(interp, count);
                    Code::Ok
                }
                Err(e) => {
                    drop_fresh(o);
                    store_error(interp, &name, &base, elem.as_deref(), e)
                }
            }
        }
        None => {
            interp.set_result(new_string_typed(&text));
            Code::Ok
        }
    }
}

/// Evaluate one `regsub -command` substitution: `words` is the whole command —
/// the prefix's own words followed by the matched text and each submatch — and
/// its result is the replacement text. Argv-based (`Interp::dispatch`), so a
/// word containing `$`/`[` is passed literally, exactly as C's `Tcl_EvalObjv`
/// does. The freshly-built words are ref-counted across the dispatch and
/// released afterwards, the same discipline `lsort -command` uses.
fn regsub_command_call(interp: &mut Interp, words: &[Vec<u8>]) -> Result<Vec<u8>, Code> {
    let call: Vec<*mut TclObj> = words.iter().map(|w| new_string(w)).collect();
    for &o in &call {
        unsafe { obj::incr_ref_count(o) };
    }
    let code = crate::cmd_coro::without_yield(|| interp.dispatch(&call));
    let result = interp.result_bytes();
    if code == Code::Error {
        interp.log_body_command(&call);
    }
    for &o in &call {
        unsafe { obj::decr_ref_count(o) };
    }
    if code == Code::Ok {
        Ok(result)
    } else {
        Err(code)
    }
}

fn set_int(interp: &mut Interp, n: i64) {
    interp.set_result(new_wide_int_obj(n));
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

    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?} → {:?}",
            String::from_utf8_lossy(src),
            String::from_utf8_lossy(&i.result_bytes())
        );
        i.result_bytes()
    }

    #[test]
    fn regexp_match_and_captures() {
        leak_free(|i| {
            assert_eq!(ok(i, b"regexp {ab+c} xxabbbcyy"), b"1");
            assert_eq!(ok(i, b"regexp {z} abc"), b"0");
            ok(i, br"regexp {(\w+)@(\w+)} user@host m u h");
            assert_eq!(ok(i, b"set m"), b"user@host");
            assert_eq!(ok(i, b"set u"), b"user");
            assert_eq!(ok(i, b"set h"), b"host");
        });
    }

    #[test]
    fn regexp_all_inline_indices_nocase() {
        leak_free(|i| {
            assert_eq!(ok(i, b"regexp -all {a} banana"), b"3");
            assert_eq!(ok(i, br"regexp -inline {(\d+)} abc123def"), b"123 123");
            ok(i, b"regexp -indices {bc} abcd m");
            assert_eq!(ok(i, b"set m"), b"1 2");
            assert_eq!(ok(i, b"regexp -nocase {ABC} xabcy"), b"1");
        });
    }

    #[test]
    fn regexp_all_follows_the_selected_subject_boundary() {
        leak_free(|interp| {
            let end = b"regexp -all -inline {a*} ab";
            let start = br"regexp -all -inline -indices -start 2 {\A\w} abcde";
            let replace = br"regsub -all {\Aa} aabbcc b";
            assert_eq!(ok(interp, end), b"a {} {}");
            assert_eq!(ok(interp, start), b"{2 2}");
            assert_eq!(ok(interp, replace), b"babbcc");
            interp.set_runtime_version(tcl_dialect::TclVersion::V9_1);
            assert_eq!(ok(interp, end), b"a {}");
            assert_eq!(ok(interp, start), b"{2 2} {3 3} {4 4}");
            assert_eq!(ok(interp, replace), b"bbbbcc");
        });
    }

    #[test]
    fn regexp_nomatch_leaves_vars_untouched() {
        // tclsh: a failed match does not modify the match variables.
        leak_free(|i| {
            ok(i, b"set m PRESET");
            assert_eq!(ok(i, b"regexp {z} abc m"), b"0");
            assert_eq!(ok(i, b"set m"), b"PRESET");
        });
    }

    #[test]
    fn regsub_basic_all_and_backrefs() {
        leak_free(|i| {
            assert_eq!(ok(i, b"regsub {b} abc X"), b"aXc");
            assert_eq!(ok(i, b"regsub -all {a} banana _"), b"b_n_n_");
            assert_eq!(
                ok(i, br"regsub {(\w+)@(\w+)} user@host {\2.\1}"),
                b"host.user"
            );
            assert_eq!(
                ok(i, b"regsub -all {[aeiou]} {hello world} {}"),
                b"hll wrld"
            );
            // with a result variable, returns the match count.
            assert_eq!(ok(i, b"regsub -all {a} banana _ out"), b"3");
            assert_eq!(ok(i, b"set out"), b"b_n_n_");
            // no match leaves the string unchanged.
            assert_eq!(ok(i, b"regsub {z} abc X"), b"abc");
            // anchor edge: `^` matches once at the start (notbol suppresses it
            // at resumed offsets), per tclsh.
            assert_eq!(ok(i, b"regsub -all {^} abc >"), b">abc");
        });
    }

    #[test]
    fn start_option() {
        leak_free(|i| {
            assert_eq!(ok(i, b"regexp -start 3 {a} {a a a}"), b"1");
            assert_eq!(ok(i, b"regsub -start 2 -all {a} aaaa X"), b"aaXX");
            assert_eq!(ok(i, b"regexp -start 1+1 {a} aaaa"), b"1");
            assert_eq!(ok(i, b"regsub -start 0x2 {a} aaaa X"), b"aaXa");
            assert_eq!(i.eval_str(b"regexp -start bogus {a} aaaa"), Code::Error);
            assert!(i.result_bytes().starts_with(b"bad index \"bogus\""));
            assert_eq!(
                i.eval_str(b"regsub -start {end - 2} {a} aaaa X"),
                Code::Error
            );
            assert!(i.result_bytes().starts_with(b"bad index \"end - 2\""));
        });
    }

    #[test]
    fn bad_pattern_errors() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"regexp {a(} b"), Code::Error);
            assert!(i
                .result_bytes()
                .starts_with(b"cannot compile regular expression pattern"));
        });
    }

    /// `regsub -command` evaluates the prefix once per substitution with the
    /// whole match and each submatch appended. Verified on tclsh 9.0.4 and
    /// 9.1b0:
    ///
    /// ```text
    /// % regsub -command {.x.} {abcxdef} {string length}
    /// ab3ef
    /// % regsub -command -all {(.)(.)} {abcdef} {list ,}
    /// , ab a b, cd c d, ef e f
    /// % regsub -command {(a)|(b)} ab {list <}
    /// < a a {}b
    /// % set n [regsub -command {.x.} abcxdef {string length} out]; list $n $out
    /// 1 ab3ef
    /// % regsub -command {z} abc {string toupper}
    /// abc
    /// ```
    #[test]
    fn regsub_command_evaluates_the_prefix() {
        leak_free(|i| {
            assert_eq!(
                ok(i, b"regsub -command {.x.} {abcxdef} {string length}"),
                b"ab3ef"
            );
            assert_eq!(
                ok(i, b"regsub -command -all {(.)(.)} {abcdef} {list ,}"),
                b", ab a b, cd c d, ef e f"
            );
            // A submatch that did not participate is an empty word, not a
            // missing one — the prefix still sees one word per submatch.
            assert_eq!(
                ok(i, b"regsub -command {(a)|(b)} ab {list <}"),
                b"< a a {}b"
            );
            assert_eq!(
                ok(
                    i,
                    b"set n [regsub -command {.x.} abcxdef {string length} out]; list $n $out"
                ),
                b"1 ab3ef"
            );
            // A pattern that never matches never calls the prefix.
            assert_eq!(ok(i, b"regsub -command {z} abc {string toupper}"), b"abc");
        });
    }

    /// A script error inside the `-command` prefix propagates, and C's context
    /// frame is appended to `errorInfo`. tclsh 9.0.4 / 9.1b0:
    ///
    /// ```text
    /// % proc boomp args { error boom }
    /// % catch {regsub -command {.x.} abcxdef boomp} e; set ::errorInfo
    /// boom
    ///     while executing
    /// "error boom "
    ///     (procedure "boomp" line 1)
    ///     invoked from within
    /// "boomp cxd"
    ///     (-command substitution computation script)
    ///     invoked from within
    /// "regsub -command {.x.} abcxdef boomp"
    /// ```
    #[test]
    fn regsub_command_error_appends_the_c_error_info_trailer() {
        leak_free(|i| {
            let got = ok(
                i,
                b"proc boomp args { error boom }\n\
                  catch {regsub -command {.x.} abcxdef boomp} e\n\
                  list $e $::errorInfo",
            );
            assert_eq!(
                String::from_utf8_lossy(&got),
                "boom {boom\n    while executing\n\"error boom \"\n    \
                 (procedure \"boomp\" line 1)\n    \
                 invoked from within\n\"boomp cxd\"\n    \
                 (-command substitution computation script)\n    \
                 invoked from within\n\"regsub -command {.x.} abcxdef boomp\"}"
            );
        });
    }

    /// A non-error completion code from the prefix propagates untouched, with
    /// no `errorInfo` trailer. tclsh 9.0.4:
    ///
    /// ```text
    /// % proc q args { return -code continue }
    /// % catch {regsub -command {.x.} {abcxdef} q} r
    /// 4
    /// % info exists ::errorInfo
    /// 0
    /// ```
    #[test]
    fn regsub_command_non_error_code_propagates_untouched() {
        leak_free(|i| {
            let got = ok(
                i,
                b"proc q args { return -code continue }\n\
                  list [catch {regsub -command {.x.} {abcxdef} q} r] $r \
                  [info exists ::errorInfo]",
            );
            assert_eq!(String::from_utf8_lossy(&got), "4 {} 0");
        });
    }

    /// `-command` is a 9.0 option: before it, `regsub` rejects it in that
    /// release's own noun and enumeration. The adapter passes the
    /// interpreter's pinned release to the core, so the refusal follows
    /// `info patchlevel`:
    ///
    /// ```text
    /// $ tclsh8.4 / tclsh8.5   (8.4.20 / 8.5.19)
    /// % catch {regsub -command {a} abc {string toupper}} r; set r
    /// bad switch "-command": must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --
    /// $ tclsh8.6              (8.6.18)
    /// bad option "-command": must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --
    /// $ tclsh9.0 / tclsh9.1   (9.0.4 / 9.1b0)
    /// Abc
    /// ```
    #[test]
    fn regsub_command_is_a_9_0_option() {
        use tcl_dialect::TclVersion;
        const ENUM: &str =
            "must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --";
        const SRC: &[u8] = b"regsub -command {a} abc {string toupper}";
        for (version, noun) in [
            (TclVersion::V8_4, "switch"),
            (TclVersion::V8_5, "switch"),
            (TclVersion::V8_6, "option"),
        ] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(i.eval_str(SRC), Code::Error, "for {version:?}");
                assert_eq!(
                    String::from_utf8_lossy(&i.result_bytes()),
                    format!("bad {noun} \"-command\": {ENUM}"),
                    "for {version:?}"
                );
            });
        }
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(i.eval_str(SRC), Code::Ok, "for {version:?}");
                assert_eq!(i.result_bytes(), b"Abc", "for {version:?}");
            });
        }
    }

    /// `\z` is an end-of-string anchor from Tcl 9.1.0 on, through every
    /// command that compiles an ARE; 9.0.4 rejects it. Verified on tclsh
    /// 9.1.0 and 9.0.4.
    #[test]
    fn z_anchor_is_a_9_1_escape() {
        use tcl_dialect::TclVersion;
        const CASES: &[(&[u8], &[u8])] = &[
            (br"regexp {a\z} xa", b"1"),
            (br"regsub {a\z} xaa b", b"xab"),
            (br"lsearch -regexp {ab xa} {a\z}", b"1"),
            (
                br"switch -regexp xa {{a\z} {set r hit} default {set r miss}}",
                b"hit",
            ),
        ];
        for &(src, want) in CASES {
            leak_free(|i| {
                i.set_runtime_version(TclVersion::V9_1);
                assert_eq!(ok(i, src), want);
            });
            leak_free(|i| {
                i.set_runtime_version(TclVersion::V9_0);
                assert_eq!(i.eval_str(src), Code::Error);
                assert_eq!(
                    String::from_utf8_lossy(&i.result_bytes()),
                    r"cannot compile regular expression pattern: invalid escape \ sequence"
                );
            });
        }
    }

    /// Tcl 9.0 reworded the compile-error prefix from `couldn't` to `cannot`,
    /// for every command that compiles an ARE. Verified on tclsh 8.4.20,
    /// 8.5.19, 8.6.18, 9.0.4 and 9.1.0.
    #[test]
    fn compile_error_prefix_follows_the_release() {
        use tcl_dialect::TclVersion;
        const CASES: &[&[u8]] = &[
            b"regexp {(} x",
            b"regexp -about {(}",
            b"regsub {(} x y",
            b"lsearch -regexp {a b} (",
            b"switch -regexp xa {( {set r hit}}",
        ];
        for (version, verb) in [
            (TclVersion::V8_4, "couldn't"),
            (TclVersion::V8_5, "couldn't"),
            (TclVersion::V8_6, "couldn't"),
            (TclVersion::V9_0, "cannot"),
            (TclVersion::V9_1, "cannot"),
        ] {
            for &src in CASES {
                leak_free(|i| {
                    i.set_runtime_version(version);
                    assert_eq!(i.eval_str(src), Code::Error);
                    assert_eq!(
                        String::from_utf8_lossy(&i.result_bytes()),
                        format!("{verb} compile regular expression pattern: parentheses () not balanced"),
                        "{version:?} `{}`",
                        String::from_utf8_lossy(src)
                    );
                });
            }
        }
    }

    /// `regsub -all {}` substitutes before each of the pinned release's
    /// characters (#2170). Measured with `regsub -all {} $s X out` over
    /// U+1D11E, `out` read back with `scan … %c`: tclsh 8.4.20 / 8.5.19
    /// count 4 (X 240 X 157 X 132 X 158), 8.6.18 2 (X 55348 X 56606) and
    /// 9.0.4 / 9.1.0 1 (X 119070).
    #[test]
    fn regsub_literal_empty_pattern_walks_the_releases_characters() {
        use tcl_dialect::TclVersion;
        let script = "set r [regsub -all {} \"\u{1D11E}\" X out]\n\
                      foreach c [split $out {}] {lappend r [scan $c %c]}\n\
                      set r";
        for (version, want) in [
            (TclVersion::V8_4, "4 88 240 88 157 88 132 88 158"),
            (TclVersion::V8_5, "4 88 240 88 157 88 132 88 158"),
            (TclVersion::V8_6, "2 88 55348 88 56606"),
            (TclVersion::V9_0, "1 88 119070"),
            (TclVersion::V9_1, "1 88 119070"),
        ] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(ok(i, script.as_bytes()), want.as_bytes(), "{version:?}");
            });
        }
    }
}
