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
//! Checks over the parsed form of a literal C Tcl regular expression: E208,
//! W303 and W316 to W320.

use tcl_cmd_core::regex::{RegexFlags, ReplacementPart, replacement_parts};
use tcl_core_types::DiagCode;
use tcl_dialect::{DialectProfile, TclVersion, model::Family};
use tcl_lexer::Span;
use tcl_regex::{
    Anchor, CaptureParticipation, CompileError, LiteralBranch, RepetitionRiskKind, SyntaxFacts,
};
use tcl_syntax::native_regex::NativeRegexpRecipe;
use tcl_syntax::native_tcl_utf::NativeCPlainChar;

use crate::analyser::types::{Diagnostic, Severity};
use crate::rules::{PatternMatcher, PatternSite};
use network::{host_pattern_findings, network_pattern_findings};
use tcl_lexer::LexerConfig;
use tcl_unit::uri_split::HostPattern;

mod expressions;

pub(super) mod network;
pub(super) mod source;

pub(super) use source::PatternSource;

/// The most pattern text one static inspection reads. The runtime accepts
/// longer patterns under its own budget.
const MAX_INSPECT_BYTES: usize = 512;

/// The most earlier `switch` patterns W320 compares a later one with.
const MAX_EARLIER_BRANCHES: usize = 64;

/// A literal and where its characters were written.
pub(super) struct LiteralSource<'a> {
    pub value: &'a str,
    /// The written characters, when each one maps to source.
    pub source: Option<PatternSource>,
    /// The whole operand, for a finding with no narrower position.
    pub whole: Span,
}

impl LiteralSource<'_> {
    fn at(&self, bytes: Option<std::ops::Range<usize>>) -> Span {
        bytes
            .and_then(|bytes| self.source.as_ref()?.span(bytes))
            .unwrap_or(self.whole)
    }
}

/// How a command uses a pattern.
#[derive(Clone, Copy)]
pub(super) enum RegexUse<'a> {
    /// The command matches with the pattern.
    Match,
    /// The command reports whether the pattern matched.
    Predicate,
    /// An iRules expression operator matches with the pattern. `edit` covers
    /// the operator and its pattern.
    Operator { edit: Option<Span> },
    /// The command only compiles the pattern (`regexp -about`).
    CompileOnly,
    /// The command matches and substitutes this template.
    Replace(&'a LiteralSource<'a>),
}

impl RegexUse<'_> {
    const fn matcher(self) -> Option<PatternMatcher> {
        match self {
            Self::Predicate => Some(PatternMatcher::Predicate),
            Self::Operator { edit } => Some(PatternMatcher::Operator(edit)),
            Self::Match | Self::CompileOnly | Self::Replace(_) => None,
        }
    }

    /// A malformed operator pattern does not stop the rule from loading.
    const fn error_severity(self) -> Severity {
        match self {
            Self::Operator { .. } => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

/// What the registered rules advise about a parsed pattern.
pub(super) type PatternRules<'a> = dyn Fn(&PatternSite<'_>) -> Vec<Diagnostic> + 'a;

/// A pattern parsed as the profile's releases read it.
pub(super) struct Inspection {
    outcome: Result<SyntaxFacts, CompileError>,
    recipe: NativeRegexpRecipe,
}

impl Inspection {
    /// Parse `pattern`. `None` when it is over the inspection budget, the
    /// profile has no C engine, or the releases it covers disagree on whether
    /// the pattern compiles.
    pub(super) fn new(pattern: &str, profile: &DialectProfile, flags: RegexFlags) -> Option<Self> {
        if pattern.len() > MAX_INSPECT_BYTES {
            return None;
        }
        let pinned = profile.runtime_version().map(|version| [version]);
        let versions = match &pinned {
            Some(only) => &only[..],
            None if profile.runtime_core_family() == Some(Family::Tcl) => &TclVersion::ALL[..],
            None => return None,
        };
        let mut selected: Option<Self> = None;
        for &version in versions {
            let recipe = NativeRegexpRecipe::for_version(version);
            let units = recipe.pattern_units(pattern.as_bytes(), NativeCPlainChar::Signed);
            let flags = flags.with_release_escapes(version);
            let outcome = tcl_regex::cmd_core::AreEngine::inspect(&units, flags);
            if selected
                .as_ref()
                .is_some_and(|seen| seen.outcome.is_ok() != outcome.is_ok())
            {
                return None;
            }
            selected = Some(Self { outcome, recipe });
        }
        selected
    }

    /// Bytes of `pattern` that supply the parser units of `span`.
    fn bytes(&self, pattern: &str, span: tcl_regex::Span) -> Option<std::ops::Range<usize>> {
        if span.start >= span.end {
            return None;
        }
        let mut units = 0;
        let mut start = None;
        for (byte, ch) in pattern.char_indices() {
            let end = byte + ch.len_utf8();
            units += self
                .recipe
                .pattern_units(&pattern.as_bytes()[byte..end], NativeCPlainChar::Signed)
                .len();
            if units > span.start {
                start.get_or_insert(byte);
            }
            if units >= span.end {
                return Some(start?..end);
            }
        }
        None
    }
}

/// The findings of one pattern, and its parse when it compiles.
pub(super) fn pattern_findings(
    pattern: &LiteralSource<'_>,
    profile: &DialectProfile,
    flags: RegexFlags,
    use_site: RegexUse<'_>,
    rules: &PatternRules<'_>,
) -> (Vec<Diagnostic>, Option<SyntaxFacts>) {
    let mut out = Vec::new();
    let Some(inspection) = Inspection::new(pattern.value, profile, flags) else {
        return (out, None);
    };
    let at = |span| pattern.at(inspection.bytes(pattern.value, span));
    let facts = match &inspection.outcome {
        Ok(facts) => facts,
        Err(error) => {
            if error.code.is_pattern_error() {
                out.push(Diagnostic::new(
                    DiagCode::E208,
                    at(error.span),
                    format!("Invalid regular expression: {}", error.code.message()),
                    use_site.error_severity(),
                ));
            }
            return (out, None);
        }
    };
    if let RegexUse::Replace(template) = use_site {
        replacement_findings(template, facts, &mut out);
    }
    if !matches!(use_site, RegexUse::CompileOnly) {
        correctness_findings(facts, &at, &mut out);
        repetition_finding(facts, &at, &mut out);
    }
    for (span, message) in network_pattern_findings(pattern.value, facts) {
        out.push(Diagnostic::new(
            DiagCode::W316,
            at(span),
            message,
            Severity::Warning,
        ));
    }
    if let Some(matcher) = use_site.matcher() {
        out.extend(rules(&PatternSite {
            event: None,
            facts,
            matcher,
            operand: pattern.whole,
            locate: &at,
        }));
    }
    (out, inspection.outcome.ok())
}

/// W316 for a pattern of `source` that matches a host value.
#[must_use]
pub fn host_pattern_diagnostics(
    source: &str,
    pattern: &HostPattern,
    profile: &DialectProfile,
) -> Vec<tcl_model::diagnostic::Diagnostic> {
    let config = LexerConfig::for_profile(Some(profile));
    let Some(written) = source.get(pattern.span.as_range()) else {
        return Vec::new();
    };
    let braced = tcl_syntax::word_rules::whole_braced_word(written);
    let quoted = || written.strip_prefix('"')?.strip_suffix('"');
    let content = braced.or_else(quoted);
    let raw = content.unwrap_or(written);
    let Some(value) =
        tcl_lowering::word_values::recorded_word_value(raw, braced.is_some(), &config)
    else {
        return Vec::new();
    };
    let start = pattern.span.start() + u32::from(content.is_some());
    let literal = LiteralSource {
        value: &value,
        source: PatternSource::at(start).project(raw, &value, braced.is_some(), config),
        whole: pattern.span,
    };
    let Some(inspection) = Inspection::new(&value, profile, pattern.flags) else {
        return Vec::new();
    };
    let Ok(facts) = &inspection.outcome else {
        return Vec::new();
    };
    host_pattern_findings(&value, pattern.subject, facts)
        .into_iter()
        .map(|(span, message)| {
            tcl_model::diagnostic::Diagnostic::new(
                tcl_model::diagnostic::Producer::Analyser,
                DiagCode::W316,
                literal.at(inspection.bytes(&value, span)),
                message,
                Severity::Warning,
            )
        })
        .collect()
}

fn repetition_finding(
    facts: &SyntaxFacts,
    at: &impl Fn(tcl_regex::Span) -> Span,
    out: &mut Vec<Diagnostic>,
) {
    let Some(risk) = facts.repetition_risk() else {
        return;
    };
    let reason = match risk.kind {
        RepetitionRiskKind::NestedVariableRepeat => {
            "An unbounded repetition contains a variable-length repetition of the same atom"
        }
        RepetitionRiskKind::OverlappingAlternatives => {
            "A repeated alternation can consume the same text with different choices or numbers of iterations"
        }
        RepetitionRiskKind::AdjacentUnboundedRepeats => {
            "Adjacent unbounded repetitions can divide the same input in multiple ways"
        }
    };
    out.push(Diagnostic::new(
        DiagCode::W303,
        at(risk.span),
        format!(
            "{reason}. Review matching cost on the target engine, especially for untrusted input."
        ),
        Severity::Warning,
    ));
}

fn correctness_findings(
    facts: &SyntaxFacts,
    at: &impl Fn(tcl_regex::Span) -> Span,
    out: &mut Vec<Diagnostic>,
) {
    for assertion in facts.contradictory_anchors() {
        let message = match assertion.kind {
            Anchor::Bol if facts.has_line_anchors() => {
                "The preceding atom cannot match the newline this start-of-line anchor requires."
            }
            Anchor::Eol if facts.has_line_anchors() => {
                "The following atom cannot match the newline this end-of-line anchor requires."
            }
            Anchor::Bol | Anchor::Bos => {
                "This start anchor follows a term that must consume a character."
            }
            Anchor::Eol | Anchor::Eos => {
                "This end anchor precedes a term that must consume a character."
            }
            _ => "This word boundary conflicts with an adjacent boundary.",
        };
        out.push(Diagnostic::new(
            DiagCode::W318,
            at(assertion.span),
            message,
            Severity::Warning,
        ));
    }
    for &span in facts.empty_alternatives() {
        out.push(Diagnostic::new(
            DiagCode::W319,
            at(span),
            "This alternation has an empty branch that can match without consuming input.",
            Severity::Hint,
        ));
    }
}

fn replacement_findings(
    template: &LiteralSource<'_>,
    facts: &SyntaxFacts,
    out: &mut Vec<Diagnostic>,
) {
    if template.value.len() > MAX_INSPECT_BYTES {
        return;
    }
    for (range, part) in replacement_parts(template.value.as_bytes()) {
        let ReplacementPart::Capture(group @ 1..) = part else {
            continue;
        };
        let message = match facts.capture_participation(usize::from(group)) {
            None => format!(
                "Replacement refers to capture group {group}, but the regular expression has {}.",
                facts.capture_count
            ),
            Some(CaptureParticipation::Never) => format!(
                "Capture group {group} can never participate, so this replacement reference expands to an empty string."
            ),
            Some(CaptureParticipation::Conditional | CaptureParticipation::Always) => continue,
        };
        out.push(Diagnostic::new(
            DiagCode::W317,
            template.at(Some(range)),
            message,
            Severity::Warning,
        ));
    }
}

/// W320 over the patterns of one ordered `switch -regexp`, in order.
#[derive(Default)]
pub(super) struct Shadowing {
    earlier: Vec<LiteralBranch>,
}

impl Shadowing {
    pub(super) fn check(
        &mut self,
        pattern: &LiteralSource<'_>,
        facts: &SyntaxFacts,
    ) -> Option<Diagnostic> {
        let branches = facts.literal_branches()?;
        let shadowed = branches
            .iter()
            .all(|branch| self.earlier.iter().any(|prior| prior.covers(branch)));
        let room = MAX_EARLIER_BRANCHES - self.earlier.len();
        self.earlier.extend(branches.into_iter().take(room));
        shadowed.then(|| {
            Diagnostic::new(
                DiagCode::W320,
                pattern.at(Some(0..pattern.value.len())),
                "Every subject matched by this pattern is matched by an earlier switch pattern.",
                Severity::Warning,
            )
        })
    }
}
