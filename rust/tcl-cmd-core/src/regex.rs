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

//! `regexp` / `regsub` command **plumbing**, shared over a [`RegexEngine`]
//! provider and [`ValueOps`](tcl_syntax::value::ValueOps).
//!
//! Tcl's ARE matching has two separable halves: the **engine** (compile a
//! pattern, find matches in a codepoint string) and the **command plumbing**
//! (option parsing, the match/advance loop, `-indices`/`-inline`/`-start`/`-all`
//! handling, submatch-variable assignment, the `regsub` substitution-spec
//! expansion, and the match-count return semantics). The native and WASM
//! runtimes use the Tcl ARE engine through the same provider contract as
//! constant analysis.
//!
//! Engine offsets count entries in the supplied subject. `regexp` and
//! `regsub` supply the release's indexed units. Other callers that supply Unicode codepoints
//! can use [`decode_utf8`]'s byte offsets to slice the original bytes.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

use tcl_dialect::{ByteStringEncoding, StringCharacterModel, TclVersion};
pub use tcl_dialect::{Characters, RegexEscapes};
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::prefix::OptionTable;

/// The "did not participate" sentinel for a subexpression's offset (mirrors the
/// engine's `(size_t)-1`).
pub const NO_MATCH: usize = usize::MAX;

/// One reported (sub-)match: half-open `[so, eo)` in **character** offsets.
/// `so == NO_MATCH` means the subexpression did not participate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegMatch {
    pub so: usize,
    pub eo: usize,
}

/// What a bounded match establishes (`docs/design/compiler/value-evaluation.md`
/// § *The typed precision result*). The only variant a compile-time fact may
/// be built from is `Exact`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegexpPrecision<V> {
    /// The search ran to completion and matched. Spans are half-open
    /// `[so, eo)` character offsets, exactly as [`RegMatch`] carries them;
    /// a non-participating subexpression is `None`.
    Exact {
        whole: V,
        groups: Vec<Option<V>>,
        /// Every span was produced by the exact path, never by an
        /// approximation.
        captures_exact: bool,
    },
    /// The search ran to completion and did not match. This is the only
    /// answer that proves a negative.
    NoMatch,
    /// The search did not establish either, for a recorded reason.
    Declined(PrecisionDecline),
}

impl RegexpPrecision<RegMatch> {
    /// A completed match as the plumbing's match vector: the whole match,
    /// then each subexpression, a non-participating one as [`NO_MATCH`].
    #[must_use]
    pub fn match_vector(&self) -> Option<Vec<RegMatch>> {
        match self {
            Self::Exact { whole, groups, .. } => Some(
                std::iter::once(*whole)
                    .chain(groups.iter().map(|group| {
                        group.unwrap_or(RegMatch {
                            so: NO_MATCH,
                            eo: NO_MATCH,
                        })
                    }))
                    .collect(),
            ),
            Self::NoMatch | Self::Declined(_) => None,
        }
    }

    fn shift(mut self, offset: usize) -> Self {
        if let Self::Exact { whole, groups, .. } = &mut self {
            for span in std::iter::once(whole).chain(groups.iter_mut().flatten()) {
                span.so += offset;
                span.eo += offset;
            }
        }
        self
    }

    /// A match vector as an exact answer: index 0 the whole match, a
    /// [`NO_MATCH`] entry a non-participating subexpression.
    #[must_use]
    pub fn exact(matches: &[RegMatch]) -> Self {
        let Some((&whole, groups)) = matches.split_first() else {
            return Self::NoMatch;
        };
        Self::Exact {
            whole,
            groups: groups
                .iter()
                .map(|group| (group.so != NO_MATCH).then_some(*group))
                .collect(),
            captures_exact: true,
        }
    }
}

/// Why a bounded match established neither a match nor a no-match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrecisionDecline {
    /// The engine's work budget ran out.
    FuelExhausted { spent: u64 },
    /// A recursion limit was reached.
    DepthExhausted { limit: u32 },
    /// A span came from an approximation.
    ApproximateCapture { group: usize },
    /// The pattern did not compile; carries the engine's detail bytes as
    /// [`RegexError`] already does.
    PatternError(RegexError),
    /// The option or form is outside what the core implements.
    FormUnsupported { option: &'static str },
    /// The releases the target stands for resume `-all` differently, and
    /// this answer rests on it.
    ResumeDiffers,
    /// The request budget or the cancellation token stopped the match.
    Cancelled,
}

impl PrecisionDecline {
    /// The error the runtime raises for a match that established nothing:
    /// the search's own reason under C Tcl's `error while matching regular
    /// expression: ` prefix (`TclRegError`), a pattern's compile error as it
    /// stands, and an unsupported form as the refusal it is.
    #[must_use]
    pub fn into_error(self) -> RegexError {
        let reason = match self {
            Self::PatternError(error) => return error,
            Self::FormUnsupported { option } => {
                return RegexError::new(format!("{option} is not yet supported"));
            }
            Self::FuelExhausted { .. } => "the search exceeded its work budget",
            Self::DepthExhausted { .. } => "the search exceeded its recursion limit",
            Self::ApproximateCapture { .. } => "a subexpression's span is only approximate",
            Self::ResumeDiffers => "the releases resume the search differently",
            Self::Cancelled => "operation cancelled",
        };
        let mut message = b"error while matching regular expression: ".to_vec();
        message.extend_from_slice(reason.as_bytes());
        RegexError::new(message)
    }
}

/// An engine's identity and revision: part of every compiled-pattern cache
/// key, so a change to the engine cannot serve a stale compilation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EngineIdentity {
    /// The engine's name.
    pub name: &'static str,
    /// Bumped whenever what a pattern compiles to, or what it matches, may
    /// change.
    pub revision: u32,
}

/// The limits one analysis-path match runs under: the engine's work
/// budget, when the caller narrows it, the token that stops it, and the
/// counter its work is charged to.
#[derive(Clone, Copy, Debug, Default)]
pub struct MatchLimits<'c> {
    /// The engine's work budget; `None` for its own default. With a
    /// [`Self::spent`] counter it bounds every search charged to that
    /// counter together: each runs under what the counter leaves of it, so
    /// a `-all` loop cannot spend it once per match.
    pub fuel: Option<u64>,
    /// Set by the caller to stop the match.
    pub cancel: Option<&'c AtomicBool>,
    /// The work each search spent, in the engine's elementary steps, added
    /// here by an engine that meters its work — what the caller charges to
    /// a budget of its own (`docs/design/compiler/value-evaluation.md`
    /// § *Units and charges*). An engine that does not meter leaves it.
    pub spent: Option<&'c Cell<u64>>,
}

/// The compile-time options that affect matching, in an engine-neutral form
/// (each provider maps these to its own flags). `-line` sets both `linestop`
/// and `lineanchor`.
#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)] // option flags, not a state machine
pub struct RegexFlags {
    /// `-nocase` — case-insensitive.
    pub nocase: bool,
    /// `-expanded` — whitespace/comments in the pattern are ignored.
    pub expanded: bool,
    /// `-linestop` — `.` and `[^…]` stop at a newline.
    pub linestop: bool,
    /// `-lineanchor` — `^`/`$` match at line boundaries.
    pub lineanchor: bool,
    /// `\z` is an end-of-string anchor ([`TclVersion::regex_z_anchor`]).
    pub z_anchor: bool,
    /// How numeric escapes read ([`TclVersion::regex_escapes`]).
    pub escapes: RegexEscapes,
    /// The character classes and case folds ([`TclVersion::characters`]).
    pub characters: Characters,
}

impl RegexFlags {
    /// No switches, with the escapes `version` accepts.
    #[must_use]
    pub const fn for_release(version: TclVersion) -> Self {
        Self {
            nocase: false,
            expanded: false,
            linestop: false,
            lineanchor: false,
            z_anchor: version.regex_z_anchor(),
            escapes: version.regex_escapes(),
            characters: version.characters(),
        }
    }
}

/// A compiled-regex provider. Stateless at the type level (compiling is a pure
/// function of pattern + flags), so the plumbing is generic over it without ever
/// holding a provider borrow across the match loop.
pub trait RegexEngine {
    /// The provider's compiled-pattern handle.
    type Regex;

    /// Compile `pattern` (UTF-8 bytes) with `flags`. On failure, return the
    /// engine's error *detail* bytes (the plumbing adds the standard prefix).
    ///
    /// # Errors
    /// The engine's compile-error detail for a malformed pattern.
    fn compile(pattern: &[u8], flags: RegexFlags) -> Result<Self::Regex, Vec<u8>>;

    /// Compile pattern text in the release's indexed units. Engines whose
    /// compiler takes Unicode text can use the default for scalar units.
    ///
    /// # Errors
    /// The compile-error detail, including a unit the engine cannot represent.
    fn compile_units(pattern: &[u32], flags: RegexFlags) -> Result<Self::Regex, Vec<u8>> {
        let text: String = pattern
            .iter()
            .copied()
            .map(char::from_u32)
            .collect::<Option<_>>()
            .ok_or_else(|| b"invalid UTF-8 in regular expression".to_vec())?;
        Self::compile(text.as_bytes(), flags)
    }

    /// Number of capturing subexpressions (so the whole match plus this many).
    fn nsub(re: &Self::Regex) -> usize;

    /// The `re_info` flag names the engine recorded while compiling, in
    /// `re_info` bit order — the second element of `regexp -about`
    /// (`REG_UBACKREF`, `REG_ULOOKAHEAD`, `REG_UBOUNDS`, `REG_UBRACES`,
    /// `REG_UBSALNUM`, `REG_UPBOTCH`, `REG_UBBS`, `REG_UNONPOSIX`,
    /// `REG_UUNSPEC`, `REG_UUNPORT`, `REG_ULOCALE`, `REG_UEMPTYMATCH`,
    /// `REG_UIMPOSSIBLE`, `REG_USHORTEST`; `TclRegAbout` in `tclRegexp.c`).
    ///
    /// Defaulted to "none recorded" rather than made required: `re_info` is
    /// the compiler's own bookkeeping — which constructs the pattern used —
    /// and nothing out here can recompute it from the pattern bytes without
    /// being a second ARE parser. An engine that tracks it (the Tcl ARE engine
    /// does, as `tcl_regex::Regex::info`) overrides this; one that does not
    /// still answers `-about` with the right subexpression count, which is the
    /// half of the answer every caller actually branches on.
    fn info_names(_re: &Self::Regex) -> Vec<&'static str> {
        Vec::new()
    }

    /// Find the leftmost match in `cps` (the whole subject as codepoints) at or
    /// after character `offset`. `notbol` requests that `^` not match at
    /// `offset` (the FFI engine's `REG_NOTBOL`; a context-aware crate engine can
    /// ignore it). The answer is three-way: the match in **absolute**
    /// character offsets, a completed no-match, or why the search established
    /// neither — which is never a no-match.
    fn exec(
        re: &mut Self::Regex,
        cps: &[u32],
        offset: usize,
        notbol: bool,
    ) -> RegexpPrecision<RegMatch>;

    /// [`Self::exec`] under `limits`. An engine without a budget of its own
    /// to narrow, or a token to read, answers as [`Self::exec`] does.
    fn exec_within(
        re: &mut Self::Regex,
        cps: &[u32],
        offset: usize,
        notbol: bool,
        limits: MatchLimits<'_>,
    ) -> RegexpPrecision<RegMatch> {
        let _ = limits;
        Self::exec(re, cps, offset, notbol)
    }

    /// The engine's identity and revision (the pattern cache's key).
    const IDENTITY: EngineIdentity;

    /// The bytes a compiled pattern keeps on the heap — what the pattern
    /// cache charges against its bound. The default charges nothing beyond
    /// the handle.
    fn retained_bytes(re: &Self::Regex) -> usize {
        let _ = re;
        std::mem::size_of::<Self::Regex>()
    }
}

/// A `regexp`/`regsub` failure: the full, ready-to-report message bytes and
/// the `-errorcode` C sets beside them, where it sets one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexError {
    pub message: Vec<u8>,
    pub code: Option<String>,
}

impl RegexError {
    /// A failure C reports with the default code.
    #[must_use]
    pub fn new(message: impl Into<Vec<u8>>) -> Self {
        Self {
            message: message.into(),
            code: None,
        }
    }

    /// A failure carrying its `-errorcode` list.
    #[must_use]
    pub fn coded(message: impl Into<Vec<u8>>, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: Some(code.into()),
        }
    }
}

/// The command-level error, keeping the code.
impl From<RegexError> for CmdError {
    fn from(error: RegexError) -> Self {
        let message = String::from_utf8_lossy(&error.message).into_owned();
        match error.code {
            Some(code) => Self::with_error_code(message, code),
            None => Self::new(message),
        }
    }
}

/// A shared-owner error (an index, an option lookup) keeps its code.
impl From<CmdError> for RegexError {
    fn from(error: CmdError) -> Self {
        let (message, code) = error.into_parts();
        Self {
            message: message.into_bytes(),
            code,
        }
    }
}

/// The `REG_*` name `regerror` gives each compile failure (`regerrs.h`),
/// keyed by its message.
const REG_ERROR_NAMES: &[(&str, &str)] = &[
    ("invalid regexp (reg version 0.8)", "REG_BADPAT"),
    ("invalid collating element", "REG_ECOLLATE"),
    ("invalid character class", "REG_ECTYPE"),
    ("invalid escape \\ sequence", "REG_EESCAPE"),
    ("invalid backreference number", "REG_ESUBREG"),
    ("brackets [] not balanced", "REG_EBRACK"),
    ("parentheses () not balanced", "REG_EPAREN"),
    ("braces {} not balanced", "REG_EBRACE"),
    ("invalid repetition count(s)", "REG_BADBR"),
    ("invalid character range", "REG_ERANGE"),
    ("out of memory", "REG_ESPACE"),
    ("invalid quantifier operand", "REG_BADRPT"),
    ("\"cannot happen\" -- you found a bug", "REG_ASSERT"),
    ("invalid argument to regex function", "REG_INVARG"),
    ("character widths of regex and string differ", "REG_MIXED"),
    ("invalid embedded option", "REG_BADOPT"),
    ("regular expression is too complex", "REG_ETOOBIG"),
    ("too many colors", "REG_ECOLORS"),
];

/// The outcome of [`regexp`] for the adapter to apply (var writes stay in the
/// adapter — they are Family-B state).
pub enum RegexpResult<V> {
    /// `-inline`: set the command result to this list value (no var writes).
    Inline(V),
    /// Non-inline: set the command result to the integer `count`. If `assign` is
    /// `Some`, also write each `(var-name, value)` first (a match occurred);
    /// `None` means no match — the match variables are left **untouched** (tclsh
    /// does not modify them on a failed match).
    Count {
        assign: Option<Vec<(Vec<u8>, V)>>,
        count: i64,
    },
}

/// The outcome of [`regsub`]: the substituted text, the substitution count, and
/// the optional result-variable name (the adapter sets the var or returns the
/// text, and owns the const-variable check).
pub struct RegsubResult {
    pub text: Vec<u8>,
    pub count: i64,
    pub var: Option<Vec<u8>>,
}

impl RegexFlags {
    /// The flags packed, for the pattern cache's key: nocase, expanded,
    /// linestop, lineanchor, `\z` as an anchor, the escape grammar, then the characters.
    #[must_use]
    pub const fn packed(self) -> u16 {
        (self.nocase as u16)
            | ((self.expanded as u16) << 1)
            | ((self.linestop as u16) << 2)
            | ((self.lineanchor as u16) << 3)
            | ((self.z_anchor as u16) << 4)
            | ((self.escapes as u16) << 5)
            | ((self.characters as u16) << 7)
    }
}

/// The compiled-pattern cache key (`docs/design/compiler/value-evaluation.md`
/// § *The pattern cache, its bound, and the cancellation point*). Every field
/// is part of the identity a compiled pattern is only valid under.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PatternCacheKey {
    /// The pattern's exact bytes, never a normalised or trimmed form.
    pub pattern: Rc<[u8]>,
    /// [`RegexFlags`], packed ([`RegexFlags::packed`]).
    pub flags: u16,
    /// The engine's identity and revision, so a change to the engine cannot
    /// serve a stale compilation.
    pub engine: EngineIdentity,
    /// The target's character model and byte-string encoding, the two axes
    /// that change what a pattern matches.
    pub target: (Option<StringCharacterModel>, Option<ByteStringEncoding>),
    /// Unit model actually used to compile this pattern, if it differs from
    /// the scalar path.
    pattern_model: Option<StringCharacterModel>,
}

/// The most compiled-pattern bytes one thread's cache retains. The bound is
/// on retained bytes, not entries: one pathological pattern compiles to far
/// more than an average one, and an entry count would not limit memory.
pub const PATTERN_CACHE_BYTES: usize = 4 * 1024 * 1024;

/// One cached compilation.
struct CachedPattern {
    compiled: Rc<dyn Any>,
    bytes: usize,
    /// The cache clock at the last use; the coldest entry goes first.
    used: u64,
}

/// The most patterns the runtime commands of one thread keep compiled. A
/// script can build a new pattern for every call, and a miss on a full cache
/// looks at each entry; C Tcl keeps 30 (`NUM_REGEXPS`).
const RUNTIME_PATTERNS: usize = 128;

/// A thread's compiled patterns, bounded by [`PATTERN_CACHE_BYTES`] and by a
/// number of entries.
struct PatternCache {
    entries: HashMap<PatternCacheKey, CachedPattern>,
    max_entries: usize,
    retained: usize,
    clock: u64,
}

impl PatternCache {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            retained: 0,
            clock: 0,
        }
    }

    fn get(&mut self, key: &PatternCacheKey) -> Option<Rc<dyn Any>> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(key).map(|entry| {
            entry.used = clock;
            Rc::clone(&entry.compiled)
        })
    }

    /// Keep `compiled` under `key`, evicting the coldest entries until it
    /// fits. A compilation larger than the whole bound is not kept.
    fn insert(&mut self, key: PatternCacheKey, compiled: Rc<dyn Any>, bytes: usize) {
        if bytes > PATTERN_CACHE_BYTES {
            return;
        }
        while self.retained + bytes > PATTERN_CACHE_BYTES || self.entries.len() >= self.max_entries
        {
            let Some(coldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&coldest) {
                self.retained -= evicted.bytes;
            }
        }
        self.clock += 1;
        let used = self.clock;
        if let Some(replaced) = self.entries.insert(
            key,
            CachedPattern {
                compiled,
                bytes,
                used,
            },
        ) {
            self.retained -= replaced.bytes;
        }
        self.retained += bytes;
    }
}

thread_local! {
    /// The thread's compiled-pattern cache.
    static PATTERN_CACHE: RefCell<PatternCache> = RefCell::new(PatternCache::new(usize::MAX));
    /// The patterns the thread's runtime commands compiled last, apart from
    /// the analysis path's, whose misses are charged.
    static RUNTIME_PATTERN_CACHE: RefCell<PatternCache> =
        RefCell::new(PatternCache::new(RUNTIME_PATTERNS));
}

/// Compile `pattern` for a runtime command, or take it from the thread's
/// cache. `pattern_model` reads the pattern in that model's units rather than
/// as scalars.
///
/// # Errors
/// The engine's bare message for a pattern that does not compile. A failure
/// is not cached.
pub fn compile_for_runtime<E: RegexEngine>(
    pattern: &[u8],
    flags: RegexFlags,
    pattern_model: Option<StringCharacterModel>,
) -> Result<Rc<RefCell<E::Regex>>, Vec<u8>>
where
    E::Regex: 'static,
{
    let key = PatternCacheKey {
        pattern: Rc::from(pattern),
        flags: flags.packed(),
        engine: E::IDENTITY,
        target: (None, None),
        pattern_model,
    };
    if let Some(hit) = RUNTIME_PATTERN_CACHE.with(|cache| cache.borrow_mut().get(&key))
        && let Ok(re) = hit.downcast::<RefCell<E::Regex>>()
    {
        return Ok(re);
    }
    let re = compile_pattern::<E>(pattern, flags, pattern_model)?;
    let bytes = E::retained_bytes(&re).saturating_add(pattern.len());
    let re = Rc::new(RefCell::new(re));
    let kept: Rc<dyn Any> = Rc::clone(&re) as Rc<dyn Any>;
    RUNTIME_PATTERN_CACHE.with(|cache| cache.borrow_mut().insert(key, kept, bytes));
    Ok(re)
}

fn compile_pattern<E: RegexEngine>(
    pattern: &[u8],
    flags: RegexFlags,
    pattern_model: Option<StringCharacterModel>,
) -> Result<E::Regex, Vec<u8>> {
    match pattern_model {
        Some(model) if TclText::is_text(pattern) => {
            let pattern = TclText::from_bytes(pattern.to_vec()).index_units(model);
            E::compile_units(&pattern, flags)
        }
        Some(_) => Err(b"invalid UTF-8 in regular expression".to_vec()),
        None => E::compile(pattern, flags),
    }
}

/// The bytes the calling thread's pattern cache retains now.
#[must_use]
pub fn pattern_cache_retained_bytes() -> usize {
    PATTERN_CACHE.with(|cache| cache.borrow().retained)
}

/// What an analysis-path run compiles and matches under: the target its
/// pattern's meaning depends on, the charge a compile pays before it runs,
/// and the limits every search runs under.
pub struct AnalysisMatch<'c> {
    /// The target's character model and byte-string encoding.
    pub target: (Option<StringCharacterModel>, Option<ByteStringEncoding>),
    /// Charge `units` of work; `false` once the caller's budget is spent,
    /// which cancels the compile rather than cache a partial entry.
    pub charge: &'c mut dyn FnMut(u64) -> bool,
    /// The engine budget and cancellation token each search runs under.
    pub limits: MatchLimits<'c>,
    /// Whether the releases the target stands for disagree on where a
    /// resumed `-all` search finds its subject start
    /// ([`TclVersion::patch_releases_resume_alike`]): an answer that depends
    /// on it declines.
    pub resume_differs: bool,
}

/// A `regexp` / `regsub` run on the analysis path that did not complete
/// normally: the error the command raises, or the decline of a match that
/// established nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegexFailure {
    /// The command raises this error.
    Error(RegexError),
    /// The match established neither a match nor a no-match.
    Declined(PrecisionDecline),
}

impl From<RegexError> for RegexFailure {
    fn from(error: RegexError) -> Self {
        Self::Error(error)
    }
}

impl RegexFailure {
    /// The runtime's reading: a decline is raised as the error it is.
    pub(crate) fn into_error(self) -> RegexError {
        match self {
            Self::Error(error) => error,
            Self::Declined(decline) => decline.into_error(),
        }
    }
}

/// What [`watching_resumes`] has seen.
#[derive(Clone, Copy)]
struct ResumeWatch {
    /// The version the answer stands for, `None` for every one.
    target: Option<TclVersion>,
    differed: bool,
}

thread_local! {
    static RESUME_WATCH: Cell<Option<ResumeWatch>> = const { Cell::new(None) };
}

/// Runs `script`, a run of the runtime whose answer stands for every patch
/// release of `target`, or for every release where it is `None`, and tells
/// whether a `-all` search in it depended on the release it ran under
/// ([`TclVersion::patch_releases_resume_alike`]).
pub fn watching_resumes<R>(target: Option<TclVersion>, script: impl FnOnce() -> R) -> (R, bool) {
    struct Restore(Option<ResumeWatch>);
    impl Drop for Restore {
        fn drop(&mut self) {
            RESUME_WATCH.set(self.0);
        }
    }
    let _restore = Restore(RESUME_WATCH.replace(Some(ResumeWatch {
        target,
        differed: false,
    })));
    let answer = script();
    let differed = RESUME_WATCH.get().is_some_and(|watch| watch.differed);
    (answer, differed)
}

/// How one `regexp` / `regsub` / `switch -regexp` run compiles its pattern
/// and matches.
pub(crate) enum Run<'a, 'c> {
    /// The runtime: its own small cache, the engine's own budget.
    Runtime,
    /// The analysis path: the thread's bounded cache, the caller's charge
    /// and limits.
    Analysis(&'a mut AnalysisMatch<'c>),
}

impl Run<'_, '_> {
    /// Compile `pattern` under `flags`, a failure worded as `version` words
    /// it. On the analysis path the thread's
    /// cache answers first; a miss charges the pattern's length squared —
    /// the parser's worst case — before it compiles, and a refused charge is
    /// `Cancelled`, never a partial entry.
    pub(crate) fn compile<E: RegexEngine>(
        &mut self,
        pattern: &[u8],
        flags: RegexFlags,
        version: TclVersion,
    ) -> Result<Rc<RefCell<E::Regex>>, RegexFailure>
    where
        E::Regex: 'static,
    {
        self.compile_with_pattern_model::<E>(pattern, flags, version, None)
    }

    fn compile_with_pattern_model<E: RegexEngine>(
        &mut self,
        pattern: &[u8],
        flags: RegexFlags,
        version: TclVersion,
        pattern_model: Option<StringCharacterModel>,
    ) -> Result<Rc<RefCell<E::Regex>>, RegexFailure>
    where
        E::Regex: 'static,
    {
        let Self::Analysis(analysis) = self else {
            return compile_for_runtime::<E>(pattern, flags, pattern_model)
                .map_err(|detail| compile_error(version, &detail).into());
        };
        let key = PatternCacheKey {
            pattern: Rc::from(pattern),
            flags: flags.packed(),
            engine: E::IDENTITY,
            target: analysis.target,
            pattern_model,
        };
        if let Some(hit) = PATTERN_CACHE.with(|cache| cache.borrow_mut().get(&key))
            && let Ok(re) = hit.downcast::<RefCell<E::Regex>>()
        {
            return Ok(re);
        }
        let length = u64::try_from(pattern.len()).unwrap_or(u64::MAX);
        if !(analysis.charge)(length.saturating_mul(length)) {
            return Err(RegexFailure::Declined(PrecisionDecline::Cancelled));
        }
        let re = compile_pattern::<E>(pattern, flags, pattern_model).map_err(|detail| {
            RegexFailure::Declined(PrecisionDecline::PatternError(compile_error(
                version, &detail,
            )))
        })?;
        let bytes = E::retained_bytes(&re).saturating_add(pattern.len());
        let re = Rc::new(RefCell::new(re));
        let kept: Rc<dyn Any> = Rc::clone(&re) as Rc<dyn Any>;
        PATTERN_CACHE.with(|cache| cache.borrow_mut().insert(key, kept, bytes));
        Ok(re)
    }

    /// Whether this run asks if other releases resume `-all` to another answer.
    fn checks_resume(&self, version: TclVersion) -> bool {
        match self {
            Self::Runtime => RESUME_WATCH.get().is_some_and(|watch| {
                let settled =
                    watch.target == Some(version) && version.patch_releases_resume_alike();
                !settled && !watch.differed
            }),
            Self::Analysis(analysis) => analysis.resume_differs,
        }
    }

    /// Takes note of an answer the releases differ on: the analysis path
    /// declines it, the runtime keeps its own release's.
    fn resume_differed(&self) -> Result<(), PrecisionDecline> {
        match self {
            Self::Runtime => {
                RESUME_WATCH.set(RESUME_WATCH.get().map(|watch| ResumeWatch {
                    differed: true,
                    ..watch
                }));
                Ok(())
            }
            Self::Analysis(_) => Err(PrecisionDecline::ResumeDiffers),
        }
    }

    /// One search. On the analysis path it runs under the caller's limits,
    /// and a match with an approximate span declines: a capture consumer
    /// needs exact captures.
    pub(crate) fn exec<E: RegexEngine>(
        &self,
        re: &RefCell<E::Regex>,
        cps: &[u32],
        offset: usize,
        notbol: bool,
    ) -> RegexpPrecision<RegMatch> {
        let mut re = re.borrow_mut();
        match self {
            Self::Runtime => E::exec(&mut re, cps, offset, notbol),
            Self::Analysis(analysis) => {
                match E::exec_within(&mut re, cps, offset, notbol, analysis.limits) {
                    RegexpPrecision::Exact {
                        groups,
                        captures_exact: false,
                        ..
                    } => RegexpPrecision::Declined(PrecisionDecline::ApproximateCapture {
                        // The engine says only that some span is approximate:
                        // the first participating subexpression is named.
                        group: groups
                            .iter()
                            .position(Option::is_some)
                            .map_or(0, |at| at + 1),
                    }),
                    answer => answer,
                }
            }
        }
    }
}

/// The subject starts at the original `-start` in 9.0.5, even when a
/// later search resumes further along it. Every other release starts a new
/// subject at the resume point, so `\A`, `\m` and `\y` see no character
/// before it. Returned indices still address the original string.
fn search_from<E: RegexEngine>(
    run: &Run<'_, '_>,
    re: &RefCell<E::Regex>,
    subject: &[u32],
    start: usize,
    offset: usize,
    version: TclVersion,
    notbol: impl Fn(&[u32], usize) -> bool,
) -> RegexpPrecision<RegMatch> {
    if offset > subject.len() {
        // Tcl_RegExpExecObj clamps the engine's subject to an empty suffix.
        // The command still reports the match relative to the requested offset.
        return run.exec::<E>(re, &[], 0, true).shift(offset);
    }
    let search = |origin: usize| {
        let Some(window) = subject.get(origin..) else {
            return RegexpPrecision::NoMatch;
        };
        run.exec::<E>(re, window, offset - origin, notbol(subject, origin))
            .shift(origin)
    };
    let (origin, other) = if version.regex_keeps_initial_subject() {
        (start, offset)
    } else {
        (offset, start)
    };
    let answer = search(origin);
    if origin != other
        && run.checks_resume(version)
        && search(other) != answer
        && let Err(decline) = run.resume_differed()
    {
        return RegexpPrecision::Declined(decline);
    }
    answer
}

/// Decode UTF-8 `bytes` into codepoints plus a parallel byte-offset table. The
/// returned `offsets` has length `codepoints.len() + 1`: `offsets[i]` is the
/// byte index where codepoint `i` starts, the final entry being `bytes.len()` —
/// so a character range `[so, eo)` slices the original bytes as
/// `bytes[offsets[so]..offsets[eo]]`. Invalid sequences decode to U+FFFD.
#[must_use]
pub fn decode_utf8(bytes: &[u8]) -> (Vec<u32>, Vec<usize>) {
    let mut cps = Vec::with_capacity(bytes.len());
    let mut offs = Vec::with_capacity(bytes.len() + 1);
    let mut i = 0;
    while i < bytes.len() {
        offs.push(i);
        let b0 = bytes[i];
        let (cp, n) = if b0 < 0x80 {
            (u32::from(b0), 1)
        } else if b0 & 0xE0 == 0xC0 {
            (u32::from(b0 & 0x1F), 2)
        } else if b0 & 0xF0 == 0xE0 {
            (u32::from(b0 & 0x0F), 3)
        } else if b0 & 0xF8 == 0xF0 {
            (u32::from(b0 & 0x07), 4)
        } else {
            (0xFFFD, 1)
        };
        let mut cp = cp;
        let mut taken = 1;
        if n > 1 && i + n <= bytes.len() {
            let mut ok = true;
            for j in 1..n {
                let b = bytes[i + j];
                if b & 0xC0 != 0x80 {
                    ok = false;
                    break;
                }
                cp = (cp << 6) | u32::from(b & 0x3F);
                taken += 1;
            }
            if !ok || taken != n {
                cp = 0xFFFD;
                taken = 1;
            }
        } else if n > 1 {
            cp = 0xFFFD;
            taken = 1;
        }
        cps.push(cp);
        i += taken;
    }
    offs.push(bytes.len());
    (cps, offs)
}

/// Tcl's per-iteration `REG_NOTBOL` rule: set unless `offset` is the very start
/// or follows a newline (so `^` behaves correctly in `-line` mode and at resumed
/// offsets).
fn notbol_at(cps: &[u32], offset: usize) -> bool {
    if offset == 0 {
        false
    } else if offset > cps.len() {
        true
    } else {
        cps[offset - 1] != u32::from(b'\n')
    }
}

/// Tcl 8.4 reads a C int. Later releases use the shared index grammar with
/// `end` set to the length, the position after the last character.
fn resolve_start_checked(
    spec: &[u8],
    char_len: usize,
    version: TclVersion,
) -> Result<usize, RegexError> {
    let text = String::from_utf8_lossy(spec);
    let index = if version == TclVersion::V8_4 {
        i64::from(crate::index::read_c_int_84(&text)?)
    } else {
        crate::index::read_under(&text, char_len.saturating_add(1), version)
            .on_this_host()
            .ok_or_else(|| crate::index::bad_index_under(&text, version))?
    };
    Ok(usize::try_from(index.max(0)).unwrap_or(usize::MAX - 1))
}

/// The compile flags + `-all`/`-start` shared by both commands' option sets.
struct Common {
    all: bool,
    flags: RegexFlags,
    start: Option<Vec<u8>>,
}

impl Common {
    const fn for_release(version: TclVersion) -> Self {
        Self {
            all: false,
            flags: RegexFlags::for_release(version),
            start: None,
        }
    }

    fn set_start(&mut self, spec: &[u8], version: TclVersion) -> Result<(), RegexError> {
        // Both commands check every option as it is scanned. Only the last
        // valid -start is retained, and its end is resolved against the subject.
        resolve_start_checked(spec, 0, version)?;
        self.start = Some(spec.to_vec());
        Ok(())
    }

    fn offset(&self, len: usize, version: TclVersion) -> Result<usize, RegexError> {
        self.start
            .as_deref()
            .map_or(Ok(0), |spec| resolve_start_checked(spec, len, version))
    }
}

fn wrong_args(usage: &[u8]) -> RegexError {
    let mut m = b"wrong # args: should be \"".to_vec();
    m.extend_from_slice(usage);
    m.push(b'"');
    RegexError::new(m)
}

/// Wrap a provider compile-error detail in `version`'s standard prefix. A
/// detail that is one of `regerror`'s takes the release's wording and
/// `TclRegError`'s `REGEXP <name> <detail>` code.
#[must_use]
pub fn compile_error(version: TclVersion, detail: &[u8]) -> RegexError {
    let prefix = version.regex_compile_error_prefix();
    let text = String::from_utf8_lossy(detail);
    let Some((text, name)) = REG_ERROR_NAMES.iter().find(|(message, _)| *message == text) else {
        return RegexError::new([prefix.as_bytes(), detail].concat());
    };
    let text = release_error_text(version, name).unwrap_or(text);
    RegexError::coded(
        format!("{prefix}{text}"),
        tcl_syntax::list::join_list(["REGEXP", name, text]),
    )
}

/// The text an earlier release's `regerrs.h` gives the failure `name`, where
/// it is not the Tcl 9 text the engine reports.
fn release_error_text(version: TclVersion, name: &str) -> Option<&'static str> {
    match name {
        "REG_BADRPT" if version < TclVersion::V9_0 => Some("quantifier operand invalid"),
        "REG_ASSERT" if version < TclVersion::V9_0 => Some("\"can't happen\" -- you found a bug"),
        "REG_ETOOBIG" if version < TclVersion::V8_6 => Some("nfa has too many states"),
        _ => None,
    }
}

const REGEXP_USAGE: &[u8] = b"regexp ?-option ...? exp string ?matchVar? ?subMatchVar ...?";

// Tcl 9.0.5 dropped `TCL_EXACT` from `Tcl_RegexpObjCmd`'s option lookup.
// Tcl 8.x and 9.1 still
// require exact runtime options, even though their compiler may abbreviate
// a literal `-nocase` in its no-match-variable fast path.
const RE_ALL: usize = 0;
const RE_ABOUT: usize = 1;
const RE_INDICES: usize = 2;
const RE_INLINE: usize = 3;
const RE_EXPANDED: usize = 4;
const RE_LINE: usize = 5;
const RE_LINESTOP: usize = 6;
const RE_LINEANCHOR: usize = 7;
const RE_NOCASE: usize = 8;
const RE_START: usize = 9;
const REGEXP_NAMES: [&str; 11] = [
    "-all",
    "-about",
    "-indices",
    "-inline",
    "-expanded",
    "-line",
    "-linestop",
    "-lineanchor",
    "-nocase",
    "-start",
    "--",
];
const REGEXP_OPTIONS_8_4: OptionTable<'static> = OptionTable::exact_only("switch", &REGEXP_NAMES);
const REGEXP_OPTIONS: OptionTable<'static> = OptionTable::exact_only("option", &REGEXP_NAMES);
const REGEXP_ABBREVIATING_OPTIONS: OptionTable<'static> =
    OptionTable::abbreviating("option", &REGEXP_NAMES);

/// The option names `regexp` accepts, in C's table order: the same in every
/// release, though 9.0 alone resolves them by unique prefix.
#[must_use]
pub fn regexp_option_names() -> &'static [&'static str] {
    &REGEXP_NAMES
}

/// Drive `regexp` over the engine `E` and value-ops `O` for `version`. `args`
/// is the command's arguments **without** the command name.
///
/// # Errors
/// Option/arg/compile errors as ready-to-report [`RegexError`] messages, and
/// a search that established neither a match nor a no-match as the error it
/// raises ([`PrecisionDecline::into_error`]) — never a count of 0.
pub fn regexp<O: ValueOps, E: RegexEngine>(
    ops: &mut O,
    args: &[&[u8]],
    version: TclVersion,
) -> Result<RegexpResult<O::Value>, RegexError>
where
    E::Regex: 'static,
{
    regexp_run::<O, E>(ops, args, version, &mut Run::Runtime).map_err(RegexFailure::into_error)
}

/// `regexp` on the analysis path: compiled through the thread's bounded
/// pattern cache, each search under `analysis`' limits, and a match that
/// established nothing kept typed ([`RegexFailure::Declined`]) rather than
/// raised — the answer a compile-time fact may be built from, or its reason.
///
/// # Errors
/// [`RegexFailure::Error`] for the error the command raises;
/// [`RegexFailure::Declined`] for a pattern that does not compile, a refused
/// compile charge, an exhausted or cancelled search, or an approximate span.
pub fn regexp_analysis<O: ValueOps, E: RegexEngine>(
    ops: &mut O,
    args: &[&[u8]],
    version: TclVersion,
    analysis: &mut AnalysisMatch<'_>,
) -> Result<RegexpResult<O::Value>, RegexFailure>
where
    E::Regex: 'static,
{
    regexp_run::<O, E>(ops, args, version, &mut Run::Analysis(analysis))
}

/// The one `regexp` algorithm both paths run.
#[allow(clippy::too_many_lines)] // option scan + match loop + result build, read top-to-bottom
fn regexp_run<O: ValueOps, E: RegexEngine>(
    ops: &mut O,
    args: &[&[u8]],
    version: TclVersion,
    run: &mut Run<'_, '_>,
) -> Result<RegexpResult<O::Value>, RegexFailure>
where
    E::Regex: 'static,
{
    let mut c = Common::for_release(version);
    let mut indices = false;
    let mut inline = false;
    let mut about = false;
    let options = if version == TclVersion::V9_0 {
        &REGEXP_ABBREVIATING_OPTIONS
    } else if version < TclVersion::V8_6 {
        &REGEXP_OPTIONS_8_4
    } else {
        &REGEXP_OPTIONS
    };

    let mut i = 0;
    while i < args.len() {
        let name = args[i];
        if name.first() != Some(&b'-') {
            break;
        }
        let idx = options.index_of_cmd(name).map_err(RegexError::from)?;
        i += 1;
        match idx {
            RE_ALL => c.all = true,
            RE_ABOUT => about = true,
            RE_INDICES => indices = true,
            RE_INLINE => inline = true,
            RE_EXPANDED => c.flags.expanded = true,
            RE_LINE => {
                c.flags.linestop = true;
                c.flags.lineanchor = true;
            }
            RE_LINESTOP => c.flags.linestop = true,
            RE_LINEANCHOR => c.flags.lineanchor = true,
            RE_NOCASE => c.flags.nocase = true,
            RE_START => match args.get(i) {
                Some(v) => {
                    c.set_start(v, version)?;
                    i += 1;
                }
                // A trailing `-start` ends the options (C's `goto
                // endOfForLoop`); the arity check below then reports it.
                None => break,
            },
            // `--`: explicit end of options.
            _ => break,
        }
    }

    let rest = &args[i..];
    // C: `(objc - i) < (2 - about)`. `-about` never looks at a subject, so the
    // pattern alone is enough — tclsh 8.4.20/8.5.19/8.6.18/9.0.4/9.1b0 all
    // answer `regexp -about {a(b)c}` with `1 {}` and give the same answer for
    // `regexp -about {(a)} extraarg`, while bare `regexp -about` is still a
    // wrong-# args.
    if rest.len() + usize::from(about) < 2 {
        return Err(wrong_args(REGEXP_USAGE).into());
    }
    // C tests `-inline` against the *exact* remaining count and does it before
    // branching to `-about`, so `regexp -about -inline {(a)}` is the mix error
    // rather than an about answer (tclsh 8.4.20–9.1b0). Without `-about` the
    // arity check above has already forced `>= 2`, so `!= 2` is the old `> 2`.
    if inline && rest.len() != 2 {
        return Err(RegexError::coded(
            b"regexp match variables not allowed when using -inline".to_vec(),
            "TCL OPERATION REGEXP MIX_VAR_INLINE",
        )
        .into());
    }

    let pattern = rest[0];
    let model = version.string_character_model();
    let pattern_model =
        (model != StringCharacterModel::UnicodeScalars && !pattern.is_ascii()).then_some(model);
    if about {
        // `TclRegAbout` (`tclRegexp.c`): a two-element list of the
        // subexpression count and the engine's `re_info` flag names. The
        // compile flags still apply — `regexp -about -expanded {a b}` is
        // `0 REG_UNONPOSIX` on every release — but nothing else about the
        // command runs: no subject decode or match loop, and
        // `-indices`/`-all` are simply ignored (all tclsh-verified, 8.4.20
        // through 9.1b0).
        let re = run.compile_with_pattern_model::<E>(pattern, c.flags, version, pattern_model)?;
        let re = re.borrow();
        let nsubs = i64::try_from(E::nsub(&re)).unwrap_or(i64::MAX);
        let count = ops.new_int(nsubs);
        let flags: Vec<O::Value> = E::info_names(&re)
            .into_iter()
            .map(|name| ops.new_str(name))
            .collect();
        let info = ops.new_list(flags);
        // `Inline` is "the command result *is* this value, and no match
        // variable is written", which is exactly `-about`'s contract too — so
        // it carries the answer rather than the result enum gaining a variant
        // every adapter would have to learn.
        return Ok(RegexpResult::Inline(ops.new_list(vec![count, info])));
    }
    let subject = RegexpSubject::new(rest[1], model);
    let char_len = subject.units.len();
    let match_vars = &rest[2..];

    let re = run.compile_with_pattern_model::<E>(pattern, c.flags, version, pattern_model)?;
    let nsubs = E::nsub(&re.borrow());

    let mut offset = c.offset(char_len, version)?;

    // Tcl's `all` doubles as flag + counter: starts 1 if `-all`, else 0.
    let mut all_count: i64 = i64::from(c.all);
    let mut inline_items: Vec<O::Value> = Vec::new();
    let mut last_matches: Option<Vec<RegMatch>> = None;

    let start = offset;
    // 8.4 never lets `^` match past the start, `-line` or not.
    let notbol = |units: &[u32], offset| {
        notbol_at(units, offset) || (version == TclVersion::V8_4 && offset > 0)
    };
    loop {
        let answer = search_from::<E>(run, &re, &subject.units, start, offset, version, notbol);
        if let RegexpPrecision::Declined(decline) = answer {
            return Err(RegexFailure::Declined(decline));
        }
        let Some(matches) = answer.match_vector() else {
            if all_count <= 1 {
                // No match at all (first time through).
                return Ok(if inline {
                    RegexpResult::Inline(ops.new_list(Vec::new()))
                } else {
                    RegexpResult::Count {
                        assign: None,
                        count: 0,
                    }
                });
            }
            break;
        };
        if offset > start && offset == char_len && run.checks_resume(version) {
            // Only the releases that keep the first subject search here.
            run.resume_differed().map_err(RegexFailure::Declined)?;
        }
        let m0 = matches[0];
        if inline {
            for k in 0..=nsubs {
                inline_items.push(build_match_item(ops, &matches, k, nsubs, indices, &subject));
            }
        } else {
            last_matches = Some(matches);
        }

        if !c.all {
            break;
        }
        // An empty match moves the search on by a character, in 8.4 only one
        // found where the search began.
        let stays = if version > TclVersion::V8_4 {
            m0.eo == m0.so
        } else {
            m0.eo == offset
        };
        offset = m0.eo + usize::from(stays);
        all_count += 1;
        if offset > char_len || (offset == char_len && !version.regex_keeps_initial_subject()) {
            break;
        }
    }

    if inline {
        return Ok(RegexpResult::Inline(ops.new_list(inline_items)));
    }
    // Non-inline: build the (var, value) pairs from the final match. `-all`'s
    // match variables hold the *last* match, so building once after the loop is
    // both correct and leak-free (no intermediate values are constructed).
    let lm = last_matches.expect("a match occurred");
    let assign = match_vars
        .iter()
        .enumerate()
        .map(|(k, &name)| {
            let v = build_match_item(ops, &lm, k, nsubs, indices, &subject);
            (name.to_vec(), v)
        })
        .collect();
    Ok(RegexpResult::Count {
        assign: Some(assign),
        count: if all_count > 0 { all_count - 1 } else { 1 },
    })
}

/// Slice the original bytes for the character range `[so, eo)` via the char→byte
/// table, **guarding every index**. `byteoff` has one entry per character plus a
/// final `bytes.len()`, so `so`/`eo` must be `<= char_len`; the FFI ARE engine
/// always honours that, but it is foreign code, so an out-of-range or inverted
/// `[so, eo)` must not index-panic here. Anything
/// off the table or backwards yields an empty slice rather than aborting.
fn slice_match<'a>(str_bytes: &'a [u8], byteoff: &[usize], so: usize, eo: usize) -> &'a [u8] {
    match (byteoff.get(so), byteoff.get(eo)) {
        (Some(&a), Some(&b)) if a <= b && b <= str_bytes.len() => &str_bytes[a..b],
        _ => &[],
    }
}

/// Subject units supplied to the engine. The scalar path keeps its original
/// byte spans; a legacy match may split one source character between units.
struct RegexpSubject<'a> {
    units: Vec<u32>,
    bytes: &'a [u8],
    byte_offsets: Option<Vec<usize>>,
}

impl<'a> RegexpSubject<'a> {
    fn new(bytes: &'a [u8], model: StringCharacterModel) -> Self {
        Self::with_units(
            bytes,
            model,
            model != StringCharacterModel::UnicodeScalars && !bytes.is_ascii(),
        )
    }

    fn with_units(bytes: &'a [u8], model: StringCharacterModel, units_only: bool) -> Self {
        let (units, byte_offsets) = if units_only {
            let units = TclText::from_bytes(bytes.to_vec()).index_units(model);
            (units, None)
        } else {
            let (units, offsets) = decode_utf8(bytes);
            (units, Some(offsets))
        };
        Self {
            units,
            bytes,
            byte_offsets,
        }
    }

    fn range_bytes(&self, from: usize, to: usize) -> Vec<u8> {
        if let Some(offsets) = &self.byte_offsets {
            slice_match(self.bytes, offsets, from, to).to_vec()
        } else {
            let units = self.units.get(from..to).unwrap_or_default();
            TclText::from_codepoints(units.iter().copied())
                .as_bytes()
                .to_vec()
        }
    }

    fn match_text<O: ValueOps>(&self, ops: &mut O, from: usize, to: usize) -> O::Value {
        if let Some(offsets) = &self.byte_offsets {
            ops.new_bytes(slice_match(self.bytes, offsets, from, to))
        } else {
            let units = self.units.get(from..to).unwrap_or_default();
            ops.new_text(TclText::from_codepoints(units.iter().copied()))
        }
    }
}

/// Build the value for match item `k`: an `{start end}` index pair (`-indices`)
/// or the matched substring (default). A non-participating group yields
/// `{-1 -1}` / the empty string, per `Tcl_RegexpObjCmd`.
// char offsets into a real subject are far below `i64::MAX`; the `i64` pair is
// Tcl's `-indices` result format.
#[allow(clippy::cast_possible_wrap)]
fn build_match_item<O: ValueOps>(
    ops: &mut O,
    matches: &[RegMatch],
    k: usize,
    nsubs: usize,
    indices: bool,
    subject: &RegexpSubject<'_>,
) -> O::Value {
    let m = if k <= nsubs {
        matches.get(k).copied()
    } else {
        None
    };
    if indices {
        let (start, end): (i64, i64) = match m {
            Some(rm) if rm.so != NO_MATCH => (rm.so as i64, rm.eo as i64 - 1),
            _ => (-1, -1),
        };
        let a = ops.new_int(start);
        let b = ops.new_int(end);
        ops.new_list(vec![a, b])
    } else {
        match m {
            Some(rm) if rm.so != NO_MATCH && rm.eo > 0 => subject.match_text(ops, rm.so, rm.eo),
            _ => ops.new_bytes(b""),
        }
    }
}

const REGSUB_USAGE: &[u8] = b"regsub ?-option ...? exp string subSpec ?varName?";

// C's `options[]` in `Tcl_RegsubObjCmd` (`tclCmdMZ.c`), matched with
// `TCL_EXACT` like `regexp`'s — and here even tclsh's bytecode compiler
// (`TclCompileRegsubCmd`) only fast-paths a literal `-all`, so `regsub` is
// exact-only in every context.
//
// Unlike `regexp`'s, this table *changed shape* at 9.0: TIP #463 inserted
// `-command` after `-all` and shifted `-nocase` into alphabetical order. The
// error noun moved too — `Tcl_GetIndexFromObj`'s `msg` argument is `"switch"`
// through 8.5 and `"option"` from 8.6 (`tclCmdMZ.c:576` / `:481` / `:521`) —
// and both are visible in the message a pre-9.0 `regsub -command` earns:
//
//   tclsh8.4.20 / 8.5.19: bad switch "-command": must be -all, -nocase,
//       -expanded, -line, -linestop, -lineanchor, -start, or --
//   tclsh8.6.18:          bad option "-command": must be -all, -nocase,
//       -expanded, -line, -linestop, -lineanchor, -start, or --
//   tclsh9.0.4 / 9.1b0:   regsub -command {a} abc {string toupper} -> Abc
const REGSUB_NAMES_8: [&str; 8] = [
    "-all",
    "-nocase",
    "-expanded",
    "-line",
    "-linestop",
    "-lineanchor",
    "-start",
    "--",
];
const REGSUB_NAMES_9: [&str; 9] = [
    "-all",
    "-command",
    "-expanded",
    "-line",
    "-linestop",
    "-lineanchor",
    "-nocase",
    "-start",
    "--",
];
const REGSUB_OPTIONS_8_4: OptionTable<'static> = OptionTable::exact_only("switch", &REGSUB_NAMES_8);
const REGSUB_OPTIONS_8_6: OptionTable<'static> = OptionTable::exact_only("option", &REGSUB_NAMES_8);
const REGSUB_OPTIONS_9_0: OptionTable<'static> = OptionTable::exact_only("option", &REGSUB_NAMES_9);

/// The option names `regsub` accepts under `version`, in C's table order.
#[must_use]
pub fn regsub_option_names(version: TclVersion) -> &'static [&'static str] {
    regsub_options(version).names()
}

/// The `regsub` option table for `version`.
fn regsub_options(version: TclVersion) -> &'static OptionTable<'static> {
    if version >= TclVersion::V9_0 {
        &REGSUB_OPTIONS_9_0
    } else if version >= TclVersion::V8_6 {
        &REGSUB_OPTIONS_8_6
    } else {
        &REGSUB_OPTIONS_8_4
    }
}

/// A `regsub` failure once a `-command` prefix can be evaluated: either
/// `regsub`'s own diagnostic, or the callback's error passed through.
///
/// The evaluation error stays the adapter's own type (as [`crate::lsort`]'s
/// `sort_command` keeps its comparator's): a script failure carries a Tcl
/// return code, an `errorCode` and an `errorInfo` trailer — C appends
/// `\n    (-command substitution computation script)` to the latter — and none
/// of that is expressible as this module's ready-to-report message bytes.
pub enum RegsubError<Err> {
    /// An option, argument, pattern or command-prefix error from `regsub`.
    Regex(RegexError),
    /// The `-command` prefix's evaluation failed.
    Eval(Err),
}

impl<Err> From<RegexError> for RegsubError<Err> {
    fn from(e: RegexError) -> Self {
        RegsubError::Regex(e)
    }
}

/// Split a `-command` prefix into its words (C's `TclListObjGetElements` on
/// `objv[2]`), rejecting an empty one.
///
/// tclsh 9.0.4 / 9.1b0:
///   % regsub -command {a} abc {}
///   command prefix must be a list of at least one element
fn command_prefix(subspec: &[u8]) -> Result<Vec<Vec<u8>>, RegexError> {
    let text = core::str::from_utf8(subspec)
        .map_err(|_| RegexError::new(b"command prefix must be a valid list".to_vec()))?;
    let words = tcl_syntax::list::split_list(text)
        .map_err(|e| RegexError::new(e.message().as_bytes().to_vec()))?;
    if words.is_empty() {
        return Err(RegexError::new(
            b"command prefix must be a list of at least one element".to_vec(),
        ));
    }
    Ok(words
        .into_iter()
        .map(|w| w.into_owned().into_bytes())
        .collect())
}

/// Scan `regsub`'s leading options against `options`, returning the shared
/// compile/`-all`/`-start` state, whether `-command` was given, and the index
/// of the first non-option argument.
///
/// # Errors
/// A bad option, in `options`' own noun and enumeration.
fn regsub_option_scan(
    args: &[&[u8]],
    version: TclVersion,
) -> Result<(Common, bool, usize), RegexError> {
    let options = regsub_options(version);
    let mut c = Common::for_release(version);
    let mut command = false;
    let mut i = 0;
    while i < args.len() {
        let name = args[i];
        if name.first() != Some(&b'-') {
            break;
        }
        let idx = options.index_of_cmd(name)?;
        i += 1;
        // Matched by name, not by table index: the 8.x and 9.x tables list the
        // same options in different orders (see the tables above), so an index
        // means nothing without knowing which one answered.
        match options.names()[idx] {
            "-all" => c.all = true,
            "-command" => command = true,
            "-expanded" => c.flags.expanded = true,
            "-line" => {
                c.flags.linestop = true;
                c.flags.lineanchor = true;
            }
            "-linestop" => c.flags.linestop = true,
            "-lineanchor" => c.flags.lineanchor = true,
            "-nocase" => c.flags.nocase = true,
            "-start" => match args.get(i) {
                Some(v) => {
                    c.set_start(v, version)?;
                    i += 1;
                }
                // A trailing `-start` ends the options (C's `goto
                // endOfForLoop`); the caller's arity check then reports it.
                None => break,
            },
            // `--`: explicit end of options.
            _ => break,
        }
    }
    Ok((c, command, i))
}

/// Drive `regsub` over the engine `E`, **without** a script evaluator. `args`
/// is the command's arguments without the command name; the result string +
/// count + optional var name are returned for the adapter to apply.
///
/// The option table is 9.0's (this crate's baseline), so `-command` parses —
/// but serving it means running a Tcl command prefix, which this entry point
/// has no way to do. It therefore refuses, and, like C, only once a
/// substitution is actually due: a `-command` call whose pattern never matches
/// still returns the subject unchanged, and an unusable command prefix is still
/// rejected up front, both as tclsh 9.0.4 does. A caller that *can* evaluate —
/// a runtime rather than the registry's const-folder — calls [`regsub_eval`]
/// instead and gets `-command` for real.
///
/// # Errors
/// Option/arg/compile errors as ready-to-report [`RegexError`] messages.
pub fn regsub<E: RegexEngine>(args: &[&[u8]]) -> Result<RegsubResult, RegexError>
where
    E::Regex: 'static,
{
    regsub_eval::<E, RegexError>(args, TclVersion::V9_0, |_| {
        Err(RegexError::new(
            b"regsub -command is not yet supported".to_vec(),
        ))
    })
    .map_err(|e| match e {
        RegsubError::Regex(e) | RegsubError::Eval(e) => e,
    })
}

/// `regsub` on the analysis path for `version`: compiled through the
/// thread's bounded pattern cache, each search under `analysis`' limits, and
/// a match that established nothing kept typed. A `-command` substitution
/// runs a script this path cannot, so one that is due declines
/// `FormUnsupported` — never the unsubstituted text, which would claim that
/// nothing matched.
///
/// # Errors
/// [`RegexFailure::Error`] for the error the command raises;
/// [`RegexFailure::Declined`] as for [`regexp_analysis`], and for a due
/// `-command` substitution.
pub fn regsub_analysis<E: RegexEngine>(
    args: &[&[u8]],
    version: TclVersion,
    analysis: &mut AnalysisMatch<'_>,
) -> Result<RegsubResult, RegexFailure>
where
    E::Regex: 'static,
{
    regsub_run::<E, RegexFailure>(
        args,
        version,
        |_| {
            Err(RegexFailure::Declined(PrecisionDecline::FormUnsupported {
                option: "regsub -command",
            }))
        },
        &mut Run::Analysis(analysis),
    )
    .map_err(|failure| match failure {
        RunFailure::Regex(error) => RegexFailure::Error(error),
        RunFailure::Eval(failure) => failure,
        RunFailure::Declined(decline) => RegexFailure::Declined(decline),
    })
}

/// A `regsub` run's failure on either path.
enum RunFailure<Err> {
    /// `regsub`'s own diagnostic.
    Regex(RegexError),
    /// The `-command` prefix's evaluation failed.
    Eval(Err),
    /// A match established neither a match nor a no-match.
    Declined(PrecisionDecline),
}

impl<Err> From<RegexError> for RunFailure<Err> {
    fn from(error: RegexError) -> Self {
        Self::Regex(error)
    }
}

impl<Err> From<RegexFailure> for RunFailure<Err> {
    fn from(failure: RegexFailure) -> Self {
        match failure {
            RegexFailure::Error(error) => Self::Regex(error),
            RegexFailure::Declined(decline) => Self::Declined(decline),
        }
    }
}

/// Drive `regsub` over the engine `E` for `version`, evaluating a `-command`
/// prefix through `eval`.
///
/// `eval` receives the whole command word list — the prefix's own words
/// followed by the matched text and each submatch (a non-participating
/// submatch is the empty string) — exactly as C hands it to `Tcl_EvalObjv`,
/// and returns the replacement text. It is called once per substitution, so a
/// `-all` run calls it per match; a pattern that never matches never calls it.
///
/// `version` selects C's option table and the noun its errors use, so
/// `-command` is refused before 9.0 in that release's own words rather than
/// served or refused generically.
///
/// # Errors
/// [`RegsubError::Regex`] for `regsub`'s own diagnostics, [`RegsubError::Eval`]
/// for a failing command prefix.
pub fn regsub_eval<E: RegexEngine, Err>(
    args: &[&[u8]],
    version: TclVersion,
    eval: impl FnMut(&[Vec<u8>]) -> Result<Vec<u8>, Err>,
) -> Result<RegsubResult, RegsubError<Err>>
where
    E::Regex: 'static,
{
    regsub_run::<E, Err>(args, version, eval, &mut Run::Runtime).map_err(|failure| match failure {
        RunFailure::Regex(error) => RegsubError::Regex(error),
        RunFailure::Eval(error) => RegsubError::Eval(error),
        RunFailure::Declined(decline) => RegsubError::Regex(decline.into_error()),
    })
}

/// The one `regsub` algorithm both paths run.
fn regsub_run<E: RegexEngine, Err>(
    args: &[&[u8]],
    version: TclVersion,
    mut eval: impl FnMut(&[Vec<u8>]) -> Result<Vec<u8>, Err>,
    run: &mut Run<'_, '_>,
) -> Result<RegsubResult, RunFailure<Err>>
where
    E::Regex: 'static,
{
    let (c, command, i) = regsub_option_scan(args, version)?;

    let rest = &args[i..];
    if rest.len() < 3 || rest.len() > 4 {
        return Err(wrong_args(REGSUB_USAGE).into());
    }
    let pattern = rest[0];
    let str_bytes = rest[1];
    let subspec = rest[2];
    let var = rest.get(3).map(|&v| v.to_vec());

    // C splits and checks the command prefix *before* the match loop, so an
    // unusable prefix is an error even when the pattern never matches (tclsh
    // 9.0.4: `regsub -command {z} abc {}` is still `command prefix must be a
    // list of at least one element`).
    let prefix = if command {
        Some(command_prefix(subspec)?)
    } else {
        None
    };

    // Tcl's literal empty-pattern path substitutes before each indexed
    // unit and never at the end. With no explicit offset it needs neither
    // a compiled regexp nor a character-to-byte table (#2170).
    let literal_empty = c.all
        && !command
        && pattern.is_empty()
        && !subspec.iter().any(|&byte| matches!(byte, b'&' | b'\\'));
    if c.start.is_none() && literal_empty {
        return Ok(substitute_before_each_unit(
            subspec,
            str_bytes,
            var,
            version.string_character_model(),
        ));
    }

    let model = version.string_character_model();
    let legacy = model != StringCharacterModel::UnicodeScalars;
    let pattern_model = (legacy && !pattern.is_ascii()).then_some(model);
    let subject = RegexpSubject::with_units(
        str_bytes,
        model,
        legacy && !(str_bytes.is_ascii() && subspec.is_ascii()),
    );
    let char_len = subject.units.len();
    let re = run.compile_with_pattern_model::<E>(pattern, c.flags, version, pattern_model)?;
    let nsubs = E::nsub(&re.borrow());
    let mut offset = c.offset(char_len, version)?;

    if offset == 0 && literal_empty {
        return Ok(substitute_before_each_unit(subspec, str_bytes, var, model));
    }

    let mut result = RegsubOutput::new(&subject, model);
    let mut count: i64 = 0;

    let start = offset;
    while offset <= char_len {
        let answer = search_from::<E>(run, &re, &subject.units, start, offset, version, notbol_at);
        if let RegexpPrecision::Declined(decline) = answer {
            // A search cut short is not a no-match: the unsubstituted text
            // would claim nothing matched.
            return Err(RunFailure::Declined(decline));
        }
        let Some(matches) = answer.match_vector() else {
            break;
        };
        if count == 0 && offset > 0 {
            // Copy the skipped prefix when a `-start` offset was given.
            result.subject(0, offset);
        }
        count += 1;

        let m0 = matches[0];
        // Text before this match.
        result.subject(offset, m0.so);
        if let Some(prefix) = prefix.as_ref() {
            // `-command`: the prefix's words, then the whole match and each
            // submatch as further words, evaluated as one command whose result
            // is the replacement (C builds the same word list for
            // `Tcl_EvalObjv`).
            let mut words = prefix.clone();
            words.extend((0..=nsubs).map(|k| match matches.get(k) {
                Some(rm) if rm.so != NO_MATCH => subject.range_bytes(rm.so, rm.eo),
                // A submatch that did not participate is an empty word, not a
                // missing one (tclsh 9.0.4: `regsub -command {(a)|(b)} ab cap`
                // passes `a a {}`).
                _ => Vec::new(),
            }));
            result.literal(&eval(&words).map_err(RunFailure::Eval)?);
        } else {
            // The substitution spec, with `&`/`\N` expanded.
            apply_subspec(&mut result, subspec, &matches, nsubs);
        }

        // Advance, always consuming at least one char on an empty match.
        if m0.eo == offset {
            if offset < char_len {
                result.subject(offset, offset + 1);
            }
            offset += 1;
        } else {
            offset = m0.eo;
            if m0.so == m0.eo {
                if offset < char_len {
                    result.subject(offset, offset + 1);
                }
                offset += 1;
            }
        }
        if !c.all {
            break;
        }
    }

    let text = if count == 0 {
        str_bytes.to_vec()
    } else {
        if offset < char_len {
            result.subject(offset, char_len);
        }
        result.finish()
    };

    Ok(RegsubResult { text, count, var })
}

/// A `regsub` result under construction. Releases that index other units
/// than scalars rebuild the text from those units, as Tcl appends them.
struct RegsubOutput<'s, 'a> {
    subject: &'s RegexpSubject<'a>,
    model: StringCharacterModel,
    bytes: Vec<u8>,
    units: Vec<u32>,
}

impl<'s, 'a> RegsubOutput<'s, 'a> {
    fn new(subject: &'s RegexpSubject<'a>, model: StringCharacterModel) -> Self {
        Self {
            subject,
            model,
            bytes: Vec::new(),
            units: Vec::new(),
        }
    }

    fn subject(&mut self, from: usize, to: usize) {
        if let Some(offsets) = &self.subject.byte_offsets {
            self.bytes
                .extend_from_slice(slice_match(self.subject.bytes, offsets, from, to));
        } else {
            let units = self.subject.units.get(from..to).unwrap_or_default();
            self.units.extend(units);
        }
    }

    fn literal(&mut self, text: &[u8]) {
        if self.subject.byte_offsets.is_some() {
            self.bytes.extend_from_slice(text);
        } else {
            self.units
                .extend(TclText::from_bytes(text.to_vec()).indexed_units(self.model));
        }
    }

    fn finish(self) -> Vec<u8> {
        if self.subject.byte_offsets.is_some() {
            self.bytes
        } else {
            TclText::from_codepoints(self.units).as_bytes().to_vec()
        }
    }
}

/// Insert a replacement before each release-specific unit, including
/// the isolated surrogate halves Tcl 8.6 can hold between replacements.
fn substitute_before_each_unit(
    subspec: &[u8],
    bytes: &[u8],
    var: Option<Vec<u8>>,
    model: StringCharacterModel,
) -> RegsubResult {
    let mut text = Vec::with_capacity(bytes.len());
    let mut count = 0usize;
    let mut remaining = bytes;
    while let Some((point, width)) = tcl_syntax::utf::decode(remaining) {
        let (encoded, rest) = remaining.split_at(width);
        let mut units = [0; 4];
        let addressed = model.address_codepoint(point.unsigned_abs(), &mut units);
        if addressed == 1 {
            text.extend_from_slice(subspec);
            text.extend_from_slice(encoded);
        } else {
            for &unit in &units[..addressed] {
                text.extend_from_slice(subspec);
                tcl_syntax::text::push_codepoint(&mut text, unit);
            }
        }
        count += addressed;
        remaining = rest;
    }
    RegsubResult {
        text,
        count: i64::try_from(count).unwrap_or(i64::MAX),
        var,
    }
}

/// A capture reference in a cooked regsub template, with its byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplacementReference {
    /// The capture number. Zero denotes the entire match.
    pub group: u8,
    /// The exact byte range in the supplied template.
    pub range: std::ops::Range<usize>,
}

/// Find capture references using the same grammar as regsub execution.
/// Tcl word substitution has already been applied to the supplied template.
pub fn replacement_references(template: &[u8]) -> impl Iterator<Item = ReplacementReference> + '_ {
    replacement_directives(template).filter_map(|(range, directive)| match directive {
        ReplacementDirective::Capture(group) => Some(ReplacementReference { group, range }),
        ReplacementDirective::Literal(_) => None,
    })
}

enum ReplacementDirective {
    Capture(u8),
    Literal(u8),
}

fn replacement_directives(
    template: &[u8],
) -> impl Iterator<Item = (std::ops::Range<usize>, ReplacementDirective)> + '_ {
    let mut index = 0;
    std::iter::from_fn(move || {
        while let Some(&byte) = template.get(index) {
            let start = index;
            index += 1;
            let directive = match byte {
                b'&' => ReplacementDirective::Capture(0),
                b'\\' => {
                    let directive = match template.get(index).copied() {
                        Some(d @ b'0'..=b'9') => ReplacementDirective::Capture(d - b'0'),
                        Some(d @ (b'\\' | b'&')) => ReplacementDirective::Literal(d),
                        _ => continue,
                    };
                    index += 1;
                    directive
                }
                _ => continue,
            };
            return Some((start..index, directive));
        }
        None
    })
}

/// Expand a `regsub` substitution spec into `out`: `&` / `\0` → whole match,
/// `\N` → capture group N, `\\` → `\`, `\&` → `&`; any other run is copied
/// verbatim. Mirrors the `wsubspec` scan in `Tcl_RegsubObjCmd`.
fn apply_subspec(out: &mut RegsubOutput<'_, '_>, sub: &[u8], matches: &[RegMatch], nsubs: usize) {
    let mut run = 0;
    for (range, directive) in replacement_directives(sub) {
        out.literal(&sub[run..range.start]);
        match directive {
            ReplacementDirective::Literal(byte) => out.literal(&[byte]),
            ReplacementDirective::Capture(group) => {
                let idx = usize::from(group);
                if idx <= nsubs
                    && let Some(rm) = matches.get(idx)
                    && rm.so != NO_MATCH
                {
                    out.subject(rm.so, rm.eo);
                }
            }
        }
        run = range.end;
    }
    out.literal(&sub[run..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_reference_ranges_follow_template_escapes() {
        let template = r"é&\0\89\&\\9\q";
        let references: Vec<_> = replacement_references(template.as_bytes())
            .map(|reference| (reference.group, &template[reference.range]))
            .collect();
        assert_eq!(references, [(0, "&"), (0, r"\0"), (8, r"\8")]);
    }

    #[test]
    fn resolve_start_handles_integer_and_end_forms() {
        for release in [
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            let resolve = |word| resolve_start_checked(word, 10, release);
            assert_eq!(resolve(b"5").unwrap(), 5);
            assert_eq!(resolve(b"0").unwrap(), 0);
            assert_eq!(resolve(b"end").unwrap(), 10);
            assert_eq!(resolve(b"end-2").unwrap(), 8);
            assert_eq!(resolve(b"end+1").unwrap(), 11);
            assert_eq!(resolve(b"1+1").unwrap(), 2);
            assert_eq!(resolve(b"0x2").unwrap(), 2);
            assert_eq!(resolve(b"+5").unwrap(), 5);
            assert_eq!(resolve(b"-3").unwrap(), 0);
            assert!(resolve(b"bad").is_err());
            assert!(resolve(b"end - 2").is_err());
            assert_eq!(resolve_start_checked(b"end", 0, release).unwrap(), 0);
        }
    }

    #[test]
    fn resolve_start_keeps_the_wide_index_sentinels() {
        let resolve = |word| resolve_start_checked(word, 10, TclVersion::V9_0);
        assert_eq!(
            resolve(b"end+9223372036854775800").unwrap(),
            usize::try_from(i64::MAX - 1).unwrap_or(usize::MAX - 1)
        );
        assert_eq!(resolve(b"end-9223372036854775800").unwrap(), 0);
        assert_eq!(resolve(b"end+99999999999999999999999").unwrap(), 11);
    }

    #[test]
    fn slice_match_guards_out_of_range_engine_offsets() {
        // The byte-offset slice must never index-panic on a (foreign)
        // engine offset past the char→byte table or with `eo < so`.
        let bytes = b"hello";
        let byteoff = [0usize, 1, 2, 3, 4, 5]; // 5 chars + final len
        assert_eq!(slice_match(bytes, &byteoff, 1, 4), b"ell");
        // `eo` past the table → empty, not a panic.
        assert_eq!(slice_match(bytes, &byteoff, 0, 99), b"");
        // `so` past the table → empty.
        assert_eq!(slice_match(bytes, &byteoff, 99, 100), b"");
        // Inverted range → empty.
        assert_eq!(slice_match(bytes, &byteoff, 4, 1), b"");
        // The `NO_MATCH` sentinel as an index → empty (never indexes).
        assert_eq!(slice_match(bytes, &byteoff, NO_MATCH, NO_MATCH), b"");
    }

    /// A throwaway `ValueOps` whose `new_list` renders real Tcl list syntax, so
    /// an assertion reads exactly as tclsh prints the answer.
    #[derive(Default)]
    struct ListOps;

    impl ValueOps for ListOps {
        type Value = String;
        fn new_str(&mut self, s: &str) -> String {
            s.to_owned()
        }
        fn new_int(&mut self, n: i64) -> String {
            n.to_string()
        }
        fn new_double(&mut self, f: f64) -> String {
            tcl_syntax::number::format_double(f)
        }
        fn new_bool(&mut self, b: bool) -> String {
            (if b { "1" } else { "0" }).to_owned()
        }
        fn new_list(&mut self, items: Vec<String>) -> String {
            tcl_syntax::list::join_list(items)
        }
        fn as_str(&mut self, v: &String) -> std::rc::Rc<str> {
            std::rc::Rc::from(v.as_str())
        }
        fn as_int(&mut self, v: &String) -> Result<i64, tcl_syntax::value::ValueError> {
            v.parse()
                .map_err(|_| tcl_syntax::value::ValueError::NotInteger(v.clone()))
        }
        fn as_double(&mut self, _v: &String) -> Result<f64, tcl_syntax::value::ValueError> {
            Ok(0.0)
        }
        fn as_bool(&mut self, _v: &String) -> Result<bool, tcl_syntax::value::ValueError> {
            Ok(false)
        }
        fn list_elements(
            &mut self,
            v: &String,
        ) -> Result<Vec<String>, tcl_syntax::value::ValueError> {
            Ok(v.split_whitespace().map(str::to_owned).collect())
        }
    }

    /// A stand-in engine for the *plumbing* tests. `regexp -about` and `regsub
    /// -command` are pure plumbing over `nsub` / `info_names` / `exec`, so a
    /// deliberately trivial provider exercises them without dragging the real
    /// ARE engine (a different crate) into this one's unit tests.
    ///
    /// Its pattern language: the text matches **literally** once `(` and `)`
    /// are dropped, `nsub` is the number of `(`, and every participating
    /// subexpression reports the whole match. A pattern of `!bad` fails to
    /// compile, so the compile-error path is reachable.
    struct LiteralEngine;

    struct LiteralRe {
        text: Vec<u32>,
        nsub: usize,
    }

    impl RegexEngine for LiteralEngine {
        type Regex = LiteralRe;

        fn compile(pattern: &[u8], _flags: RegexFlags) -> Result<LiteralRe, Vec<u8>> {
            if pattern == b"!bad" {
                return Err(b"brackets [] not balanced".to_vec());
            }
            let (cps, _) = decode_utf8(pattern);
            Ok(LiteralRe {
                nsub: cps.iter().filter(|&&c| c == u32::from(b'(')).count(),
                text: cps
                    .into_iter()
                    .filter(|&c| c != u32::from(b'(') && c != u32::from(b')'))
                    .collect(),
            })
        }

        fn nsub(re: &LiteralRe) -> usize {
            re.nsub
        }

        fn exec(
            re: &mut LiteralRe,
            cps: &[u32],
            offset: usize,
            _notbol: bool,
        ) -> RegexpPrecision<RegMatch> {
            let n = re.text.len();
            let at = cps
                .len()
                .checked_sub(n)
                .and_then(|last| (offset..=last).find(|&i| cps[i..i + n] == re.text[..]));
            let Some(at) = at else {
                return RegexpPrecision::NoMatch;
            };
            let whole = RegMatch { so: at, eo: at + n };
            RegexpPrecision::exact(&core::iter::repeat_n(whole, re.nsub + 1).collect::<Vec<_>>())
        }

        const IDENTITY: EngineIdentity = EngineIdentity {
            name: "literal",
            revision: 1,
        };
    }

    /// The same engine with `re_info` flags, to prove `-about` renders the
    /// engine's list in the engine's order.
    struct FlaggyEngine;

    impl RegexEngine for FlaggyEngine {
        type Regex = LiteralRe;
        fn compile(pattern: &[u8], flags: RegexFlags) -> Result<LiteralRe, Vec<u8>> {
            LiteralEngine::compile(pattern, flags)
        }
        fn nsub(re: &LiteralRe) -> usize {
            re.nsub
        }
        fn info_names(_re: &LiteralRe) -> Vec<&'static str> {
            vec!["REG_UNONPOSIX", "REG_ULOCALE"]
        }
        fn exec(
            re: &mut LiteralRe,
            cps: &[u32],
            offset: usize,
            notbol: bool,
        ) -> RegexpPrecision<RegMatch> {
            LiteralEngine::exec(re, cps, offset, notbol)
        }

        const IDENTITY: EngineIdentity = EngineIdentity {
            name: "flaggy",
            revision: 1,
        };
    }

    /// An engine whose every search stops: what a search that ran out of
    /// budget looks like to the plumbing.
    struct StoppingEngine;

    impl RegexEngine for StoppingEngine {
        type Regex = LiteralRe;
        fn compile(pattern: &[u8], flags: RegexFlags) -> Result<LiteralRe, Vec<u8>> {
            LiteralEngine::compile(pattern, flags)
        }
        fn nsub(re: &LiteralRe) -> usize {
            re.nsub
        }
        fn exec(
            _re: &mut LiteralRe,
            _cps: &[u32],
            _offset: usize,
            _notbol: bool,
        ) -> RegexpPrecision<RegMatch> {
            RegexpPrecision::Declined(PrecisionDecline::FuelExhausted { spent: 7 })
        }
        const IDENTITY: EngineIdentity = EngineIdentity {
            name: "stopping",
            revision: 1,
        };
    }

    /// A search that established neither a match nor a no-match is raised on
    /// the runtime path — never a count of 0, never the unsubstituted text —
    /// and kept typed on the analysis path.
    #[test]
    fn a_stopped_search_is_raised_at_run_time_and_typed_in_analysis() {
        let raised =
            b"error while matching regular expression: the search exceeded its work budget";
        let mut ops = ListOps;
        assert!(matches!(
            regexp::<ListOps, StoppingEngine>(&mut ops, &[b"abc", b"xabcx"], TclVersion::V9_0),
            Err(RegexError { message, .. }) if message == raised
        ));
        assert!(matches!(
            regsub::<StoppingEngine>(&[b"abc", b"xabcx", b"-"]),
            Err(RegexError { message, .. }) if message == raised
        ));
        let mut charge = |_: u64| true;
        let mut analysis = AnalysisMatch {
            target: (None, None),
            charge: &mut charge,
            limits: MatchLimits::default(),
            resume_differs: false,
        };
        assert!(matches!(
            regexp_analysis::<ListOps, StoppingEngine>(
                &mut ops,
                &[b"abc", b"xabcx"],
                TclVersion::V9_0,
                &mut analysis
            ),
            Err(RegexFailure::Declined(PrecisionDecline::FuelExhausted {
                spent: 7
            }))
        ));
        assert!(matches!(
            regsub_analysis::<StoppingEngine>(
                &[b"abc", b"xabcx", b"-"],
                TclVersion::V9_0,
                &mut analysis
            ),
            Err(RegexFailure::Declined(PrecisionDecline::FuelExhausted {
                spent: 7
            }))
        ));
    }

    /// The analysis path compiles through the thread's cache: a pattern is
    /// charged its length squared once, then served from the cache; a
    /// different target is a different key; a refused charge is `Cancelled`
    /// and caches nothing; and a `-command` substitution that is due
    /// declines rather than answer with the unsubstituted text.
    #[test]
    fn the_pattern_cache_charges_a_compile_once_per_key() {
        let mut ops = ListOps;
        let mut ledger: Vec<u64> = Vec::new();
        let mut charge = |units: u64| {
            ledger.push(units);
            true
        };
        {
            let mut analysis = AnalysisMatch {
                target: (None, None),
                charge: &mut charge,
                limits: MatchLimits::default(),
                resume_differs: false,
            };
            for _ in 0..2 {
                let answer = regexp_analysis::<ListOps, LiteralEngine>(
                    &mut ops,
                    &[b"cached-abc", b"xcached-abcx"],
                    TclVersion::V9_0,
                    &mut analysis,
                );
                assert!(matches!(answer, Ok(RegexpResult::Count { count: 1, .. })));
            }
            // Another target is another key.
            analysis.target = (Some(StringCharacterModel::Utf16CodeUnits), None);
            let answer = regexp_analysis::<ListOps, LiteralEngine>(
                &mut ops,
                &[b"cached-abc", b"xcached-abcx"],
                TclVersion::V9_0,
                &mut analysis,
            );
            assert!(answer.is_ok());
            // A `-command` substitution that is due declines.
            assert!(matches!(
                regsub_analysis::<LiteralEngine>(
                    &[b"-command", b"b", b"abc", b"string toupper"],
                    TclVersion::V9_0,
                    &mut analysis
                ),
                Err(RegexFailure::Declined(
                    PrecisionDecline::FormUnsupported { .. }
                ))
            ));
        }
        assert_eq!(
            ledger,
            [100, 100, 1],
            "one compile per key, charged its length squared"
        );
        let mut refuse = |_: u64| false;
        let mut refused = AnalysisMatch {
            target: (None, None),
            charge: &mut refuse,
            limits: MatchLimits::default(),
            resume_differs: false,
        };
        assert!(matches!(
            regexp_analysis::<ListOps, LiteralEngine>(
                &mut ops,
                &[b"uncached", b"x"],
                TclVersion::V9_0,
                &mut refused
            ),
            Err(RegexFailure::Declined(PrecisionDecline::Cancelled))
        ));
    }

    #[test]
    fn regexp_indexed_patterns_do_not_reuse_scalar_patterns_from_the_cache() {
        let subject = "a𝄞b".as_bytes();
        let pattern = "𝄞".as_bytes();
        let mut ledger = Vec::new();
        let mut charge = |units| {
            ledger.push(units);
            true
        };
        let mut analysis = AnalysisMatch {
            target: (Some(StringCharacterModel::BmpCharsElseUtf8Bytes), None),
            charge: &mut charge,
            limits: MatchLimits::default(),
            resume_differs: false,
        };
        let mut ops = ListOps;

        let scalar = regsub_analysis::<LiteralEngine>(
            &[pattern, subject, b"x"],
            TclVersion::V9_0,
            &mut analysis,
        )
        .expect("regsub uses the scalar pattern");
        assert_eq!(scalar.text, b"axb");
        for _ in 0..2 {
            let indexed = regexp_analysis::<ListOps, LiteralEngine>(
                &mut ops,
                &[b"-indices", b"-inline", pattern, subject],
                TclVersion::V8_4,
                &mut analysis,
            );
            assert!(matches!(indexed, Ok(RegexpResult::Inline(text)) if text == "{1 4}"));
        }
        assert_eq!(ledger, [16, 16]);
    }

    /// The runtime keeps its release's answer, and a watched run tells that
    /// another patch release would give a different one.
    #[test]
    fn a_watched_run_tells_when_the_patch_release_matters() {
        let run = |target, version, args: &[&[u8]]| {
            let (answer, differed) = watching_resumes(target, || {
                regexp::<ListOps, LiteralEngine>(&mut ListOps, args, version)
            });
            let Ok(RegexpResult::Count { count, .. }) = answer else {
                panic!("a count");
            };
            (count, differed)
        };
        let empty: &[&[u8]] = &[b"-all", b"", b"abc"];
        let (v8_6, v9_0, v9_1) = (TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1);
        for (target, version, answer) in [
            (Some(v8_6), v8_6, (4, true)),
            (Some(v9_0), v9_0, (4, true)),
            (Some(v9_1), v9_1, (3, false)),
            (Some(v9_1), v9_0, (4, true)),
            (None, v9_0, (4, true)),
        ] {
            assert_eq!(run(target, version, empty), answer, "{target:?}");
            let plain: &[&[u8]] = &[b"-all", b"a", b"aba"];
            assert_eq!(run(target, version, plain), (2, false), "{target:?}");
            assert_eq!(run(target, version, &empty[1..]), (1, false), "{target:?}");
        }
    }

    /// The cache's bound is retained bytes: filling it past
    /// [`PATTERN_CACHE_BYTES`] evicts the coldest entries, and it never
    /// holds more.
    #[test]
    fn the_pattern_cache_stays_within_its_byte_bound() {
        let mut ops = ListOps;
        let mut charge = |_: u64| true;
        let mut analysis = AnalysisMatch {
            target: (None, None),
            charge: &mut charge,
            limits: MatchLimits::default(),
            resume_differs: false,
        };
        for n in 0..6u8 {
            let mut pattern = vec![b'q'; 1024 * 1024];
            pattern[0] = b'a' + n;
            let answer = regexp_analysis::<ListOps, LiteralEngine>(
                &mut ops,
                &[&pattern, b"z"],
                TclVersion::V9_0,
                &mut analysis,
            );
            assert!(matches!(answer, Ok(RegexpResult::Count { count: 0, .. })));
            assert!(pattern_cache_retained_bytes() <= PATTERN_CACHE_BYTES);
        }
        assert!(
            pattern_cache_retained_bytes() >= 3 * 1024 * 1024,
            "the cache keeps what fits"
        );
    }

    /// The runtime reuses a pattern under the same flags and units only, and
    /// keeps a bounded number of them.
    #[test]
    fn the_runtime_pattern_cache_reuses_equal_compilations_only() {
        let compile = |pattern: &[u8], flags, model| {
            compile_for_runtime::<LiteralEngine>(pattern, flags, model).expect("compiles")
        };
        let plain = RegexFlags::default();
        let nocase = RegexFlags {
            nocase: true,
            ..plain
        };
        let first = compile(b"pat", plain, None);
        assert!(Rc::ptr_eq(&first, &compile(b"pat", plain, None)));
        assert!(!Rc::ptr_eq(&first, &compile(b"pat", nocase, None)));
        let legacy = Some(StringCharacterModel::Utf16CodeUnits);
        assert!(!Rc::ptr_eq(&first, &compile(b"pat", plain, legacy)));
        for n in 0..RUNTIME_PATTERNS {
            compile(format!("p{n}").as_bytes(), plain, None);
        }
        RUNTIME_PATTERN_CACHE
            .with(|cache| assert_eq!(cache.borrow().entries.len(), RUNTIME_PATTERNS));
        assert!(!Rc::ptr_eq(&first, &compile(b"pat", plain, None)));
    }

    fn about(args: &[&[u8]]) -> Result<String, String> {
        let mut ops = ListOps;
        match regexp::<ListOps, LiteralEngine>(&mut ops, args, TclVersion::V9_0) {
            Ok(RegexpResult::Inline(v)) => Ok(v),
            Ok(RegexpResult::Count { count, .. }) => Ok(count.to_string()),
            Err(RegexError { message: m, .. }) => Err(String::from_utf8_lossy(&m).into_owned()),
        }
    }

    #[test]
    fn regexp_about_reports_the_subexpression_count_and_info_list() {
        // Regression (#2124): `-about` was refused outright with `regexp -about
        // is not yet supported`, on every release. tclsh 8.4.20, 8.5.19,
        // 8.6.18, 9.0.4 and 9.1b0 all answer:
        //   % regexp -about {a(b)c}        ;# 1 {}
        //   % regexp -about abc            ;# 0 {}
        //   % regexp -about {(a)(b)}       ;# 2 {}
        //   % regexp -about {(a)} extraarg ;# 1 {}   (the subject is ignored)
        assert_eq!(about(&[b"-about", b"a(b)c"]).unwrap(), "1 {}");
        assert_eq!(about(&[b"-about", b"abc"]).unwrap(), "0 {}");
        assert_eq!(about(&[b"-about", b"(a)(b)"]).unwrap(), "2 {}");
        assert_eq!(about(&[b"-about", b"(a)", b"extraarg"]).unwrap(), "1 {}");
        assert_eq!(about(&[b"-about", b"--", b"(a)"]).unwrap(), "1 {}");
        // `-all`/`-indices`/`-start` are ignored in about mode, and `-nocase`
        // only reaches the compile.
        assert_eq!(about(&[b"-all", b"-about", b"(a)"]).unwrap(), "1 {}");
        assert_eq!(about(&[b"-about", b"-indices", b"(a)"]).unwrap(), "1 {}");
        assert_eq!(
            about(&[b"-about", b"-start", b"3", b"(a)"]).unwrap(),
            "1 {}"
        );
        // The engine's `re_info` names become the second element, in order.
        let mut ops = ListOps;
        let Ok(RegexpResult::Inline(v)) =
            regexp::<ListOps, FlaggyEngine>(&mut ops, &[b"-about", b"(a)"], TclVersion::V9_0)
        else {
            panic!("-about must answer")
        };
        assert_eq!(v, "1 {REG_UNONPOSIX REG_ULOCALE}");
    }

    #[test]
    fn regexp_about_keeps_cs_arity_and_inline_rules() {
        // C's arity bound is `(objc - i) < (2 - about)`, so `-about` needs the
        // pattern and nothing more, but a bare `regexp -about` is still a
        // wrong-# args (tclsh 8.6.18/9.0.4/9.1b0 word it with `?-option ...?`).
        assert_eq!(
            about(&[b"-about"]).unwrap_err(),
            "wrong # args: should be \"regexp ?-option ...? exp string \
             ?matchVar? ?subMatchVar ...?\""
        );
        assert_eq!(
            about(&[b"-about", b"--"]).unwrap_err(),
            "wrong # args: should be \"regexp ?-option ...? exp string \
             ?matchVar? ?subMatchVar ...?\""
        );
        // C checks `-inline` before branching to `-about`, so the mix error
        // wins — tclsh 8.4.20 through 9.1b0:
        //   % regexp -about -inline {(a)}
        //   regexp match variables not allowed when using -inline
        assert_eq!(
            about(&[b"-about", b"-inline", b"(a)"]).unwrap_err(),
            "regexp match variables not allowed when using -inline"
        );
        // A bad pattern is still a compile error, not an about answer.
        assert_eq!(
            about(&[b"-about", b"!bad"]).unwrap_err(),
            "cannot compile regular expression pattern: brackets [] not balanced"
        );
        // Without `-about`, the ordinary two-argument minimum still applies.
        assert_eq!(
            about(&[b"(a)"]).unwrap_err(),
            "wrong # args: should be \"regexp ?-option ...? exp string \
             ?matchVar? ?subMatchVar ...?\""
        );
    }

    #[test]
    fn compile_error_prefix_follows_the_release() {
        // tclsh 8.4.20 / 8.5.19 / 8.6.18 vs 9.0.4 / 9.1.0:
        //   % regexp {[a} b
        //   couldn't compile regular expression pattern: brackets [] not balanced
        //   cannot compile regular expression pattern: brackets [] not balanced
        for (version, verb) in [
            (TclVersion::V8_4, "couldn't"),
            (TclVersion::V8_5, "couldn't"),
            (TclVersion::V8_6, "couldn't"),
            (TclVersion::V9_0, "cannot"),
            (TclVersion::V9_1, "cannot"),
        ] {
            let want =
                format!("{verb} compile regular expression pattern: brackets [] not balanced");
            for args in [&[b"!bad".as_slice(), b"x"][..], &[b"-about", b"!bad"]] {
                let mut ops = ListOps;
                let Err(RegexError { message: m, .. }) =
                    regexp::<ListOps, LiteralEngine>(&mut ops, args, version)
                else {
                    panic!("{version:?}: a bad pattern must not compile")
                };
                assert_eq!(String::from_utf8_lossy(&m), want, "{version:?}");
            }
            assert_eq!(
                regsub_at(version, &[b"!bad", b"x", b"y"]).unwrap_err(),
                want,
                "{version:?}"
            );
        }
    }

    fn regsub_at(version: TclVersion, args: &[&[u8]]) -> Result<(String, i64), String> {
        let joined = |argv: &[Vec<u8>]| {
            let words: Vec<String> = argv
                .iter()
                .map(|w| String::from_utf8_lossy(w).into_owned())
                .collect();
            Ok::<Vec<u8>, String>(format!("<{}>", words.join("|")).into_bytes())
        };
        match regsub_eval::<LiteralEngine, String>(args, version, joined) {
            Ok(r) => Ok((String::from_utf8_lossy(&r.text).into_owned(), r.count)),
            Err(RegsubError::Regex(RegexError { message: m, .. })) => {
                Err(String::from_utf8_lossy(&m).into_owned())
            }
            Err(RegsubError::Eval(e)) => Err(e),
        }
    }

    #[test]
    fn regsub_command_is_refused_before_9_0_in_cs_own_words() {
        // Regression (#2124): `-command` was refused with `regsub -command is
        // not yet supported` on every release, where C has three answers.
        //
        // tclsh8.4.20 and tclsh8.5.19 (`Tcl_GetIndexFromObj`'s noun is
        // "switch" until 8.6, and the table has no `-command`):
        //   % regsub -command {a} abc {string toupper}
        //   bad switch "-command": must be -all, -nocase, -expanded, -line,
        //   -linestop, -lineanchor, -start, or --
        for v in [TclVersion::V8_4, TclVersion::V8_5] {
            assert_eq!(
                regsub_at(v, &[b"-command", b"a", b"abc", b"up"]).unwrap_err(),
                "bad switch \"-command\": must be -all, -nocase, -expanded, \
                 -line, -linestop, -lineanchor, -start, or --",
                "{v:?}"
            );
        }
        // tclsh8.6.18 — same table, the noun becomes "option":
        //   % regsub -command {a} abc {string toupper}
        //   bad option "-command": must be -all, -nocase, -expanded, -line,
        //   -linestop, -lineanchor, -start, or --
        assert_eq!(
            regsub_at(TclVersion::V8_6, &[b"-command", b"a", b"abc", b"up"]).unwrap_err(),
            "bad option \"-command\": must be -all, -nocase, -expanded, -line, \
             -linestop, -lineanchor, -start, or --"
        );
        // The rest of the 8.x enumeration is the 8.x table too, not 9.0's —
        // tclsh8.6.18 `regsub -bogus a b c` prints exactly the same list.
        assert_eq!(
            regsub_at(TclVersion::V8_6, &[b"-bogus", b"a", b"abc", b"x"]).unwrap_err(),
            "bad option \"-bogus\": must be -all, -nocase, -expanded, -line, \
             -linestop, -lineanchor, -start, or --"
        );
        // …while 9.0's own enumeration carries `-command` and puts `-nocase`
        // last but one (tclsh9.0.4 / 9.1b0 `regsub -bogus a b c`).
        assert_eq!(
            regsub_at(TclVersion::V9_0, &[b"-bogus", b"a", b"abc", b"x"]).unwrap_err(),
            "bad option \"-bogus\": must be -all, -command, -expanded, -line, \
             -linestop, -lineanchor, -nocase, -start, or --"
        );
    }

    #[test]
    fn regsub_command_evaluates_the_prefix_from_9_0() {
        // tclsh9.0.4 / 9.1b0 serve `-command` by appending the match and its
        // submatches to the prefix and substituting the result:
        //   % proc cap args {return "<[join $args |]>"}
        //   % regsub -command {(a)(b)} xabcy cap   ;# x<ab|a|b>cy
        //   % regsub -all -command {b} abc {list X} ;# aX bc
        for v in [TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                regsub_at(v, &[b"-command", b"(a)(b)", b"xabcy", b"cap"]).unwrap(),
                ("x<cap|ab|ab|ab>cy".to_owned(), 1),
                "{v:?}"
            );
            // The prefix is a *list*, so its words arrive as separate words.
            assert_eq!(
                regsub_at(v, &[b"-command", b"b", b"abc", b"list X"]).unwrap(),
                ("a<list|X|b>c".to_owned(), 1),
                "{v:?}"
            );
            // `-all` evaluates once per match.
            assert_eq!(
                regsub_at(v, &[b"-all", b"-command", b"b", b"abcb", b"f"]).unwrap(),
                ("a<f|b>c<f|b>".to_owned(), 2),
                "{v:?}"
            );
            // A pattern that never matches returns the subject and never
            // evaluates (tclsh9.0.4: `regsub -command {z} abc {string toupper}`
            // → `abc`).
            assert_eq!(
                regsub_at(v, &[b"-command", b"z", b"abc", b"f"]).unwrap(),
                ("abc".to_owned(), 0),
                "{v:?}"
            );
            // …but an unusable prefix is still rejected, match or no match
            // (tclsh9.0.4: `regsub -command {z} abc {}`).
            assert_eq!(
                regsub_at(v, &[b"-command", b"z", b"abc", b""]).unwrap_err(),
                "command prefix must be a list of at least one element",
                "{v:?}"
            );
            // Without `-command` the subspec is still expanded, not evaluated.
            assert_eq!(
                regsub_at(v, &[b"b", b"abc", b"[&]"]).unwrap(),
                ("a[b]c".to_owned(), 1),
                "{v:?}"
            );
        }
    }

    #[test]
    fn regsub_without_an_evaluator_still_refuses_command() {
        // The evaluator-free `regsub` keeps 9.0's option table (the VM's own
        // tests pin that enumeration) and refuses only when a substitution is
        // actually due — so a non-matching `-command` call still answers.
        let refused = regsub::<LiteralEngine>(&[b"-command", b"a", b"abc", b"f"])
            .err()
            .map(|RegexError { message: m, .. }| String::from_utf8_lossy(&m).into_owned());
        assert_eq!(
            refused.as_deref(),
            Some("regsub -command is not yet supported")
        );
        let Ok(r) = regsub::<LiteralEngine>(&[b"-command", b"z", b"abc", b"f"]) else {
            panic!("a non-matching -command needs no evaluator")
        };
        assert_eq!(
            (String::from_utf8_lossy(&r.text).into_owned(), r.count),
            ("abc".to_owned(), 0)
        );
    }

    #[test]
    fn regsub_all_with_the_literal_empty_pattern_substitutes_once_per_character() {
        // Regression (#2147): `regsub -all {} abc X` counted 4 and produced
        // `XaXbXcX` — the general empty-match rule, one substitution before
        // each character *and* one at end-of-string. C never runs the engine
        // here: a metacharacter-free pattern goes down `Tcl_RegsubObjCmd`'s
        // literal string-map path, whose empty-pattern branch walks the
        // subject's characters and stops at the last one.
        //
        //   % regsub -all {} abc X r ;# 3, r is XaXbXc
        //
        // (tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.4 / 9.1b0 all agree.)
        for v in [
            TclVersion::V8_4,
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            assert_eq!(
                regsub_at(v, &[b"-all", b"", b"abc", b"X"]).unwrap(),
                ("XaXbXc".to_owned(), 3)
            );
            // One character, and a multi-character replacement, so a fix that
            // merely subtracted one from the old count is not enough: the
            // *text* has to lose its trailing replacement too.
            assert_eq!(
                regsub_at(v, &[b"-all", b"", b"a", b"YZ"]).unwrap(),
                ("YZa".to_owned(), 1)
            );
            // An empty subject has no characters, so nothing is substituted —
            // where the general rule (and `regexp -all`) still reports one
            // empty match at offset 0.
            assert_eq!(
                regsub_at(v, &[b"-all", b"", b"", b"X"]).unwrap(),
                (String::new(), 0)
            );
        }
    }

    #[test]
    fn regsub_empty_pattern_special_case_keeps_cs_guard_terms() {
        // Each row here is a way C *declines* its literal string-map path and
        // falls back to the engine's general empty-match rule, which counts
        // one more (a substitution at end-of-string). They are the guard's
        // reason for existing: drop a term and its row swings to the
        // once-per-character answer.
        let v = TclVersion::V9_0;
        // `&` in the substitution spec (C: `strpbrk(subSpec, "&\\")`).
        assert_eq!(
            regsub_at(v, &[b"-all", b"", b"abc", b"&"]).unwrap(),
            ("abc".to_owned(), 4)
        );
        // A backslash in the substitution spec, same C term.
        assert_eq!(
            regsub_at(v, &[b"-all", b"", b"abc", br"\0"]).unwrap(),
            ("abc".to_owned(), 4)
        );
        // A non-zero resolved `-start` (C: `offset == 0`).
        assert_eq!(
            regsub_at(v, &[b"-all", b"-start", b"1", b"", b"abc", b"X"]).unwrap(),
            ("aXbXcX".to_owned(), 3)
        );
        // `-start 0` resolves to 0, so the special case *does* apply.
        assert_eq!(
            regsub_at(v, &[b"-all", b"-start", b"0", b"", b"abc", b"X"]).unwrap(),
            ("XaXbXc".to_owned(), 3)
        );
        // `-command` (C: `command == 0`, 9.0's added term).
        assert_eq!(
            regsub_at(v, &[b"-all", b"-command", b"", b"abc", b"f"]).unwrap(),
            ("<f|>a<f|>b<f|>c<f|>".to_owned(), 4)
        );
        // No `-all` at all: a single substitution at offset 0, untouched.
        assert_eq!(
            regsub_at(v, &[b"", b"abc", b"X"]).unwrap(),
            ("Xabc".to_owned(), 1)
        );
    }

    #[test]
    fn regsub_all_literal_empty_pattern_walks_the_releases_characters() {
        // Regression (#2170): a supplementary subject declined the fast path
        // and the general loop answered one replacement per scalar plus one
        // at end-of-string (2 for U+1D11E on every release). Measured with
        // `regsub -all {} $s X out`, `$s` built as
        // `[encoding convertfrom utf-8 "\xf0\x9d\x84\x9e"]`, `out` read back
        // with `scan … %c` over `split $out {}`, under LANG=C.UTF-8 and
        // unset alike:
        //
        //   subject   8.4.20, 8.5.19                  8.6.18                    9.0.4, 9.1.0
        //   G         4: X 240 X 157 X 132 X 158      2: X 55348 X 56606        1: X 119070
        //   aGb       6: X a X 240 … X 158 X b        4: X a X 55348 X 56606 X b 3: X a X G X b
        //
        // Tcl 8.6.18 puts X between the surrogate halves. Inspect Tcl UTF
        // bytes so a Unicode-only test renderer cannot erase the distinction.
        let g = "\u{1D11E}".as_bytes();
        let a_g_b = "a\u{1D11E}b".as_bytes();
        let latin1 = "\u{F0}\u{9D}\u{84}\u{9E}";
        for v in [TclVersion::V8_4, TclVersion::V8_5] {
            assert_eq!(
                regsub_at(v, &[b"-all", b"", g, b"X"]).unwrap(),
                ("X\u{F0}X\u{9D}X\u{84}X\u{9E}".to_owned(), 4),
                "{v:?}"
            );
            assert_eq!(
                regsub_at(v, &[b"-all", b"", a_g_b, b"X"]).unwrap(),
                ("XaX\u{F0}X\u{9D}X\u{84}X\u{9E}Xb".to_owned(), 6),
                "{v:?}"
            );
            assert_eq!(
                regsub_at(v, &[b"-all", b"", g, b""]).unwrap(),
                (latin1.to_owned(), 4),
                "{v:?}"
            );
        }
        for (subject, expected, count) in [
            (g, b"X\xed\xa0\xb4X\xed\xb4\x9e".as_slice(), 2),
            (a_g_b, b"XaX\xed\xa0\xb4X\xed\xb4\x9eXb".as_slice(), 4),
        ] {
            let result = regsub_eval::<LiteralEngine, ()>(
                &[b"-all", b"", subject, b"X"],
                TclVersion::V8_6,
                |_| unreachable!("literal replacement does not invoke a callback"),
            );
            let Ok(result) = result else {
                panic!("a literal empty pattern must succeed");
            };
            assert_eq!(result.count, count);
            assert_eq!(result.text, expected);
        }
        for v in [TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                regsub_at(v, &[b"-all", b"", g, b"X"]).unwrap(),
                ("X\u{1D11E}".to_owned(), 1),
                "{v:?}"
            );
            assert_eq!(
                regsub_at(v, &[b"-all", b"", a_g_b, b"X"]).unwrap(),
                ("XaX\u{1D11E}Xb".to_owned(), 3),
                "{v:?}"
            );
        }
        // `-start 0` resolves to 0 and takes the same path (8.4.20: 4).
        assert_eq!(
            regsub_at(TclVersion::V8_4, &[b"-all", b"-start", b"0", b"", g, b"<>"])
                .unwrap()
                .1,
            4
        );
    }
}
