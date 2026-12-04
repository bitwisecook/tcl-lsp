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

//! The completions a command raises
//! (`docs/design/compiler/value-transfers.md` § *`catch`, `try`, and
//! completion*): `error`'s `TCL_ERROR`, the codes of `return`, `break` and
//! `continue`, the protocols by which a body's completion becomes its
//! command's, and the handler chain of `try`, whose facts every consumer of
//! the handler list reads from [`HandlerChain`].

use tcl_dialect::{DialectProfile, TclVersion};
use tcl_syntax::number::{Number, NumberSyntax, Numbers};
use tcl_syntax::word_rules::WordValueRules;

use crate::completion::{CompletionCode, completion_code_selector};
use crate::invocation_words::{InvocationArguments, InvocationWord};

use super::answers::HandlerMatch;

/// The revision of the registry-owned completion evaluators.

/// One value read by the return-options decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnWord<'w> {
    /// An exact logical value.
    Text(&'w str),
    /// Exact counted bytes, which expose ASCII option syntax only. Opaque
    /// non-ASCII bytes retain an unknown value rather than a text projection.
    Bytes(&'w [u8]),
    /// A computed value whose nonempty prefix cannot begin with `-`.
    NotAnOption,
    /// A computed value with no selected option syntax.
    Unknown,
}

/// Why the return-options decoder cannot determine a completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnUnknown {
    /// A word whose value the selected grammar reads is not exact.
    Word,
    /// An options dictionary lacks exact contents.
    Options,
    /// An engine, release, numeric width or source/compiler distinction remains.
    Release,
}

/// The admitted facet of a return invocation, independently of its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnInvocationFacet {
    /// Original-source advice without a selected native compiler artifact.
    /// A source/worker disagreement remains unknown.
    OriginalSource,
    /// Already evaluated argv consumed by the selected original worker.
    /// This facet does not itself establish that worker's availability.
    EvaluatedArguments,
}

/// The completion carried by accepted return options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnCompletion {
    /// Eventual code. C Tcl normalises `return` to `ok` one level further out;
    /// Jim retains code two and the supplied level.
    pub code: CompletionCode,
    /// Pending unwind count. Wider Jim levels remain unresolved because this
    /// public representation does not carry Jim's signed-wide catch field.
    pub level: u32,
    /// Original argv ordinal of the result, or no result word.
    pub result: Option<usize>,
    /// Original argv ordinal of the selected direct `-errorcode` value.
    pub error_code: Option<usize>,
    /// Exact selected `-errorcode` from an options dictionary. A nested member
    /// is a value, not an invented original argv ordinal.
    pub merged_error_code: Option<String>,
}

impl ReturnCompletion {
    /// Immediate completion, before a procedure consumes any unwind level.
    #[must_use]
    pub fn own_code(&self) -> CompletionCode {
        if self.level == 0 {
            self.code
        } else {
            CompletionCode::Return
        }
    }
}

/// A selected return grammar's completion or explicit unresolved premise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnDecoding {
    /// The selected grammar accepts these values.
    Completes(ReturnCompletion),
    /// The selected grammar rejects a known option or value.
    Rejects,
    /// A required value, grammar or invocation facet is unavailable.
    Unknown(ReturnUnknown),
}

#[derive(Debug, Clone, Copy)]
struct ReturnTarget {
    grammar: crate::completion_route::ReturnInvocationGrammar,
    numbers: Numbers,
    release: Option<TclVersion>,
    facet: ReturnInvocationFacet,
}

impl ReturnTarget {
    fn for_profile(profile: Option<&DialectProfile>) -> Self {
        let dialect = profile.map(tcl_native_model::InvocationDialect::of_profile);
        Self {
            grammar: dialect.map_or(
                crate::completion_route::ReturnInvocationGrammar::Unknown,
                crate::completion_route::ReturnInvocationGrammar::for_dialect,
            ),
            numbers: dialect.map_or(Numbers::Unknown, |dialect| Numbers::Target(dialect.numbers)),
            release: dialect.and_then(|dialect| dialect.tcl_version),
            facet: ReturnInvocationFacet::OriginalSource,
        }
    }

    fn option_name(self, text: &str) -> &str {
        if self.grammar == crate::completion_route::ReturnInvocationGrammar::Jim {
            text.split_once('\0').map_or(text, |(prefix, _)| prefix)
        } else {
            text
        }
    }
}

/// Explicit standalone original-source advice under the supplied profile.
/// The last odd word is the result even when it resembles an option. Actual
/// retained invocations use [`decode_return_words_in`] with their real facet.
#[must_use]
pub fn decode_return<'w>(
    profile: Option<&'static DialectProfile>,
    count: usize,
    word: impl Fn(usize) -> ReturnWord<'w>,
) -> ReturnDecoding {
    decode_return_in(ReturnTarget::for_profile(profile), count, &word)
}

/// The decoding of `count` return words under an analysis context: its
/// profile selects the grammar and release, and with a profile its numeral
/// grammar reads the `-code` and `-level` words.
#[must_use]
pub fn decode_return_in_context<'w>(
    context: &super::context::AnalysisContext,
    count: usize,
    word: impl Fn(usize) -> ReturnWord<'w>,
) -> ReturnDecoding {
    let mut target = ReturnTarget::for_profile(context.profile);
    if context.profile.is_some() {
        target.numbers = Numbers::Target(context.grammar.numbers);
    }
    decode_return_in(target, count, &word)
}

/// Standalone source-word adapter. An actual retained dialect is consumed
/// directly; the profile is only this explicit compatibility entry's input.
#[must_use]
pub fn decode_return_words(
    profile: Option<&'static DialectProfile>,
    args: InvocationArguments<'_>,
) -> ReturnDecoding {
    let mut target = ReturnTarget::for_profile(profile);
    if let Some(dialect) = args.dialect() {
        target.grammar = crate::completion_route::ReturnInvocationGrammar::for_dialect(dialect);
        target.numbers = Numbers::Target(dialect.numbers);
        target.release = dialect.tcl_version;
    }
    decode_argument_words(target, args)
}

/// Decode the selected original grammar, numeric policy, actual release and
/// invocation facet. Source advice cannot establish a worker, compiler entry,
/// result object or frame. Expansion and opaque operand syntax stay unknown.
#[must_use]
pub fn decode_return_words_in(
    grammar: crate::completion_route::ReturnInvocationGrammar,
    numbers: Numbers,
    args: InvocationArguments<'_>,
    facet: ReturnInvocationFacet,
) -> ReturnDecoding {
    decode_argument_words(
        ReturnTarget {
            grammar,
            numbers,
            release: args.dialect().and_then(|dialect| dialect.tcl_version),
            facet,
        },
        args,
    )
}

fn decode_argument_words(target: ReturnTarget, args: InvocationArguments<'_>) -> ReturnDecoding {
    let Some(count) = args.exact_argv_len() else {
        return ReturnDecoding::Unknown(ReturnUnknown::Word);
    };
    decode_return_in(target, count, &|at| match args.get(at) {
        Some(InvocationWord::Literal(text))
            if args.is_source_aware() || !tcl_syntax::naming::is_dynamic_word(text) =>
        {
            ReturnWord::Text(text)
        }
        Some(InvocationWord::KnownBytes(bytes)) => ReturnWord::Bytes(bytes),
        Some(InvocationWord::DynamicNonOption) => ReturnWord::NotAnOption,
        _ => ReturnWord::Unknown,
    })
}

fn unanimous_return(answers: impl IntoIterator<Item = ReturnDecoding>) -> ReturnDecoding {
    let mut answers = answers.into_iter();
    let Some(first) = answers.next() else {
        return ReturnDecoding::Unknown(ReturnUnknown::Release);
    };
    if answers.all(|answer| answer == first) {
        first
    } else {
        ReturnDecoding::Unknown(ReturnUnknown::Release)
    }
}

fn decode_return_in<'w>(
    target: ReturnTarget,
    count: usize,
    word: &impl Fn(usize) -> ReturnWord<'w>,
) -> ReturnDecoding {
    use crate::completion_route::ReturnInvocationGrammar as Grammar;
    if target.grammar == Grammar::Unknown {
        return unanimous_return(
            [Grammar::LegacyTcl, Grammar::OptionsTcl, Grammar::Jim]
                .map(|grammar| decode_return_in(ReturnTarget { grammar, ..target }, count, word)),
        );
    }
    if target.grammar == Grammar::OptionsTcl && target.release.is_none() {
        return unanimous_return([TclVersion::V8_5, TclVersion::V8_6, TclVersion::V9_0].map(
            |release| {
                decode_return_in(
                    ReturnTarget {
                        release: Some(release),
                        ..target
                    },
                    count,
                    word,
                )
            },
        ));
    }
    if target.grammar == Grammar::OptionsTcl
        && target.release == Some(TclVersion::V8_5)
        && target.facet == ReturnInvocationFacet::OriginalSource
    {
        // Native source379/380 and worker383 measure different nested-option
        // readings in C85. No selected compiler artifact is present here.
        return unanimous_return(
            [false, true].map(|inline| decode_return_selected(target, count, word, inline)),
        );
    }
    decode_return_selected(
        target,
        count,
        word,
        target.release != Some(TclVersion::V8_5),
    )
}

#[derive(Debug, Clone)]
struct ReturnOption<'w> {
    value: Option<std::borrow::Cow<'w, str>>,
    ordinal: Option<usize>,
}

impl<'w> ReturnOption<'w> {
    fn from_word(value: ReturnWord<'w>, ordinal: usize) -> Self {
        Self {
            value: return_word_text(value).map(std::borrow::Cow::Borrowed),
            ordinal: Some(ordinal),
        }
    }

    fn text(&self) -> Result<&str, ReturnDecoding> {
        self.value
            .as_deref()
            .ok_or(ReturnDecoding::Unknown(ReturnUnknown::Word))
    }
}

fn return_word_text(word: ReturnWord<'_>) -> Option<&str> {
    match word {
        ReturnWord::Text(text) => Some(text),
        ReturnWord::Bytes(bytes) if bytes.is_ascii() => std::str::from_utf8(bytes).ok(),
        ReturnWord::Bytes(_) | ReturnWord::NotAnOption | ReturnWord::Unknown => None,
    }
}

#[derive(Debug, Default)]
struct ReturnOptions<'w> {
    code: Option<ReturnOption<'w>>,
    level: Option<ReturnOption<'w>>,
    error_code: Option<ReturnOption<'w>>,
    error_stack: Option<ReturnOption<'w>>,
}

impl<'w> ReturnOptions<'w> {
    fn select(&mut self, name: &str, value: ReturnOption<'w>) {
        match name {
            "-code" => self.code = Some(value),
            "-level" => self.level = Some(value),
            "-errorcode" => self.error_code = Some(value),
            "-errorstack" => self.error_stack = Some(value),
            _ => {}
        }
    }

    fn direct(
        &mut self,
        target: ReturnTarget,
        name: &str,
        value: ReturnOption<'w>,
    ) -> Result<(), ReturnDecoding> {
        use crate::completion_route::ReturnInvocationGrammar as Grammar;
        match name {
            "-code" => {
                read_return_code(value.text()?, target)?;
            }
            "-level" if target.grammar == Grammar::Jim => {
                read_return_level(value.text()?, target)?;
            }
            "-errorinfo" | "-errorcode" => {}
            _ => return Err(ReturnDecoding::Rejects),
        }
        self.select(name, value);
        Ok(())
    }

    fn finish(
        self,
        target: ReturnTarget,
        result: Option<usize>,
    ) -> Result<ReturnCompletion, ReturnDecoding> {
        use crate::completion_route::ReturnInvocationGrammar as Grammar;
        let mut code = self.code.as_ref().map_or(Ok(CompletionCode::Ok), |value| {
            read_return_code(value.text()?, target)
        })?;
        let mut level = self
            .level
            .as_ref()
            .map_or(Ok(1), |value| read_return_level(value.text()?, target))?;
        if target.grammar == Grammar::OptionsTcl {
            if let Some(value) = &self.error_code {
                validate_return_list(value.text()?, false)?;
            }
            if target
                .release
                .is_some_and(|release| release >= TclVersion::V8_6)
                && let Some(value) = &self.error_stack
            {
                validate_return_list(value.text()?, true)?;
            }
        }
        if code == CompletionCode::Return && target.grammar != Grammar::Jim {
            code = CompletionCode::Ok;
            if level == i32::MAX.unsigned_abs() {
                return Err(ReturnDecoding::Unknown(ReturnUnknown::Release));
            }
            level += 1;
        }
        let error_code = self.error_code.as_ref().and_then(|value| value.ordinal);
        let merged_error_code = self
            .error_code
            .filter(|value| value.ordinal.is_none())
            .and_then(|value| value.value.map(std::borrow::Cow::into_owned));
        Ok(ReturnCompletion {
            code,
            level,
            result,
            error_code,
            merged_error_code,
        })
    }
}

fn decode_return_selected<'w>(
    target: ReturnTarget,
    count: usize,
    word: &impl Fn(usize) -> ReturnWord<'w>,
    inline: bool,
) -> ReturnDecoding {
    use crate::completion_route::ReturnInvocationGrammar as Grammar;
    let result = (count % 2 == 1).then(|| count - 1);
    let mut options = ReturnOptions::default();
    for at in (0..count - count % 2).step_by(2) {
        let name_word = word(at);
        let Some(name) = return_word_text(name_word) else {
            if name_word == ReturnWord::NotAnOption {
                if target.grammar == Grammar::OptionsTcl {
                    continue;
                }
                return ReturnDecoding::Rejects;
            }
            return ReturnDecoding::Unknown(ReturnUnknown::Word);
        };
        let name = target.option_name(name);
        let value = ReturnOption::from_word(word(at + 1), at + 1);
        let selected = if target.grammar != Grammar::OptionsTcl {
            options.direct(target, name, value)
        } else if name == "-options" {
            merge_return_options(&mut options, value, inline)
        } else {
            options.select(name, value);
            Ok(())
        };
        if let Err(answer) = selected {
            return answer;
        }
    }
    options
        .finish(target, result)
        .map_or_else(|answer| answer, ReturnDecoding::Completes)
}

/// C85 expands the selected nested dictionary after merging its surrounding
/// entries. C86+ expands every nested list pair in place. The iterative stack
/// preserves that order without imposing a source-depth or host-stack limit.
fn merge_return_options<'w>(
    options: &mut ReturnOptions<'w>,
    value: ReturnOption<'w>,
    inline: bool,
) -> Result<(), ReturnDecoding> {
    let text = value
        .value
        .ok_or(ReturnDecoding::Unknown(ReturnUnknown::Options))?;
    let mut pending = vec![return_option_pairs(&text)?.into_iter()];
    let mut deferred: Vec<Option<String>> = Vec::new();
    while let Some(pairs) = pending.last_mut() {
        let Some((name, value)) = pairs.next() else {
            pending.pop();
            if !inline && let Some(value) = deferred.pop().flatten() {
                pending.push(return_option_pairs(&value)?.into_iter());
                deferred.push(None);
            }
            continue;
        };
        if name == "-options" {
            if inline {
                pending.push(return_option_pairs(&value)?.into_iter());
            } else if let Some(nested) = deferred.last_mut() {
                *nested = Some(value);
            } else {
                deferred.push(Some(value));
            }
        } else {
            options.select(
                &name,
                ReturnOption {
                    value: Some(std::borrow::Cow::Owned(value)),
                    ordinal: None,
                },
            );
        }
    }
    Ok(())
}

fn return_option_pairs(text: &str) -> Result<Vec<(String, String)>, ReturnDecoding> {
    let elements = WordValueRules::TCL
        .split_list(text)
        .map_err(|_| ReturnDecoding::Rejects)?;
    if elements.len() % 2 != 0 {
        return Err(ReturnDecoding::Rejects);
    }
    Ok(elements
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (key.to_string(), value.to_string()))
        .collect())
}

fn read_return_code(text: &str, target: ReturnTarget) -> Result<CompletionCode, ReturnDecoding> {
    use crate::completion::{CompletionCodeSelection, resolve_completion_code_selector};
    match resolve_completion_code_selector(
        target.option_name(text),
        target.numbers,
        target.grammar.completion_code_policy(target.release),
    ) {
        CompletionCodeSelection::Exact(code) => Ok(code),
        CompletionCodeSelection::Invalid => Err(ReturnDecoding::Rejects),
        CompletionCodeSelection::Unknown => Err(ReturnDecoding::Unknown(ReturnUnknown::Release)),
    }
}

fn read_return_level(text: &str, target: ReturnTarget) -> Result<u32, ReturnDecoding> {
    use crate::completion::CompletionCodePolicy as Policy;
    let text = target.option_name(text);
    let Some(value) = target.numbers.parse_wide(text) else {
        return Err(not_an_integer(text, target.numbers));
    };
    let policy = target.grammar.completion_code_policy(target.release);
    if policy == Policy::Jim {
        if value < 0 {
            return Err(ReturnDecoding::Rejects);
        }
        return u32::try_from(value)
            .ok()
            .filter(|level| *level <= i32::MAX.unsigned_abs())
            .ok_or(ReturnDecoding::Unknown(ReturnUnknown::Release));
    }
    let lower = match policy {
        Policy::Tcl8 => -i64::from(u32::MAX),
        Policy::Tcl9 | Policy::Unknown => i64::from(i32::MIN),
        Policy::Jim => unreachable!("Jim levels use their separate width contract"),
    };
    if value < lower || value > i64::from(u32::MAX) {
        return Err(
            if policy == Policy::Unknown && value >= -i64::from(u32::MAX) && value < lower {
                ReturnDecoding::Unknown(ReturnUnknown::Release)
            } else {
                ReturnDecoding::Rejects
            },
        );
    }
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::try_from(i32::from_le_bytes([a, b, c, d])).map_err(|_| ReturnDecoding::Rejects)
}

fn not_an_integer(text: &str, numbers: Numbers) -> ReturnDecoding {
    let integer = |syntax: NumberSyntax| {
        matches!(
            Numbers::Target(syntax).parse_whole(text),
            Some(Number::Int(_) | Number::Big { .. })
        )
    };
    if numbers.syntax().is_none() && NumberSyntax::any(integer) {
        ReturnDecoding::Unknown(ReturnUnknown::Release)
    } else {
        ReturnDecoding::Rejects
    }
}

fn validate_return_list(text: &str, even: bool) -> Result<(), ReturnDecoding> {
    match WordValueRules::TCL.split_list(text) {
        Ok(elements) if !even || elements.len() % 2 == 0 => Ok(()),
        _ => Err(ReturnDecoding::Rejects),
    }
}

/// One handler of a `try`, as [`HandlerChain`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandlerLink<'a> {
    /// How the handler's pattern word selects it.
    pub matches: HandlerMatch,
    /// The pattern word's value: the spelling of a completion code for a
    /// selection by code, unread for a selection by `-errorcode` prefix.
    pub selector: &'a str,
    /// Whether the handler's script is the fall-through marker, which runs
    /// the script of the next handler that has one.
    pub falls_through: bool,
}

/// A handler with its selector decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChainEntry {
    matches: HandlerMatch,
    code: Option<CompletionCode>,
    falls_through: bool,
}

/// The handlers of one `try`, in order, read the way `try` runs them: the
/// first handler whose selector matches the body's completion runs, a `-`
/// handler still selects its own code and runs the script of the next handler
/// that has one, and a `trap` selects only an error whose `-errorcode` starts
/// with its pattern. Every fact a consumer needs of the list — which handler
/// takes a completion, which can never run, which scripts a match may reach,
/// whether a handler selects a code — is answered here, so that the control
/// flow graph, the solvers and the optimiser read one answer
/// (`docs/design/compiler/value-transfers.md` § *`catch`, `try`, and
/// completion*).
///
/// Measured under 8.6, 9.0 and 9.1:
///
/// ```tcl
/// try {error boom} on error {} {A} on error {} {B}              ;# A
/// try {error boom} on error {} - on ok {} {X}                   ;# X
/// try {error boom} on error {} - on error {} {B} on ok {} {C}   ;# B
/// try {error boom} on error {} {E} trap {} {} {T}               ;# E
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerChain {
    entries: Vec<ChainEntry>,
}

impl HandlerChain {
    /// The chain of `links`, each selector decoded under `numbers`: `on 010`
    /// selects code 8 up to 8.6 and code 10 from 9.0.
    pub fn new<'a>(links: impl IntoIterator<Item = HandlerLink<'a>>, numbers: Numbers) -> Self {
        Self {
            entries: links
                .into_iter()
                .map(|link| ChainEntry {
                    matches: link.matches,
                    code: Self::selected(link.matches, link.selector, numbers),
                    falls_through: link.falls_through,
                })
                .collect(),
        }
    }

    /// The completion code a handler selects: `TCL_ERROR` for a selection by
    /// `-errorcode` prefix, whatever its pattern, and for a selection by code
    /// the one `numbers` reads the selector as — `None` for a selector that
    /// names no code, which the registry cannot decide.
    #[must_use]
    pub fn selected(
        matches: HandlerMatch,
        selector: &str,
        numbers: Numbers,
    ) -> Option<CompletionCode> {
        match matches {
            HandlerMatch::ErrorCodePrefix => Some(CompletionCode::Error),
            HandlerMatch::CompletionCode => completion_code_selector(selector, numbers),
        }
    }

    /// The number of handlers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no handlers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The completion code handler `index` selects ([`Self::selected`]).
    #[must_use]
    pub fn code(&self, index: usize) -> Option<CompletionCode> {
        self.entries[index].code
    }

    /// The handler whose script handler `index` runs: itself, or for a `-`
    /// handler the next one with a script of its own. A chain that ends on a
    /// `-`, which `try` rejects, gives the handler itself.
    #[must_use]
    pub fn owner(&self, index: usize) -> usize {
        self.entries[index..]
            .iter()
            .position(|entry| !entry.falls_through)
            .map_or(index, |offset| index + offset)
    }

    /// The first handler of the group that runs `owner`'s script: the `-`
    /// handlers just before it.
    fn group_start(&self, owner: usize) -> usize {
        self.entries[..owner]
            .iter()
            .rposition(|entry| !entry.falls_through)
            .map_or(0, |earlier| earlier + 1)
    }

    /// Whether handler `index` can never run because a handler before its
    /// group always takes its completions first: only an unconditional
    /// handler pre-empts — an `on` with the same code, a `-` one included,
    /// since it still selects its code and only delegates its script — and a
    /// `trap` never does, its pattern may not match. A selector that names no
    /// code pre-empts nothing and is pre-empted by nothing. Handlers of one
    /// group run one script, so none of them pre-empts another.
    #[must_use]
    pub fn preempted(&self, index: usize) -> bool {
        let Some(code) = self.code(index) else {
            return false;
        };
        let start = self.group_start(self.owner(index));
        self.entries[..start].iter().any(|earlier| {
            earlier.matches == HandlerMatch::CompletionCode && earlier.code == Some(code)
        })
    }

    /// The handlers whose match runs handler `index`'s own script: the
    /// handler with the `-` handlers that hand it their match, less any an
    /// earlier handler pre-empts ([`Self::preempted`]). Empty for a `-`
    /// handler, whose script is its owner's, and for a group of which every
    /// member is pre-empted.
    #[must_use]
    pub fn live_group(&self, index: usize) -> Vec<usize> {
        if self.entries[index].falls_through {
            return Vec::new();
        }
        (self.group_start(index)..=index)
            .filter(|member| !self.preempted(*member))
            .collect()
    }

    /// Whether handler `index` certainly does not select a completion with
    /// `code`: its selector names another. A selector that names no code
    /// might select it.
    #[must_use]
    pub fn misses(&self, index: usize, code: CompletionCode) -> bool {
        self.code(index).is_some_and(|selected| selected != code)
    }

    /// Whether handler `index` takes every completion with `code`: it selects
    /// by code and names it. A `trap` takes none, its pattern may not match.
    #[must_use]
    pub fn takes(&self, index: usize, code: CompletionCode) -> bool {
        let entry = &self.entries[index];
        entry.matches == HandlerMatch::CompletionCode && entry.code == Some(code)
    }

    /// The handler that certainly runs for a completion with `code`: the
    /// first whose selector is not known to name another code, when it takes
    /// the code whole. `None` when no handler selects it, and when the first
    /// that might is a `trap` or has a selector the registry cannot decide —
    /// either may or may not run it.
    #[must_use]
    pub fn first_taking(&self, code: CompletionCode) -> Option<usize> {
        let first = self
            .entries
            .iter()
            .position(|entry| entry.code.is_none_or(|selected| selected == code))?;
        self.takes(first, code).then_some(first)
    }
}

#[cfg(test)]
mod return_decoder_tests;
