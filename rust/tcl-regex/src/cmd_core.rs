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

//! A [`tcl_cmd_core::regex::RegexEngine`] provider backed by this crate, so the
//! shared `regexp` / `regsub` / `lsearch -regexp` / `switch -regexp` command
//! plumbing can drive a faithful Tcl 9 ARE engine — replacing both the C-FFI
//! engine (`runtime/rust`) and the approximate `regex`-crate path (the bytecode
//! VM). Gated behind the `cmd-core` feature so the engine stays dependency-free
//! by default.

use crate::{
    CompileError, EditorInspection, ExecLimits, ExecOutcome, ExecStop, InfoFlag, Regex,
    SyntaxFacts, defs,
};
use tcl_cmd_core::regex::{
    Characters, EngineIdentity, MatchLimits, PrecisionDecline, RegMatch, RegexEngine, RegexEscapes,
    RegexFlags, RegexpPrecision,
};

/// The ARE engine as the shared plumbing's provider.
pub struct AreEngine;

impl AreEngine {
    /// Compile a pattern in the caller's indexed units, returning a located error.
    ///
    /// # Errors
    /// The first compile error under these flags.
    pub fn compile_located(pattern: &[u32], flags: RegexFlags) -> Result<Regex, CompileError> {
        Regex::compile_located(pattern, Self::compile_flags(flags))
    }

    /// Inspect the pattern with the command adapter's effective compile flags.
    ///
    /// # Errors
    /// The first compile error under these flags.
    pub fn inspect(pattern: &[u32], flags: RegexFlags) -> Result<SyntaxFacts, CompileError> {
        Regex::inspect(pattern, Self::compile_flags(flags))
    }

    /// Inspect editor components under the command adapter's effective flags.
    #[must_use]
    pub fn inspect_editor(pattern: &[u32], flags: RegexFlags) -> EditorInspection {
        Regex::inspect_editor_with_error(pattern, Self::compile_flags(flags))
    }

    /// The compile flags that select `escapes`.
    #[must_use]
    pub const fn escape_flags(escapes: RegexEscapes) -> i32 {
        match escapes {
            RegexEscapes::Tcl84 => defs::REG_ESC84,
            RegexEscapes::Tcl86 => defs::REG_ESC86,
            RegexEscapes::Tcl90 => 0,
        }
    }

    /// The compile flags that select `characters`.
    #[must_use]
    pub const fn character_flags(characters: Characters) -> i32 {
        match characters {
            Characters::Tcl84 => defs::REG_CHARS84,
            Characters::Tcl85 => defs::REG_CHARS85,
            Characters::Tcl86 => defs::REG_CHARS86,
            Characters::Tcl90 => defs::REG_CHARS90,
            Characters::Tcl91 => 0,
        }
    }

    fn compile_flags(flags: RegexFlags) -> i32 {
        let mut cflags = defs::REG_ADVANCED;
        if flags.nocase {
            cflags |= defs::REG_ICASE;
        }
        if flags.expanded {
            cflags |= defs::REG_EXPANDED;
        }
        if flags.linestop {
            cflags |= defs::REG_NLSTOP;
        }
        if flags.lineanchor {
            cflags |= defs::REG_NLANCH;
        }
        if flags.z_anchor {
            cflags |= defs::REG_ZANCHOR;
        }
        cflags |= Self::escape_flags(flags.escapes);
        cflags |= Self::character_flags(flags.characters);
        cflags
    }
}

impl RegexEngine for AreEngine {
    type Regex = Regex;

    fn compile(pattern: &[u8], flags: RegexFlags) -> Result<Regex, Vec<u8>> {
        let text = core::str::from_utf8(pattern)
            .map_err(|_| b"invalid UTF-8 in regular expression".to_vec())?;
        let cps: Vec<u32> = text.chars().map(u32::from).collect();
        Self::compile_units(&cps, flags)
    }

    fn compile_units(pattern: &[u32], flags: RegexFlags) -> Result<Regex, Vec<u8>> {
        Self::compile_located(pattern, flags).map_err(|e| e.code.message().as_bytes().to_vec())
    }

    fn nsub(re: &Regex) -> usize {
        re.nsub()
    }

    /// The `re_info` flag names, in `re_info` bit order — what `regexp -about`
    /// reports as the second element of its result.
    ///
    /// This engine records the bits as it compiles, which is the only place
    /// they exist: nothing downstream can recompute "which constructs did this
    /// pattern use" without being a second ARE parser, which is why the trait
    /// defaults to an empty list and the engine that knows overrides it.
    /// `InfoFlag::ALL` is `infonames[]`'s order from `tclRegexp.c`, so the
    /// rendered list matches tclsh element for element — `regexp -about
    /// {(?:a)}` is `0 REG_UNONPOSIX` on 8.4.20 through 9.1b0.
    fn info_names(re: &Regex) -> Vec<&'static str> {
        re.info().flags().into_iter().map(InfoFlag::name).collect()
    }

    fn exec(re: &mut Regex, cps: &[u32], offset: usize, notbol: bool) -> RegexpPrecision<RegMatch> {
        Self::exec_within(re, cps, offset, notbol, MatchLimits::default())
    }

    /// The engine's three-way answer onto the plumbing's: the spans as
    /// [`RegMatch`]es, a completed no-match, and a stopped search as the
    /// decline it is. The work the search spent is added to the caller's
    /// counter, and the search runs under what that counter leaves of the
    /// caller's budget.
    fn exec_within(
        re: &mut Regex,
        cps: &[u32],
        offset: usize,
        notbol: bool,
        limits: MatchLimits<'_>,
    ) -> RegexpPrecision<RegMatch> {
        // A subject beginning at a non-line boundary must still suppress
        // `^` even though its first character is at position zero here.
        let already = limits.spent.map_or(0, std::cell::Cell::get);
        let engine_limits = ExecLimits {
            fuel: limits
                .fuel
                .unwrap_or(crate::MATCH_FUEL)
                .saturating_sub(already),
            cancel: limits.cancel,
        };
        let eflags = if notbol { crate::defs::REG_NOTBOL } else { 0 };
        let (outcome, spent) = re.exec_metered(cps, offset, eflags, &engine_limits);
        if let Some(counter) = limits.spent {
            counter.set(already.saturating_add(spent));
        }
        match outcome {
            ExecOutcome::Matched(groups) => {
                let span = |s: &crate::Span| RegMatch {
                    so: s.start,
                    eo: s.end,
                };
                let whole = groups
                    .first()
                    .copied()
                    .flatten()
                    .map_or(RegMatch { so: 0, eo: 0 }, |s| span(&s));
                RegexpPrecision::Exact {
                    whole,
                    groups: groups
                        .iter()
                        .skip(1)
                        .map(|g| g.as_ref().map(span))
                        .collect(),
                    captures_exact: true,
                }
            }
            ExecOutcome::NoMatch => RegexpPrecision::NoMatch,
            ExecOutcome::Stopped(stop) => RegexpPrecision::Declined(match stop {
                ExecStop::Fuel { spent } => PrecisionDecline::FuelExhausted { spent },
                ExecStop::Depth { limit } => PrecisionDecline::DepthExhausted { limit },
                ExecStop::Cancelled => PrecisionDecline::Cancelled,
            }),
        }
    }

    /// Bumped with any change to what a pattern compiles to or matches.
    const IDENTITY: EngineIdentity = EngineIdentity {
        name: "tcl-regex ARE",
        revision: 2,
    };

    fn retained_bytes(re: &Regex) -> usize {
        re.retained_bytes()
    }
}
