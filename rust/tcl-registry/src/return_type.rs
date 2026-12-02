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

//! Per-call return typing — the algorithms behind [`ReturnTypeHookId`].
//!
//! [`CommandSpec::return_type`] is one fact per command. A handful of core
//! commands hand back a different *kind* of value depending on how they were
//! called, and the spec names the algorithm for those with a
//! [`ReturnTypeHookId`]; this module keeps the algorithms themselves, the way
//! the compiler keeps the lowering and analyser hook implementations.
//!
//! They live in the registry rather than the compiler because a consumer
//! inside the registry needs them: [`crate::taint::is_sanitiser`] asks whether
//! a call's result is a fixed numeric type, which is the same question.
//! Keeping one implementation is the point —
//! [`CommandSpec::return_type_for_call`] is the single entry point for "what
//! does this call return", so SSA type propagation, the taint sanitiser test
//! and the shimmer byte-array check cannot disagree about a per-form result.
//!
//! Every algorithm may answer `None`, meaning the result's intrep is unknown
//! for that call, and every consumer already handles that. A confidently wrong
//! type is the hazard this guards against, so an algorithm names a type only where the
//! intrep is *guaranteed*. Three things make it not guaranteed:
//!
//! * **The value is the caller's.** `lsearch -inline` hands back an element
//!   lifted out of the source list, whose intrep is whatever was put there.
//! * **The empty result is a pure string.** Several list-returning forms only
//!   build a list object when they find something: verified with
//!   `tcl::unsupported::representation` on tclsh 9.0.4,
//!   `regexp -inline z a`, `lsearch -all {a b} z`, `scan "" {%d %d}` and
//!   `pid` on a non-pipeline channel are each a *pure string*, while their
//!   matching counterparts are lists. Typing those `List` would both hide a
//!   real string→list conversion and invent list→string ones. (`regexp
//!   -about` and `lsearch -subindices` *are* guaranteed — `-about` never
//!   matches at all, and `-subindices` answers `-1 0` rather than a bare
//!   `-1`.)
//! * **A switch could be hiding in a substitution.** See
//!   [`switches_are_certain`].
//!
//! One thing this layer cannot see is `{*}` expansion: the lexer strips the
//! prefix, so `regexp {*}$opts $s` arrives as `["$opts", "$s"]`. The dynamic
//! word still trips [`switches_are_certain`], so such a call answers
//! "unknown" — but by that route rather than by recognising the expansion.

use crate::hooks::ReturnTypeHookId;
use crate::spec::CommandSpec;
use crate::types::TclType;

/// The type `[<spec's command> args…]` produces, for a spec carrying `hook`.
///
/// `args` excludes the command name. The `match` is exhaustive, so adding a
/// [`ReturnTypeHookId`] variant requires a corresponding arm here.
#[must_use]
pub(crate) fn resolve(
    hook: ReturnTypeHookId,
    spec: &CommandSpec,
    args: &[&str],
) -> Option<TclType> {
    match hook {
        ReturnTypeHookId::Regexp => regexp(spec, args),
        ReturnTypeHookId::Lsearch => lsearch(spec, args),
        ReturnTypeHookId::Regsub => regsub(spec, args),
        ReturnTypeHookId::Scan => scan(spec, args),
        ReturnTypeHookId::Pid => pid(spec, args),
    }
}

/// Project result representation from exact retained slots, without inventing
/// strings for dynamic operands. The option owner decides where literal
/// switches stop; positional values need not be known to select a result kind.
pub(crate) fn resolve_arguments(
    hook: ReturnTypeHookId,
    args: crate::InvocationArguments<'_>,
    options: crate::resolved_invocation::InvocationOptions<'_, '_>,
) -> Option<TclType> {
    let count = args.exact_argv_len()?;
    let available = options.available().cloned().collect::<Vec<_>>();
    let prefix = (0..count)
        .map_while(|index| args.literal_at(index))
        .collect::<Vec<_>>();
    let option_end = count
        .saturating_sub(options.reserved_trailing_words)
        .min(prefix.len());
    let scanned = crate::spec::leading_option_word_count_with(
        &available,
        &prefix[..option_end],
        options.prefix_matching,
    );
    if scanned > prefix.len() {
        return None;
    }
    let mut selected = Vec::new();
    let mut index = 0;
    let mut terminated = false;
    while index < scanned {
        if prefix[index] == "--" {
            terminated = true;
            break;
        }
        let option = crate::spec::resolve_option_prefix_with(
            &available,
            prefix[index],
            options.prefix_matching,
        )?;
        selected.push(option.name);
        index += 1 + option.value_word_count_for_arguments(args, index)?;
    }
    if !terminated
        && scanned < option_end
        && prefix[scanned].starts_with('-')
        && prefix[scanned].len() > 1
    {
        return None;
    }
    let closed_options = scanned < prefix.len()
        || terminated
        || scanned == count.saturating_sub(options.reserved_trailing_words);
    match hook {
        ReturnTypeHookId::Regexp => regexp_selected_type(&selected, closed_options),
        ReturnTypeHookId::Lsearch => lsearch_selected_type(&selected, closed_options),
        ReturnTypeHookId::Regsub if closed_options => match count.checked_sub(scanned)? {
            3 => Some(TclType::String),
            4 => Some(TclType::Int),
            _ => None,
        },
        ReturnTypeHookId::Scan => (count > 2).then_some(TclType::Int),
        ReturnTypeHookId::Pid => (count == 0).then_some(TclType::Int),
        ReturnTypeHookId::Regsub => None,
    }
}

/// `regexp ?switches? exp string ?matchVar ...?`.
///
/// `-about` skips matching entirely and always returns the two-element
/// `{subexpressionCount propertyList}` — a guaranteed list.
///
/// `-inline` returns the matched substrings, which is a list *when something
/// matched*: `regexp -inline z a` is a pure string on tclsh 9.0.4. So the
/// answer is "not the int a bare `regexp` returns", without claiming a
/// list intrep that only a match produces.
///
/// Everything else is the 0/1 flag, or the count under `-all`.
fn regexp(spec: &CommandSpec, args: &[&str]) -> Option<TclType> {
    regexp_selected_type(
        &spec.leading_switch_names(args),
        switches_are_certain(spec, args),
    )
}

fn regexp_selected_type(switches: &[&str], certain: bool) -> Option<TclType> {
    if switches.contains(&"-about") {
        return Some(TclType::List);
    }
    if switches.contains(&"-inline") {
        return None;
    }
    certain.then_some(TclType::Int)
}

/// `lsearch ?options? list pattern`.
///
/// Order matters here in a way no switch/type table captures, which is why
/// this is a program:
///
/// * `-all` and `-inline` both leave the result untypeable, for different
///   reasons — `-all` builds a list only when it matches (`lsearch -all {a b}
///   z` is a pure string), and `-inline` hands back an element whose intrep is
///   the caller's. Both dominate, so they are tested first.
/// * `-inline` in particular beats `-subindices`, which only reshapes an
///   *index* result: `lsearch -inline -index 0 -subindices {{a} {b}} b` is
///   `b` on tclsh 9.0.4, the element, not a path.
/// * `-subindices` (legal only beside `-index`) is therefore reached only for
///   a plain index result, and turns it into the full index path. Unlike the
///   others it *is* guaranteed a list: the no-match answer is `-1 0`, not a
///   bare `-1`.
fn lsearch(spec: &CommandSpec, args: &[&str]) -> Option<TclType> {
    lsearch_selected_type(
        &spec.leading_switch_names(args),
        switches_are_certain(spec, args),
    )
}

fn lsearch_selected_type(switches: &[&str], certain: bool) -> Option<TclType> {
    if switches.contains(&"-all") || switches.contains(&"-inline") {
        return None;
    }
    if switches.contains(&"-subindices") {
        return Some(TclType::List);
    }
    certain.then_some(TclType::Int)
}

/// `regsub ?switches? exp string subSpec ?varName?`.
///
/// Three positionals is the `varName`-omitted form, which returns the
/// substituted string; four is the counting form. True in every release 8.4
/// through 9.1 — `Tcl_RegsubObjCmd`: "no varname supplied, so just return the
/// modified string".
fn regsub(spec: &CommandSpec, args: &[&str]) -> Option<TclType> {
    if !switches_are_certain(spec, args) {
        return None;
    }
    match spec.positional_word_count(args) {
        3 => Some(TclType::String),
        4 => Some(TclType::Int),
        // Any other count is an arity error, which is a diagnostic's job to
        // report and not a shape this can name a type for.
        _ => None,
    }
}

/// `scan string format ?varName ...?`.
///
/// Two positionals is the inline form: no variables to write, so the
/// converted values come back as a list — but only once something converts.
/// `scan "" {%d %d}` is a pure string on tclsh 9.0.4, so the inline form is
/// "not the conversion count", not a guaranteed list. With variables the
/// result really is the count.
fn scan(spec: &CommandSpec, args: &[&str]) -> Option<TclType> {
    match spec.positional_word_count(args) {
        n if n > 2 => Some(TclType::Int),
        _ => None,
    }
}

/// `pid ?fileId?`.
///
/// Bare `pid` is this process's id, an int. The `fileId` form yields the
/// pipeline's process ids as a list — except on a channel that is not a
/// pipeline, where tclsh 9.0.4 answers a pure string, so that form is not a
/// guaranteed list.
fn pid(spec: &CommandSpec, args: &[&str]) -> Option<TclType> {
    match spec.positional_word_count(args) {
        0 => Some(TclType::Int),
        _ => None,
    }
}

/// Whether the switch run this call shows us is the switch run Tcl will see.
///
/// Tcl parses options after substitution, so a word that arrives as `$mode`
/// can be `-inline` at run time: `set mode -inline; regexp $mode {.+} $x`
/// really does return the matched substrings. Reading the visible words alone
/// would type that call `Int` and let `is_sanitiser` launder attacker-derived
/// text — a mistake reached through substitution.
///
/// A `--` in the consumed run settles it: everything after is positional
/// whatever it looks like, which is exactly why W304 tells authors to write
/// one. Otherwise the word the scan stopped on is the risk, and only when it
/// is dynamic; a literal there is a positional and always was.
///
/// A switch we *did* resolve stays authoritative regardless, since
/// substitution can add words but never remove them, so each algorithm
/// consults this only after failing to find its own.
fn switches_are_certain(spec: &CommandSpec, args: &[&str]) -> bool {
    let scanned = spec.switch_word_count(args);
    if args[..scanned].contains(&"--") {
        return true;
    }
    args.get(scanned).is_none_or(|word| !is_dynamic(word))
}

/// Whether *word* gets its value at run time, so its spelling is not known
/// here. Covers `$var`, `[cmd]`, and a `{*}`-expanded word (whose `{*}` prefix
/// the lexer has already stripped, leaving the substitution behind).
fn is_dynamic(word: &str) -> bool {
    word.contains('$') || word.contains('[')
}
