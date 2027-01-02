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

//! The regexp owner's direct routes: `regexp` and `regsub` over the shared
//! command plumbing's analysis path (`tcl_cmd_core::regex::regexp_analysis`,
//! `regsub_analysis`) and the Tcl ARE engine
//! (`docs/design/compiler/value-evaluation.md` § *The typed precision
//! result*).
//!
//! A match writes each match variable; a completed no-match preserves them —
//! the only answer that proves a negative; a search that established
//! neither declines the whole answer, so an exhausted search is never a
//! no-match. The engine's work is charged to the evaluation's budget: the
//! compile as the pattern's length squared, each search as the fuel it
//! spent, every search of one call drawing on one allowance.

use std::cell::Cell;

use tcl_cmd_core::regex::{
    AnalysisMatch, MatchLimits, PrecisionDecline, RegexEngine, RegexFailure, RegexpResult,
    regexp_analysis, regsub_analysis,
};
use tcl_dialect::TclVersion;
use tcl_dialect::model::SpecSurface;
use tcl_regex::cmd_core::AreEngine;
use tcl_syntax::number::{Number, reads::NumberRead};

use crate::types::TclType;

use super::CommandSemantics;
use super::answers::EvalAnswer;
use super::const_ops::{ConstOps, ConstValue, Needs, Raised, TargetSemantics};
use super::context::Budget;
use super::decline::{Axis, BudgetLimit, DeclineReason, NoRouteReason};
use super::inputs::{AnalysisInputs, OperandId, TargetId};
use super::publication::{
    ArrayWrite, Checked, PendingStore, Publication, open_words, raised_outcome,
};
use super::route::{EvalRoute, NativeEvalId};

/// The command-specific revisions are combined with the engine revision.
const REGSUB_ROUTE_REVISION: u64 = 4;
const REGEXP_ROUTE_REVISION: u64 = 5;

/// The axes the two routes read: the ARE feature set and its limits, the
/// character indices `-indices` and `-start` count in, the source decoding
/// of a non-ASCII operand, and the list rendering of an `-inline`,
/// `-indices` or `-about` answer.
const NEEDS: Needs = Needs::REGEXP_FEATURES
    .union(Needs::CHAR_INDEXING)
    .union(Needs::SOURCE_ENCODING)
    .union(Needs::LIST_RENDERING);

/// The routes' revision: this module's in the high half and the engine's in
/// the low, so a change to either invalidates an answer computed under the
/// other.
fn route_revision(id: NativeEvalId) -> u64 {
    let revision = if id == NativeEvalId::RegexpMatch {
        REGEXP_ROUTE_REVISION
    } else {
        REGSUB_ROUTE_REVISION
    };
    (revision << 32) | u64::from(<AreEngine as RegexEngine>::IDENTITY.revision)
}

/// Where `args`' option run ends and the `-start` values it holds, scanned
/// as both commands scan it: `--` (consumed) or the first word without a
/// leading `-` ends the run, and `-start` takes the word after it. A word
/// the command rejects as an option is its error to raise; the scan reads
/// past it.
fn option_run(args: &[String]) -> (usize, Vec<&str>) {
    let mut starts = Vec::new();
    let mut end = 0;
    while let Some(word) = args.get(end) {
        if !word.starts_with('-') {
            break;
        }
        end += 1;
        if word == "--" {
            break;
        }
        if word == "-start" {
            match args.get(end) {
                Some(value) => {
                    starts.push(value.as_str());
                    end += 1;
                }
                None => break,
            }
        }
    }
    (end, starts)
}

/// Whether every release reads `value` as the same `-start` index: a
/// decimal integer in the signed C int range, `-` its only sign, with no
/// leading zero and no whitespace. 8.4 reads `-start` as an integer (`-start 010` is 8 there,
/// `-start end` an error), 8.5 and 8.6 as an index with octal numerals
/// (`010` is 8), 9.0 on as a decimal index (`010` is 10) — measured on
/// tclsh 8.4.20 to 9.1b0.
fn start_is_release_stable(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && matches!(
            NumberRead::for_release(TclVersion::V8_4).whole_integer(value),
            Some(Number::Int(value)) if i32::try_from(value).is_ok()
        )
}

/// The decline for an option run whose `-start` index the releases may read
/// differently.
fn start_decline(args: &[String]) -> Option<DeclineReason> {
    option_run(args)
        .1
        .into_iter()
        .any(|value| !start_is_release_stable(value))
        .then_some(DeclineReason::Unsupported)
}

/// Run one analysis-path command under `ops`' budget: the compile charge and
/// every search's fuel drawn from one allowance — the work the budget has
/// left, each search's fuel at most the engine's own per-search budget —
/// and the work spent charged once the run returns.
///
/// # Errors
///
/// The budget's limit when the work spent exceeds what it had left.
pub(super) fn metered<R>(
    ops: &mut ConstOps<'_>,
    run: impl FnOnce(&mut ConstOps<'_>, &mut AnalysisMatch<'_>) -> R,
) -> Result<R, DeclineReason> {
    let remaining = ops.remaining_work();
    let target: TargetSemantics = *ops.target();
    let spent = Cell::new(0_u64);
    let mut charge = |units: u64| {
        let total = spent.get().saturating_add(units);
        spent.set(total);
        total <= remaining
    };
    let answer = {
        let mut analysis = AnalysisMatch {
            target: (target.character_model, target.byte_strings),
            charge: &mut charge,
            limits: MatchLimits {
                fuel: Some(remaining.min(tcl_regex::MATCH_FUEL)),
                cancel: None,
                spent: Some(&spent),
            },
            resume_differs: target
                .release
                .is_none_or(|release| !release.patch_releases_resume_alike()),
        };
        run(ops, &mut analysis)
    };
    ops.charge(spent.get())?;
    Ok(answer)
}

/// The decline a run that did not complete normally answers with
/// (`value-evaluation.md` § *The typed precision result*): the run's own
/// fault when one was recorded; an error the command raises — a malformed
/// pattern among them — is never a value, and before the completion slice
/// it is a decline; an exhausted, too-deep or approximate search is
/// `Approximate`; a form the core does not implement is `Unsupported`; an
/// answer the target's releases differ on is `ReleaseAmbiguous`; a stopped
/// one is the cancelled request's.
pub(super) fn failure_reason(ops: &ConstOps<'_>, failure: &RegexFailure) -> DeclineReason {
    if let Some(fault) = ops.fault() {
        return fault;
    }
    match failure {
        RegexFailure::Error(_) | RegexFailure::Declined(PrecisionDecline::PatternError(_)) => {
            DeclineReason::WrongRepresentation
        }
        RegexFailure::Declined(
            PrecisionDecline::FuelExhausted { .. }
            | PrecisionDecline::DepthExhausted { .. }
            | PrecisionDecline::ApproximateCapture { .. },
        ) => DeclineReason::Approximate,
        RegexFailure::Declined(PrecisionDecline::FormUnsupported { .. }) => {
            DeclineReason::Unsupported
        }
        RegexFailure::Declined(PrecisionDecline::ResumeDiffers) => {
            DeclineReason::ReleaseAmbiguous(Axis::RegexpFeatures)
        }
        RegexFailure::Declined(PrecisionDecline::Cancelled) => {
            DeclineReason::Budget(BudgetLimit::Cancelled)
        }
    }
}

/// What `regexp` and `regsub` answer for a run that failed: an error the
/// command raises — a malformed pattern among them, worded by the engine —
/// is the completion it is, with the message unproven; any other failure
/// is [`failure_reason`]'s decline.
fn failed(ops: &ConstOps<'_>, failure: &RegexFailure, id: NativeEvalId) -> EvalAnswer {
    let reason = failure_reason(ops, failure);
    if reason == DeclineReason::WrongRepresentation && ops.fault().is_none() {
        return raised_outcome(id, route_revision(id), ops.target(), Raised::unproven());
    }
    EvalAnswer::Declined(reason)
}

/// The exact words of every operand and the operands the resolver gives the
/// `VarWrite` role, with a value model admitted for the routes' axes — or
/// the answer that stands in for an input that is not exact, or a `-start`
/// index the releases read differently.
fn open<'b>(
    input: &dyn AnalysisInputs,
    budget: &'b mut Budget,
) -> Result<(ConstOps<'b>, Vec<String>, Vec<OperandId>), EvalAnswer> {
    let (ops, texts, targets) = open_words(input, budget, NEEDS)?;
    if let Some(reason) = start_decline(&texts) {
        return Err(EvalAnswer::Declined(reason));
    }
    check_hex_escapes(ops.target().release, texts.iter().map(String::as_bytes))
        .and_then(|()| check_characters(ops.target().release, texts.iter().map(String::as_str)))
        .map_err(EvalAnswer::Declined)?;
    Ok((ops, texts, targets))
}

/// Declines a pattern whose `\x` has more than two hex digits, which
/// the engine reads as every release from 8.6 on does. 8.4, 8.5 and BIG-IP
/// read all the digits (`lexescape` in `regc_lex.c`), so `\x61b` is one
/// character there.
pub(super) fn check_hex_escapes<'w>(
    release: Option<TclVersion>,
    mut words: impl Iterator<Item = &'w [u8]>,
) -> Result<(), DeclineReason> {
    let long = |word: &[u8]| {
        word.windows(5)
            .any(|at| at.starts_with(b"\\x") && at[2..].iter().all(u8::is_ascii_hexdigit))
    };
    if release.is_none_or(|release| release < TclVersion::V8_6) && words.any(long) {
        return Err(DeclineReason::Unsupported);
    }
    Ok(())
}

/// Declines a word with a character that the patch releases of the target
/// class or convert differently: with no release named, 8.6's may be meant.
pub(super) fn check_characters<'w>(
    release: Option<TclVersion>,
    words: impl Iterator<Item = &'w str>,
) -> Result<(), DeclineReason> {
    let release = release.unwrap_or(TclVersion::V8_6);
    if words
        .flat_map(str::chars)
        .all(|c| release.patch_releases_agree_on(c))
    {
        Ok(())
    } else {
        Err(DeclineReason::ReleaseAmbiguous(Axis::StringClasses))
    }
}

/// The release the regex core runs under: the target's own, or 9.0's where
/// it names none — unless a word spells `\z`, which 9.1 reads as an
/// end-of-string anchor and 8.4 to 9.0 reject as an invalid escape, so the
/// answer would rest on the release the target leaves open.
pub(super) fn core_release(
    release: Option<TclVersion>,
    words: &[String],
) -> Result<TclVersion, DeclineReason> {
    match release {
        Some(release) => Ok(release),
        None if words.iter().any(|word| word.contains("\\z")) => Err(
            DeclineReason::ReleaseAmbiguous(Axis::Availability(SpecSurface::TCL91[0])),
        ),
        None => Ok(TclVersion::V9_0),
    }
}

/// `regexp ?switches? exp string ?matchVar …?` on the direct route: on a
/// match the count as the result and one `Write` per match variable (an
/// unmatched subgroup writes the empty string, or `-1 -1` with
/// `-indices`); on a completed no-match 0 and one `Preserve` per match
/// variable, because the command leaves them untouched; with `-inline` the
/// list as the result and nothing written; with `-all` the count of
/// matches, the variables holding the last; with `-about` the
/// subexpression count and the engine's `re_info` names. Any
/// `PrecisionDecline` declines the whole answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexpSemantics;

/// `regexp`.
pub static REGEXP: RegexpSemantics = RegexpSemantics;

impl RegexpSemantics {
    /// The axes the route reads.
    pub const NEEDS: Needs = NEEDS;

    fn evaluate_regexp(input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let (mut ops, texts, targets) = match open(input, budget) {
            Ok(opened) => opened,
            Err(answer) => return answer,
        };
        let version = match core_release(ops.target().release, &texts) {
            Ok(version) => version,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let args: Vec<&[u8]> = texts.iter().map(String::as_bytes).collect();
        let run = metered(&mut ops, |ops, analysis| {
            regexp_analysis::<ConstOps<'_>, AreEngine>(ops, &args, version, analysis)
        });
        let publication = match run {
            Err(reason) => return EvalAnswer::Declined(reason),
            Ok(Err(failure)) => return failed(&ops, &failure, NativeEvalId::RegexpMatch),
            Ok(Ok(RegexpResult::Inline(list))) => {
                Publication::preserving(list, TclType::List, &targets)
            }
            Ok(Ok(RegexpResult::Count {
                assign: None,
                count,
            })) => Publication::preserving(ConstValue::int(count), TclType::Int, &targets),
            Ok(Ok(RegexpResult::Count {
                assign: Some(pairs),
                count,
            })) => {
                // The core names the variables it writes; each must be the
                // operand the resolver gave the role, in order, or the
                // stores would land on the wrong places.
                if pairs.len() != targets.len()
                    || pairs
                        .iter()
                        .zip(&targets)
                        .any(|((name, _), id)| name.as_slice() != texts[id.0].as_bytes())
                {
                    return EvalAnswer::Declined(DeclineReason::Unsupported);
                }
                Publication {
                    result: ConstValue::int(count),
                    result_type: TclType::Int,
                    stores: targets
                        .iter()
                        .zip(pairs)
                        .map(|(id, (_, value))| PendingStore::Write(TargetId(*id), value))
                        .collect(),
                }
            }
        };
        let checked = Checked {
            input,
            write: ArrayWrite::Match,
        };
        publication.publish(
            ops,
            Some(checked),
            NativeEvalId::RegexpMatch,
            route_revision(NativeEvalId::RegexpMatch),
        )
    }
}

impl CommandSemantics for RegexpSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::RegexpMatch.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::RegexpMatch,
        }
    }

    fn truthy_result_writes_outputs(&self) -> bool {
        true
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_regexp(input, budget)
    }
}

/// `regsub ?switches? exp string subSpec ?varName?` on the direct route: the
/// substituted text as the result, or — with a result variable — the count
/// as the result and the text written to the variable, which the command
/// writes whether or not anything matched. The callback form (`-command`,
/// from 9.0) runs a script on each match and has no route of its own:
/// `NoRoute(Callback)`. Any `PrecisionDecline` declines the whole answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegsubSemantics;

/// `regsub`.
pub static REGSUB: RegsubSemantics = RegsubSemantics;

impl RegsubSemantics {
    /// The axes the route reads.
    pub const NEEDS: Needs = NEEDS;

    fn evaluate_regsub(input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let (mut ops, texts, targets) = match open(input, budget) {
            Ok(opened) => opened,
            Err(answer) => return answer,
        };
        if crate::commands::tcl::regsub_names_a_callback(&texts) {
            return EvalAnswer::Declined(DeclineReason::NoRoute(NoRouteReason::Callback));
        }
        // The output is bounded before it is built: the subject once, and
        // the substitution spec once per match — at most one more match
        // than the subject has characters — with each of its references
        // expanded to at most the subject's bytes over all the matches.
        let positional = &texts[option_run(&texts).0..];
        let length = |at: usize| {
            positional
                .get(at)
                .map_or(0, |word| u64::try_from(word.len()).unwrap_or(u64::MAX))
        };
        let bound = length(1)
            .saturating_add(1)
            .saturating_mul(length(2).saturating_mul(2).saturating_add(1));
        if let Err(reason) = ops.charge_bytes(bound) {
            return EvalAnswer::Declined(reason);
        }
        // With no release named, the 9.0 table reads every option the
        // earlier tables do; the one it adds is the callback form above.
        let version = match core_release(ops.target().release, &texts) {
            Ok(version) => version,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let args: Vec<&[u8]> = texts.iter().map(String::as_bytes).collect();
        let run = metered(&mut ops, |_, analysis| {
            regsub_analysis::<AreEngine>(&args, version, analysis)
        });
        let substituted = match run {
            Err(reason) => return EvalAnswer::Declined(reason),
            Ok(Err(failure)) => return failed(&ops, &failure, NativeEvalId::RegsubSubstitute),
            Ok(Ok(substituted)) => substituted,
        };
        let Ok(text) = String::from_utf8(substituted.text) else {
            return EvalAnswer::Declined(DeclineReason::NotText);
        };
        let publication = match substituted.var {
            None => Publication::preserving(ConstValue::text(&text), TclType::String, &targets),
            Some(name) => {
                let [id] = targets.as_slice() else {
                    return EvalAnswer::Declined(DeclineReason::Unsupported);
                };
                if name.as_slice() != texts[id.0].as_bytes() {
                    return EvalAnswer::Declined(DeclineReason::Unsupported);
                }
                Publication {
                    result: ConstValue::int(substituted.count),
                    result_type: TclType::Int,
                    stores: vec![PendingStore::Write(TargetId(*id), ConstValue::text(&text))],
                }
            }
        };
        let checked = Checked {
            input,
            write: ArrayWrite::Match,
        };
        publication.publish(
            ops,
            Some(checked),
            NativeEvalId::RegsubSubstitute,
            route_revision(NativeEvalId::RegsubSubstitute),
        )
    }
}

impl CommandSemantics for RegsubSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::RegsubSubstitute.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::RegsubSubstitute,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_regsub(input, budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_hex_escape_declines_before_8_6() {
        let declines = |release, word: &str| {
            check_hex_escapes(release, std::iter::once(word.as_bytes())).is_err()
        };
        for release in [None, Some(TclVersion::V8_4), Some(TclVersion::V8_5)] {
            assert!(declines(release, r"^\x61b$"), "{release:?}");
            assert!(!declines(release, r"^\x61$"), "{release:?}");
            assert!(!declines(release, r"^\x61z$"), "{release:?}");
        }
        assert!(!declines(Some(TclVersion::V8_6), r"^\x61b$"));
    }

    #[test]
    fn only_a_plain_decimal_start_reads_alike_everywhere() {
        for stable in ["0", "7", "-3", "-0", "120", "2147483647", "-2147483648"] {
            assert!(start_is_release_stable(stable), "{stable}");
        }
        for unstable in [
            "010",
            "0x2",
            "end",
            "end-1",
            "1_0",
            " 1",
            "+1",
            "",
            "-",
            "1.0",
            "2147483648",
            "-2147483649",
        ] {
            assert!(!start_is_release_stable(unstable), "{unstable}");
        }
        let args = |words: &[&str]| words.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            option_run(&args(&["-all", "-start", "010", "a", "b"])),
            (3, vec!["010"])
        );
        assert_eq!(
            option_run(&args(&["--", "-start", "010", "a"])),
            (1, Vec::new())
        );
        assert_eq!(option_run(&args(&["-start"])), (1, Vec::new()));
        assert_eq!(option_run(&args(&["a", "-start"])), (0, Vec::new()));
    }
}
