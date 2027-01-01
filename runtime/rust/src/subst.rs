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

//! Tcl substitution engine (`subst`, and the eval loop's word expander).
//!
//! The scan half is not implemented here: [`scan`] is a flag adapter over
//! [`tcl_lexer::word_parts::decompose`], the one owner of Tcl word-component
//! decomposition, shared with this crate's word parser and with `tcl-vm`.
//! This module owns only the *resolve* half.
//!
//! Substitution is two halves:
//! 1. **Scan** the input into components ([`scan`]) — pure, done here.
//! 2. **Resolve** each component to bytes ([`resolve_with`]) — backslashes and
//!    literals resolve here; **variables** and **command substitutions** are
//!    supplied as caller closures, because resolving them needs the var tables
//!    and the eval loop. The interpreter's own eval loop resolves those
//!    directly instead of calling through [`resolve_with`], so this half is
//!    exercised only by this module's own unit tests against mock resolvers.
//!
//! `unsafe`-free.

#![forbid(unsafe_code)]

use tcl_core_types::RecursionLimit;
use tcl_dialect::TclVersion;

use crate::parse::{WordBody, WordPart};
use tcl_lexer::{EscapeSyntax, LexerConfig};

/// Cap on `$name(index)` nesting depth [`resolve_parts`] will recurse into
/// while resolving a `WordPart::Variable`'s own `index` components. Separate
/// from (but the same class of bug as) `crate::parse::MAX_SCAN_PARTS_DEPTH`:
/// that cap bounds how deep the *scanner* will parse a nested array index
/// into its own substitution components; this one bounds how deep the
/// *resolver* will walk back down that same shape of tree when substituting
/// it, since a `WordBody` can in principle reach this function from other
/// callers than `crate::parse::scan_parts` — no shared helper ties the two
/// recursions together, so each needs its own guard. Same
/// construct, same conservative value; see that constant's doc comment for
/// the full empirical crash-threshold measurements.
const MAX_RESOLVE_PARTS_DEPTH: RecursionLimit = RecursionLimit(64);

/// Which substitution kinds are active (mirrors `subst`'s `-no*` options).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubstFlags {
    /// `$var` / `${var}` / `$arr(i)` (disabled by `-novariables`).
    pub vars: bool,
    /// `[cmd]` (disabled by `-nocommands`).
    pub cmds: bool,
    /// `\x` escapes (disabled by `-nobackslashes`).
    pub backslashes: bool,
}

impl Default for SubstFlags {
    /// All substitutions active — bare/quoted word context, and plain `subst`.
    fn default() -> Self {
        SubstFlags {
            vars: true,
            cmds: true,
            backslashes: true,
        }
    }
}

/// Scan `src` into substitution components per `flags`, without evaluating.
/// `config` is the emulated release's resolved grammar — its backslash rules
/// and its `${…}` close rule both differ by release, so `subst` must read
/// the template the way that release's parser would.
pub fn scan(src: &[u8], flags: SubstFlags, config: LexerConfig) -> WordBody<'_> {
    tcl_lexer::word_parts::decompose(src, scan_flags(flags), config)
}

/// The command 8.4 evaluates to find the end of a `[…]` that has none, and
/// logs.
pub struct EvaluatedFault {
    /// Its own parse error; `None` where it only lacks the `]`, and its trace
    /// starts with the result so far.
    pub message: Option<&'static str>,
    pub command: Vec<u8>,
}

/// [`scan`] for the `subst` command: where a `[…]` has a parse fault, the
/// commands before it still run, and nothing after it is read.
pub fn scan_template(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
    version: TclVersion,
) -> (WordBody<'_>, Option<EvaluatedFault>) {
    let mut body = scan(src, flags, config);
    let WordBody::Parts(parts) = &mut body else {
        return (body, None);
    };
    let Some((index, message)) = parts
        .iter()
        .enumerate()
        .find_map(|(index, part)| Some((index, part_fault(part, config)?)))
    else {
        return (body, None);
    };
    let at = tcl_lexer::word_parts::decompose_spanned(src, scan_flags(flags), config)
        .get(index)
        .map_or(src.len(), |part| part.start);
    let Some(inner) = src[at..].strip_prefix(b"[") else {
        return (body, None);
    };
    let split = match &parts[index] {
        WordPart::Command(script) => *script,
        _ => inner,
    };
    let split = std::str::from_utf8(split).unwrap_or_default();
    let split = tcl_lexer::split_at_fault(split, config);
    let evaluated = EvaluatedFault {
        message: split.fault,
        command: inner[split.runs.len()..].trim_ascii_start().to_vec(),
    };
    parts.truncate(index);
    parts.push(WordPart::Command(split.runs.as_bytes()));
    parts.push(WordPart::ParseError(tcl_cmd_core::subst::bracket_fault(
        version, message,
    )));
    (body, Some(evaluated))
}

/// The parse error of a part of a template. The commands of a `[…]` that is
/// closed fail only after a quoted or braced word.
fn part_fault(part: &WordPart<'_>, config: LexerConfig) -> Option<&'static str> {
    match part {
        WordPart::ParseError(message) => Some(message),
        WordPart::Command(script) if script.iter().any(|byte| matches!(byte, b'"' | b'}')) => {
            let script = std::str::from_utf8(script).ok()?;
            tcl_lexer::first_parse_cut(script, config).map(|cut| cut.message)
        }
        _ => None,
    }
}

fn scan_flags(flags: SubstFlags) -> tcl_lexer::word_parts::SubstFlags {
    tcl_lexer::word_parts::SubstFlags {
        vars: flags.vars,
        cmds: flags.cmds,
        backslashes: flags.backslashes,
        // Source `subst` reads every `$name` spelling C does, and an
        // unclosed `[` keeps C's parse error.
        bare_var_refs: true,
        tcl_values: true,
        ..tcl_lexer::word_parts::SubstFlags::default()
    }
}

/// Resolve a scanned [`WordBody`] to bytes. Literals are copied and backslashes
/// decoded here; `var` resolves a variable reference (name + optional resolved
/// index), `cmd` resolves a command substitution (the inner script). Either
/// returning `None` contributes nothing (an unset var / empty
/// result appends nothing) — error propagation is layered on with the eval loop.
pub fn resolve_with<V, C>(body: &WordBody, var: &V, cmd: &C) -> Vec<u8>
where
    V: Fn(&[u8], Option<&[u8]>) -> Option<Vec<u8>>,
    C: Fn(&[u8]) -> Option<Vec<u8>>,
{
    match body {
        WordBody::Literal(b) => b.to_vec(),
        WordBody::Parts(parts) => resolve_parts(parts, var, cmd, 0),
    }
}

/// [`resolve_with`]'s worker, threading the `$name(index)` nesting `depth`
/// through the self-recursive index-resolution call — see
/// [`MAX_RESOLVE_PARTS_DEPTH`]. Past the cap, a nested `$name(index)` is
/// resolved as if it had no index at all (`var` is called with `None`
/// instead of recursively resolving the index's own components) rather than
/// recursing further — a bounded, defined fallback instead of an uncatchable
/// native-stack overflow.
fn resolve_parts<V, C>(parts: &[WordPart], var: &V, cmd: &C, depth: u32) -> Vec<u8>
where
    V: Fn(&[u8], Option<&[u8]>) -> Option<Vec<u8>>,
    C: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let past_cap = MAX_RESOLVE_PARTS_DEPTH.exceeded(depth);
    let mut out = Vec::new();
    for part in parts {
        match part {
            WordPart::Text(b) => out.extend_from_slice(b),
            WordPart::Variable(v) => {
                let index = if past_cap {
                    None
                } else {
                    v.index
                        .as_ref()
                        .map(|p| resolve_parts(p, var, cmd, depth + 1))
                };
                if let Some(val) = var(v.name, index.as_deref()) {
                    out.extend_from_slice(&val);
                }
            }
            WordPart::Command(script) => {
                if let Some(val) = cmd(script) {
                    out.extend_from_slice(&val);
                }
            }
            // This layer is deliberately error-free (see `resolve_with`): an
            // unresolved var contributes nothing, and so does a parse error.
            // The eval loop — `Interp::resolve_subst_parts` / `substitute_word`
            // — is where it becomes C's raised error.
            WordPart::ParseError(_) => {}
        }
    }
    out
}

/// `subst` with only backslashes active (`-novariables -nocommands`): `$` and
/// `[` are literal, `\x` decodes. Equivalent to decoding the whole span via the
/// shared [`tcl_syntax::backslash`] decoder under the emulated release's escape
/// grammar.
pub fn backslashes_only(src: &[u8], escapes: EscapeSyntax) -> Vec<u8> {
    tcl_syntax::backslash::decode_bytes_in(src, escapes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::VarRef;

    // A mock variable table + command evaluator for the resolve tests.
    fn var(name: &[u8], index: Option<&[u8]>) -> Option<Vec<u8>> {
        match (name, index) {
            (b"x", None) => Some(b"42".to_vec()),
            (b"greeting", None) => Some(b"hi".to_vec()),
            (b"arr", Some(b"k")) => Some(b"val".to_vec()),
            (b"arr", Some(b"42")) => Some(b"indexed-by-x".to_vec()),
            // Self-referential index chaining, for the moderate-depth
            // `resolve_parts` regression test below: `$arr(k)` -> "val", so
            // `$arr($arr(k))` -> `$arr(val)` -> "nested-val".
            (b"arr", Some(b"val")) => Some(b"nested-val".to_vec()),
            _ => None,
        }
    }
    fn cmd(script: &[u8]) -> Option<Vec<u8>> {
        // Pretend `[upper hi]` evaluates to `HI`; everything else echoes.
        if script == b"upper hi" {
            Some(b"HI".to_vec())
        } else {
            Some(script.to_vec())
        }
    }

    fn subst(src: &[u8]) -> Vec<u8> {
        subst_in(src, EscapeSyntax::default())
    }

    /// [`subst`] under an explicit release grammar.
    fn subst_in(src: &[u8], escapes: EscapeSyntax) -> Vec<u8> {
        let config = LexerConfig {
            escapes,
            ..LexerConfig::default()
        };
        resolve_with(&scan(src, SubstFlags::default(), config), &var, &cmd)
    }

    /// The `${…}` close rule moves with the release.
    ///
    /// `Tcl_ParseVarName` ends the brace form at the **first** literal `}` in
    /// 8.4–8.6 (`tclParse.c(8.6.16):1398`) but counts nested `{…}` and skips
    /// `\X` pairs from 9.0 (`tclParse.c(9.0.4):1315`). `subst` reads its
    /// template with the parser of the release it emulates, so
    /// `subst {${a{b}c}}` names `a{b` under 8.x and `a{b}c` under 9.x.
    /// Scanning to the first `}` regardless of the pinned release would miss
    /// that difference.
    #[test]
    fn braced_var_close_rule_follows_the_emulated_release() {
        let nine = LexerConfig {
            braced_var: tcl_lexer::BracedVarStyle::Tcl9Nesting,
            ..LexerConfig::default()
        };
        let eight = LexerConfig {
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            ..LexerConfig::default()
        };
        // `var` below answers for the name it is handed, so assert on the name
        // each rule extracts rather than on a value.
        let name_of = |src: &[u8], config: LexerConfig| -> Vec<u8> {
            let body = scan(src, SubstFlags::default(), config);
            let seen = std::cell::RefCell::new(Vec::new());
            let capture = |name: &[u8], _idx: Option<&[u8]>| -> Option<Vec<u8>> {
                seen.borrow_mut().extend_from_slice(name);
                Some(Vec::new())
            };
            let _ = resolve_with(&body, &capture, &cmd);
            seen.into_inner()
        };
        // 9.x balances the inner braces; 8.x stops at the first `}` and leaves
        // `c}` as ordinary text.
        assert_eq!(name_of(b"${a{b}c}", nine), b"a{b}c");
        assert_eq!(name_of(b"${a{b}c}", eight), b"a{b");
        assert_eq!(
            resolve_with(&scan(b"${a{b}c}", SubstFlags::default(), eight), &var, &cmd),
            b"c}",
            "8.x leaves the text past the first close-brace in the template"
        );
        // The escaped-brace half of the same rule.
        assert_eq!(name_of(b"${a\\}b}", nine), b"a\\}b");
        assert_eq!(name_of(b"${a\\}b}", eight), b"a\\");

        // An unterminated `${` is NOT a name that runs to end-of-input — it is
        // C's `missing close-brace for variable name`, on both releases. The
        // scanner emits a `ParseError` part and no variable at all, so no name
        // reaches the resolver.
        fn parts_of(src: &[u8], config: LexerConfig) -> Vec<WordPart<'_>> {
            match scan(src, SubstFlags::default(), config) {
                WordBody::Parts(p) => p,
                WordBody::Literal(_) => panic!("expected parts"),
            }
        }
        let err_part = WordPart::ParseError(tcl_lexer::MISSING_CLOSE_BRACE_FOR_VAR);
        for style in [nine, eight] {
            assert_eq!(name_of(b"${abc", style), b"");
            assert_eq!(parts_of(b"${abc", style), vec![err_part.clone()]);
            assert_eq!(parts_of(b"${a{b", style), vec![err_part.clone()]);
        }
        // The nesting rule widens "unterminated": 8.x closes these, 9.x does
        // not. Matches real tclsh — 8.6.16 reads the names `a{b` / `a\`, while
        // 9.0.4 raises on both.
        assert_eq!(parts_of(b"${a{b}", nine), vec![err_part.clone()]);
        assert_eq!(name_of(b"${a{b}", eight), b"a{b");
        assert_eq!(parts_of(b"${a\\}", nine), vec![err_part.clone()]);
        assert_eq!(name_of(b"${a\\}", eight), b"a\\");
    }

    #[test]
    fn literal_passthrough() {
        assert_eq!(subst(b"plain text"), b"plain text");
    }

    #[test]
    fn variable_simple_and_braced() {
        assert_eq!(subst(b"$x"), b"42");
        assert_eq!(subst(b"a${greeting}b"), b"ahib");
        assert_eq!(subst(b"$greeting $x"), b"hi 42");
    }

    #[test]
    fn array_index_is_itself_substituted() {
        assert_eq!(subst(b"$arr(k)"), b"val");
        // index `$x` → "42" → arr(42)
        assert_eq!(subst(b"$arr($x)"), b"indexed-by-x");
    }

    /// A moderately nested array index — `$arr($arr(k))`, two levels of
    /// self-referential index resolution via the normal `scan` ->
    /// `resolve_with` pipeline — well under `MAX_RESOLVE_PARTS_DEPTH` (64).
    /// The safety net must not alter this at all: `$arr(k)` resolves to
    /// "val" first, so the outer becomes `$arr(val)` -> "nested-val", with no
    /// trailing text: `scan_parts`'s `)`-terminator search skips the nested
    /// `$name(…)`'s own parens (see `parse::tests::
    /// moderately_nested_array_index_still_scans_fully`), which is the C Tcl
    /// reading — `subst {$arr($arr(k))}` yields `nested-val` under `tclsh9.0`.
    #[test]
    fn moderately_nested_array_index_resolves_correctly() {
        assert_eq!(subst(b"$arr($arr(k))"), b"nested-val");
    }

    /// Regression coverage for the native-stack recursion hazard
    /// `MAX_RESOLVE_PARTS_DEPTH` guards against: `resolve_parts` recurses
    /// once per `$name(index)` nesting level while resolving a
    /// `WordPart::Variable`'s own `index` components. In the
    /// live pipeline this tree comes from `crate::parse::scan_parts`, which
    /// `MAX_SCAN_PARTS_DEPTH` (64) bounds — bounding what
    /// `resolve_with` receives via the normal `scan` -> `resolve_with` path —
    /// but `resolve_parts` has no shared helper with `scan_parts` (see
    /// `MAX_RESOLVE_PARTS_DEPTH`'s doc comment) and `resolve_with` is public
    /// API surface in its own right, reachable from any `WordBody` a caller
    /// builds. This test builds a `WordPart` tree directly — bypassing
    /// `scan_parts` entirely — to exercise `resolve_parts`'s own cap in
    /// isolation. 5000 levels is comfortably past `MAX_RESOLVE_PARTS_DEPTH`
    /// (64) and the same order of magnitude past the crash depths this class
    /// of unguarded recursion hits elsewhere in this crate (SIGABRT between
    /// depth 100-150 on a 256 KiB stack, still crashing at depth 2000 on a 1
    /// MiB stack); the assertion is that resolution returns at all, not what
    /// it returns.
    #[test]
    fn deeply_nested_array_index_survives_resolve_parts() {
        const DEPTH: usize = 5000;
        // $v($v($v(...($v)))) — built directly as a `WordPart` tree (every
        // level reuses the same borrowed name; only the nesting depth
        // matters for this test).
        let mut index: Option<Vec<WordPart>> = None;
        for _ in 0..DEPTH {
            index = Some(vec![WordPart::Variable(VarRef { name: b"v", index })]);
        }
        let body = WordBody::Parts(index.expect("DEPTH > 0"));
        let _ = resolve_with(&body, &var, &cmd);
    }

    #[test]
    fn command_substitution() {
        assert_eq!(subst(b"[upper hi] there"), b"HI there");
        // nested brackets stay together
        assert_eq!(subst(b"[a [b] c]"), b"a [b] c");
    }

    #[test]
    fn backslash_decoding() {
        assert_eq!(subst(b"a\\tb"), b"a\tb");
        assert_eq!(subst(b"\\x41\\x42"), b"AB");
        // `\$` is a literal dollar (unknown escape → byte verbatim)
        assert_eq!(subst(b"\\$x"), b"$x");
    }

    #[test]
    fn dollar_not_a_name_is_literal() {
        // `$` not followed by a name char / `{` is a literal `$` (tclParse.c).
        assert_eq!(subst(b"$ x"), b"$ x");
        assert_eq!(subst(b"price$"), b"price$");
        assert_eq!(subst(b"a$%b"), b"a$%b");
    }

    /// `subst` decodes under the emulated release's escape grammar — visible
    /// via `--tcl-version 8.4`.
    #[test]
    fn subst_backslashes_follow_the_release() {
        assert_eq!(subst_in(b"\\x4142", EscapeSyntax::Tcl84), b"B");
        assert_eq!(subst_in(b"\\x4142", EscapeSyntax::Tcl86), b"A42");
        assert_eq!(subst_in(b"\\x4142", EscapeSyntax::Tcl90), b"A42");
        assert_eq!(subst_in(b"\\U0001F600", EscapeSyntax::Tcl84), b"U0001F600");
        assert_eq!(
            subst_in(b"\\U0001F600", EscapeSyntax::Tcl90),
            "\u{1F600}".as_bytes()
        );
        // Octal's third digit is guarded from 8.6: `\400` is one NUL before,
        // `\40` plus a literal `0` after.
        assert_eq!(subst_in(b"\\400", EscapeSyntax::Tcl84), b"\0");
        assert_eq!(subst_in(b"\\400", EscapeSyntax::Tcl90), b" 0");
        // `-novariables -nocommands` takes the same axis.
        assert_eq!(backslashes_only(b"\\x4142", EscapeSyntax::Tcl84), b"B");
        assert_eq!(backslashes_only(b"\\x4142", EscapeSyntax::Tcl90), b"A42");
    }

    #[test]
    fn flags_disable_kinds() {
        // -novariables: `$x` stays literal, `\t` still decodes.
        let f = SubstFlags {
            vars: false,
            cmds: true,
            backslashes: true,
        };
        assert_eq!(
            resolve_with(&scan(b"$x\\t", f, LexerConfig::default()), &var, &cmd),
            b"$x\t"
        );
        // backslashes_only: `$`/`[` literal, `\n` decodes.
        assert_eq!(
            backslashes_only(b"$x[y]\\n", EscapeSyntax::default()),
            b"$x[y]\n"
        );
    }
}
