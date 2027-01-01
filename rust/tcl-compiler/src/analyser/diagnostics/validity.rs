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

//! Command validity and arity checks emitted during the command walk.
//!
//! These diagnostics decide whether a command invocation is well-formed
//! against the registry and the active dialect: an unknown subcommand
//! (W001), a command disabled in the dialect (W002), an invalid dialect
//! option (W004) or expression operator (W003), wrong argument counts
//! (the arity diagnostics), a malformed `if` (E004), a missing `--` option
//! terminator before a value that looks like an option (W304), an `unset`
//! whose options consume every argument so nothing is unset (W217), and a stub
//! `proc` that shadows a built-in command or `expr` function (W116, W117).
//! The disabled-command, arity, and W304 emitters buffer their candidates
//! and flush them after the walk.

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_core_types::DiagCode;
use tcl_dialect::model::SpecProvider;
use tcl_registry::Arity;
use tcl_registry::lifecycle::Lifecycle;

use super::helpers::{has_substitution, is_ident_continue};
use crate::analyser::namespace_exports;
use crate::analyser::state::Analyser;
use crate::analyser::types::{DiagnosticSubject, PendingUserCallArity, Severity};
use crate::expr_ast::{ExprNode, render_expr};
use tcl_dialect::model::SpecSurface;

/// The argument words of one command invocation, scoped to the prefix the
/// caller has already consumed: `args` / `arg_tokens` / `arg_expand` are the
/// slices *after* that prefix (the command name for the simple path; the
/// command name + subcommand word for the subcommand path), and `cmd_tok`
/// anchors the diagnostic span.  Bundled to keep [`Analyser::check_simple_arity`]
/// under the argument limit.
struct ArityWords<'a> {
    args: &'a [String],
    arg_tokens: &'a [tcl_lexer::Token],
    arg_expand: &'a [bool],
    cmd_tok: tcl_lexer::Token,
}

/// Positional-argument lower bound + whether any positional word is
/// `{*}`-expanded, starting at `start` (the caller has already classified
/// / skipped everything before it — leading declared option flags for a
/// registry command, nothing for a same-file user call). A `{*}`-expanded
/// word contributes an unknown number of runtime arguments, so once one
/// is seen the count becomes a lower bound only — matches
/// [`Analyser::check_simple_arity`]'s original inline formula exactly;
/// shared here so [`Analyser::queue_user_call_arity_candidate`] doesn't
/// reimplement it.
/// The tight E003 anchor: the span covering the run of *surplus*
/// positional arguments (from the first argument past the command's `max`
/// up to the last argument), plus where a "remove surplus arguments" fix
/// should start deleting — the end of the last *kept* word, so the fix
/// also removes the separating whitespace.
#[derive(Debug, Clone, Copy)]
pub(in crate::analyser) struct ExcessArgs {
    /// Span of the surplus argument run (diagnostic anchor).
    pub span: tcl_lexer::Span,
    /// Deletion start for the removal fix (end of the preceding word).
    pub delete_from: u32,
}

/// Compute the [`ExcessArgs`] anchor. `positional_start` is the index of
/// the first positional word (after any leading option flags), `max` the
/// command's maximum positional count, `fallback_delete_from` the widened
/// end of whatever word precedes the first positional (the command head or
/// subcommand word) for the `max == 0` case. Returns `None` — so
/// [`arity_verdict`] falls back to the whole-command span — when the
/// positional region contains a `{*}` expansion (which makes "the first
/// surplus word" ambiguous) or the index arithmetic can't land on a real
/// token.
fn excess_positional_span(
    arg_tokens: &[tcl_lexer::Token],
    arg_expand: &[bool],
    positional_start: usize,
    max: usize,
    source_map: &tcl_lexer::SourceMap<'_>,
    fallback_delete_from: u32,
) -> Option<ExcessArgs> {
    if (positional_start..arg_tokens.len()).any(|i| arg_expand.get(i).copied().unwrap_or(false)) {
        return None;
    }
    let first_excess = positional_start.checked_add(max)?;
    let first = arg_tokens.get(first_excess)?;
    let last = arg_tokens.last()?;
    let delete_from = match first_excess.checked_sub(1).and_then(|i| arg_tokens.get(i)) {
        Some(prev) => widen_token_end_in(source_map, *prev),
        None => fallback_delete_from,
    };
    Some(ExcessArgs {
        span: tcl_lexer::Span::new(first.span.start(), widen_token_end_in(source_map, *last)),
        delete_from,
    })
}

/// Everything [`excess_positional_span`] needs except the `max`, kept so a
/// deferred verdict can recompute the surplus once the resolved floor has
/// chosen a window.
///
/// A gated call's `max` is not known during the walk, and the surplus run
/// depends on it: anchoring to the fallback's `max` and then reporting
/// against a window with a *smaller* `max` deletes only the tail of the
/// surplus and leaves a call that is still wrong. The word spans are already
/// widened here, so recomputation needs no second source-map pass.
#[derive(Debug, Clone)]
pub(in crate::analyser) struct ExcessInputs {
    /// `(start, widened end)` per argument word, in order.
    words: Vec<(u32, u32)>,
    /// Index of the first positional word, after any leading option flags.
    positional_start: usize,
    /// Deletion start for the `max == 0` case.
    fallback_delete_from: u32,
    /// A `{*}` expansion in the positional region makes "the first surplus
    /// word" ambiguous, so every `max` abstains.
    blocked_by_expansion: bool,
}

impl ExcessInputs {
    /// Capture the inputs, widening each word end once.
    fn capture(
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
        positional_start: usize,
        source_map: &tcl_lexer::SourceMap<'_>,
        fallback_delete_from: u32,
    ) -> Self {
        Self {
            words: arg_tokens
                .iter()
                .map(|tok| (tok.span.start(), widen_token_end_in(source_map, *tok)))
                .collect(),
            positional_start,
            fallback_delete_from,
            blocked_by_expansion: (positional_start..arg_tokens.len())
                .any(|i| arg_expand.get(i).copied().unwrap_or(false)),
        }
    }

    /// The surplus run for `max`, mirroring [`excess_positional_span`].
    pub(in crate::analyser) fn at(&self, max: usize) -> Option<ExcessArgs> {
        if self.blocked_by_expansion {
            return None;
        }
        let first_excess = self.positional_start.checked_add(max)?;
        let (first_start, _) = *self.words.get(first_excess)?;
        let (_, last_end) = *self.words.last()?;
        let delete_from = match first_excess.checked_sub(1).and_then(|i| self.words.get(i)) {
            Some((_, prev_end)) => *prev_end,
            None => self.fallback_delete_from,
        };
        Some(ExcessArgs {
            span: tcl_lexer::Span::new(first_start, last_end),
            delete_from,
        })
    }
}

fn execution_surface(
    mut dialect: tcl_dialect::model::SurfaceQuery<'_>,
) -> tcl_dialect::model::SurfaceQuery<'_> {
    dialect.core = tcl_dialect::model::CorePoints::from_ordered(dialect.core.nearest());
    dialect
}

fn leading_arity_option_words(
    sig: &super::dispatch::CommandSig,
    args: &[String],
    expanded: impl Fn(usize) -> bool,
    prefix: tcl_registry::abbrev::PrefixMatching,
) -> usize {
    let mut index = 0;
    let scan_end = args.len().saturating_sub(sig.reserved_trailing_words);
    let option_words = &args[..scan_end];
    while let Some(arg) = option_words.get(index) {
        if expanded(index) {
            break;
        }
        if arg == "--" {
            return index + usize::from(sig.leading_options.contains(arg));
        }
        if let Some(option) = tcl_registry::patterns::resolve_available_option_prefix_with(
            &sig.leading_option_specs,
            arg,
            prefix,
        ) {
            // A value runs into the reserved words, which leaves too few:
            // `string compare -length 10 10` is an error.
            index += 1 + option.value_word_count(args, index);
        } else if sig.leading_options.contains(arg) {
            index += 1;
        } else {
            break;
        }
    }
    index.min(args.len())
}

fn count_positionals(args: &[String], arg_expand: &[bool], start: usize) -> (usize, bool) {
    let expanded = |i: usize| arg_expand.get(i).copied().unwrap_or(false);
    let start = start.min(args.len());
    let any_expand = (start..args.len()).any(expanded);
    let nargs_min = if any_expand {
        (start..args.len()).filter(|&i| !expanded(i)).count()
    } else {
        args.len() - start
    };
    (nargs_min, any_expand)
}

/// One leading option word the call supplied, as the relation checker needs
/// it: the canonical name, the flag word's span, and the option's first value
/// word when that word is statically known.
#[derive(Debug, Clone)]
pub(in crate::analyser) struct SeenOption {
    pub(in crate::analyser) name: &'static str,
    pub(in crate::analyser) span: tcl_lexer::Span,
    pub(in crate::analyser) value: Option<String>,
}

/// One positional word after the leading option run: its literal text when
/// statically known, and its span.
#[derive(Debug, Clone)]
pub(in crate::analyser) struct SeenPositional {
    pub(in crate::analyser) value: Option<String>,
    pub(in crate::analyser) span: tcl_lexer::Span,
}

/// One invocation as the E-R14 relation checker reads it — the whole result
/// of [`scan_invocation_words`], kept together so the three facts a verdict
/// depends on cannot be passed apart.
#[derive(Debug, Default)]
pub(in crate::analyser) struct ScannedInvocation {
    pub(in crate::analyser) options: Vec<SeenOption>,
    pub(in crate::analyser) positionals: Vec<SeenPositional>,
    /// Whether the call was read to its end with every word statically known.
    /// **Only** this licenses proving a relation term *absent*.
    pub(in crate::analyser) complete: bool,
}

/// The span a relation violation points at: the run from the first to the last
/// word the violation names, or `fallback` when it names none the call
/// actually supplied (a `requires-one-of` that found nothing).
fn relation_span(
    present: &[tcl_registry::OptionTerm],
    seen_options: &[SeenOption],
    positionals: &[SeenPositional],
    fallback: tcl_lexer::Span,
) -> tcl_lexer::Span {
    let span_of = |term: tcl_registry::OptionTerm| -> Option<tcl_lexer::Span> {
        match term {
            tcl_registry::OptionTerm::Option(name)
            | tcl_registry::OptionTerm::OptionValue(name, _) => seen_options
                .iter()
                .find(|option| option.name == name)
                .map(|option| option.span),
            tcl_registry::OptionTerm::Argument(index)
            | tcl_registry::OptionTerm::ArgumentValue(index, _) => {
                positionals.get(usize::from(index)).map(|word| word.span)
            }
        }
    };
    present
        .iter()
        .copied()
        .filter_map(span_of)
        .reduce(|span, next| {
            tcl_lexer::Span::new(span.start().min(next.start()), span.end().max(next.end()))
        })
        .unwrap_or(fallback)
}

/// **The whole E-R14 consumer**, shared by the ordinary command path and the
/// object-instance dispatch path so one invocation is judged by one rule.
///
/// Every relation is evaluated natively; the `constraints` hook is reached
/// only when a spec declares one *and* nothing declarative had anything to
/// report — so a registry with no `constraints` hook (which is every shipped
/// command) never enters the VM at any call site.
///
/// Each entry pairs the relation's [`Lifecycle`] with its diagnostic, so the
/// caller can buffer a version-gated relation for the post-walk floor and push
/// an ungated one inline.
pub(in crate::analyser) fn option_relation_diagnostics(
    display_name: &str,
    relations: &[&'static tcl_registry::OptionRelation],
    constraints_hook: Option<tcl_registry::ConstraintsHook>,
    call: &ScannedInvocation,
    fallback_span: tcl_lexer::Span,
) -> Vec<(Lifecycle, crate::analyser::types::Diagnostic)> {
    let seen_options = &call.options;
    let positionals = &call.positionals;
    if relations.is_empty() && constraints_hook.is_none() {
        tcl_registry::spec::note_relation_check(!seen_options.is_empty(), false, 0, false);
        return Vec::new();
    }
    let options: Vec<(&'static str, Option<&str>)> = seen_options
        .iter()
        .map(|option| (option.name, option.value.as_deref()))
        .collect();
    let positional_values: Vec<Option<&str>> = positionals
        .iter()
        .map(|word| word.value.as_deref())
        .collect();
    let facts = tcl_registry::OptionFacts {
        options: &options,
        positionals: &positional_values,
        complete: call.complete,
    };

    let mut out = Vec::new();
    for relation in relations {
        let tcl_registry::RelationVerdict::Violated(violation) = relation.evaluate(&facts) else {
            continue;
        };
        let span = relation_span(&violation.present, seen_options, positionals, fallback_span);
        let code = if violation.kind.is_exclusion() {
            DiagCode::W147
        } else {
            DiagCode::W152
        };
        out.push((
            relation.lifecycle,
            crate::analyser::types::Diagnostic::new(
                code,
                span,
                violation.message_for(display_name),
                Severity::Warning,
            ),
        ));
    }

    // The escape hatch, and only here: a spec that declares no `constraints`
    // hook never reaches the hook seam at all, and one that does is asked only
    // when the declarative relations found nothing to report.
    if !out.is_empty() {
        tcl_registry::spec::note_relation_check(
            !seen_options.is_empty(),
            true,
            relations.len(),
            false,
        );
        return out;
    }
    let Some(hook) = constraints_hook else {
        tcl_registry::spec::note_relation_check(
            !seen_options.is_empty(),
            true,
            relations.len(),
            false,
        );
        return out;
    };
    tcl_registry::spec::note_relation_check(!seen_options.is_empty(), true, relations.len(), true);
    for report in hook(&facts) {
        let span = match report.slot {
            tcl_registry::ConstraintSlot::Option(name) => seen_options
                .iter()
                .find(|option| option.name == name)
                .map_or(fallback_span, |option| option.span),
            tcl_registry::ConstraintSlot::Argument(index) => positionals
                .get(usize::from(index))
                .map_or(fallback_span, |word| word.span),
            tcl_registry::ConstraintSlot::Command => fallback_span,
        };
        let code = if report.conflict {
            DiagCode::W147
        } else {
            DiagCode::W152
        };
        out.push((
            Lifecycle::UNSPECIFIED,
            crate::analyser::types::Diagnostic::new(code, span, report.message, Severity::Warning),
        ));
    }
    out
}

/// Whether a word's value is statically known — the precondition for proving
/// a relation term *absent*.
///
/// A `Var`/`Cmd` token is a substitution outright; a `$`/`[` anywhere else in
/// the text is an interpolation inside a quoted word. Both mean the word could
/// be anything at run time, including the very option a `requires` relation is
/// about to complain is missing.
fn statically_known_word(text: &str, token: Option<&tcl_lexer::Token>) -> bool {
    if token.is_some_and(|tok| {
        matches!(
            tok.kind,
            tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
        )
    }) {
        return false;
    }
    !text.contains('$') && !text.contains('[')
}

/// Read one invocation's option and positional words — **the single walk the
/// E-R14 relation checker judges from**, shared by the ordinary command path
/// and the object-instance dispatch path.
///
/// `args` / `arg_tokens` / `arg_expand` are the words *after* whatever prefix
/// the caller has already consumed (the command word, or the command and
/// method words), so the indices a relation names line up with the synopsis.
///
/// The third return is `complete`: whether the call was read to its end with
/// every word statically known. Only `complete` licenses proving a term
/// *absent*, which is what keeps a `requires` relation from accusing a
/// `{*}$opts` call of omitting an option the expansion may well supply.
///
/// [`tcl_registry::OptionPlacement`] decides where options may be found.
/// `Leading` stops at the first non-option word — what core Tcl's own C option
/// loops do, so a later option-shaped word there is a positional and reading
/// it as an option would invent a relation the interpreter never applies.
/// `Anywhere` keeps recognising declared options between positional words, up
/// to an explicit `--`, which is the script-level `foreach {flag value}`
/// shape (`http::geturl`).
/// A call's words as the walk wrote them and as the lattice proves them,
/// for the relation checks over proven words.
pub(in crate::analyser) struct ProvenCall<'a> {
    pub cmd_name: &'a str,
    pub cmd_tok: tcl_lexer::Token,
    /// The written words: arguments and their tokens.
    pub written: (&'a [String], &'a [tcl_lexer::Token]),
    /// The words with each proven one substituted.
    pub proven: (&'a [String], &'a [tcl_lexer::Token]),
    /// Parallel to the whole argv, the command word at `0`.
    pub arg_expand_in: &'a [bool],
    pub scope_path: &'a [usize],
}

pub(in crate::analyser) fn scan_invocation_words(
    option_specs: &[&'static tcl_registry::prelude::OptionSpec],
    placement: tcl_registry::OptionPlacement,
    args: &[String],
    arg_tokens: &[tcl_lexer::Token],
    arg_expand: &[bool],
    source: &str,
    fallback_span: tcl_lexer::Span,
) -> ScannedInvocation {
    let expanded = |i: usize| arg_expand.get(i).copied().unwrap_or(false);
    let span_at = |index: usize| {
        arg_tokens.get(index).map_or(fallback_span, |token| {
            super::super::utils::full_word_span(*token, source)
        })
    };
    let known = |index: usize| {
        args.get(index)
            .is_some_and(|text| statically_known_word(text, arg_tokens.get(index)))
            && !expanded(index)
    };
    let mut options: Vec<SeenOption> = Vec::new();
    let mut positionals: Vec<SeenPositional> = Vec::new();
    let mut complete = true;
    let mut i = 0usize;
    let mut in_options = true;
    while i < args.len() {
        if expanded(i) {
            // An expanded word could be anything, options included, so the
            // walk stops and nothing may be proven absent.
            complete = false;
            break;
        }
        if in_options && args[i] == "--" {
            in_options = false;
            i += 1;
            continue;
        }
        if in_options && let Some(opt) = option_specs.iter().find(|o| o.matches(&args[i])) {
            let consumed = opt.value_word_count(args, i);
            let value = (consumed > 0 && known(i + 1))
                .then(|| args.get(i + 1).cloned())
                .flatten();
            options.push(SeenOption {
                name: opt.name,
                span: span_at(i),
                value,
            });
            i += 1 + consumed;
            continue;
        }
        if in_options && placement == tcl_registry::OptionPlacement::Leading {
            // The leading run is over; everything from here is positional.
            in_options = false;
        }
        if !known(i) {
            complete = false;
        }
        positionals.push(SeenPositional {
            value: known(i).then(|| args[i].clone()),
            span: span_at(i),
        });
        i += 1;
    }
    ScannedInvocation {
        options,
        positionals,
        complete,
    }
}

/// Compatibility adapter for existing end-offset consumers. The delimiter
/// policy itself lives once in [`super::super::utils::full_word_span`], which
/// delegates to the lexer's authoritative `word_span` helper.
fn widen_token_end(tok: tcl_lexer::Token, source: &str) -> u32 {
    super::super::utils::full_word_span(tok, source).end()
}

/// [`widen_token_end`] against an already-built [`tcl_lexer::SourceMap`], for
/// the per-command / per-word call sites — see
/// [`super::super::utils::full_word_span_in`] for why the rebuild is
/// quadratic there.
fn widen_token_end_in(source_map: &tcl_lexer::SourceMap<'_>, tok: tcl_lexer::Token) -> u32 {
    super::super::utils::full_word_span_in(source_map, tok).end()
}

/// Whether `word` is a literal list value: braced, or free of outer Tcl
/// substitutions. A braced word is literal even when its eventual elements
/// contain `$` / `[`. A computed value can be valid or invalid at runtime, so
/// reporting it would be an unsound claim.
fn is_literal_list_word(word: &str, token: &tcl_lexer::Token) -> bool {
    token.kind == tcl_lexer::TokenType::Str
        || (token.kind != tcl_lexer::TokenType::Expand && !has_substitution(word, token))
}

/// Emit E002 / E003 / E005 for one definition-body member call whose word
/// count the registry pins (#2606): `method m {}` in a class body,
/// `oo::objdefine o class`, `superclass -clear B`.
///
/// The caller resolves the member, its wrapper and its dialect, and abstains
/// on a `{*}` word; this routine only compares `counted` (from
/// [`tcl_registry::definer::MemberSpec::counted_words_in`]) with the call.
/// `arg_tokens` are the member's arguments after `keyword_tok`. E002 and
/// E005 anchor on the keyword, as a command's anchor on its head; E003 on
/// the surplus words, with the same review-only removal fix.
pub(in crate::analyser) fn emit_definition_member_word_count(
    analyser: &mut Analyser,
    (keyword, keyword_tok): (&str, tcl_lexer::Token),
    arg_tokens: &[tcl_lexer::Token],
    counted: &tcl_registry::definer::CountedMemberWords,
) {
    let max = usize::from(counted.arity.max);
    let excess = counted.indices.get(max).and_then(|&first| {
        let source_map = analyser.cached_source_map();
        let first = arg_tokens.get(first)?;
        let last = arg_tokens.get(*counted.indices.last()?)?;
        let kept = max
            .checked_sub(1)
            .and_then(|kept| arg_tokens.get(*counted.indices.get(kept)?))
            .copied()
            .unwrap_or(keyword_tok);
        Some(ExcessArgs {
            span: tcl_lexer::Span::new(first.span.start(), widen_token_end_in(&source_map, *last)),
            delete_from: widen_token_end_in(&source_map, kept),
        })
    });
    if let Some(diagnostic) = arity_verdict(
        keyword,
        counted.arity,
        counted.indices.len(),
        false,
        keyword_tok.span,
        excess,
        None,
    ) {
        analyser.result.diagnostics.push(diagnostic);
    }
}

/// Emit E006 for every registry-identified, statically-known formal-parameter
/// list that Tcl would reject while creating its callable.  Callers supply the
/// role-derived indices so this routine deliberately has no knowledge of the
/// command or definition-body member that owns the list.
pub(in crate::analyser) fn emit_invalid_formal_parameter_list_diagnostics(
    analyser: &mut Analyser,
    args: &[String],
    arg_tokens: &[tcl_lexer::Token],
    parameter_indices: &[usize],
) {
    for &index in parameter_indices {
        let (Some(params), Some(token)) = (args.get(index), arg_tokens.get(index)) else {
            continue;
        };
        if !is_literal_list_word(params, token) {
            continue;
        }
        let Err(error) =
            crate::signature_scan::params::parse_param_list_strict(params, analyser.word_rules())
        else {
            continue;
        };
        let span = super::super::utils::full_word_span(*token, &analyser.source);
        let fixes = tcl_syntax::formal_params::split_overlong_parameter_specifier(params, &error)
            .map_or_default(|repaired| {
                vec![crate::analyser::types::CodeFix::review(
                    span,
                    tcl_syntax::list::list_element(&repaired),
                    "Split the grouped fields into separate parameters",
                )]
            });
        analyser.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::E006,
                span,
                format!("Invalid formal parameter list: {error}"),
                Severity::Error,
            )
            .with_fixes(fixes),
        );
    }
}

/// E006 for a registry-identified ([`tcl_registry::ArgRole::StaticVarList`]),
/// statically-known static-variable list with an element of more than two
/// fields: a static is a name, a `{name value}` pair or `&name`, and `jimsh`
/// rejects any other shape while creating the procedure.
pub(in crate::analyser) fn emit_invalid_static_variable_list_diagnostics(
    analyser: &mut Analyser,
    args: &[String],
    arg_tokens: &[tcl_lexer::Token],
    static_indices: &[usize],
) {
    for &index in static_indices {
        let (Some(statics), Some(token)) = (args.get(index), arg_tokens.get(index)) else {
            continue;
        };
        if !is_literal_list_word(statics, token) {
            continue;
        }
        let word_rules = analyser.word_rules();
        let Ok(elements) = word_rules.split_list(statics) else {
            continue;
        };
        let too_many = elements.iter().find(|element| {
            word_rules
                .split_list(element)
                .is_ok_and(|fields| fields.len() > 2)
        });
        let Some(element) = too_many else {
            continue;
        };
        let span = super::super::utils::full_word_span(*token, &analyser.source);
        analyser.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
            DiagCode::E006,
            span,
            format!("Invalid static variable list: too many fields in static specifier \"{element}\""),
            Severity::Error,
        ));
    }
}

/// E006's lambda-literal companion.  `ArgRole::LambdaLiteral` declares the
/// standard `{parameters body ?namespace?}` value shape, so a consumer can
/// discover the nested parameter list without knowing the command that owns
/// the literal.
pub(in crate::analyser) fn emit_invalid_lambda_parameter_list_diagnostics(
    analyser: &mut Analyser,
    args: &[String],
    arg_tokens: &[tcl_lexer::Token],
    lambda_indices: &[usize],
) {
    for &index in lambda_indices {
        let (Some(lambda), Some(token)) = (args.get(index), arg_tokens.get(index)) else {
            continue;
        };
        if token.kind != tcl_lexer::TokenType::Str {
            continue;
        }
        let word_rules = analyser.word_rules();
        let Ok(fields) = word_rules.split_list(lambda) else {
            continue;
        };
        let Some(params) = fields.first() else {
            continue;
        };
        let Err(error) = crate::signature_scan::params::parse_param_list_strict(params, word_rules)
        else {
            continue;
        };
        let span = super::super::utils::full_word_span(*token, &analyser.source);
        let fixes = tcl_syntax::formal_params::split_overlong_parameter_specifier(params, &error)
            .map_or_default(|repaired| {
                let mut repaired_fields = fields.clone();
                repaired_fields[0] = repaired.into();
                let repaired_lambda = tcl_syntax::list::join_list(repaired_fields);
                vec![crate::analyser::types::CodeFix::review(
                    span,
                    tcl_syntax::list::list_element(&repaired_lambda),
                    "Split the grouped fields into separate parameters",
                )]
            });
        analyser.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::E006,
                span,
                format!("Invalid formal parameter list: {error}"),
                Severity::Error,
            )
            .with_fixes(fixes),
        );
    }
}

/// Two shape-based reasons `first_arg` is never W001 regardless of whether
/// it names a real subcommand of the resolved ensemble — split out of
/// [`Analyser::emit_w001_unknown_subcommand`] to keep that function under
/// the line-count lint.
/// Which option table an option scan runs against, and how its dispatch
/// treats abbreviated spellings.
struct OptionScanContext {
    /// The resolved option table (command-level, or the subcommand's).
    options: &'static [tcl_registry::hover::OptionSpec],
    /// Dialect set the options inherit when they declare none.
    parent_surface: Option<&'static [SpecSurface]>,
    /// First argument index the scan starts at (1 past a subcommand word).
    start_idx: usize,
    /// The resolved subcommand path, for messages — just the subcommand
    /// (`chan configure`), or the subcommand plus the second-level operation
    /// whose own option table answered (`namespace ensemble configure`).
    sub_name: Option<String>,
    /// Whether abbreviations resolve in this table.
    prefix_matching: tcl_registry::abbrev::PrefixMatching,
    /// Mandatory trailing operands the scan must stop before, from
    /// [`tcl_registry::CommandSpec::reserved_trailing_words`]. `subst`'s
    /// `string`, `switch`'s `string` and pattern list, `lsearch`'s `list` and
    /// `pattern` are operands whatever their shape: the C implementations
    /// stop scanning for switches before them, so a `-`-looking value there
    /// is data, not an option.
    reserved_trailing_words: usize,
}

/// The dialect-available options (canonical spellings plus declared aliases)
/// as a [`tcl_registry::abbrev::KeywordTable`], for abbreviation resolution.
///
/// Tcl's own option table holds the aliases, so `-bd` prefix-matches exactly
/// like `-borderwidth`.
fn option_keyword_table(
    options: &'static [tcl_registry::hover::OptionSpec],
    available: impl Fn(&tcl_registry::hover::OptionSpec) -> bool,
    prefix_matching: tcl_registry::abbrev::PrefixMatching,
) -> tcl_registry::abbrev::KeywordTable<'static> {
    tcl_registry::abbrev::KeywordTable::from_keywords(
        options.iter().filter(|opt| available(opt)).flat_map(|opt| {
            std::iter::once(opt.name)
                .chain(opt.aliases.iter().copied())
                .map(move |name| tcl_registry::abbrev::Keyword {
                    name,
                    min_abbrev: opt.min_abbrev,
                })
        }),
        prefix_matching,
    )
}

/// The arity of the invocation form the call selects, the longest selector
/// winning. A selector matches the words the call starts with, or, when it is
/// one of the command's own options, that option anywhere the command reads
/// options (`socket -myaddr h -server cmd port`, `set_property -quiet -dict
/// …`). An expanded word selects nothing.
fn literal_form_arity(
    sig: &super::dispatch::CommandSig,
    args: &[String],
    arg_expand: &[bool],
    options: &[SeenOption],
) -> Option<Arity> {
    sig.command_forms
        .iter()
        .filter_map(|form| {
            let words = form.literal_argument_prefix?.words;
            let starts = words.len() <= args.len()
                && words.iter().enumerate().all(|(i, word)| {
                    !arg_expand.get(i).copied().unwrap_or(false) && args[i] == *word
                });
            let option = matches!(words, [word] if options.iter().any(|seen| seen.name == *word));
            (starts || option).then_some((words.len(), form.arity))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, arity)| arity)
}

fn shape_exempt_from_w001(sig: &super::dispatch::SubcommandSig, first_arg: &str) -> bool {
    // A command may declare a *default* form selected by a first word of a
    // particular value shape rather than a subcommand — `after` dispatches
    // on `cancel` / `idle` / `info`, but an integer first word is a
    // millisecond delay (`after 200 {…}`), not an unknown subcommand. The
    // shape comes from the spec's `default_form_first_word`; no command is
    // named here. (Non-matching words such as `after foo` remain genuine
    // errors and still fire.)
    if sig.matches_default_form(first_arg) {
        return true;
    }
    // A subcommand name never starts with `.`, so a `.`-prefixed first word
    // is a Tk window pathname, not an unknown subcommand.  This covers both
    // the geometry-manager shortcut (`grid .w ?args?` for `grid configure
    // .w …`, per grid.n / pack.n / place.n) and widget-creation commands
    // (`entry .e …`, `canvas .c …`), whose registry `subcommands` describe
    // the created widget's *instance* command rather than a first-word
    // subcommand of the creator.  Either way `.path` is never W001.
    first_arg.starts_with('.')
}

/// Describe [`Arity`]'s [`Arity::step`] / [`Arity::also_exact`] shape in
/// prose for the E005 message — `"0, 2, 4, …"` for a plain progression,
/// `"2, or 3, 5, 7, …"` when `also_exact` adds an exception (`switch`'s
/// shorthand-or-pairs union). Only called when `step != 0` (a caller with
/// no parity constraint never reaches the E005 branch).
fn describe_step_shape(arity: Arity) -> String {
    let min = u32::from(arity.min);
    let step = u32::from(arity.step);
    let progression = format!("{min}, {}, {}, …", min + step, min + step * 2);
    match arity.also_exact {
        Some(exact) => format!("{exact}, or {progression}"),
        None => progression,
    }
}

/// Compare a resolved [`Arity`] against an observed positional-argument
/// count and build the E002 / E003 / E005 diagnostic, or `None` when the
/// count fits. Shared by the registry-command arity path
/// ([`Analyser::check_simple_arity`]), the same-file proc / `TclOO`
/// method / `interp alias` / `rename` arity path
/// ([`Analyser::flush_arity_diagnostics`]), and the `TclOO` method-call
/// arity check ([`super::var_command`]), so all three diagnostics carry
/// identical wording.
///
/// **E005** fires when `nargs_min` is within `[min, max]` (so neither
/// E002 nor E003 applies) but doesn't land on [`Arity::step`]'s
/// progression or match [`Arity::also_exact`] — a count that's
/// individually "enough" but doesn't fit the command's key/value-pair /
/// paired-argument shape (`dict create a` — one word, not a key/value
/// pair; `foreach a b c d` — an unpaired trailing var-list). Same
/// `{*}`-expansion abstention as E002: an expanded tail's true final
/// count is unknowable, so a merely-in-range lower bound proves nothing
/// about its parity either.
///
/// `usage` is the resolved spec's primary synopsis; when present it is
/// appended to every verdict as a " — usage: …" suffix so the message
/// shows the expected call shape, not just the counts. Callers with no
/// registry spec (same-file procs, `TclOO` constructors/methods, `apply`
/// lambdas) pass `None` and keep the count-only message.
pub(super) fn arity_verdict(
    display_name: &str,
    arity: Arity,
    nargs_min: usize,
    positional_any_expand: bool,
    span: tcl_lexer::Span,
    excess: Option<ExcessArgs>,
    usage: Option<&str>,
) -> Option<crate::analyser::types::Diagnostic> {
    let usage_suffix = usage.map_or_default(|u| format!(" — usage: {u}"));
    let min = usize::from(arity.min);
    let max = usize::from(arity.max);
    // `also_exact` is valid regardless of `min`/`max`/`step` — checked
    // first so it exempts the shorthand count from every branch below,
    // not just E005 (`switch $s {p1 b1 p2 b2}`'s 2-arg form must not
    // trip E002 just because `switch`'s own `min` is 3).
    if arity
        .also_exact
        .is_some_and(|exact| usize::from(exact) == nargs_min)
    {
        return None;
    }
    if !positional_any_expand && nargs_min < min {
        Some(crate::analyser::types::Diagnostic::new(
            DiagCode::E002,
            span,
            format!(
                "Too few arguments for '{display_name}': expected at least {min}, \
got {nargs_min}{usage_suffix}"
            ),
            Severity::Error,
        ))
    } else if !arity.is_unlimited() && nargs_min > max {
        // Highlight only the surplus arguments when the caller could
        // isolate them (the whole command otherwise), and offer to delete
        // exactly that run (plus the separating whitespace). E002/E005 keep
        // the whole-command anchor: a too-few or wrong-shape count has no
        // specific surplus word to point at.
        let (e003_span, fixes) = match &excess {
            Some(ex) => (
                ex.span,
                vec![crate::analyser::types::CodeFix {
                    span: tcl_lexer::Span::new(ex.delete_from, ex.span.end()),
                    new_text: String::new(),
                    description: "Remove surplus argument(s)".to_string(),
                    // E003: deleting the surplus words assumes they were the mistake
                    // rather than a missing option that would have consumed them.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                }],
            ),
            None => (span, Vec::new()),
        };
        Some(
            crate::analyser::types::Diagnostic::new(
                DiagCode::E003,
                e003_span,
                format!(
                    "Too many arguments for '{display_name}': expected at most {max}, \
got {nargs_min}{usage_suffix}"
                ),
                Severity::Error,
            )
            .with_fixes(fixes),
        )
    } else if !positional_any_expand
        && arity.step != 0
        && !(nargs_min - min).is_multiple_of(usize::from(arity.step))
    {
        Some(crate::analyser::types::Diagnostic::new(
            DiagCode::E005,
            span,
            format!(
                "Wrong argument-count shape for '{display_name}': expected {}, \
got {nargs_min}{usage_suffix}",
                describe_step_shape(arity)
            ),
            Severity::Error,
        ))
    } else {
        None
    }
}

/// Format the "(available in: …)" suffix for a W002 message from a
/// command/subcommand's registry-declared dialect restriction — entirely
/// data-driven from [`tcl_registry::CommandSpec::surface`] /
/// [`tcl_registry::SubCommand::surface`], never a per-command name check.
/// Empty when `surface` is `None` (unrestricted) or has no primitive
/// member (defensive; a restricted spec always has at least one).
///
/// Members print as the profile catalogue's `short_name` ("Tcl 8.5",
/// "iRules") — this suffix is the highest-traffic dialect naming in
/// editor-visible prose, so it uses the human spelling; a member with no
/// catalogue profile keeps its canonical name.
fn dialect_availability_suffix(surface: Option<&'static [SpecSurface]>) -> String {
    surface.map_or_else(String::new, dialect_availability_suffix_for_rows)
}

/// [`dialect_availability_suffix`] over surface rows the caller already holds.
fn dialect_availability_suffix_for_rows(rows: &[SpecSurface]) -> String {
    // The dialect ids the rows name, in the registry's own projection —
    // the reader wants the dialects they can select, not the row spelling.
    let labels: Vec<String> = tcl_registry::model::surface::dialect_names_for_rows(rows)
        .into_iter()
        .map(|name| {
            tcl_dialect::DialectProfile::find(&name)
                .map_or(name.clone(), |profile| profile.short_name.to_owned())
        })
        .collect();
    if labels.is_empty() {
        return String::new();
    }
    format!(" (available in: {})", labels.join(", "))
}

/// The *content* range of a subcommand word token — excluding a wrapper
/// delimiter (`{…}` / `"…"`) when present.  Wrapper tokens carry the opening
/// delimiter via `content_offset` and intentionally exclude the closing
/// delimiter from `span.end` (see the word-token closing-delimiter
/// convention); using the content range gives `length` (not `{length}` /
/// `"length"`) for a wrapped subcommand and is identical to the full span for
/// a bare `Esc` word (`content_offset == 0`). Shared by the W001 diagnostic
/// span and its "did you mean" [`CodeFix`](super::types::CodeFix) span so the
/// squiggle and the quick-fix target the same text.
pub(in crate::analyser) fn subcommand_content_span(tok: tcl_lexer::Token) -> tcl_lexer::Span {
    let content_start = tok.span.start() + u32::from(tok.content_offset);
    tcl_lexer::Span::new(content_start, tok.span.end())
}

/// Namespace-qualify `cmd_name`'s resolution candidates the Tcl way: current
/// namespace first, then global. Shared by the builtin-shadowing suppression
/// check ([`Analyser::flush_arity_diagnostics`]) and the same-file
/// proc/alias/rename resolution chase
/// ([`Analyser::resolve_indirect_call_target`]), so both walk the identical
/// candidate order — and, via [`crate::naming::bareword_resolution_candidates`],
/// the identical order the optimiser's interprocedural proc resolution uses,
/// so a fix to the rule can't drift between the two.
pub(super) fn qualify_candidates(ns: &str, cmd_name: &str) -> Vec<String> {
    crate::naming::bareword_resolution_candidates(ns, cmd_name)
}

/// [`qualify_candidates`] plus the **implicit `namespace path`** in force at
/// `call_off` — today only a `TclOO` member body's `::oo::Helpers`, and that
/// name comes from the registry
/// ([`tcl_registry::definer::TCLOO_MEMBER_BODY_NAMESPACE_PATH`], read through
/// [`crate::analyser::scope::implicit_command_namespace_path_at`]), never from
/// a literal here.
///
/// Without the path a bare word written in a method body only ever qualifies
/// to `::WORD`, so a document that installs its own
/// `proc ::oo::Helpers::callback` — the documented "`TclOO` Tricks" wiki
/// helper `ticklecharts` uses under 8.6 — would not count as shadowing the
/// like-named 9.0 builtin, and the call would draw a W002 "disabled in the
/// active dialect profile" the program provably never sees. tclsh 8.6.14 runs
/// that file: the helper *is* the command the method body reaches.
fn qualify_candidates_with_path(ns: &str, cmd_name: &str, path: &[&str]) -> Vec<String> {
    crate::naming::command_resolution_candidates(ns, path, cmd_name)
}

/// Whole-file facts needed to decide whether a same-file call resolves to a
/// user definition rather than falling through to a registry builtin.
///
/// Shared by the two same-file "does this call resolve away from the
/// builtin" suppression checks — [`Analyser::flush_arity_diagnostics`]
/// (suppress a builtin arity mismatch) and
/// [`Analyser::flush_disabled_command_diagnostics`] (suppress a
/// disabled-in-dialect warning) — both need the identical resolution rule,
/// so a fix to one (e.g. the `rename`-target gap this closed) automatically
/// applies to the other. Built once per flush pass over the fully-merged
/// post-walk facts (`all_procs` / `all_classes` / `command_aliases` /
/// `renamed_commands` / `ensemble_namespaces` — populated cross-item after
/// every per-item body has been grafted).
///
/// Owns its data (rather than borrowing `Analyser`) so a flush loop can
/// build it once up front and then freely take/mutate other `Analyser`
/// fields (`pending_arity`, `result.diagnostics`, …) while iterating —
/// borrowing through a whole-`&Analyser` build call would otherwise pin the
/// borrow checker's view to "all of `self`" for the facts' lifetime.
pub(super) struct UserResolutionFacts {
    /// Fully-qualified names that unconditionally denote a user command once
    /// declared anywhere in the file: `TclOO`/snit/itcl classes, `interp
    /// alias` names, and `namespace ensemble create` namespaces. Not
    /// order-gated — a deliberately permissive, false-negative-avoiding
    /// convention (a genuinely order-violating call is rare enough that
    /// abstaining from a real builtin-mismatch report is the safer trade).
    non_proc_qnames: FxHashSet<String>,
    /// Qualified proc name → the offset of its *earliest* declaration —
    /// the point from which the name denotes a user command at all. A name
    /// declared twice keeps the first offset here (`all_procs` alone only
    /// remembers the second), so a call between the two still suppresses the
    /// builtin-mismatch diagnostic it shadows.
    proc_offsets: FxHashMap<String, u32>,
    /// Qualified name another command establishes → the earliest offset it
    /// does so at: a static `rename OLD NEW`, `coroutine NAME`, `interp create
    /// NAME`. `rename` moves an existing command's
    /// identity onto `NEW`, so once in effect `NEW` is a real command
    /// exactly like a proc definition — order-gated the same way.
    established: FxHashMap<String, u32>,
    /// Document-global `# tcl-lsp: stub` command names (unqualified).
    stub_names: std::collections::HashSet<String>,
}

/// Registry classes whose class object gains members from an `oo::objdefine`
/// here or an `oo::define` in another workspace document. Their registry
/// subcommand table no longer lists everything the class answers to.
fn extended_registry_classes(a: &Analyser) -> impl Iterator<Item = String> + '_ {
    let elsewhere = a.workspace_class_defs.iter().flat_map(|defs| defs.keys());
    a.objdefined_vars
        .iter()
        .chain(a.result.object_member_state.keys())
        .chain(elsewhere)
        .filter(|name| {
            a.registry
                .as_deref()
                .is_some_and(|r| r.object_class(name).is_some())
        })
        .map(|name| crate::naming::normalise_qualified_name(name))
}

/// The command that a call of `name` in the namespace `ns` reaches before the
/// global one.
pub(super) fn namespace_command(name: &str, ns: &str) -> Option<DiagnosticSubject> {
    let ns = ns.trim_end_matches("::");
    (!ns.is_empty() && !name.contains("::"))
        .then(|| DiagnosticSubject::NamespaceCommand(format!("{ns}::{name}").into()))
}

impl UserResolutionFacts {
    pub(super) fn build(a: &Analyser) -> Self {
        let mut non_proc_qnames: FxHashSet<String> = FxHashSet::default();
        non_proc_qnames.extend(a.result.all_classes.keys().cloned());
        non_proc_qnames.extend(a.result.command_aliases.keys().cloned());
        non_proc_qnames.extend(a.ensemble_namespaces.iter().cloned());
        non_proc_qnames.extend(extended_registry_classes(a));
        let proc_offsets: FxHashMap<String, u32> = a
            .result
            .all_procs
            .keys()
            .map(|qname| {
                let earliest = a
                    .result
                    .proc_declarations(qname)
                    .map(|def| def.name_span.start())
                    .min()
                    .unwrap_or(u32::MAX);
                (qname.clone(), earliest)
            })
            .collect();
        let mut established: FxHashMap<String, u32> = a
            .result
            .renamed_commands
            .keys()
            .filter_map(|new_qname| {
                a.rename_offsets
                    .get(new_qname)
                    .map(|&off| (new_qname.clone(), off))
            })
            .collect();
        for (name, offsets) in &a.command_establishments {
            for &at in offsets {
                established
                    .entry(name.clone())
                    .and_modify(|first| *first = (*first).min(at))
                    .or_insert(at);
            }
        }
        let stub_names = super::utils::scan_stub_command_names(&a.source);
        Self {
            non_proc_qnames,
            proc_offsets,
            established,
            stub_names,
        }
    }

    /// Whether a call to `cmd_name` (resolved at `ns`, through the implicit
    /// `namespace path` `path`, at byte offset `call_off`) resolves to a
    /// user-declared proc, class, alias, rename target, ensemble, or stub,
    /// rather than falling through to the registry builtin that produced the
    /// candidate diagnostic.
    ///
    /// `enforce_order` gates **proc** and **rename** shadowing to a
    /// definition that lexically precedes the call: true for a top-level
    /// call site (the module body, a `namespace eval` body, or a
    /// conditional), which executes in source order during load, so a
    /// same-named definition appearing later in the file has not run yet. A
    /// proc-body call (`enforce_order == false`) runs only after the whole
    /// file has loaded, so any same-named definition anywhere in the file is
    /// already in effect. Classes / aliases / ensembles / stubs always exist
    /// by run time and are never order-gated.
    pub(super) fn resolves_to_user(
        &self,
        cmd_name: &str,
        ns: &str,
        path: &[&str],
        enforce_order: bool,
        call_off: u32,
    ) -> bool {
        let bare = cmd_name.rsplit("::").next().unwrap_or(cmd_name);
        let candidates = qualify_candidates_with_path(ns, cmd_name, path);
        candidates.iter().any(|c| {
            self.non_proc_qnames.contains(c.as_str())
                || self
                    .proc_offsets
                    .get(c.as_str())
                    .is_some_and(|&off| !enforce_order || off < call_off)
                || self
                    .established
                    .get(c.as_str())
                    .is_some_and(|&off| !enforce_order || off < call_off)
        }) || self.stub_names.contains(bare)
            || super::utils::names_a_stub(&self.stub_names, &candidates)
    }

    /// Whether **any** of an invocation's already-resolved command-resolution
    /// candidates names a command this document itself declares — a proc, a
    /// class, an `interp alias`, a static `rename` target, an ensemble
    /// namespace, or a `# tcl-lsp: stub` name.
    ///
    /// The order-gated sibling ([`Self::resolves_to_user`]) answers "which
    /// definition is in effect *at this call*", which is what a
    /// wrong-arguments verdict needs. This one answers the weaker question
    /// W120 asks — "does this file define the command at all" — for which
    /// order is irrelevant: `package require` is a statement about what the
    /// *file* needs loaded, and a file that defines the command needs nothing
    /// loaded to make the name exist, whatever line the definition is on.
    /// Deliberately permissive for the same reason the non-proc set is
    /// (a file with `proc ::argparse {args}` beside a call to it must not be
    /// told to `package require argparse`).
    pub(super) fn declares_any(&self, candidates: &[String], bare: &str) -> bool {
        candidates.iter().any(|c| {
            self.non_proc_qnames.contains(c.as_str())
                || self.proc_offsets.contains_key(c.as_str())
                || self.established.contains_key(c.as_str())
        }) || self.stub_names.contains(bare)
            || super::utils::names_a_stub(&self.stub_names, candidates)
    }
}

/// Shift a resolved [`Arity`] down by an `interp alias` / `TclOO`
/// `forward`'s prepended-argument count — real Tcl partial application
/// (confirmed against tclsh 9.0.4: `interp alias {} short {} target
/// extra` requires exactly `target`'s arity minus one fewer argument at
/// the `short` call site).
///
/// When the prepended count already exceeds a *bounded* target's own
/// max, the alias/forward is unconditionally broken — every call fails
/// at run time regardless of how many further arguments are supplied
/// (confirmed against tclsh 9.0.4: `proc target {a} {}; interp alias {}
/// bad {} target fixed extra; bad` fails "wrong # args" for zero, one,
/// or two further arguments alike). Saturating both bounds to zero would
/// misrepresent that as "callable with exactly zero arguments" — a
/// silent false negative. Returning an unsatisfiable range (`min > max`)
/// instead guarantees `arity_verdict` flags every call, whatever count
/// it's called with.
pub(super) fn shift_arity(arity: Arity, prepended: u16) -> Arity {
    if !arity.is_unlimited() && prepended > arity.max {
        return Arity::new(1, 0);
    }
    let min = arity.min.saturating_sub(prepended);
    let max = if arity.is_unlimited() {
        Arity::UNLIMITED
    } else {
        arity.max.saturating_sub(prepended)
    };
    Arity::new(min, max)
}

/// Add `extra` to both bounds of `arity` — the inverse of [`shift_arity`].
/// Used for `oo::class create NAME ?args?`'s mandatory leading object-name
/// word: a caller-side *extra* required argument ahead of the
/// constructor's own parameters, the opposite of an alias/forward's
/// baked-in prepended args (which the *target* never sees).
fn bump_arity(arity: Arity, extra: u16) -> Arity {
    let min = arity.min.saturating_add(extra);
    let max = if arity.is_unlimited() {
        Arity::UNLIMITED
    } else {
        arity.max.saturating_add(extra)
    };
    Arity::new(min, max)
}

/// Whether `metaclass` denotes a genuine `TclOO` class. Snit (`snit::type` /
/// `snit::widget` / `::snit::widgetadaptor`) and [incr Tcl] (`itcl::class`)
/// instantiate via `TypeName instanceName ?args?`, never `new`/`create` — a
/// class recorded under one of those metaclasses must not be
/// constructor-arity-checked here.
///
/// Registry-driven, not a hardcoded metaclass-name list: `metaclass` is
/// itself a definer *command* name (`oo::class`, `snit::type`, `itcl::class`,
/// …), each registered with a [`DefinitionBodyGrammar`](tcl_registry::definer::DefinitionBodyGrammar)
/// tagged by [`DefinerFamily`](tcl_registry::definer::DefinerFamily), so any
/// future `TclOo`-family metaclass the registry gains is recognised
/// automatically. Shared with `var_command.rs`'s `e001_for_bare_object_dispatch`
/// (the E001 "`$obj` with no method word" check), so the two paths that both
/// need to tell `TclOO` apart from snit/itcl never disagree on the same input.
pub(super) fn is_tcloo_metaclass(
    registry: Option<&tcl_registry::CommandRegistry>,
    metaclass: &str,
) -> bool {
    registry.and_then(|r| r.get(metaclass)).is_some_and(|s| {
        s.definition_body
            .is_some_and(|g| g.family == tcl_registry::definer::DefinerFamily::TclOo)
    })
}

impl Analyser {
    /// **W146.** Run the resolved invocation's registry-owned relationship or
    /// literal-content validator. The analyser knows only how to project
    /// source words, anchor the returned argument index, and render the typed
    /// issue; every legal set and cross-argument relationship stays in the
    /// command registry.
    pub(in crate::analyser) fn emit_w146_literal_argument_validation(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_single: &[bool],
        arg_expand: &[bool],
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let source_map = super::super::state::Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let words: Vec<_> = args
            .iter()
            .enumerate()
            .map(|(index, text)| {
                crate::signature_scan::command_prefix::invocation_word(
                    Some(&source_map),
                    text,
                    arg_tokens.get(index).copied(),
                    arg_single.get(index).copied().unwrap_or(false),
                    arg_expand.get(index).copied().unwrap_or(false),
                )
            })
            .collect();
        let Some(validation) = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(cmd_name),
                    &words,
                ),
                Some(self.analysis_context().context().authoring_query()),
            )
            .resolved()
            .and_then(|invocation| invocation.validate_literal_arguments())
        else {
            return;
        };
        let tcl_registry::LiteralArgumentValidation::Invalid(issue) = validation else {
            return;
        };
        let Some(token) = arg_tokens.get(issue.argument_index).copied() else {
            return;
        };
        let source_map = super::super::state::Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let span = tcl_lexer::word_span(&source_map, token);
        let allowed = issue.allowed_values.join(", ");
        let (message, invalid_description) = match &issue.reason {
            tcl_registry::LiteralArgumentIssueReason::Empty => (
                format!(
                    "Empty {}; expected one or more of: {allowed}",
                    issue.subject
                ),
                String::new(),
            ),
            tcl_registry::LiteralArgumentIssueReason::InvalidMembers(invalid) => {
                let quoted = invalid
                    .iter()
                    .map(|member| format!("'{member}'"))
                    .collect::<Vec<_>>()
                    .join(", ");
                (
                    format!(
                        "Invalid member(s) {quoted} in {}; expected one or more of: {allowed}",
                        issue.subject
                    ),
                    quoted,
                )
            }
        };
        let fixes = issue
            .replacement_value
            .map_or_else(Vec::new, |replacement| {
                vec![crate::analyser::types::CodeFix::review(
                    span,
                    tcl_syntax::list::list_element(&replacement),
                    format!("Remove invalid member(s) {invalid_description}"),
                )]
            });
        let diagnostic = crate::analyser::types::Diagnostic::new(
            DiagCode::W146,
            span,
            message,
            Severity::Warning,
        )
        .with_fixes(fixes);
        let namespace = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        self.pending_arity
            .push((cmd_name.to_owned(), namespace, enforce_order, diagnostic));
    }

    /// **W002** — the command is disabled in the active dialect profile: it
    /// exists in the registry but not for the active dialect (e.g. `dict` under
    /// `tcl8.4`, added in 8.5).  Only a *literal* command head is checked — a
    /// `$obj` / `[cmd]` head is W307's concern.
    ///
    /// Queues the candidate onto [`Self::pending_disabled_commands`] rather
    /// than emitting inline: whether the call actually reaches the disabled
    /// builtin depends on same-file facts (a shadowing proc / class / `interp
    /// alias` / static `rename` / `namespace ensemble create`) that may not
    /// be fully known until the whole file (or, on the per-item path, every
    /// grafted body) has been walked — a forward-declared shadowing proc is
    /// the common case a same-pass check would miss entirely.
    /// [`Self::flush_disabled_command_diagnostics`] resolves every candidate
    /// post-walk using the same current-namespace-then-global resolution and
    /// top-level order gate as [`Self::flush_arity_diagnostics`].
    pub(in crate::analyser) fn emit_w002_disabled_command(
        &mut self,
        cmd_name: &str,
        cmd_tok: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        // A dynamic command head (`$obj method`, `[lookup] arg`) is resolved at
        // runtime — W307 handles it, not W002.
        if matches!(
            cmd_tok.kind,
            tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
        ) {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let bare = cmd_name.trim_start_matches(':');
        if bare.is_empty() {
            return;
        }
        let generation = self.analysis_context();
        // EXISTS in the active dialect's context → fine.  UNKNOWN everywhere →
        // W123's concern.  Only DISALLOWED (exists in some dialect, not this
        // one) fires.  Resolution goes through the resolved context so the
        // composed (version|vendor) authoring mask admits the dialect's
        // embedded Tcl core.  Existence must be checked
        // *dialect-agnostically*: the analyser registry only loads the
        // active dialect, so `get(bare)` misses an iRules command like
        // `when`/`log`/`session` under tcl8.6, so use the
        // dialect-independent `known_in_any_dialect`.
        if generation.context().resolve_spec(registry, bare).is_some()
            || !registry.known_in_any_dialect(bare)
        {
            return;
        }
        // "Disabled here" needs a dialect that has the command and that this
        // document's world is related to: a `tcl8.4` document writing a `tcl8.6`
        // command, a `jim` document writing a Tcl command Jim's roster omits.
        // A name only an unrelated environment offers — Expect's `system` in a
        // `jim` document — is not disabled here, it is unknown here: W123
        // reports it, as it would any other name nothing defines.
        if registry
            .providers_in_any_dialect(bare)
            .is_some_and(|offered| !generation.context().is_related_to_a_provider_of(offered))
        {
            return;
        }
        // An earlier *unconditional* user proc with this name shadows the
        // would-be-disabled built-in at the call site.
        let qualified = crate::naming::normalise_qualified_name(bare);
        if super::utils::proc_shadows_call(&self.result.all_procs, &qualified, cmd_tok.span.start())
        {
            return;
        }
        // measurements §4b: the 31 iRules-"disabled" stock builtins are two
        // mechanisms, not one. A command **present in TMM's interpreter but
        // refused by the rule compiler** at load (reachable via `eval` at
        // runtime — `rename` demonstrably works) is a *policy* statement
        // about rule source, not a statement about the language, so it draws
        // the distinct IRULE2004 policy warning instead of the
        // undifferentiated W002. An interpreter-absent command falls through
        // to W002 below — its unavailability is a language fact. A
        // compiler-refused name reached only through dynamic `eval`
        // (variable-held) is never a literal head here, so it is not
        // flagged at all — it works at runtime (§4c).
        if self.profile.is_irules()
            && tcl_registry::irules_policy::irules_disabled_class(bare)
                .is_some_and(|class| !class.is_language_fact())
        {
            let diag = crate::analyser::types::Diagnostic::new(
                DiagCode::Irule2004,
                cmd_tok.span,
                format!(
                    "'{cmd_name}' is refused by the iRules rule compiler when written \
                     literally in rule source; the command exists in TMM's interpreter \
                     and is reachable through eval at runtime."
                ),
                Severity::Warning,
            );
            let ns = self.command_resolution_namespace(scope_path);
            let enforce_order = !self.scope_path_in_proc_body(scope_path);
            self.pending_disabled_commands
                .push((cmd_name.to_string(), ns, enforce_order, diag));
            return;
        }
        // The "available in: …" hint is read from the spec's own dialect gate.
        // A command exclusive to a *different* dialect family (an iRules-only
        // name, Jim's `loop`, referenced from a `tcl8.6` file) isn't loaded in
        // this registry, so its gate is read from the rows every dialect's
        // specs of the name state.
        let suffix = registry.get(bare).map_or_else(
            || {
                registry
                    .providers_in_any_dialect(bare)
                    .filter(|offered| !offered.unrestricted)
                    .map_or_else(String::new, |offered| {
                        dialect_availability_suffix_for_rows(&offered.rows)
                    })
            },
            |spec| dialect_availability_suffix(spec.surface),
        );
        let diag = crate::analyser::types::Diagnostic::new(
            DiagCode::W002,
            cmd_tok.span,
            format!("'{cmd_name}' is disabled in the active dialect profile{suffix}"),
            Severity::Warning,
        );
        let ns = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        self.pending_disabled_commands
            .push((cmd_name.to_string(), ns, enforce_order, diag));
    }

    /// Resolve a command's signature, honouring the active scoped command
    /// environment.
    ///
    /// Inside a scoped body (a `report::defstyle` style script, …) a scoped
    /// head (`top`, `columns`) resolves to its scoped signature; every other
    /// head — including the ordinary core commands used in the body
    /// (`set`, `split`, `string`) — falls back to the global registry.  This
    /// is the single scope-aware chokepoint that keeps the arity / subcommand
    /// emitters generic: they never learn a scoped command name.
    #[must_use]
    pub(in crate::analyser) fn resolve_command_signature(
        &self,
        cmd_name: &str,
    ) -> Option<super::dispatch::CommandSignature> {
        if let Some(env) = self.body_scope_stack.last()
            && let Some(scoped) = env.command(cmd_name)
        {
            return Some(super::dispatch::signature_for_scoped_command(scoped));
        }
        let generation = self.analysis_context();
        super::dispatch::signature_for_command(
            generation.commands(),
            cmd_name,
            generation.context(),
        )
    }

    /// **W001.** Emit "Unknown subcommand" warning for commands
    /// whose registry signature is a [`SubcommandSig`](super::dispatch::SubcommandSig)
    /// when the first argument doesn't resolve to a known subcommand.
    ///
    /// Skips:
    ///
    /// - commands the registry doesn't know (no signature),
    /// - simple-command signatures (no subcommand dispatch),
    /// - signatures with `allow_unknown == true` (generated
    ///   dialect packs),
    /// - a `{*}`-expanded subcommand word (`cmd {*}bogus …`) — its literal
    ///   text is not what ends up in the subcommand position at run time,
    /// - first-arg values containing ``$`` / ``[`` (dynamic
    ///   substitution — runtime-resolved),
    /// - empty arg lists (handled by the E001 emitter).
    ///
    /// When emission is warranted, includes a "did you mean…?"
    /// suffix using [`crate::text::suggest_similar`] over the
    /// known subcommand set (max 1 suggestion within the length-scaled
    /// edit-distance budget), and anchors the diagnostic at the subcommand token's
    /// *content* range only ([`subcommand_content_span`]) — not the command
    /// name — so the squiggle sits tightly on the one word that is actually
    /// wrong, matching the "did you mean" fix's replacement range.
    ///
    /// A verdict is not pushed directly: the genuinely-unknown-subcommand
    /// case is queued into [`Analyser::pending_arity`] — the same queue the
    /// sibling E002/E003 arity check and W004 use, since a wrong subcommand
    /// name is the same species of "call is malformed against the resolved
    /// registry signature" as a wrong argument count — and the
    /// subcommand-level-disabled-in-dialect case into
    /// [`Analyser::pending_disabled_commands`] (the same queue
    /// [`Self::emit_w002_disabled_command`] uses). Both are resolved
    /// post-walk through [`UserResolutionFacts`], the identical shadow
    /// computation every one of those checks shares. This covers the same
    /// tricky-Tcl surface: a same-file `proc string {…}`, an `oo::class` /
    /// snit / itcl class named `string`, an `interp alias` pointed at
    /// `string`, a `namespace ensemble create -command string`, a static
    /// `rename` target, or an inline `# tcl-lsp: stub string` all resolve
    /// the call to something the registry ensemble signature has nothing to
    /// do with, so none of them may draw a false "unknown subcommand".
    pub(in crate::analyser) fn emit_w001_unknown_subcommand(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
        arg_expand_in: &[bool],
        scope_path: &[usize],
    ) {
        use super::dispatch::CommandSignature;

        if self.registry.is_none() {
            return;
        }
        let Some(first_arg) = args.first() else {
            // Empty arg list — E001 path; not in scope here.
            return;
        };
        // A `{*}`-expanded subcommand word splices its *elements* into the
        // subcommand position at run time, not its literal text.
        // `arg_expand_in` is parallel to the full argv (command name at
        // index 0); drop that slot so it lines up with `args`.
        let arg_expand: &[bool] = arg_expand_in.get(1..).unwrap_or(&[]);
        if arg_expand.first().copied().unwrap_or(false) {
            return;
        }
        // Dynamic-value subcommand position — can't resolve statically.
        if arg_tokens
            .first()
            .is_some_and(|tok| has_substitution(first_arg, tok))
        {
            return;
        }
        // Scope-aware resolution: an ensemble scoped command (`top`, `data`)
        // inside a `report::defstyle` body is checked against its scoped
        // subcommand set, so `top bogus` still draws W001. Tk
        // geometry/widget ensemble commands (`grid` / `pack` / `wm` / …)
        // are additionally recognised regardless of the active dialect — a
        // `.tcl` script may `package require Tk` at runtime, so W001 fires
        // on `grid bogus` under every dialect (the Tk-tagged fallback
        // below; Tk is a library over a Tcl base, not a profile).
        let tk_fallback = || {
            let registry = self.registry.as_deref()?;
            let spec = registry.get(cmd_name)?;
            spec.surface
                .is_some_and(|rows| {
                    rows.iter()
                        .any(|row| row.provider == SpecProvider::Package("Tk"))
                })
                .then(|| super::dispatch::signature_for_command_any_dialect(registry, cmd_name))
                .flatten()
        };
        let Some(CommandSignature::WithSubcommands(sig)) = self
            .resolve_command_signature(cmd_name)
            .or_else(tk_fallback)
        else {
            // Not a registered ensemble — buffer as a widget-dispatch
            // candidate, resolved post-walk.
            self.record_widget_dispatch_candidate(
                cmd_name,
                args,
                cmd_tok,
                arg_tokens,
                arg_expand_in,
            );
            return;
        };
        if sig.allow_unknown {
            return;
        }
        if shape_exempt_from_w001(&sig, first_arg) {
            return;
        }
        if !self.load_time_ensemble_maps.is_empty()
            && self
                .load_time_ensemble_key(cmd_name, cmd_tok.span.start(), scope_path)
                .and_then(|key| self.load_time_ensemble_maps.get(&key))
                .is_some_and(|map| {
                    map.allows_map_evidence()
                        && map
                            .added_keys
                            .as_ref()
                            .is_some_and(|keys| keys.contains(first_arg))
                })
        {
            return;
        }
        // Resolve the word through the shared registry abbreviation API:
        // a unique prefix (`string le` ⇒ `length`) is legal and must
        // not trip W001; an ambiguous one (`string l`) is a guaranteed
        // runtime error with its own diagnostic (W145) rather than an
        // "unknown subcommand" guess.
        match sig.resolve_word(first_arg) {
            tcl_registry::abbrev::KeywordMatch::Unique(_) => {
                self.emit_w001_unknown_operation(
                    cmd_name, args, arg_tokens, arg_expand, scope_path,
                );
                return;
            }
            tcl_registry::abbrev::KeywordMatch::Ambiguous(candidates) => {
                let candidates: Vec<String> = candidates.iter().map(|s| (*s).to_string()).collect();
                self.emit_w145_ambiguous_abbreviation(
                    cmd_name,
                    first_arg,
                    &candidates,
                    cmd_tok,
                    arg_tokens,
                );
                return;
            }
            tcl_registry::abbrev::KeywordMatch::Unknown => {}
        }
        // The subcommand is unknown *in the active dialect* — before
        // reporting it as nonexistent, check whether it exists in some
        // *other* dialect (e.g. a Tcl 9.0-only subcommand under an 8.6
        // profile) and report disabled-in-dialect instead.
        if self.check_disabled_in_other_dialect_subcommand(
            cmd_name, first_arg, cmd_tok, arg_tokens, scope_path,
        ) {
            return;
        }
        // A statically-declared ensemble's subcommand table can't reflect a
        // runtime `namespace ensemble configure <cmd> -map [dict replace
        // [namespace ensemble configure <cmd> -map] NAME impl]` patch (the
        // real tcllib `dicttool.tcl` idiom for `dict getnull`/`print`/
        // `is_dict`/…) — if a proc exists at this
        // ensemble's conventional implementation location for the written
        // subcommand name, treat it as known rather than reporting a false
        // "unknown subcommand". Registry-driven via
        // `CommandSpec::implementation_namespace`, so it applies to any
        // future ensemble that declares one, not just `dict`.
        if self.dynamic_ensemble_subcommand_known(cmd_name, first_arg)
            || self.statically_mapped_ensemble_subcommand_known(cmd_name, first_arg, scope_path)
        {
            return;
        }
        self.push_w001_unknown_subcommand(
            (cmd_name, cmd_name),
            first_arg,
            sig.subcommands.keys().map(String::as_str),
            arg_tokens.first().copied().unwrap_or(cmd_tok),
            scope_path,
        );
    }

    /// W001 for the operation of a nested ensemble, `info class OPERATION`.
    ///
    /// Only for the ensembles that Tcl ships, whose operations the registry
    /// lists completely. A word that another release knows, or that fits
    /// several operations, belongs to other checks.
    fn emit_w001_unknown_operation(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
        scope_path: &[usize],
    ) {
        use tcl_registry::shipped_ensembles::{shipped_ensemble_members, shipped_ensemble_name};

        let ([written, word, ..], [_, token, ..]) = (args, arg_tokens) else {
            return;
        };
        if arg_expand.get(1).copied().unwrap_or(false) || has_substitution(word, token) {
            return;
        }
        let Some((command, sub, available)) = self.registry.as_deref().and_then(|registry| {
            let spec = registry.get(cmd_name)?;
            let sub = spec.resolve_subcommand(written)?;
            let available = sub.available_sub_subcommands(registry.own_surface_query(), None);
            Some((spec.name, sub.clone(), available))
        }) else {
            return;
        };
        let ensemble = format!("{command} {}", sub.name);
        // Code that names the ensemble's own command may give it operations.
        let may_be_extended = self.source.contains("ensemble")
            || shipped_ensemble_members(&ensemble)
                .filter_map(|(_, target)| target.trim_start_matches("::").rsplit_once("::"))
                .any(|(namespace, _)| self.source.contains(namespace));
        if shipped_ensemble_name(&ensemble).is_none()
            || may_be_extended
            || (sub.sub_subcommands.iter()).any(|known| known.name.starts_with(word.as_str()))
        {
            return;
        }
        self.push_w001_unknown_subcommand(
            (cmd_name, &ensemble),
            word,
            available.iter().map(|known| known.name),
            *token,
            scope_path,
        );
    }

    /// Queue the W001 verdict for a genuinely unknown subcommand word, with
    /// its "did you mean…?" suffix and matching quick fix.
    ///
    /// Split out of [`Self::emit_w001_unknown_subcommand`], which is all
    /// abstention checks up to this point.
    fn push_w001_unknown_subcommand<'n>(
        &mut self,
        (cmd_name, shown): (&str, &str),
        word: &str,
        known: impl Iterator<Item = &'n str>,
        token: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        let ns = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        let mut message = format!("Unknown subcommand '{word}' for '{shown}'");
        let suggestions =
            crate::text::suggest_similar(word, known, 1, crate::text::scaled_max_distance(word));
        let mut fixes: Vec<super::types::CodeFix> = Vec::new();
        // Anchor the squiggle at the subcommand token's content range only —
        // not the command name — so it sits tightly on the one word that is
        // actually wrong; the "did you mean" fix targets the identical range.
        let span = subcommand_content_span(token);
        if let Some(best) = suggestions.first() {
            use std::fmt::Write as _;
            let _ = write!(message, "; did you mean '{best}'?");
            fixes.push(super::types::CodeFix {
                span,
                new_text: (*best).to_string(),
                description: format!("Replace with '{best}'"),
                // W001: an edit-distance guess at the intended subcommand.
                safety: crate::irules_checks::FixSafety::RequiresReview,
            });
        }
        self.pending_arity.push((
            cmd_name.to_string(),
            ns,
            enforce_order,
            crate::analyser::types::Diagnostic::new(
                DiagCode::W001,
                span,
                message,
                Severity::Warning,
            )
            .with_fixes(fixes),
        ));
    }

    /// **W145.** The subcommand word prefixes more than one subcommand, so
    /// the call is a guaranteed runtime error (`string l` →
    /// `unknown or ambiguous subcommand "l"` in real tclsh).
    ///
    /// The message quotes the *matching* candidates rather than the whole
    /// table — that is what the user needs to disambiguate — and offers one
    /// `RequiresReview` quick fix per candidate, since the tool cannot know
    /// which was meant.
    ///
    /// Abstains when the file configured this ensemble with
    /// `namespace ensemble … -prefixes 0`: prefix matching is off there, so
    /// the word is a plain unknown subcommand and W001 owns it.  A strict
    /// registry table never produces `Ambiguous` in the first place.
    fn emit_w145_ambiguous_abbreviation(
        &mut self,
        cmd_name: &str,
        word: &str,
        candidates: &[String],
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
    ) {
        if self.result.ensemble_refuses_prefixes(cmd_name) {
            return;
        }
        let span = match arg_tokens.first() {
            Some(sub_tok) => subcommand_content_span(*sub_tok),
            None => cmd_tok.span,
        };
        let listed = candidates
            .iter()
            .map(|c| format!("'{c}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let fixes: Vec<super::types::CodeFix> = candidates
            .iter()
            .map(|candidate| super::types::CodeFix {
                span,
                new_text: candidate.clone(),
                description: format!("Expand to '{cmd_name} {candidate}'"),
                // The tool cannot know which candidate was meant, so this is
                // never auto-applied by Fix All.
                safety: crate::irules_checks::FixSafety::RequiresReview,
            })
            .collect();
        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::W145,
                span,
                format!("Ambiguous abbreviation '{word}' for '{cmd_name}': matches {listed}."),
                Severity::Warning,
            )
            .with_fixes(fixes),
        );
    }

    /// W147 / W152 over a call's proven words: the relations the call's
    /// signature declares, evaluated over the words as `proven` spells them,
    /// each violation the `written` words did not already draw — a
    /// relation needing an option the walk could not read abstained there.
    /// Returned as builtin-call verdicts for
    /// [`Self::settle_builtin_verdicts`]; a relation carrying a lifecycle
    /// is left to the version-gated path, which has settled by now.
    pub(in crate::analyser) fn proven_option_relations(
        &self,
        call: &ProvenCall<'_>,
    ) -> Vec<(String, String, bool, crate::analyser::types::Diagnostic)> {
        use super::dispatch::CommandSignature;
        let arg_expand = call.arg_expand_in.get(1..).unwrap_or(&[]);
        let (display_name, sig, skip) = match self.resolve_command_signature(call.cmd_name) {
            Some(CommandSignature::Simple(sig)) => (call.cmd_name.to_owned(), sig, 0),
            Some(CommandSignature::WithSubcommands(sig)) => {
                let (Some(sub_name), Some(sub_token)) =
                    (call.proven.0.first(), call.proven.1.first())
                else {
                    return Vec::new();
                };
                if arg_expand.first().copied().unwrap_or(false)
                    || has_substitution(sub_name, sub_token)
                {
                    return Vec::new();
                }
                let Some(sub_sig) = sig.resolve(sub_name) else {
                    return Vec::new();
                };
                (format!("{} {sub_name}", call.cmd_name), sub_sig.clone(), 1)
            }
            None => return Vec::new(),
        };
        if sig
            .traits
            .contains(tcl_registry::Traits::STRUCTURALLY_CHECKED_ARITY)
        {
            return Vec::new();
        }
        let relations = |(args, tokens): (&[String], &[tcl_lexer::Token])| {
            let scanned = scan_invocation_words(
                &sig.leading_option_specs,
                sig.option_placement,
                args.get(skip..).unwrap_or(&[]),
                tokens.get(skip..).unwrap_or(&[]),
                arg_expand.get(skip..).unwrap_or(&[]),
                &self.source,
                call.cmd_tok.span,
            );
            option_relation_diagnostics(
                &display_name,
                &sig.option_relations,
                sig.constraints_hook,
                &scanned,
                call.cmd_tok.span,
            )
        };
        let written = relations(call.written);
        let ns = self.command_resolution_namespace(call.scope_path);
        let enforce_order = !self.scope_path_in_proc_body(call.scope_path);
        relations(call.proven)
            .into_iter()
            .filter(|(lifecycle, diagnostic)| {
                lifecycle.is_unspecified()
                    && !written.iter().any(|(_, seen)| {
                        seen.code == diagnostic.code
                            && seen.span == diagnostic.span
                            && seen.message == diagnostic.message
                    })
            })
            .map(|(_, diagnostic)| {
                (
                    call.cmd_name.to_owned(),
                    ns.clone(),
                    enforce_order,
                    diagnostic,
                )
            })
            .collect()
    }

    /// W145 for a subcommand word the walk could not read: its proven value
    /// resolved against `cmd_name`'s ensemble exactly as
    /// [`Self::emit_w001_unknown_subcommand`] resolves a literal word, and
    /// reported only as an ambiguous abbreviation — an unknown word stays
    /// the literal path's.
    pub(in crate::analyser) fn emit_w145_for_proven_word(
        &mut self,
        cmd_name: &str,
        word: &str,
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
    ) {
        let Some(super::dispatch::CommandSignature::WithSubcommands(sig)) =
            self.resolve_command_signature(cmd_name)
        else {
            return;
        };
        if sig.allow_unknown || shape_exempt_from_w001(&sig, word) {
            return;
        }
        if let tcl_registry::abbrev::KeywordMatch::Ambiguous(candidates) = sig.resolve_word(word) {
            let candidates: Vec<String> = candidates.iter().map(|s| (*s).to_string()).collect();
            self.emit_w145_ambiguous_abbreviation(cmd_name, word, &candidates, cmd_tok, arg_tokens);
        }
    }

    /// Whether `cmd_name subcommand_name …` is a call into an ensemble
    /// whose `-map` may have been reconfigured at runtime to add
    /// `subcommand_name`, pointing at a proc this file defines at the
    /// ensemble's conventional implementation location — the real tcllib
    /// `dicttool.tcl` idiom: `proc ::tcl::dict::getnull {d args} {...} ;
    /// namespace ensemble configure dict -map [dict replace [namespace
    /// ensemble configure dict -map] getnull ::tcl::dict::getnull]`.
    ///
    /// Deliberately does **not** require observing an actual `namespace
    /// ensemble configure -map` call in the file — only that
    /// [`tcl_registry::CommandSpec::implementation_namespace`] is set (so
    /// this stays inert for every other ensemble, `string`/`array`/…, whose
    /// subcommands are C `switch` arms with no such backing namespace) and
    /// that a same-named proc exists there. This is a deliberate,
    /// conservative-suppression trade: a proc defined at
    /// `<implementation_namespace>::<subcommand_name>` but never actually
    /// spliced into the ensemble's map (a genuine "unknown subcommand"
    /// error at run time) is wrongly suppressed here — the same
    /// risk-tolerance precedent as W123's file-wide "any `package require`
    /// suppresses every unknown-command diagnostic" abstention, and much
    /// narrower in scope (this ensemble, this subcommand name, a proc
    /// already known to exist).
    fn dynamic_ensemble_subcommand_known(&self, cmd_name: &str, subcommand_name: &str) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let Some(spec) = registry.get(cmd_name) else {
            return false;
        };
        let Some(ns) = spec.implementation_namespace else {
            return false;
        };
        self.result
            .all_procs
            .contains_key(&format!("{ns}::{subcommand_name}"))
    }

    /// Whether `cmd_name subcommand_name` is a call into an ensemble whose
    /// `-map`/`-subcommands` *this file itself* literally, statically
    /// extends via `namespace ensemble create`/`configure`
    /// ([`super::super::handlers::Analyser::handle_namespace_ensemble`],
    /// which populates [`AnalysisResult::ensemble_subcommand_targets`]) —
    /// the real `tk/library/systray.tcl` idiom:
    /// `namespace ensemble configure tk -map [dict merge [namespace
    /// ensemble configure tk -map] {systray ::tk::systray sysnotify
    /// ::tk::sysnotify::sysnotify}]`, which splices `systray`/`sysnotify`
    /// onto the pre-existing, registry-builtin `tk` ensemble.
    ///
    /// Complements [`Self::dynamic_ensemble_subcommand_known`] (which needs
    /// [`tcl_registry::CommandSpec::implementation_namespace`] — unset for
    /// `tk`, since `tk systray`'s own genuinely 2-level nested-ensemble
    /// shape doesn't fit that field's single-hop `<ns>::<subcommand>`
    /// convention anyway) with the general, ensemble-agnostic fact this
    /// file's own analysis already recorded, rather than a `tk`-specific
    /// escape hatch.
    ///
    /// [`AnalysisResult::ensemble_subcommand_targets`]: super::super::types::AnalysisResult::ensemble_subcommand_targets
    fn statically_mapped_ensemble_subcommand_known(
        &self,
        cmd_name: &str,
        subcommand_name: &str,
        scope_path: &[usize],
    ) -> bool {
        let ns = self.command_resolution_namespace(scope_path);
        crate::naming::bareword_resolution_candidates(&ns, cmd_name)
            .into_iter()
            .any(|cand| {
                self.result
                    .ensemble_subcommand_targets
                    .get(&cand)
                    .is_some_and(|subs| subs.contains_key(subcommand_name))
                    || self.exports_ensemble_subcommand(&cand, subcommand_name)
            })
    }

    /// `first_arg` is unknown in the active dialect profile but exists as a
    /// real subcommand in some *other* dialect (e.g. a Tcl 9.0-only
    /// subcommand checked under an 8.6 profile) — the
    /// subcommand-level analogue of the whole-command W002 check
    /// (`emit_w002_disabled_command`): it EXISTS, just not here, so report
    /// disabled-in-dialect rather than "Unknown subcommand" with a
    /// misleading spelling suggestion. Deferred like the whole-command
    /// form (buffered into `pending_disabled_commands`, not emitted
    /// inline): whether `cmd_name` itself resolves to the registry
    /// ensemble, rather than a same-file proc/alias/rename/class/ensemble
    /// that shadows it, can depend on facts not yet known mid-walk.
    /// Returns whether it handled (and buffered) the site — the caller
    /// should return without falling through to W001 either way.
    /// Split out of [`Self::emit_w001_unknown_subcommand`] to keep that
    /// function under the line-count lint.
    fn check_disabled_in_other_dialect_subcommand(
        &mut self,
        cmd_name: &str,
        first_arg: &str,
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
        scope_path: &[usize],
    ) -> bool {
        use super::dispatch::{CommandSignature, signature_for_command_any_dialect};

        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let Some(CommandSignature::WithSubcommands(any_sig)) =
            signature_for_command_any_dialect(registry, cmd_name)
        else {
            return false;
        };
        if !any_sig.is_known(first_arg) {
            return false;
        }
        let span = match arg_tokens.first() {
            Some(sub_tok) => tcl_lexer::Span::new(cmd_tok.span.start(), sub_tok.span.end()),
            None => cmd_tok.span,
        };
        // Best-effort "available in: …" hint from the registry's own
        // dialect gate on the matching `SubCommand` entry (falling back to
        // the parent command's, the same inheritance
        // `emit_w004_dialect_invalid_option` uses). An abbreviated
        // `first_arg` that doesn't literally match a `SubCommand.name` just
        // yields no hint — the base message stays accurate either way.
        let suffix = registry.get(cmd_name).map_or(String::new(), |spec| {
            spec.subcommands
                .iter()
                .find(|s| s.name == first_arg)
                .map_or(String::new(), |sub| {
                    dialect_availability_suffix(sub.surface.or(spec.surface))
                })
        });
        let diag = crate::analyser::types::Diagnostic::new(
            DiagCode::W002,
            span,
            format!("'{cmd_name} {first_arg}' is disabled in the active dialect profile{suffix}"),
            Severity::Warning,
        );
        let ns = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        self.pending_disabled_commands
            .push((cmd_name.to_string(), ns, enforce_order, diag));
        true
    }

    /// **E002 / E003 / W147.** Argument-count and leading-option checks for simple (non-
    /// subcommand) commands: skip leading declared
    /// option flags, then compare the positional-argument count
    /// against the registry signature's arity bounds.
    ///
    /// Option skipping uses the dialect-filtered
    /// [`CommandSig::leading_options`](super::dispatch::CommandSig::leading_options)
    /// set, so switches introduced in a later Tcl release (e.g.
    /// `regsub -command`, 9.0+) are only skipped under a dialect that
    /// declares them.  This prevents both a false positive (declared
    /// switches counted as positional → spurious E003) and a dialect
    /// leak (9.0-only switches skipped under 8.x).
    ///
    /// `arg_expand[i]` marks an argument preceded by the Tcl 8.5+
    /// `{*}` expansion prefix.  A `{*}`-expanded word contributes an
    /// unknown number of runtime arguments, so option skipping stops
    /// at the first such word and the positional upper bound becomes
    /// unbounded — only the count of *non-expanded* positional words
    /// can still trip E003.
    ///
    /// **Intentional gaps:**
    /// - The `leading_options` skip is name-only, so the *value*
    ///   of a value-taking leading option is **not** skipped.
    /// - Statically-resolvable literal `{*}` expansions (`{*}{a b c}`)
    ///   are not refined to their element count; the conservative form
    ///   here can miss a genuine over-arity but never invents a false
    ///   positive.
    ///
    /// Subcommand-dispatch commands are handled by
    /// [`Self::emit_w001_unknown_subcommand`] and skipped here;
    /// per-subcommand arity is not checked.
    // The bare-ensemble deferral adds a few lines over the threshold; the
    // block shares `ns` / `enforce_order` / `cmd_tok` with the inline path,
    // so lifting it out would need an argument list longer than the lint it
    // would silence.
    #[allow(clippy::too_many_lines)]
    pub(in crate::analyser) fn emit_arity_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand_in: &[bool],
        cmd_tok: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        use super::dispatch::CommandSignature;

        // `arg_expand_in` is parallel to the full argv (command name at
        // index 0); drop that slot so it lines up with `args`.
        let arg_expand: &[bool] = arg_expand_in.get(1..).unwrap_or(&[]);

        // Same-file proc / TclOO forward / `interp alias` / static
        // `rename` arity — queued unconditionally, independent of the
        // registry resolution below, since a user proc can shadow a
        // builtin name (`proc ::ns::close {...}` inside `::ns`).
        self.queue_user_call_arity_candidate(
            cmd_name,
            &ArityWords {
                args,
                arg_tokens,
                arg_expand,
                cmd_tok,
            },
            scope_path,
        );

        // `TclOO` constructor-call arity (`ClassName new ?args?` /
        // `ClassName create name ?args?` / `ClassName createWithNamespace
        // name ::ns ?args?`) and `next`/`nextto` call-site arity — see
        // [`Self::queue_tcloo_arity_candidates`].
        self.queue_tcloo_arity_candidates(
            cmd_name,
            &ArityWords {
                args,
                arg_tokens,
                arg_expand,
                cmd_tok,
            },
            scope_path,
        );

        // `apply {{params} body} ?arg ...?` — a direct call to an inline
        // lambda. Unlike the two candidates above, the lambda's own arity
        // is fully knowable at the call site (no forward reference, no
        // cross-item merge to wait for), so this checks synchronously
        // rather than through the pending/flush queue.
        self.emit_apply_lambda_arity(cmd_name, args, arg_tokens, arg_expand, cmd_tok, scope_path);

        // Scope-aware: a head inside a scoped command environment resolves to
        // its scoped signature (`top set …`, `columns`), everything else to
        // the global registry via the active profile.
        match self.resolve_command_signature(cmd_name) {
            Some(CommandSignature::Simple(sig)) => {
                self.check_simple_arity(
                    cmd_name,
                    cmd_name,
                    &sig,
                    &ArityWords {
                        args,
                        arg_tokens,
                        arg_expand,
                        cmd_tok,
                    },
                    scope_path,
                );
            }
            Some(CommandSignature::WithSubcommands(sig)) => {
                // Per-subcommand arity on `args[1:]`.  The W001
                // unknown-subcommand path is handled separately by
                // [`Self::emit_w001_unknown_subcommand`].
                let Some(sub_name) = args.first() else {
                    // **E001.** A subcommand-dispatch command invoked with no
                    // subcommand at all (`string` / `dict` / `info` on its
                    // own). Skipped when the registry's `subcommand_required`
                    // is `false` — a bare call has a well-defined default
                    // (e.g. `history` == `history info`), so it is not an
                    // arity error at all, not merely a suppressed one.
                    // Otherwise queued as a `pending_arity` candidate so an
                    // earlier shadowing user proc / class / alias / ensemble
                    // / stub suppresses it, exactly like the E002 / E003
                    // paths.
                    let ns = self.command_resolution_namespace(scope_path);
                    let enforce_order = !self.scope_path_in_proc_body(scope_path);
                    // A versioned parent cannot answer "was a subcommand
                    // required?" here: the shape depends on the resolved
                    // floor, which a later `package require` still raises.
                    // Buffer and let the post-walk pass decide.
                    if !sig.arity_windows.is_empty() {
                        let axis = self.gated_arity_axis(cmd_name);
                        self.pending_gated_bare_ensemble.push(
                            super::version_gate::GatedBareEnsemble {
                                axis,
                                windows: sig.arity_windows,
                                fallback: tcl_registry::Arity::at_least(u16::from(
                                    sig.subcommand_required,
                                )),
                                cmd_name: cmd_name.to_string(),
                                namespace: ns,
                                enforce_order,
                                span: cmd_tok.span,
                            },
                        );
                        return;
                    }
                    if !sig.subcommand_required {
                        return;
                    }
                    self.pending_arity.push((
                        cmd_name.to_string(),
                        ns,
                        enforce_order,
                        crate::analyser::types::Diagnostic::new(
                            DiagCode::E001,
                            cmd_tok.span,
                            format!("'{cmd_name}' requires a subcommand"),
                            Severity::Error,
                        ),
                    ));
                    return;
                };
                // A `{*}`-expanded subcommand word resolves to an unknown
                // name at runtime; skip resolution and arity entirely.
                if arg_expand.first().copied().unwrap_or(false) {
                    return;
                }
                // Dynamic subcommand value — can't resolve statically.
                if arg_tokens
                    .first()
                    .is_some_and(|tok| has_substitution(sub_name, tok))
                {
                    return;
                }
                // Resolve exact-or-unique-prefix so an abbreviated subcommand
                // (`string le $s`) is arity-checked against `length`.
                let Some(sub_sig) = sig.resolve(sub_name) else {
                    // Unknown / ambiguous subcommand — W001's job, not arity.
                    return;
                };
                let display_name = format!("{cmd_name} {sub_name}");
                self.check_simple_arity(
                    cmd_name,
                    &display_name,
                    sub_sig,
                    &ArityWords {
                        args: &args[1..],
                        arg_tokens: arg_tokens.get(1..).unwrap_or(&[]),
                        arg_expand: arg_expand.get(1..).unwrap_or(&[]),
                        cmd_tok,
                    },
                    scope_path,
                );
            }
            None => {}
        }
    }

    fn case_list_starts_with_subject(&self, resolution_name: &str, words: &ArityWords<'_>) -> bool {
        let [subject, list] = words.args else {
            return false;
        };
        if !subject.starts_with('-') || words.arg_expand.iter().any(|expanded| *expanded) {
            return false;
        }
        let context = self.analysis_context();
        let registry = context.commands();
        // This rule belongs to the executing core. Jim's inherited command
        // catalogue alone does not grant Tcl's argument grammar.
        let dialect = Some(execution_surface(context.context().authoring_query()));
        let args = [subject.as_str(), list.as_str()];
        let Some(case) = registry
            .get(resolution_name)
            .and_then(|spec| spec.case_list)
        else {
            return false;
        };
        case.subject_args == 1
            && case.two_arg_body_roles_allowed(&args, dialect)
            && (words.arg_tokens.get(1).is_some_and(|token| {
                token.kind != tcl_lexer::TokenType::Str && has_substitution(list, token)
            }) || registry
                .case_invocation(resolution_name, &args, dialect)
                .is_some_and(|(_, invocation)| invocation.subject_index == Some(0)))
    }

    fn raw_command_arity(&self, resolution_name: &str, words: &ArityWords<'_>) -> Option<Arity> {
        use tcl_registry::{InvocationArguments, InvocationWord};
        let context = self.analysis_context();
        let resolve_arity = context
            .resolve_command(resolution_name)?
            .raw_arity_resolver()?;
        let config = self.lexer_config();
        let cooked: Vec<_> = words
            .args
            .iter()
            .zip(words.arg_tokens)
            .map(|(text, token)| {
                matches!(
                    token.kind,
                    tcl_lexer::TokenType::Esc | tcl_lexer::TokenType::Str
                )
                .then(|| {
                    crate::value_transfer::recorded_word_value(
                        text,
                        token.kind == tcl_lexer::TokenType::Str,
                        &config,
                    )
                })
                .flatten()
            })
            .collect();
        let args: Vec<_> = (0..words.args.len())
            .map(|index| {
                if words.arg_expand.get(index) == Some(&true) {
                    return InvocationWord::Expanded;
                }
                cooked
                    .get(index)
                    .and_then(Option::as_deref)
                    .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
            })
            .collect();
        Some(resolve_arity(
            InvocationArguments::structured(&args),
            execution_surface(context.context().authoring_query()),
        ))
    }

    /// Compare a positional-argument count against a single
    /// [`CommandSig`]'s arity bounds and queue an E002 / E003
    /// candidate.  Shared by the simple-command and per-subcommand
    /// arity paths in [`Self::emit_arity_diagnostics`].
    ///
    /// `resolution_name` is the base command name used by the
    /// post-walk [`Self::flush_arity_diagnostics`] to honour a
    /// shadowing user proc / class / alias (e.g. `file` for the
    /// `file link` subcommand check), while `display_name` is the
    /// human-facing name shown in the message (`file link`).
    ///
    /// `args` / `arg_tokens` / `arg_expand` are the slices *after*
    /// whatever prefix the caller has already consumed (the command
    /// name for the simple path; the command name and subcommand word
    /// for the subcommand path), so the leading-option scan and
    /// positional count operate on the same coordinate system as
    /// `sig`.
    ///
    /// A `sig` carrying [`tcl_registry::Traits::STRUCTURALLY_CHECKED_ARITY`]
    /// (`if`) is skipped entirely: its registry `arity` is a descriptive
    /// floor only, and its dedicated structural diagnostic (E004) already
    /// covers every too-few-/malformed-shape case this generic check
    /// would otherwise duplicate.
    // Capturing the surplus-run inputs for a gated call adds a few lines over
    // the threshold, and they are the same `arg_tokens` / `arg_expand` /
    // `positional_start` / source map the inline path already holds.
    #[allow(clippy::too_many_lines)]
    fn check_simple_arity(
        &mut self,
        resolution_name: &str,
        display_name: &str,
        sig: &super::dispatch::CommandSig,
        words: &ArityWords<'_>,
        scope_path: &[usize],
    ) {
        if sig
            .traits
            .contains(tcl_registry::Traits::STRUCTURALLY_CHECKED_ARITY)
        {
            return;
        }
        let ArityWords {
            args,
            arg_tokens,
            arg_expand,
            cmd_tok,
        } = *words;
        let expanded = |i: usize| arg_expand.get(i).copied().unwrap_or(false);

        // Skip leading declared option flags *and the value word(s) each
        // consumes*.  Stop at the first non-option word, the option
        // terminator `--` (consumed), or a `{*}`-expanded word (whose value
        // can't be classified).  Skipping the value words is what keeps a
        // value-taking option (`regsub -start 0 …`, `file link -symbolic
        // dst src`) from having its value counted as a positional argument
        // — the same `value_word_count` skip the W004 dialect-option loop
        // uses.
        let spec = self.analysis_context().resolve_command(resolution_name);
        let case_prefix = spec
            .filter(|spec| spec.case_list.is_some())
            .map_or(tcl_registry::abbrev::PrefixMatching::Strict, |spec| {
                spec.prefix_matching
            });
        // The relation checker reads its own walk rather than reusing the
        // arity skip above: the arity question is "where do the positionals
        // start", which stops at the first unclassifiable word, while a
        // relation must also know the option *values*, the positional words,
        // and whether the call was readable to its end.
        let source = self.source.clone();
        let call = scan_invocation_words(
            &sig.leading_option_specs,
            sig.option_placement,
            args,
            arg_tokens,
            arg_expand,
            &source,
            cmd_tok.span,
        );
        let raw_arity = self.raw_command_arity(resolution_name, words);
        let arity = raw_arity
            .or_else(|| literal_form_arity(sig, args, arg_expand, &call.options))
            .unwrap_or(sig.arity);
        let positional_start =
            if raw_arity.is_some() || self.case_list_starts_with_subject(resolution_name, words) {
                0
            } else {
                leading_arity_option_words(sig, args, expanded, case_prefix)
            };
        let (mut nargs_min, positional_any_expand) =
            count_positionals(args, arg_expand, positional_start);

        // Options found after a positional word (`interp create a -safe`)
        // are not positionals either; only that walk sees them.
        if sig.option_placement == tcl_registry::OptionPlacement::Anywhere
            && raw_arity.is_none()
            && !positional_any_expand
        {
            nargs_min = call.positionals.len();
        }
        self.queue_option_relation_violations(
            resolution_name,
            display_name,
            sig,
            &call,
            cmd_tok,
            scope_path,
        );

        let full_span = match arg_tokens.last() {
            Some(last) => tcl_lexer::Span::new(cmd_tok.span.start(), last.span.end()),
            None => cmd_tok.span,
        };

        // Capture the call-site command-resolution namespace so the
        // post-walk flush can resolve this command the Tcl way (current
        // namespace → global) and only suppress the arity check when
        // the call actually resolves to a user definition — not to any
        // same-tail-named proc elsewhere in the file. Uses the proc's
        // *defining* namespace (so `close` inside a body of
        // `proc ::ns::x` resolves through `::ns`), not just lexical
        // `namespace eval` nesting.
        let ns = self.command_resolution_namespace(scope_path);

        // Top-level calls (module body, `namespace eval` bodies, and
        // conditionals) execute in source order during load, so a
        // shadowing proc only silences the builtin arity check when its
        // definition lexically precedes the call.  Calls inside a proc
        // body resolve after the whole script has loaded, so order is
        // not enforced there.
        let enforce_order = !self.scope_path_in_proc_body(scope_path);

        // Collect as a *candidate*; the post-walk
        // [`Self::flush_arity_diagnostics`] drops it if the call
        // resolves to a user proc / class / alias / ensemble / stub.
        // A class / alias / ensemble / stub match suppresses regardless
        // of definition order; a *proc* match additionally honours
        // `enforce_order` (in-order/reachability gate).
        let excess = {
            // One hoisted map for all three word-span resolutions below: this
            // runs once per command in the document (see
            // `utils::full_word_span_in`).
            let source_map = self.cached_source_map();
            excess_positional_span(
                arg_tokens,
                arg_expand,
                positional_start,
                usize::from(raw_arity.map_or(sig.arity.max, |arity| arity.max)),
                &source_map,
                widen_token_end_in(&source_map, cmd_tok),
            )
        };
        // A command whose signature changed across its owning package's
        // releases cannot be judged here at all: the shape that applies
        // depends on the resolved floor, and a `package require` further down
        // the file still raises it. Buffer the inputs and let
        // `flush_gated_arity_calls` form the verdict once the floor is known
        // — including whether the count is simply wrong (E002/E003) or is
        // right for a *different* release (W149).
        if !sig.arity_windows.is_empty() {
            let axis = self.gated_arity_axis(resolution_name);
            // The surplus run depends on the `max` the floor selects, so it is
            // captured rather than computed: `excess` above is anchored to the
            // fallback and would delete the wrong run for any window narrower
            // than it.
            let excess_inputs = {
                let source_map = self.cached_source_map();
                ExcessInputs::capture(
                    arg_tokens,
                    arg_expand,
                    positional_start,
                    &source_map,
                    widen_token_end_in(&source_map, cmd_tok),
                )
            };
            self.pending_gated_arity
                .push(super::version_gate::GatedArityCall {
                    axis,
                    windows: sig.arity_windows,
                    fallback: sig.arity,
                    display_name: display_name.to_string(),
                    resolution_name: resolution_name.to_string(),
                    namespace: ns,
                    enforce_order,
                    nargs_min,
                    positional_any_expand,
                    span: full_span,
                    excess_inputs,
                    synopsis: sig.synopsis,
                });
            return;
        }

        if let Some(diag) = arity_verdict(
            display_name,
            arity,
            nargs_min,
            positional_any_expand,
            full_span,
            excess,
            sig.synopsis,
        ) {
            self.pending_arity
                .push((resolution_name.to_string(), ns, enforce_order, diag));
        }
    }

    /// The version axis governing `resolution_name`'s arity windows.
    ///
    /// Resolves the spec back out of the registry rather than threading the
    /// axis through [`super::dispatch::CommandSig`]: only a command that
    /// actually declares windows ever asks, which is almost none of them, and
    /// [`Analyser::lifecycle_axis`] is already the single place that decides
    /// which axis a spec sits on.
    fn gated_arity_axis(
        &self,
        resolution_name: &str,
    ) -> Option<super::version_gate::VersionGateAxis> {
        let registry = self.profile_registry();
        let spec = registry.get(resolution_name)?;
        self.lifecycle_axis(spec)
    }

    /// **W147 / W152** for every registry-declared option relation this call
    /// violates (E-R14).
    ///
    /// Option relations are registry data, checked **natively**: the whole
    /// evaluation is [`tcl_registry::OptionRelation::evaluate`] over the facts
    /// the option walk above already collected, with no hook and no VM entry
    /// (principle P-B). A `constraints` hook runs only where a spec declares
    /// one *and* the declarative relations reported nothing.
    ///
    /// The generic analyser only projects the option words and the positional
    /// words around them; dynamic option names and `{*}` expansions leave
    /// `complete` false, and every relation whose verdict would need to prove
    /// a term *absent* then abstains. No repair is offered because choosing
    /// which option expresses the caller's intent is inherently ambiguous.
    ///
    /// A relation carrying a lifecycle is *buffered* rather than queued: a
    /// relation declared `-introduced 2.0` does not exist in a file whose
    /// owning package resolves to 1.x, and — like every other lifecycle fact —
    /// the floor is not known until every `package require` has been walked.
    /// An unversioned relation keeps the inline path exactly as it was.
    fn queue_option_relation_violations(
        &mut self,
        resolution_name: &str,
        display_name: &str,
        sig: &super::dispatch::CommandSig,
        call: &ScannedInvocation,
        cmd_tok: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        let reports = option_relation_diagnostics(
            display_name,
            &sig.option_relations,
            sig.constraints_hook,
            call,
            cmd_tok.span,
        );
        if reports.is_empty() {
            return;
        }
        let ns = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        for (lifecycle, diagnostic) in reports {
            if lifecycle.is_unspecified() {
                self.pending_arity.push((
                    resolution_name.to_string(),
                    ns.clone(),
                    enforce_order,
                    diagnostic,
                ));
            } else {
                self.record_gated_option_conflict(
                    resolution_name,
                    lifecycle,
                    ns.clone(),
                    enforce_order,
                    diagnostic,
                );
            }
        }
    }

    /// **E002 / E003** for `apply {{params} body} ?arg ...?`: check the
    /// trailing arguments against the inline lambda's *own* declared
    /// parameter list — the same "wrong # args" `TclOO`/`proc` argument
    /// binding rules apply to a lambda (confirmed against tclsh 9.0.4:
    /// `apply {{a b} {}} 1` fails `wrong # args: should be "apply
    /// lambdaExpr a b"`).
    ///
    /// A no-op when the first argument isn't a *braced* literal lambda
    /// (matching [`Analyser::parse_apply_lambda_elements`]'s guard — a
    /// dynamic `apply $lambda …` is opaque and left unchecked, the same
    /// any-uncertainty-abstains convention as every other arity path here).
    ///
    /// Queued through [`Self::pending_arity`] rather than pushed
    /// immediately: `apply` is an ordinary command name and can be shadowed
    /// by a user `proc apply {lambda x} {…}` exactly like any other
    /// builtin (confirmed against tclsh 9.0.4 — a user-defined `apply`
    /// resolves ahead of the language builtin), so this candidate must go
    /// through the same post-walk builtin-shadowing suppression
    /// (`Self::flush_arity_diagnostics`) as every other simple-command
    /// arity check, rather than bypassing it.
    fn emit_apply_lambda_arity(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
        cmd_tok: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        // The head must actually resolve to `apply` — registry hook
        // resolution, not a name literal, decides that (the same
        // [`AnalyserHookId::Apply`] gate the handler dispatch uses).
        // Without the gate, any command whose first argument is a braced
        // literal (`proc {a b} {…}`) would be arity-checked as a lambda.
        if !matches!(
            self.resolve_analyser_hook(cmd_name, args),
            Some(tcl_registry::hooks::AnalyserHookId::Apply)
        ) {
            return;
        }
        let Some(elements) = self.parse_apply_lambda_elements(args, arg_tokens) else {
            return;
        };
        let Some((_, params_text)) = elements.first() else {
            return;
        };
        let params =
            crate::signature_scan::params::parse_param_list(params_text, self.word_rules());
        let arity = crate::signature_scan::arity::arity_of(&params);
        // Positional count starts *after* the lambda literal (index 1).
        let (nargs_min, positional_any_expand) = count_positionals(args, arg_expand, 1);
        let full_span = match arg_tokens.last() {
            Some(last) => tcl_lexer::Span::new(cmd_tok.span.start(), last.span.end()),
            None => cmd_tok.span,
        };
        // Positional args (and so the surplus run) start after the lambda
        // literal at index 1.
        let excess = {
            let source_map = self.cached_source_map();
            excess_positional_span(
                arg_tokens,
                arg_expand,
                1,
                usize::from(arity.max),
                &source_map,
                widen_token_end_in(&source_map, cmd_tok),
            )
        };
        if let Some(diag) = arity_verdict(
            "apply",
            arity,
            nargs_min,
            positional_any_expand,
            full_span,
            excess,
            None,
        ) {
            let ns = self.command_resolution_namespace(scope_path);
            let enforce_order = !self.scope_path_in_proc_body(scope_path);
            self.pending_arity
                .push((cmd_name.to_string(), ns, enforce_order, diag));
        }
    }

    /// Post-walk flush of the [`Self::pending_disabled_commands`] candidates
    /// collected by [`Self::emit_w002_disabled_command`] and the subcommand
    /// form embedded in [`Self::emit_w001_unknown_subcommand`].
    ///
    /// Runs after the command walk completes, when `all_procs`,
    /// `all_classes`, `command_aliases`, `renamed_commands` and
    /// `ensemble_namespaces` are fully populated (post cross-item merge on
    /// the per-item path). A candidate is dropped exactly when
    /// [`UserResolutionFacts::resolves_to_user`] says the call resolves to a
    /// user definition rather than the builtin the candidate warns about —
    /// the identical resolution rule [`Self::flush_arity_diagnostics`] uses
    /// to suppress a builtin-arity mismatch, so e.g. a namespace-scoped `proc
    /// ::ns::dict {...}` correctly suppresses a `dict` call inside `::ns`,
    /// and an `interp alias {} dict {} …` / `rename myimpl dict` /
    /// `oo::class create dict {…}` established anywhere in the file
    /// (unconditionally for aliases/classes/ensembles/stubs; only when
    /// lexically preceding a top-level call for a proc/rename target)
    /// likewise suppresses it.
    ///
    /// Idempotent: drains `pending_disabled_commands`, so a second call is a
    /// no-op.
    pub(in crate::analyser) fn flush_disabled_command_diagnostics(&mut self) {
        if self.pending_disabled_commands.is_empty() {
            return;
        }
        let facts = UserResolutionFacts::build(self);
        let pending = std::mem::take(&mut self.pending_disabled_commands);
        for (cmd_name, ns, enforce_order, diag) in pending {
            let call_off = diag.span.start();
            let path = crate::analyser::scope::implicit_command_namespace_path_at(
                &self.result.global_scope,
                call_off,
            );
            if facts.resolves_to_user(&cmd_name, &ns, path, enforce_order, call_off) {
                continue;
            }
            if diag.code == DiagCode::W002 {
                self.result
                    .disabled_command_sites
                    .push((diag.span, cmd_name.clone()));
            }
            let mut diag = diag;
            if let Some(unreached) = self.unreached_same_named_proc(&cmd_name) {
                // A compatibility shim such as `proc ::oo::Helpers::callback`
                // is on the command path only inside a TclOO method body
                // (#2574); say why this call does not reach it.
                use std::fmt::Write as _;
                let _ = write!(
                    diag.message,
                    "; this document defines '{unreached}', which a call here does not reach"
                );
            }
            self.result.diagnostics.push(diag);
        }
    }

    /// The first (by name) document proc whose tail is the bare command
    /// `name` — a definition the unresolved call shares a name with.
    fn unreached_same_named_proc(&self, name: &str) -> Option<&str> {
        if name.contains("::") {
            return None;
        }
        self.result
            .all_procs
            .keys()
            .filter(|qualified| crate::naming::key_tail(qualified) == name)
            .min()
            .map(String::as_str)
    }

    /// Whether `name` resolves to a registry command that only exists once a
    /// `required_package` / `tcllib_package` is loaded, and this document
    /// neither `package require`s nor `package provide`s it — with the
    /// profile's ambient packages excluded, exactly as
    /// [`Analyser::is_package_gated_non_ambient`] and the W120 emitter do.
    ///
    /// Such a call has **no proven identity**: the registry's `CommandSpec`
    /// describes the package's command, but nothing in this document says
    /// that package is what the name will resolve to at run time — which is
    /// the very thing W120 is emitted to say. Asserting a hard arity *error*
    /// against that spec while simultaneously warning that the package is not
    /// loaded is self-contradictory, and it is wrong whenever the name is
    /// actually supplied by something else: a proc defined in a file this one
    /// `source`s, an `interp alias` set up by its host application.
    ///
    /// The real corpus case is
    /// georgtree/argparse's own `proc ::argparse {args}`: a sibling file that
    /// `source`s it and calls `argparse` with no arguments — which real tclsh
    /// 9.0.4 / 8.6.16 both run happily, printing `case0` — must not draw
    /// `Too few arguments for 'argparse': expected at least 1, got 0`
    /// resolved against the *package's* spec that this workspace never loads.
    /// Whole-file `source`-graph knowledge is not available here (the analyser
    /// is single-file by construction, see
    /// [`Analyser::emit_missing_package_require_diagnostics`]), so the sound
    /// answer is to abstain and let W120 carry the (retractable, warning-level)
    /// report.
    ///
    /// The true positive is untouched: a document that *does* `package
    /// require argparse` has proven the identity, W120 does not fire, and a
    /// bad-arity call to it is still an error.
    fn spec_is_an_unloaded_package_command(&self, name: &str) -> bool {
        // Resolution reads the un-overlaid generation's store (as the old
        // `registry_for_profile` call did); the ambient answer reads this
        // walk's own — possibly pack-overlaid — context, exactly the old
        // `profile_registry().is_ambient_package` split.
        let base = crate::environment_ingress::context_for_profile(self.profile);
        let Some(pkg) = base
            .context()
            .resolve_spec(base.commands(), name)
            .and_then(tcl_registry::CommandSpec::owning_package)
        else {
            return false;
        };
        if self.analysis_context().context().ambient_package(pkg) {
            return false;
        }
        !self
            .result
            .package_requires
            .iter()
            .map(|pr| pr.name.as_str())
            .chain(
                self.result
                    .package_provides
                    .iter()
                    .map(|pp| pp.name.as_str()),
            )
            .any(|imported| imported == pkg)
    }

    /// Push each queued verdict about a builtin call whose call does not
    /// resolve to a user definition — the drain
    /// [`Self::flush_arity_diagnostics`] runs over `pending_arity`, shared
    /// with the proven-word pass, which settles its own verdicts after the
    /// flush.
    pub(super) fn settle_builtin_verdicts(
        &mut self,
        facts: &UserResolutionFacts,
        pending: Vec<(String, String, bool, crate::analyser::types::Diagnostic)>,
    ) {
        for (cmd_name, ns, enforce_order, diag) in pending {
            let call_off = diag.span.start();
            let path = crate::analyser::scope::implicit_command_namespace_path_at(
                &self.result.global_scope,
                call_off,
            );
            if facts.resolves_to_user(&cmd_name, &ns, path, enforce_order, call_off) {
                continue;
            }
            // Arity verdicts only — the *count* claim is the one that needs
            // the spec to be the command actually being called. W001
            // (unknown subcommand) and W004 (dialect-invalid option) share
            // this queue but are claims about the *word the user wrote*
            // against a name the registry knows, and they stay useful for a
            // package the file has not required yet (`wm bogus` is still a
            // typo whether or not `package require Tk` is present) — the two
            // TP tests in `fp::sty` pin exactly that.
            if matches!(diag.code, DiagCode::E002 | DiagCode::E003 | DiagCode::E005)
                && self.spec_is_an_unloaded_package_command(&cmd_name)
            {
                continue;
            }
            if diag.code == DiagCode::W001 && self.may_answer_otherwise(&cmd_name, &diag) {
                continue;
            }
            self.result
                .diagnostics
                .push(match namespace_command(&cmd_name, &ns) {
                    Some(subject) => diag.with_subject(subject),
                    None => diag,
                });
        }
    }

    /// Whether the unknown subcommand `report` names may exist: the document
    /// binds `cmd_name` to a command of its own by an import, a `namespace
    /// path` or an object, or it loads a file that may extend one of Tcl's
    /// nested ensembles. A misspelling of a known operation stays reported
    /// after such a file.
    fn may_answer_otherwise(
        &self,
        cmd_name: &str,
        report: &crate::analyser::types::Diagnostic,
    ) -> bool {
        let result = &self.result;
        let tail = cmd_name.rsplit("::").next().unwrap_or(cmd_name);
        if result.instance_classes.contains_key(tail)
            || result.created_instance_commands.contains(tail)
        {
            return true;
        }
        let finds_others = !result.namespace_imports.is_empty()
            || !result.namespace_paths.is_empty()
            || !result.namespace_path_computed.is_empty();
        if finds_others
            && (result.all_procs.keys())
                .chain(result.all_classes.keys())
                .chain(result.command_aliases.keys())
                .any(|name| name.rsplit("::").next() == Some(tail))
        {
            return true;
        }
        let names_an_operation = (result.command_invocations.iter())
            .all(|call| call.subcommand_word.is_none_or(|word| word != report.span));
        names_an_operation && report.fixes.is_empty() && !result.source_targets.is_empty()
    }

    /// Post-walk flush of the [`Self::pending_arity`] / [`Self::pending_user_call_arity`]
    /// candidates collected by [`Self::emit_arity_diagnostics`] and
    /// [`Self::queue_user_call_arity_candidate`].
    ///
    /// The [`Self::pending_arity`] half drops a candidate exactly when
    /// [`UserResolutionFacts::resolves_to_user`] says the call **resolves
    /// to** a user definition rather than the builtin whose registry arity
    /// produced it — resolution follows Tcl's rule for unqualified commands
    /// (the call-site namespace, then global `::`), using the namespace
    /// captured at emit time.  So `proc ::ns::close {...}` suppresses a
    /// `close` call inside `::ns` (and a qualified `::ns::close ...`), but a
    /// `close` call in another namespace still resolves to the builtin and
    /// is checked.  Document-global declarations — inline `# tcl-lsp:
    /// stub`s — suppress by bare name regardless of namespace.
    ///
    /// Suppression by a shadowing **proc** or **rename target** also honours
    /// definition reachability: a top-level call (one whose `enforce_order`
    /// flag is set — module body, `namespace eval` body, or a conditional)
    /// is silenced only when the definition lexically precedes it, since
    /// top-level commands run in source order during load (so a `close x y
    /// z` *before* a later `proc close` still reaches the builtin).
    /// Proc-body calls run after load and are not order-gated.  Classes /
    /// aliases / ensembles / stubs always exist at run time and are never
    /// order-gated.  (Excluding *conditionally* defined procs would need the
    /// CFG dominator model, which is not modelled here.)
    ///
    /// Idempotent: drains `pending_arity` and `pending_user_call_arity`,
    /// so a second call is a no-op.
    ///
    /// `pending_arity` carries E002/E003 arity candidates, W004
    /// (dialect-invalid-option) candidates, and W001 (unknown-subcommand)
    /// candidates (see its field doc); the *shadowing* suppression never
    /// inspects `diag.code`, so all three share it with no special-casing.
    /// The package-loaded gate below is the one exception, and it is scoped
    /// to the arity verdicts because only they assert against the resolved
    /// spec's own argument counts — see
    /// [`Self::spec_is_an_unloaded_package_command`].
    pub fn flush_arity_diagnostics(&mut self) {
        if self.pending_arity.is_empty() && self.pending_user_call_arity.is_empty() {
            return;
        }
        let facts = UserResolutionFacts::build(self);

        let pending = std::mem::take(&mut self.pending_arity);
        self.settle_builtin_verdicts(&facts, pending);

        // Same-file proc / TclOO forward / `interp alias` / static
        // `rename` arity — resolved now that `all_procs`,
        // `command_aliases`, and `renamed_commands` are fully populated
        // (post cross-item merge, same as the drain above). Unlike the
        // builtin path, there is nothing to *suppress* here: a candidate
        // either resolves to a definite arity (and is checked) or it
        // doesn't (and is silently dropped — a class / ensemble / stub /
        // genuinely unknown name, or a dynamic rename/alias target,
        // exactly like the registry path's own abstention rules).
        let user_pending = std::mem::take(&mut self.pending_user_call_arity);
        for cand in user_pending {
            let bare = cand.cmd_name.rsplit("::").next().unwrap_or(&cand.cmd_name);
            if facts.stub_names.contains(bare) {
                continue;
            }
            let Some(arity) = self.resolve_indirect_call_target(&cand) else {
                continue;
            };
            // The surplus-run anchor: only computable now that the resolved
            // arity's `max` is known. `arg_spans` is empty under `{*}`
            // expansion, so `.get(max)` naturally abstains there.
            let excess = (!arity.is_unlimited())
                .then(|| {
                    let max = usize::from(arity.max);
                    let first = cand.arg_spans.get(max)?;
                    let last = cand.arg_spans.last()?;
                    let delete_from = match max.checked_sub(1).and_then(|i| cand.arg_spans.get(i)) {
                        Some(prev) => prev.end(),
                        None => cand.head_end,
                    };
                    Some(ExcessArgs {
                        span: tcl_lexer::Span::new(first.start(), last.end()),
                        delete_from,
                    })
                })
                .flatten();
            if let Some(diag) = arity_verdict(
                &cand.cmd_name,
                arity,
                cand.nargs_min,
                cand.positional_any_expand,
                cand.full_span,
                excess,
                None,
            ) {
                self.result.diagnostics.push(diag);
            }
        }
    }

    /// Idempotent: drains `pending_ctor_arity`, so a second call is a no-op.
    ///
    /// Resolves each queued registry-declared class-manufacturer candidate against
    /// `all_classes` (fully populated post-walk, after every per-item body
    /// has been grafted) using the same current-namespace-then-global
    /// resolution and top-level order gate as the same-file proc/alias
    /// arity path. Only calls with a reachable manufacturer descriptor for
    /// the resolved class family are checked; unrelated methods with the
    /// same spelling are dropped.
    ///
    /// A candidate resolving to a class with no explicit constructor
    /// anywhere in its MRO is dropped — `TclOO`'s inherited default
    /// constructor accepts any argument count (confirmed against tclsh
    /// 9.0.4). The descriptor's structural leading words are folded into
    /// the expected bound (`bump_arity`) before comparison.
    pub fn flush_ctor_arity_diagnostics(&mut self) {
        self.instantiated_classes = self.classes_with_objects();
        if self.pending_ctor_arity.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_ctor_arity);
        let mut diags: Vec<super::types::Diagnostic> = Vec::new();
        {
            for cand in &pending {
                let candidates = qualify_candidates(&cand.ns, &cand.class_name);
                let Some(class_qn) = candidates.iter().find_map(|c| {
                    let cd = self.result.all_classes.get(c)?;
                    let in_effect = !cand.enforce_order || cd.name_span.start() < cand.call_off;
                    in_effect.then_some(c.as_str())
                }) else {
                    continue; // not a (yet-defined) class call — nothing to check
                };
                let Some(method) = self.class_manufacturer_method(class_qn, &cand.manufacturer)
                else {
                    continue; // wrong family, hidden method, or explicitly unexported
                };
                let extra = u16::from(method.constructor_args_from.saturating_sub(1));
                let provider = self
                    .result
                    .class_hierarchy()
                    .constructor_provider(class_qn, &self.source)
                    .map(str::to_owned);
                let Some(provider) = provider else {
                    // No explicit constructor anywhere in the MRO — TclOO's
                    // inherited default constructor accepts any argument
                    // count. The manufacturer's own
                    // mandatory leading words are a separate requirement
                    // enforced by the dispatcher itself, independent of the
                    // constructor: `oo::class create Foo {}; Foo create` still
                    // raises "wrong # args" (confirmed against tclsh 9.0.4)
                    // even though nothing constrains the constructor args that
                    // may follow the name. The descriptor covers every method
                    // layout through the same rule.
                    if extra > 0 {
                        let arity = bump_arity(Arity::at_least(0), extra);
                        let display_name = format!("{} {}", cand.class_name, cand.manufacturer);
                        if let Some(diag) = arity_verdict(
                            &display_name,
                            arity,
                            cand.nargs_min,
                            cand.positional_any_expand,
                            cand.full_span,
                            None,
                            None,
                        ) {
                            diags.push(diag);
                        }
                    }
                    continue;
                };
                // `constructor_provider` picked `provider` from its *final*
                // (last-declared) constructor only — re-select within it,
                // honouring both the empty-body exclusion and (for a
                // top-level call) definition order: a class created via
                // `oo::class create Foo {}` and only later given a
                // `constructor` through a separate `oo::define Foo { … }`
                // has no constructor in effect for any call between the
                // two (confirmed against tclsh 9.0.4). A redefinition
                // mid-file is honoured the same way — the constructor
                // *in effect at the call site*, not simply the last one
                // written anywhere in the file, the same convention
                // `resolve_indirect_call_target` uses for a same-file proc.
                // When the immediate provider has no qualifying entry, this
                // abstains rather than walking further up the MRO for an
                // ancestor's constructor that might have been in effect —
                // a conservative, sound-by-abstention simplification for
                // this rare a combination (order-sensitive call *and*
                // multiple inheritance/redefinition), not a soundness gap.
                let Some(ctor) = self.result.all_classes.get(&provider).and_then(|cd| {
                    cd.constructors.iter().rev().find(|c| {
                        !super::class_hierarchy::is_empty_method_body(&self.source, c.body_span)
                            && (!cand.enforce_order || c.name_span.start() < cand.call_off)
                    })
                }) else {
                    continue;
                };
                let arity = ctor.arity();
                let arity = bump_arity(arity, extra);
                let display_name = format!("{} {}", cand.class_name, cand.manufacturer);
                if let Some(diag) = arity_verdict(
                    &display_name,
                    arity,
                    cand.nargs_min,
                    cand.positional_any_expand,
                    cand.full_span,
                    None,
                    None,
                ) {
                    diags.push(diag);
                }
            }
        }
        self.result.diagnostics.extend(diags);
    }

    /// Idempotent: drains `pending_next_arity`, so a second call is a no-op.
    ///
    /// Resolves each queued `next` / `nextto` candidate against
    /// `all_classes` (fully populated post-walk) via
    /// [`super::class_hierarchy::ClassHierarchy::next_provider`], treating
    /// the enclosing method's own class as the receiver's MRO — the same
    /// "same instance" simplification [`super::var_command::Analyser::method_arity_diagnostic`]
    /// already makes for `$obj method` dispatch. This is exact for single
    /// inheritance (confirmed against tclsh 9.0.4: a linear chain's MRO
    /// tail from any ancestor onward is identical regardless of which
    /// subclass views it); with mixins or multiple inheritance a
    /// subclass's C3-style linearisation can reorder ancestors, so a
    /// `next` inherited unchanged into such a subclass could in principle
    /// resolve to a different provider there than this check assumes — a
    /// known, narrow imprecision in the same spirit as this module's other
    /// documented gaps, not a soundness hole for the common case.
    ///
    /// A `nextto` target that isn't a locally-known class, or a `next`
    /// past the end of the MRO chain (a real `next` there is itself a
    /// runtime error — Tcl raises "no next" — not an arity mismatch), is
    /// silently dropped. A forwarded method (`forward` — see
    /// [`super::var_command::Analyser::method_arity_diagnostic`]'s own hop
    /// chase) is not resolved further here; forwarding to `next`/`nextto`
    /// is vanishingly rare and left unchecked rather than duplicating that
    /// hop logic.
    pub fn flush_next_arity_diagnostics(&mut self) {
        if self.pending_next_arity.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_next_arity);
        let mut diags: Vec<super::types::Diagnostic> = Vec::new();
        {
            let hierarchy = self.result.class_hierarchy();
            for cand in &pending {
                let start_from = match &cand.target_class {
                    Some(name) => {
                        let candidates = qualify_candidates(&cand.ns, name);
                        let Some(qn) = candidates
                            .into_iter()
                            .find(|c| self.result.all_classes.contains_key(c.as_str()))
                        else {
                            continue; // dynamic / cross-file / unresolvable target class
                        };
                        Some(qn)
                    }
                    None => None,
                };
                // `member_next_provider` routes the two nameless slots to
                // their own providers, so a `next` inside a `constructor`
                // (or `destructor`) is arity-checked exactly like one
                // inside a plain `method`.  Dropping it silently would let a
                // real `wrong # args` crash into a superclass constructor go
                // undiagnosed.
                let Some(provider) = hierarchy.member_next_provider(
                    &cand.class_qualified,
                    &cand.method_name,
                    &cand.class_qualified,
                    start_from.as_deref(),
                    &self.source,
                ) else {
                    continue;
                };
                let Some(method_def) =
                    self.result.all_classes.get(provider).and_then(|cd| {
                        super::class_hierarchy::class_member_def(cd, &cand.method_name)
                    })
                else {
                    continue;
                };
                if method_def.kind == "forward" {
                    continue;
                }
                let arity = method_def.arity();
                if let Some(diag) = arity_verdict(
                    &cand.display_name,
                    arity,
                    cand.nargs_min,
                    cand.positional_any_expand,
                    cand.full_span,
                    None,
                    None,
                ) {
                    diags.push(diag);
                }
            }
        }
        self.result.diagnostics.extend(diags);
    }

    /// Queue the `TclOO`-specific arity candidates a call may trigger,
    /// alongside the ordinary same-file/registry checks
    /// [`Self::emit_arity_diagnostics`] always runs: a constructor call
    /// (queued when the first word has a manufacturer descriptor in the
    /// registry) and a `next`/`nextto` call (queued whenever the
    /// registry marks the command [`tcl_registry::Traits::TCLOO_NEXT_CHAIN`]).
    /// Both are resolved post-walk, once `all_classes` is fully
    /// populated — see [`Self::flush_ctor_arity_diagnostics`] /
    /// [`Self::flush_next_arity_diagnostics`]. Split out purely to keep
    /// `emit_arity_diagnostics` under the line-count lint.
    fn queue_tcloo_arity_candidates(
        &mut self,
        cmd_name: &str,
        words: &ArityWords<'_>,
        scope_path: &[usize],
    ) {
        if words.args.first().is_some_and(|word| {
            self.registry
                .as_deref()
                .is_some_and(|registry| registry.manufacturer_methods(word).next().is_some())
        }) {
            self.queue_ctor_arity_candidate(cmd_name, words, scope_path);
        }
        if self.registry.as_deref().is_some_and(|r| {
            r.get(cmd_name)
                .is_some_and(|sig| sig.traits.contains(tcl_registry::Traits::TCLOO_NEXT_CHAIN))
        }) {
            self.queue_next_arity_candidate(cmd_name, words, scope_path);
        }
    }

    fn expanded_user_call_arity(
        &self,
        words: &ArityWords<'_>,
        source_map: &tcl_lexer::SourceMap<'_>,
    ) -> Option<(usize, tcl_lexer::Span)> {
        let last = *words.arg_tokens.last()?;
        let start = words.cmd_tok.span.start();
        let end = widen_token_end_in(source_map, last);
        let command = self.source.get(start as usize..end as usize)?;
        let config = self.lexer_config();
        let commands =
            crate::segmenter::segment_commands_with_offset_and_config(command, start, config);
        let [command] = commands.as_slice() else {
            return None;
        };
        if command.is_partial || command.execution_span(&self.source).end() != end {
            return None;
        }
        let markers = command.expand_word.as_deref()?.get(1..)?;
        if command.args() != words.args || markers != words.arg_expand {
            return None;
        }
        let tokens = crate::ir::CommandTokens::from_segmented(source_map, config, command);
        let args = crate::registry_invocation::expanded_command_arguments(&tokens, &config)?;
        Some((args.len(), tcl_lexer::Span::new(start, end)))
    }

    /// Queue a same-file user-call arity candidate for every command
    /// invocation, independent of whether it also resolves to a
    /// registry signature — [`Self::flush_arity_diagnostics`] resolves
    /// it post-walk against same-file procs / `TclOO` forwards / `interp
    /// alias` / static `rename` targets it can't see yet mid-walk
    /// (forward references, cross-item merging). A call that turns out
    /// to resolve to nothing with a known arity (a builtin, a class, an
    /// ensemble, a stub, or simply unresolved) is silently dropped at
    /// flush time — this queue never invents a diagnostic the resolver
    /// can't back up.
    ///
    /// User procs have no declared option flags, so — unlike
    /// [`Self::check_simple_arity`] — there is no leading-option skip:
    /// every word is positional from index 0.
    fn queue_user_call_arity_candidate(
        &mut self,
        cmd_name: &str,
        words: &ArityWords<'_>,
        scope_path: &[usize],
    ) {
        if cmd_name.is_empty() || cmd_name.contains(['$', '[']) {
            return; // dynamic command name — nothing to resolve statically
        }
        let ArityWords {
            args,
            arg_tokens,
            arg_expand,
            cmd_tok,
        } = *words;
        let (nargs_min, positional_any_expand) = count_positionals(args, arg_expand, 0);
        let full_span = match arg_tokens.last() {
            Some(last) => tcl_lexer::Span::new(cmd_tok.span.start(), last.span.end()),
            None => cmd_tok.span,
        };
        // One `SourceMap` for every word of this call: this runs once per
        // command in the document and the loop below once per argument, so
        // rebuilding the map per word made span resolution quadratic in
        // document size (see `utils::full_word_span_in`).
        let source_map = super::super::state::Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        // Argument-word spans for the flush-time E003 surplus anchor —
        // omitted under `{*}` expansion, where the surplus run is ambiguous.
        let expanded = positional_any_expand
            .then(|| self.expanded_user_call_arity(words, &source_map))
            .flatten();
        let arg_spans: Vec<tcl_lexer::Span> = if positional_any_expand {
            Vec::new()
        } else {
            arg_tokens
                .iter()
                .map(|t| super::super::utils::full_word_span_in(&source_map, *t))
                .collect()
        };
        self.pending_user_call_arity.push(PendingUserCallArity {
            cmd_name: cmd_name.to_string(),
            ns: self.command_resolution_namespace(scope_path),
            enforce_order: !self.scope_path_in_proc_body(scope_path),
            call_off: cmd_tok.span.start(),
            full_span: expanded.map_or(full_span, |(_, span)| span),
            nargs_min: expanded.map_or(nargs_min, |(count, _)| count),
            positional_any_expand: positional_any_expand && expanded.is_none(),
            arg_spans,
            head_end: widen_token_end_in(&source_map, cmd_tok),
            may_have_options: args
                .iter()
                .zip(arg_tokens)
                .any(|(arg, token)| arg.starts_with('-') || has_substitution(arg, token)),
        });
    }

    /// Queue a constructor-call arity candidate whose first word has at
    /// least one registry manufacturer descriptor —
    /// [`Self::flush_ctor_arity_diagnostics`] resolves it post-walk against
    /// `all_classes`, which mid-walk may not yet hold a forward-referenced
    /// class. A call whose head doesn't resolve to a locally-known class is
    /// silently dropped at flush time, exactly like
    /// [`Self::queue_user_call_arity_candidate`].
    ///
    /// `words.args` still has the keyword at index 0; the positional count
    /// starts at index 1 so the keyword itself is never counted.
    fn queue_ctor_arity_candidate(
        &mut self,
        cmd_name: &str,
        words: &ArityWords<'_>,
        scope_path: &[usize],
    ) {
        if cmd_name.is_empty() || cmd_name.contains(['$', '[']) {
            return; // dynamic class name — nothing to resolve statically
        }
        let ArityWords {
            args,
            arg_tokens,
            arg_expand,
            cmd_tok,
        } = *words;
        let manufacturer = args[0].clone();
        let (nargs_min, positional_any_expand) = count_positionals(args, arg_expand, 1);
        let full_span = match arg_tokens.last() {
            Some(last) => tcl_lexer::Span::new(cmd_tok.span.start(), last.span.end()),
            None => cmd_tok.span,
        };
        self.pending_ctor_arity
            .push(super::types::PendingCtorArity {
                class_name: cmd_name.to_string(),
                ns: self.command_resolution_namespace(scope_path),
                enforce_order: !self.scope_path_in_proc_body(scope_path),
                manufacturer,
                call_off: cmd_tok.span.start(),
                full_span,
                nargs_min,
                positional_any_expand,
            });
    }

    /// Queue a `TclOO` `next` / `nextto` call-site arity candidate.
    ///
    /// The callee is never named at the call site — it's derived from
    /// *where* the call sits ([`Analyser::current_method_context`]).
    /// Silently drops the candidate when the call isn't lexically inside
    /// a method body: a `next`/`nextto` there is a runtime error in Tcl
    /// itself ("next may only be called from inside a method"), not an
    /// arity mismatch, and no other diagnostic here models that shape.
    ///
    /// `nextto`'s explicit target-class word (marked [`ArgRole::CommandName`] at
    /// index 0 in the registry — see `tcl-registry/src/commands/tcl/nextto.rs`)
    /// is read directly off `words.args`, structurally, never by
    /// comparing `cmd_name` against the literal string `"nextto"`.
    fn queue_next_arity_candidate(
        &mut self,
        cmd_name: &str,
        words: &ArityWords<'_>,
        scope_path: &[usize],
    ) {
        use tcl_registry::ArgRole;
        let Some((class_qualified, method_name)) = self.current_method_context(scope_path) else {
            return;
        };
        let ArityWords {
            args,
            arg_tokens,
            arg_expand,
            cmd_tok,
        } = *words;
        let has_target_class = self
            .registry
            .as_ref()
            .and_then(|r| r.get(cmd_name))
            .is_some_and(|sig| {
                sig.arg_roles
                    .iter()
                    .any(|&(i, role)| i == 0 && role == ArgRole::CommandName)
            });
        let target_class = has_target_class.then(|| args.first().cloned()).flatten();
        // A `nextto` with no target word at all has nothing to resolve —
        // the registry's own `Arity::at_least(1)` already reports it.
        if has_target_class && target_class.is_none() {
            return;
        }
        let start = usize::from(has_target_class);
        let (nargs_min, positional_any_expand) = count_positionals(args, arg_expand, start);
        let full_span = match arg_tokens.last() {
            Some(last) => tcl_lexer::Span::new(cmd_tok.span.start(), last.span.end()),
            None => cmd_tok.span,
        };
        self.pending_next_arity
            .push(super::types::PendingNextArity {
                class_qualified,
                method_name,
                target_class,
                ns: self.command_resolution_namespace(scope_path),
                display_name: cmd_name.to_string(),
                full_span,
                nargs_min,
                positional_any_expand,
            });
    }

    /// Whether a fact (a proc definition, `rename`, or `interp alias`)
    /// established at `established_off` is observably in effect by the
    /// time `cand`'s call executes: unconditionally true inside a
    /// proc/method body (the whole file loads, running every top-level
    /// statement, before any body runs), and order-gated by textual
    /// offset at top level (confirmed against tclsh 9.0.4: a top-level
    /// call textually before the statement that establishes a proc /
    /// rename / alias executes first at run time, so the fact isn't in
    /// effect there yet).
    fn fact_in_effect(cand: &PendingUserCallArity, established_off: u32) -> bool {
        !cand.enforce_order || established_off < cand.call_off
    }

    /// Whether a recorded deletion of `name` supersedes a specific fact (a
    /// proc definition, a `rename` target, or an `interp alias` target) that
    /// was itself established at `fact_off`.
    ///
    /// Every deletion counts, not only the last one: a name can be deleted,
    /// taken by something else and deleted again (each test of a suite that
    /// makes and removes its own `foo`). Comparing each against `fact_off`,
    /// not just against the call site, keeps a re-established name live: a
    /// name deleted at offset 7 and given a fresh `proc` at offset 50 is live
    /// for any call after 50 (confirmed against tclsh 9.0.4: `proc p {} {}`,
    /// `rename p {}`, `proc p {a b} {}`, `p 1 2` succeeds).
    ///
    /// A deletion recorded *inside* a proc/class/method body is itself
    /// conditional — it executes only if and when that body is ever
    /// invoked, which the textual load-order gate can't know — so it
    /// never supersedes anything (confirmed against tclsh
    /// 8.6.14 that `proc p {a b} {}`, `proc maybeDelete {} { rename p {}
    /// }`, `p 1 2 3` still fails "wrong # args" against `p`'s original
    /// 2-arg signature, since `maybeDelete` is never called and the
    /// `rename` never runs). Mirrors the equivalent guard
    /// [`Self::fact_live_for_call`] applies for the same question in the
    /// W123 pass.
    fn fact_superseded_by_deletion(
        &self,
        name: &str,
        fact_off: u32,
        cand: &PendingUserCallArity,
    ) -> bool {
        let retired = self.result.retired_commands.get(name);
        self.deleted_commands
            .get(name)
            .into_iter()
            .chain(retired.into_iter().flatten())
            .any(|&del_off| {
                del_off > fact_off
                    && !self.result.offset_is_inside_any_definition_body(del_off)
                    && Self::fact_in_effect(cand, del_off)
            })
    }

    /// Chase `cand.cmd_name` (as it resolves at `cand.ns`) through
    /// same-file proc / static `rename` / `interp alias` indirection to
    /// a definite [`Arity`], or `None` when nothing with a known arity
    /// is reached.
    ///
    /// Each hop is namespace-qualified via [`qualify_candidates`] — the
    /// same resolution order as the builtin-shadowing suppression check
    /// in [`Self::flush_arity_diagnostics`]. A proc target, a `rename`
    /// target, and an `interp alias` target are all order-gated via
    /// [`Self::fact_in_effect`] (`proc_offsets` for procs,
    /// `rename_offsets` / `alias_offsets` for the other two) — a
    /// candidate whose defining statement hasn't executed yet at a
    /// top-level call site is not a match. A name `rename`d away
    /// (`deleted_commands`) is skipped as a proc match only when the
    /// deletion postdates *that specific fact's* own offset (see
    /// [`Self::fact_superseded_by_deletion`]) — a fact re-established
    /// after its deletion is live again (see
    /// [`crate::analyser::handlers::Analyser::handle_rename`]).
    /// `interp alias`'s prepended arguments shift the eventual arity
    /// down (real partial application, confirmed against tclsh 9.0.4);
    /// chained aliases/renames accumulate the shift transitively.
    /// Hop-limited as a defensive guard against a self-referential
    /// rename/alias cycle (never legitimate Tcl). Reaching a registry
    /// builtin only counts once at least one hop has happened — a
    /// *direct* hit on a builtin name is [`Self::check_simple_arity`]'s
    /// job, not this one's.
    /// The declaration of `qualified` that `cand`'s call actually dispatches
    /// — the latest one written before it under the top-level order gate,
    /// the last in the file inside a body.
    ///
    /// A qualified name declared twice is two definitions with two parameter
    /// lists, and `all_procs` only ever keeps the second; asking it alone made
    /// a call *between* the two unresolvable (the sole surviving definition
    /// fails the order gate), so a genuine `wrong # args` against the first
    /// definition went unreported. Oracle (tclsh 8.6.16 and 9.0.4): with
    /// `proc p {} {…}`, `p a b` between the declarations fails `wrong # args:
    /// should be "p"` — against the *first* signature, whatever the later one
    /// says.
    fn proc_definition_reached_by<'a>(
        &'a self,
        qualified: &str,
        cand: &PendingUserCallArity,
    ) -> Option<&'a super::super::types::ProcDef> {
        let winner = self.result.all_procs.get(qualified)?;
        if let Some(test) = self.result.enclosing_test_span(cand.call_off) {
            return self.proc_definition_reached_in_test(qualified, test, cand);
        }
        if !cand.enforce_order {
            return Some(winner);
        }
        self.result
            .proc_declarations(qualified)
            .rfind(|def| Self::fact_in_effect(cand, def.name_span.start()))
    }

    /// The declaration that a call inside `test` is checked against. The
    /// test's own declarations count alone. Without one, tests before it may
    /// have run or not, so the call is checked against a declaration that takes
    /// its arguments, if any that can exist by then does.
    fn proc_definition_reached_in_test<'a>(
        &'a self,
        qualified: &str,
        test: tcl_lexer::Span,
        cand: &PendingUserCallArity,
    ) -> Option<&'a super::super::types::ProcDef> {
        let at = |def: &super::super::types::ProcDef| def.name_span.start();
        let in_effect = || {
            self.result
                .proc_declarations(qualified)
                .filter(|def| Self::fact_in_effect(cand, at(def)))
        };
        let own =
            |def: &&super::super::types::ProcDef| test.start() <= at(def) && at(def) < test.end();
        let fits = |def: &&super::super::types::ProcDef| {
            let (arity, expand) = (def.arity(), cand.positional_any_expand);
            arity_verdict(
                "",
                arity,
                cand.nargs_min,
                expand,
                cand.full_span,
                None,
                None,
            )
            .is_none()
        };
        if let Some(last) = in_effect().rfind(own) {
            // The test's own script runs in order; a body may run between two
            // declarations.
            let fitting = in_effect().rfind(|def| own(def) && fits(def));
            return Some(fitting.filter(|_| !cand.enforce_order).unwrap_or(last));
        }
        let reachable = |def: &&super::super::types::ProcDef| {
            at(def) < test.start() || self.result.enclosing_test_span(at(def)).is_none()
        };
        in_effect()
            .rfind(|def| reachable(def) && fits(def))
            .or_else(|| in_effect().rfind(|def| at(def) < test.start()))
            .or_else(|| in_effect().rfind(reachable))
    }

    fn import_fact_precedes(&self, established: u32, at: u32) -> bool {
        let body = self.result.innermost_definition_body_span(established);
        let enclosing_body = self.result.innermost_definition_body_span(at);
        (body.is_none() || body == enclosing_body)
            && super::super::indirection::in_effect_within(established, at, enclosing_body)
    }

    fn import_source_arity(
        &self,
        target: &str,
        at: u32,
        cand: &PendingUserCallArity,
        by_name: bool,
    ) -> Option<Arity> {
        let source_definition = |at| {
            self.result
                .proc_def_in_effect_at(target, at)
                .filter(|def| self.import_fact_precedes(def.name_span.start(), at))
        };
        let original = source_definition(at)?;
        let moved = self
            .deleted_commands
            .get(target)
            .copied()
            .filter(|&off| self.import_fact_precedes(off, cand.call_off));
        if by_name {
            let current = source_definition(cand.call_off)?;
            return moved
                .is_none_or(|off| self.import_fact_precedes(off, current.name_span.start()))
                .then(|| current.arity());
        }
        if moved.is_some_and(|off| {
            self.import_fact_precedes(original.name_span.start(), off)
                && self.import_fact_precedes(off, at)
        }) || self
            .result
            .destroyed_commands
            .get(target)
            .is_some_and(|&off| {
                self.import_fact_precedes(at, off) && self.import_fact_precedes(off, cand.call_off)
            })
        {
            return None;
        }
        // C Tcl imports follow redefinition under the same name and retain
        // the command object if it moves to a different name.
        let as_of = moved
            .filter(|&off| self.import_fact_precedes(at, off))
            .unwrap_or(cand.call_off);
        source_definition(as_of).map(super::super::types::ProcDef::arity)
    }

    fn imported_procedure_arity(
        &self,
        qualified: &str,
        occupied_at: Option<u32>,
        slot: &PendingUserCallArity,
        cand: &PendingUserCallArity,
    ) -> Option<Arity> {
        if self.result.namespace_imports.is_empty() {
            return None;
        }
        let (namespace, name) = qualified.rsplit_once("::")?;
        let namespace = if namespace.is_empty() {
            "::"
        } else {
            namespace
        };
        // Jim installs an alias by name and does not consult the export list.
        let by_name = self.jim_formals();
        self.result
            .namespace_imports
            .iter()
            .rev()
            .find_map(|import| {
                let at = import.range.start();
                if import.conjectured
                    || import.conditional
                    || import.ns != namespace
                    || !self.import_fact_precedes(at, slot.call_off)
                    || occupied_at.is_some_and(|off| {
                        (!import.forced && !by_name) || !self.import_fact_precedes(off, at)
                    })
                    || self.fact_superseded_by_deletion(qualified, at, slot)
                {
                    return None;
                }
                let target =
                    tcl_cmd_core::namespace::imported_command_candidate(&import.pattern, name)?;
                let (origin, _) = target.rsplit_once("::")?;
                let origin = if origin.is_empty() { "::" } else { origin };
                // Events in another proc's body may never run, so they
                // neither export nor clear here.
                let exported =
                    || namespace_exports::surely_exported_at(&self.result, origin, name, at);
                let forgotten = || {
                    self.result.namespace_forgets.iter().any(|forget| {
                        forget.ns == namespace
                            && forget.source_ns.as_deref().is_none_or(|ns| ns == origin)
                            && tcl_syntax::glob::string_match(&forget.pattern, name)
                            && self.import_fact_precedes(at, forget.range.start())
                            && self.import_fact_precedes(forget.range.start(), slot.call_off)
                    })
                };
                if origin == namespace || !by_name && (!exported() || forgotten()) {
                    return None;
                }
                self.import_source_arity(&target, at, cand, by_name)
            })
    }

    /// The arity of the procedure `name` holds for `cand`'s call. `renamed`
    /// stands for the `rename` that moved the command away from `name`: what
    /// counts is what the name held then.
    fn local_procedure_arity(
        &self,
        name: &str,
        renamed: Option<&PendingUserCallArity>,
        cand: &PendingUserCallArity,
    ) -> Option<Arity> {
        let slot = renamed.unwrap_or(cand);
        let rebound = [&self.rename_offsets, &self.alias_offsets]
            .into_iter()
            .filter_map(|offsets| offsets.get(name).copied())
            .filter(|&at| Self::fact_in_effect(slot, at))
            .max();
        let direct = if renamed.is_some() {
            self.result
                .proc_def_in_effect_at(name, slot.call_off)
                .filter(|def| {
                    let at = def.name_span.start();
                    self.import_fact_precedes(at, slot.call_off)
                        && rebound.is_none_or(|rebound| rebound < at)
                })
        } else {
            // A later `interp alias` takes the name from the procedure.
            self.proc_definition_reached_by(name, cand).filter(|def| {
                rebound.is_none_or(|rebound| {
                    rebound < def.name_span.start()
                        || !self.import_fact_precedes(rebound, cand.call_off)
                })
            })
        }
        .filter(|def| !self.fact_superseded_by_deletion(name, def.name_span.start(), slot));
        let occupied = rebound
            .filter(|&at| !self.fact_superseded_by_deletion(name, at, slot))
            .max(direct.map(|def| def.name_span.start()));
        if let Some(arity) = self.imported_procedure_arity(name, occupied, slot, cand) {
            return Some(arity);
        }
        direct.map(super::super::types::ProcDef::arity)
    }

    /// Whether the rename `slot` stands for runs in a body, and `name` may hold
    /// commands of different arities when that body is called.
    fn renamed_command_is_unsettled(
        &self,
        name: &str,
        slot: &PendingUserCallArity,
        cand: &PendingUserCallArity,
    ) -> bool {
        let Some(body) = self.result.innermost_definition_body_span(slot.call_off) else {
            return false;
        };
        let in_body = |def: &&super::super::types::ProcDef| {
            let at = def.name_span.start();
            body.start() <= at && at < body.end()
        };
        let declarations = || self.result.proc_declarations(name);
        if declarations().any(|def| in_body(&def) && def.name_span.start() < slot.call_off) {
            return false;
        }
        let rebound = [&self.rename_offsets, &self.alias_offsets]
            .into_iter()
            .any(|offsets| offsets.contains_key(name));
        let mut held = declarations()
            .filter(|def| !in_body(def))
            .map(super::super::types::ProcDef::arity)
            .chain(self.imported_procedure_arity(name, None, slot, cand));
        held.next()
            .is_some_and(|first| rebound || held.any(|other| other != first))
    }

    /// The words `spec` takes, its options counted: `puts` has at most two
    /// arguments, but three words with `-nonewline`.
    fn arity_with_options(&self, spec: &tcl_registry::CommandSpec) -> Arity {
        let context = self.analysis_context();
        let options = context.context().available_option_specs(spec);
        if spec.arity.is_unlimited() || options.is_empty() {
            return spec.arity;
        }
        let flags_only = options
            .iter()
            .all(|option| matches!(option.value, tcl_registry::hover::OptionValue::Flag));
        let max = u16::try_from(options.len())
            .ok()
            .filter(|_| flags_only)
            .and_then(|flags| spec.arity.max.checked_add(flags))
            .unwrap_or(Arity::UNLIMITED);
        Arity::new(spec.arity.min, max)
    }

    /// `cand` as if it were made where the rename of `old` at `at` runs.
    fn at_rename(&self, cand: &PendingUserCallArity, old: &str, at: u32) -> PendingUserCallArity {
        let run = self.sole_load_call_running(cand, old, at).unwrap_or(at);
        PendingUserCallArity {
            enforce_order: !self.result.offset_is_inside_any_definition_body(run),
            call_off: run,
            ..cand.clone()
        }
    }

    /// The call that runs the procedure body holding the rename of `old` at
    /// `at`, when it is the only one in the file, made as the file loads.
    /// `None` too when the body gives `old` a definition of its own first.
    fn sole_load_call_running(
        &self,
        cand: &PendingUserCallArity,
        old: &str,
        at: u32,
    ) -> Option<u32> {
        let body = self.result.innermost_definition_body_span(at)?;
        let holds = |off: u32| body.start() <= off && off < body.end();
        let defined_here = qualify_candidates(&cand.ns, old)
            .iter()
            .flat_map(|name| self.result.proc_declarations(name))
            .any(|def| holds(def.name_span.start()));
        if defined_here {
            return None;
        }
        let name = self.result.enclosing_definition_qualified_name(at)?;
        self.result.all_procs.get(name)?;
        let tail = |name: &str| name.rsplit("::").next().map(str::to_owned);
        let mut calls = self
            .result
            .command_invocations
            .iter()
            .filter(|call| !call.existence_probe && tail(&call.name) == tail(name));
        let call = calls.next()?;
        let run = call.range.start();
        let as_it_loads =
            call.callback_arity.is_none() && !self.result.offset_is_inside_any_definition_body(run);
        (as_it_loads && calls.next().is_none()).then_some(run)
    }

    fn resolve_indirect_call_target(&self, cand: &PendingUserCallArity) -> Option<Arity> {
        const MAX_HOPS: u8 = 8;
        let mut cur = cand.cmd_name.clone();
        let mut prepended_total: u16 = 0;
        let mut hopped = false;
        // The rename that `cur` was just reached through, if any. `rename OLD
        // NEW` hands `NEW` the command `OLD` held at that moment, so `OLD` is
        // read as of the rename: its own deletion and a later `proc OLD` do
        // not count. An *alias* target, by contrast, is re-resolved by name
        // every time it's invoked (confirmed against tclsh 9.0.4: `interp
        // alias {} bar {} foo` then `rename foo baz` — or `rename foo {}` —
        // makes `bar` fail too, "invalid command name foo").
        let mut renamed: Option<PendingUserCallArity> = None;
        for _ in 0..MAX_HOPS {
            let candidates = qualify_candidates(&cand.ns, &cur);
            let slot = renamed.as_ref().unwrap_or(cand);
            if renamed.is_some()
                && candidates
                    .iter()
                    .any(|c| self.renamed_command_is_unsettled(c, slot, cand))
            {
                return None;
            }
            for c in &candidates {
                if let Some(arity) = self.local_procedure_arity(c, renamed.as_ref(), cand) {
                    return Some(shift_arity(arity, prepended_total));
                }
            }
            // A later deletion of `c` shadows the statement that established
            // it. In `rename a b; rename b c`, `b` is read as of the second
            // rename, which is before that rename deletes it.
            let live = |c: &str, at: &u32| {
                Self::fact_in_effect(slot, *at) && !self.fact_superseded_by_deletion(c, *at, slot)
            };
            // The later of a name's `rename` and `interp alias` holds it.
            let hop = candidates.iter().find_map(|c| {
                let offset = |offsets: &std::collections::HashMap<String, u32>| {
                    offsets.get(c).copied().filter(|at| live(c, at))
                };
                let renamed_at = offset(&self.rename_offsets);
                let aliased_at = offset(&self.alias_offsets);
                if renamed_at > aliased_at {
                    let old = self.renamed_commands.get(c)?;
                    return Some((old, 0, renamed_at));
                }
                let (target, prepended) = aliased_at.and(self.command_aliases.get(c))?;
                Some((target, prepended.len(), None))
            });
            if let Some((source, prepended, renamed_at)) = hop {
                prepended_total =
                    prepended_total.saturating_add(u16::try_from(prepended).unwrap_or(u16::MAX));
                cur.clone_from(source);
                hopped = true;
                renamed = renamed_at.map(|at| self.at_rename(cand, &cur, at));
                continue;
            }
            if hopped {
                // Mirrors `command_binding.rs::default_binding`: only an
                // unqualified global name the registry knows is a
                // builtin.
                let bare = cur.strip_prefix("::").unwrap_or(&cur);
                if !bare.contains("::")
                    && let Some(sig) = self.registry.as_deref().and_then(|r| r.get(bare))
                {
                    let options = cand.may_have_options || prepended_total > 0;
                    let arity = if options {
                        self.arity_with_options(sig)
                    } else {
                        sig.arity
                    };
                    return Some(shift_arity(arity, prepended_total));
                }
            }
            return None;
        }
        None
    }

    /// **E004.** Emit a precise "malformed `if`" diagnostic from the
    /// registry's structural defect for the call — the walk of `if`'s
    /// clause grammar (`tcl_registry::clause_grammar`), the same walk that
    /// answers its argument roles for highlighting, so this emitter never
    /// re-parses `if`'s shape independently.
    ///
    /// Dispatched generically off
    /// [`tcl_registry::CommandRegistry::clause_shape_defect`] (see
    /// [`Self::emit_dispatch_site_diagnostics`]) rather than
    /// `cmd_name == "if"`, so a namespace-qualified `::if` is covered
    /// too — registry name resolution already normalises the leading
    /// `::` for every command. `if` is the only command whose arity its
    /// grammar owns today, so the diagnostic code below is hardcoded to
    /// `E004`; a second one would need this to carry its own code.
    ///
    /// Verified against Tcl 9.0.4's `TclNRIfObjCmd` /
    /// `IfConditionCallback` (`generic/tclCmdIL.c`) and tclsh 8.6 (same
    /// algorithm): a leading `else`/`elseif` bareword condition
    /// (`if else {a}`) is *not* a malformed `if` — it is a well-formed
    /// `if` whose condition fails at expression-evaluation time (an
    /// invalid-bareword error), a distinct problem this diagnostic does
    /// not own.
    ///
    /// Anchors on the offending word(s) — the dangling keyword or
    /// condition for a missing expression/script, or just the extra
    /// words for a trailing-words error — not the whole `if` statement,
    /// which can span many lines in an `elseif` chain. Offers a code fix
    /// only where one is unambiguous:
    /// - **extra words** — merge them into the final recognised body by
    ///   wrapping the untouched source slice from that body through the
    ///   last extra word in one more brace pair (preserves original
    ///   word delimiters and whitespace verbatim; no re-parsing);
    /// - **a dangling `elseif`/`else` clause following at least one
    ///   complete clause** — remove it, restoring the last well-formed
    ///   prefix;
    /// - a missing *first* clause (`if` alone, or `if {cond}` with
    ///   nothing else) offers no fix: there is no well-formed prefix to
    ///   fall back to, and inventing a body would be a guess, not a
    ///   mechanical fix.
    pub(in crate::analyser) fn emit_e004_clause_shape_diagnostic(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
        arg_expand_in: &[bool],
    ) {
        use tcl_registry::ClauseShapeError;

        let arg_expand = arg_expand_in.get(1..).unwrap_or(&[]);
        let Some((error, words)) =
            self.clause_shape_defect_of_call(cmd_name, args, arg_tokens, arg_expand)
        else {
            return;
        };
        let binding = self
            .head_identities
            .binding_at(cmd_name, cmd_tok.span.start());
        if binding == crate::realm::RealmBindingFact::Rebound {
            return;
        }

        let written = |i: usize| words.get(i).map(|&(written, _)| written);
        let word_text = |i: usize| words.get(i).map_or("", |(_, text)| text.as_str());
        let word_span = |i: usize| {
            written(i)
                .and_then(|i| arg_tokens.get(i))
                .map_or(cmd_tok.span, |t| {
                    super::super::utils::full_word_span(*t, &self.source)
                })
        };

        let (span, message) = match error {
            ClauseShapeError::MissingExpr { after: None } => (
                cmd_tok.span,
                format!("No expression after \"{cmd_name}\" argument"),
            ),
            ClauseShapeError::MissingExpr { after: Some(i) } => (
                word_span(i),
                format!("No expression after \"{}\" argument", word_text(i)),
            ),
            ClauseShapeError::MissingBody { after: i } => (
                word_span(i),
                format!("No script following \"{}\" argument", word_text(i)),
            ),
            ClauseShapeError::ExtraWords { first_extra } => {
                let start = written(first_extra)
                    .and_then(|i| arg_tokens.get(i))
                    .map(|t| t.span.start());
                let end = arg_tokens.last().map(|t| widen_token_end(*t, &self.source));
                let span = match (start, end) {
                    (Some(s), Some(e)) => tcl_lexer::Span::new(s, e),
                    _ => cmd_tok.span,
                };
                // Matches Tcl's own message text exactly: `Tcl_IfObjCmd`
                // builds this from a *static* string, always naming "if"
                // literally — never the invoked spelling (unlike the
                // other two messages above, which do use it).
                (
                    span,
                    "Extra words after \"else\" clause in \"if\" command".to_string(),
                )
            }
        };

        // The edits cut between written words, which an expansion splits.
        let fixes = if arg_expand.contains(&true) {
            Vec::new()
        } else {
            self.e004_fixes(args, arg_tokens, error)
        };

        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(DiagCode::E004, span, message, Severity::Error)
                .with_fixes(fixes),
        );
    }

    /// The clause-shape defect of a call as Tcl receives it, with the words it
    /// was read from: each paired with the index of the written word that
    /// supplies it.
    ///
    /// `{*}` over a literal list supplies that list's elements. Any other
    /// expansion may supply any number of words, so the walk stops there and
    /// only words already surplus before it count as a defect.
    fn clause_shape_defect_of_call(
        &self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
    ) -> Option<(tcl_registry::ClauseShapeError, Vec<(usize, String)>)> {
        let registry = self.registry.as_deref()?;
        if !arg_expand.contains(&true) {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let error = registry.clause_shape_defect(cmd_name, &words)?;
            return Some((error, args.iter().cloned().enumerate().collect()));
        }
        let delivered = super::delivered::DeliveredWords::read(
            args,
            arg_tokens,
            arg_expand,
            &self.lexer_config(),
        )?;
        let known = delivered.known();
        let texts: Vec<&str> = delivered.args[..known].iter().map(String::as_str).collect();
        let error = registry.clause_shape_defect(cmd_name, &texts)?;
        let certain = delivered.is_complete()
            || matches!(error, tcl_registry::ClauseShapeError::ExtraWords { .. });
        let words = delivered.written.into_iter().zip(delivered.args);
        certain.then(|| (error, words.take(known).collect()))
    }

    /// **W142.** Runs a resolved command's [`tcl_registry::CommandSpec::context_gate`]
    /// — a restriction keyed on lexical/dispatch context rather than
    /// argument shape (iRules `return`: bare-only directly inside a `when
    /// EVENT { … }` body, full syntax inside any `proc`). `self.current_event`
    /// is explicitly cleared for the duration of a `proc` body walk
    /// (`handle_proc_command`) — a proc is a new call frame, entered only
    /// when later called, never inline — so it reads `None` there even when
    /// the `proc` statement itself sits lexically inside a `when` body
    /// (itself a separate, independently-flagged `Irule5006` placement
    /// error). Passing it straight through is enough to distinguish the two
    /// contexts.
    pub(in crate::analyser) fn emit_w142_context_gate(
        &mut self,
        gate: tcl_registry::ContextGate,
        args: &[String],
        cmd_tok: tcl_lexer::Token,
    ) {
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(message) = gate(&arg_strs, self.current_event.is_some()) else {
            return;
        };
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::W142,
                cmd_tok.span,
                message.to_string(),
                Severity::Warning,
            ));
    }

    /// Code fixes for [`Self::emit_e004_clause_shape_diagnostic`]. See
    /// that method's doc comment for which cases get a fix and why.
    fn e004_fixes(
        &self,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        error: tcl_registry::ClauseShapeError,
    ) -> Vec<super::types::CodeFix> {
        use tcl_registry::ClauseShapeError;

        match error {
            ClauseShapeError::ExtraWords { first_extra } => {
                // `first_extra >= 2` always: the walk only reaches
                // `ExtraWords` after consuming the mandatory first
                // clause's body (index >= 1), so the recognised final
                // body this merges from is always in range.
                let Some(body_tok) = arg_tokens.get(first_extra - 1) else {
                    return Vec::new();
                };
                let Some(last_tok) = arg_tokens.last() else {
                    return Vec::new();
                };
                let start = body_tok.span.start();
                let end = widen_token_end(*last_tok, &self.source);
                let Some(slice) = self.source.get(start as usize..end as usize) else {
                    return Vec::new();
                };
                vec![super::types::CodeFix {
                    span: tcl_lexer::Span::new(start, end),
                    new_text: format!("{{{slice}}}"),
                    description: "Merge trailing words into the if body".to_string(),
                    // E004: merging the trailing words into the body is one reading of
                    // a malformed `if`; a missing `elseif` keyword is another.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                }]
            }
            ClauseShapeError::MissingExpr {
                after: Some(kw_idx),
            } => {
                // A dangling `elseif` always follows a complete clause
                // (the walk only reaches the `elseif`/`else` lookup after
                // consuming one), so removing from the keyword onward
                // always restores a well-formed prefix.
                self.remove_dangling_clause_fix(kw_idx, arg_tokens)
            }
            ClauseShapeError::MissingBody { after } => {
                // `after` names the last present word of the *dangling*
                // clause (a condition, `then`, or `else`) — walk back to
                // the `elseif`/`else` keyword that opened it. Word 0 is
                // never a real keyword (it is always the mandatory first
                // condition, whatever its text), so the search excludes
                // it — `after` staying at 0 or 1 there means the very
                // first clause never completed, and no prefix fix
                // exists.
                let Some(start_idx) = (1..=after)
                    .rev()
                    .find(|&k| args.get(k).is_some_and(|w| w == "elseif" || w == "else"))
                else {
                    return Vec::new();
                };
                self.remove_dangling_clause_fix(start_idx, arg_tokens)
            }
            ClauseShapeError::MissingExpr { after: None } => Vec::new(),
        }
    }

    /// A [`super::types::CodeFix`] removing every word from
    /// `arg_tokens[start_idx]` through the end of the command —
    /// restoring the well-formed `if` prefix that precedes a dangling
    /// trailing clause.
    fn remove_dangling_clause_fix(
        &self,
        start_idx: usize,
        arg_tokens: &[tcl_lexer::Token],
    ) -> Vec<super::types::CodeFix> {
        let (Some(start_tok), Some(last_tok)) = (arg_tokens.get(start_idx), arg_tokens.last())
        else {
            return Vec::new();
        };
        let start = start_tok.span.start();
        let end = widen_token_end(*last_tok, &self.source);
        vec![super::types::CodeFix {
            span: tcl_lexer::Span::new(start, end),
            new_text: String::new(),
            description: "Remove incomplete trailing clause".to_string(),
            // E004: deleting the dangling clause discards written code.
            safety: crate::irules_checks::FixSafety::RequiresReview,
        }]
    }

    /// **W304.** Emit "Missing option terminator (`--`)" diagnostics
    /// for option-bearing commands whose first positional argument
    /// could be misinterpreted as an option.
    ///
    /// Resolves the command's option-
    /// terminator profile via
    /// [`tcl_registry::CommandRegistry::resolve_option_terminator`],
    /// scans for the first positional argument that lacks a
    /// preceding `--`, and emits a tristate-severity diagnostic:
    ///
    /// - **OFF** (no diagnostic) — the value is provably non-`-`-
    ///   prefixed (a non-dynamic literal whose representative token
    ///   isn't a `Var`/`Cmd` and whose text doesn't start with `-`).
    /// - **INFO** — dynamic value (`Var` / `Cmd` token) with no
    ///   proof of starting with `-`.  When the value is a single-
    ///   token `Var` whose most recent literal `set` resolves to a
    ///   non-`-`-prefixed value, an additional "origin" diagnostic
    ///   is emitted at the resolution site to explain the INFO
    ///   downgrade.
    /// - **WARNING** — the value is known to start with `-`: either
    ///   a literal whose first character is `-`, or a `Var` whose
    ///   constant-propagated value starts with `-`.
    ///
    /// The diagnostic carries a code-fix that prepends `"-- "` to
    /// the positional-argument span (with a one-byte extension for
    /// `Cmd` tokens whose lexer span excludes the closing `]`).
    pub(in crate::analyser) fn emit_w304_missing_option_terminator(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: tcl_lexer::Token,
        arg_tokens: &[tcl_lexer::Token],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        if args.is_empty() || arg_tokens.is_empty() {
            return;
        }

        // Resolve the option-terminator profile *dialect-agnostically*:
        // resolving with no dialect means W304 still fires on a command
        // that the active dialect disables (e.g. `exec` / `glob` under
        // f5-irules, which also draw W002 / W123).  Passing the dialect
        // here would over-filter via `get_for_surface` and silently drop
        // those W304s.
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(profile) = registry.resolve_option_terminator(cmd_name, &arg_strs, None) else {
            return;
        };

        let context = self.analysis_context();
        if !profile.is_supported(context.context().authoring_query()) {
            return;
        }

        let Some(positional_idx) = first_positional_without_terminator(args, &profile) else {
            return;
        };
        if positional_idx >= arg_tokens.len() {
            return;
        }

        let tok = arg_tokens[positional_idx];
        let text = &args[positional_idx];

        let is_dynamic = matches!(
            tok.kind,
            tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
        );
        let looks_like_option = text.starts_with('-');

        // OFF — non-dynamic value that does not start with `-` can
        // never be confused with an option.
        if !is_dynamic && !looks_like_option {
            return;
        }

        let command_label = match profile.subcommand {
            Some(sub) => format!("{cmd_name} {sub}"),
            None => cmd_name.to_string(),
        };

        // Build the code-fix span.  For ``Cmd`` (`[…]`) tokens the
        // lexer span covers ``[inner`` but excludes the closing
        // ``]``; extend by one byte when the byte after ``span.end``
        // is ``]`` so the replacement encompasses the bracket pair.
        // (Body-local: the fix text is the argument's own source slice, so it is
        // computable in an isolated body and rebased by the graft.)
        let (fix_span, diag_end) = self.compute_w304_fix_span(tok);
        // The *fix* needs the argument's own source text; the *warning* does
        // not.  A span that cannot be sliced costs the fix, never the finding.
        let fixes = Analyser::source_slice(
            &self.source,
            fix_span.start() as usize,
            fix_span.end() as usize,
        )
        .map_or_default(|fix_src| {
            vec![super::types::CodeFix {
                span: fix_span,
                new_text: format!("-- {fix_src}"),
                description: "Insert '--' option terminator".to_string(),
                // W304: `--` stops the following word being read as an
                // option, which is the whole point — a call that meant it
                // as one changes.
                safety: crate::irules_checks::FixSafety::BehaviourHardening,
            }]
        });
        let diag_span = tcl_lexer::Span::new(tok.span.start(), diag_end);
        // Suppress unused-warning on the rare path where `cmd_tok`
        // isn't needed (the diagnostic anchors at the positional
        // arg's span, not the command head).
        let _ = cmd_tok;

        // The `Var` dynamic-not-option branch of `classify_w304` resolves the
        // variable against the most recent literal `set` in the *whole file*
        // (`last_literal_set_value_for_var` scans `self.source`).  An isolated
        // proc body's `self.source` is only the body, so an enclosing-scope set
        // would be missed.  On the per-item path, defer that one source-dependent
        // case to the tail (where `self.source` is the full file); every other
        // branch is body-local and emitted inline.
        if self.capture_global_reads.is_some()
            && is_dynamic
            && !looks_like_option
            && matches!(tok.kind, tcl_lexer::TokenType::Var)
        {
            self.deferred_diagnostics
                .pending_w304
                .push((tok, command_label, fixes, diag_span));
            return;
        }

        let (severity, message, origin) =
            self.classify_w304(tok, is_dynamic, looks_like_option, &command_label);
        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(DiagCode::W304, diag_span, message, severity)
                .with_fixes(fixes),
        );
        if let Some(origin_diag) = origin {
            self.result.diagnostics.push(origin_diag);
        }
    }

    /// **W217.** An `unset` whose leading option words (`-nocomplain` / `--`)
    /// consume *every* argument, so the call unsets no variable at all.
    ///
    /// This is almost always a mistake: either a variable name was forgotten,
    /// or the author meant to unset a variable whose name begins with `-` (e.g.
    /// a variable literally named `-nocomplain`) and needs a `--` terminator in
    /// front of it — `unset -nocomplain` is parsed as the flag, not the name.
    ///
    /// Fires only when at least one option word was consumed **and** no variable
    /// name follows (`unset -nocomplain`, `unset --`, `unset -nocomplain --`).
    /// A call with any real variable (`unset -nocomplain $x`, `unset x`,
    /// `unset foo -nocomplain` where `-nocomplain` is a name) stays silent.
    /// Carries a fix that inserts `--` before the first option word so the
    /// remaining words are unset as variable names.
    pub(in crate::analyser) fn emit_w217_unset_option_only(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
    ) {
        if cmd_name != "unset" || args.is_empty() || arg_tokens.len() != args.len() {
            return;
        }
        // `unset` recognises only `-nocomplain` (skippable, repeatable) and `--`
        // (terminator); any other word ends option parsing and is a variable
        // name.  Mirrors `lower_unset` and the registry `unset` arg-role
        // resolver (verified against tclsh 8.6/9.0).
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "-nocomplain" => i += 1,
                "--" => {
                    i += 1;
                    break;
                }
                _ => break,
            }
        }
        // Fire only when the options consumed every argument (no variable name
        // remains) after consuming at least one option word.
        if i == 0 || i < args.len() {
            return;
        }

        let first = arg_tokens[0];
        let last = arg_tokens[args.len() - 1];
        let diag_span = tcl_lexer::Span::new(first.span.start(), last.span.end());
        // Fix: prepend `--` to the first option word so every following word —
        // including a `-`-named variable — is unset as a variable name.
        // As W304 above: an unusable span costs the fix, not the warning.
        let fixes = Analyser::source_slice(
            &self.source,
            first.span.start() as usize,
            first.span.end() as usize,
        )
        .map_or_default(|slice| {
            vec![super::types::CodeFix {
                span: first.span,
                new_text: format!("-- {slice}"),
                description: "Insert '--' so the following words are variable names".to_string(),
                // W217: as W304 — `--` re-reads the following words as
                // variable names rather than options.
                safety: crate::irules_checks::FixSafety::BehaviourHardening,
            }]
        });
        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::W217,
                diag_span,
                "`unset` unsets no variable here — `-nocomplain` / `--` are consumed as \
options. To unset a variable whose name begins with `-`, put `--` before it \
(e.g. `unset -- -nocomplain`)."
                    .to_string(),
                Severity::Warning,
            )
            .with_fixes(fixes),
        );
    }

    /// Emit the per-item path's pending W304 diagnostics, classifying each
    /// `$var` against the **full-file** most-recent-literal-`set` resolution
    /// (impossible inside an isolated body, whose `self.source` is only the
    /// body).  All inputs are absolute by the time the tail runs (the graft
    /// rebased the token, fix, and diagnostic spans), so the result is identical
    /// to the inline whole-file emission.  No-op on the `analyse` path
    /// (`pending_w304` empty).
    pub(in crate::analyser) fn flush_w304_diagnostics(&mut self) {
        let pending = std::mem::take(&mut self.deferred_diagnostics.pending_w304);
        for (tok, command_label, fixes, diag_span) in pending {
            let (severity, message, origin) = self.classify_w304(tok, true, false, &command_label);
            self.result.diagnostics.push(
                crate::analyser::types::Diagnostic::new(
                    DiagCode::W304,
                    diag_span,
                    message,
                    severity,
                )
                .with_fixes(fixes),
            );
            if let Some(origin_diag) = origin {
                self.result.diagnostics.push(origin_diag);
            }
        }
    }

    /// Emit the per-item path's deferred W103 / W300 dynamic-argument
    /// diagnostics, resolving each `$var` against the **full-file**
    /// most-recent-literal-`set` scan (impossible inside an isolated body —
    /// see [`super::super::state::Analyser::pending_var_literal_checks`]).
    /// The token spans are absolute by the time the tail runs (the graft
    /// rebased them), so the result is identical to the inline whole-file
    /// emission.  No-op on the `analyse` path (the queue is only fed under
    /// `capture_global_reads`).
    pub(in crate::analyser) fn flush_var_literal_checks(&mut self) {
        let pending = std::mem::take(&mut self.pending_var_literal_checks);
        for (code, cmd_name, tok) in pending {
            match code {
                DiagCode::W103 => self.emit_w103_dynamic_first_arg(&cmd_name, tok),
                DiagCode::W300 => self.emit_w300_dynamic_path(&cmd_name, tok),
                other => unreachable!("unexpected pending var-literal code {other:?}"),
            }
        }
    }

    /// **W153.** A `# tcl-lsp:` stub declaration written outside every stubs
    /// block (#2365): the stub grammar accepts the line and the block rule
    /// discards it, so a call it names stays unknown (`W123`) with nothing
    /// on the line that caused it. Only a lexer-confirmed comment
    /// ([`document_script_comment_facts`](crate::analyser::utils::document_script_comment_facts),
    /// the walk `# noqa` reads, over the document's stub declarations too) is
    /// reported, so the same text inside braced data stays silent and a body a
    /// stub declares is walked. The walk runs only when the stub scan found a
    /// candidate.
    pub(in crate::analyser) fn emit_w153_stubs_outside_block(&mut self, source: &str) {
        if self.stubs_outside_block.is_empty() {
            return;
        }
        let generation = crate::environment_ingress::context_for_profile(self.profile);
        let comments = crate::analyser::utils::document_script_comment_facts(
            source,
            tcl_lexer::LexerConfig::for_file_grammar(self.profile.grammar),
            tcl_registry::model::DocumentCommandSurface::new(
                generation.commands(),
                self.declared_commands.as_ref(),
            ),
        );
        for line in std::mem::take(&mut self.stubs_outside_block) {
            let Some(comment) = comments
                .iter()
                .find(|fact| (line.start()..line.end()).contains(&fact.span.start()))
            else {
                continue;
            };
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W153,
                    tcl_lexer::Span::new(comment.span.start(), line.end()),
                    "Stub declaration is outside a stubs block, so it declares nothing; \
                     wrap it in `# tcl-lsp: stubs-begin` and `# tcl-lsp: stubs-end`.",
                    Severity::Warning,
                ));
        }
    }

    /// **W116 / W117.** Stub command / expression definition shadows a
    /// built-in.  Post-walk check.  W116 fires when a `# tcl-lsp:
    /// stub` command name (with leading `::` stripped) collides with a
    /// registered command; W117 when a stub expr function/operator name
    /// collides with a built-in `expr` function or operator.
    pub(in crate::analyser) fn emit_w116_w117_stub_shadows(&mut self) {
        use super::types::Severity;

        if self.result.stub_commands.is_empty() && self.result.stub_expr_defs.is_empty() {
            return;
        }

        // W116 — stub command shadows a built-in command.  Build the
        // dialect command-name set locally.
        if !self.result.stub_commands.is_empty() {
            // The shared per-profile registry cache: same contents as a
            // fresh build_default + load_dialect, without rebuilding the
            // whole registry per analysed document.
            let registry =
                tcl_registry::model::ingress::static_context_for(self.dialect()).commands();
            let commands: std::collections::HashSet<&str> = registry.command_names().collect();
            let hits: Vec<(String, tcl_lexer::Span)> = self
                .result
                .stub_commands
                .iter()
                .filter(|s| !s.from_sidecar && commands.contains(s.name.trim_start_matches(':')))
                .map(|s| (s.name.clone(), s.range))
                .collect();
            for (name, span) in hits {
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::W116,
                        span,
                        format!("Stub command '{name}' shadows built-in command."),
                        Severity::Warning,
                    ));
            }
        }

        // W117 — stub expr function/operator shadows a built-in.
        if !self.result.stub_expr_defs.is_empty() {
            let irules = self.profile.is_irules();
            let hits: Vec<(String, String, tcl_lexer::Span)> = self
                .result
                .stub_expr_defs
                .iter()
                .filter(|s| {
                    !s.from_sidecar
                        && (is_builtin_math_function(&s.name)
                            || is_builtin_expr_op(&s.name)
                            || (irules && is_irules_only_expr_op(&s.name)))
                })
                .map(|s| (s.name.clone(), s.kind.clone(), s.range))
                .collect();
            for (name, kind, span) in hits {
                let kind_label = if kind == "function" {
                    "function"
                } else {
                    "operator"
                };
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::W117,
                        span,
                        format!(
                            "Stub expression {kind_label} '{name}' shadows built-in {kind_label}."
                        ),
                        Severity::Warning,
                    ));
            }
        }
    }

    /// **IRULE2002.** Warn when a deprecated iRules command is used —
    /// the command's spec carries a `deprecated_replacement`.  Only fires
    /// under the `f5-irules` dialect.
    ///
    /// When the spec additionally marks the replacement as a drop-in
    /// rename (`deprecated_replacement_drop_in` — the replacement accepts
    /// the same argument list, e.g. `client_addr` → `IP::client_addr`),
    /// the diagnostic carries a quick fix swapping exactly the command
    /// head token for the replacement name.  Non-mechanical replacements
    /// (`use pool` → `pool`, prose like
    /// `"(removed)"`) keep the message-only warning.
    pub(in crate::analyser) fn emit_irule2002_deprecated_command(
        &mut self,
        cmd_name: &str,
        cmd_tok: tcl_lexer::Token,
    ) {
        if !self.profile.is_irules() {
            return;
        }
        let Some(spec) = self.registry.as_deref().and_then(|r| r.get(cmd_name)) else {
            return;
        };
        let Some(replacement) = spec.deprecated_replacement else {
            return;
        };
        let fixes = if spec.deprecated_replacement_drop_in {
            vec![super::types::CodeFix {
                span: cmd_tok.span,
                new_text: replacement.to_string(),
                description: format!("Replace with '{replacement}'"),
                // IRULE2002: offered only when the registry marks the replacement
                // `deprecated_replacement_drop_in` — its contract is that the
                // replacement takes the deprecated command's argument list unchanged,
                // so swapping the head is a pure re-spelling. A replacement that
                // restructures arguments carries no fix at all (see the `else` arm).
                safety: crate::irules_checks::FixSafety::SemanticsEquivalent,
            }]
        } else {
            Vec::new()
        };
        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::Irule2002,
                cmd_tok.span,
                format!("'{cmd_name}' is deprecated in iRules. Use '{replacement}' instead."),
                Severity::Warning,
            )
            .with_fixes(fixes),
        );
    }

    /// **W143.** Warn on a direct call into a private, undocumented
    /// `::tcl::` implementation namespace (`::tcl::dict::create`,
    /// `tcl::string::totitle`, …) — real Tcl backs several built-in ensemble
    /// commands this way, and the call works, but it is never a documented
    /// or supported way to write Tcl.
    ///
    /// Registry-driven — the namespace table, its per-namespace
    /// [`TailRule`](tcl_registry::private_tcl_namespaces::TailRule), and the
    /// tail-to-subcommand resolution all live in
    /// [`tcl_registry::private_tcl_namespaces`], not here.  So a user's own
    /// namespace nested under `tcl::`, Tcl's own public `tcl::`-rooted
    /// commands (`tcl::mathop::*`, `tcl::mathfunc::*`, `tcl::prefix`), and
    /// tcllib's public packages that live *inside* a shared private
    /// namespace (`tcl::chan::memchan` and the rest of `virtchannel_base`)
    /// are never flagged.
    ///
    /// The **quick fix** is attached only when the classifier hands back a
    /// `suggestion` — i.e. when the tail is a genuine subcommand of the
    /// public ensemble in the active dialect, so `<public> <tail>` is a
    /// legal rewrite — and only for an undelimited command head (see
    /// [`Self::head_word_is_delimited`]).  A private helper with no public
    /// spelling (`::tcl::clock::GetSystemTimeZone`) still warns, but with no
    /// code-corrupting fix.
    ///
    /// Always **deferred** to [`Self::flush_w143_diagnostics`]: the two
    /// remaining suppressions are whole-file facts (a `proc` this document
    /// defines at the qualified name, and a `package require` covering it).
    pub(in crate::analyser) fn emit_w143_private_tcl_namespace(
        &mut self,
        cmd_name: &str,
        cmd_tok: tcl_lexer::Token,
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let Some(call) = tcl_registry::private_tcl_namespaces::classify_private_tcl_namespace_call(
            cmd_name,
            registry,
            Some(self.analysis_context().context().authoring_query()),
        ) else {
            return;
        };
        let message = match &call.suggestion {
            Some(suggestion) => format!(
                "'{cmd_name}' is a private Tcl implementation namespace; use the public \
                 ensemble command instead — e.g. '{suggestion}'."
            ),
            None => format!(
                "'{cmd_name}' is a private Tcl implementation namespace; '{}' is not a \
                 subcommand of the public '{}' ensemble, so there is no supported \
                 spelling of this call.",
                call.tail, call.public_command
            ),
        };
        let fixes = match call.suggestion {
            Some(suggestion) if !self.head_word_is_delimited(cmd_tok) => {
                vec![super::types::CodeFix {
                    span: cmd_tok.span,
                    description: format!("Replace with '{suggestion}'"),
                    new_text: suggestion,
                    // W143: the public spelling is inferred from the private one; the
                    // private implementation need not behave identically to the ensemble.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                }]
            }
            _ => Vec::new(),
        };
        let diag = crate::analyser::types::Diagnostic::new(
            DiagCode::W143,
            cmd_tok.span,
            message,
            Severity::Warning,
        )
        .with_fixes(fixes);
        let ns = self.command_resolution_namespace(scope_path);
        let enforce_order = !self.scope_path_in_proc_body(scope_path);
        self.pending_w143
            .push((cmd_name.to_string(), ns, enforce_order, diag));
    }

    /// Whether the command head at `cmd_tok` is written as a *delimited*
    /// word — braced (`{::tcl::dict::create}`) or quoted
    /// (`"::tcl::dict::create"`).
    ///
    /// The lexer's word tokens do not span their delimiters uniformly: a
    /// braced word's span is the inner text only (the `{`/`}` are stripped),
    /// while a quoted word's span starts *on* the opening `"` and stops
    /// before the closing one.  A head-token-sized replacement therefore
    /// leaves an orphan `}` / `"` behind, and for the braced form the result
    /// (`{dict create} a 1`) is a single command word rather than the
    /// intended two — so the quick fix is suppressed for these heads and the
    /// warning stands on its own.
    fn head_word_is_delimited(&self, cmd_tok: tcl_lexer::Token) -> bool {
        cmd_tok.kind == tcl_lexer::TokenType::Str
            || self
                .source
                .as_bytes()
                .get(cmd_tok.span.start() as usize)
                .is_some_and(|b| *b == b'"')
    }

    /// Post-walk flush of the [`Self::pending_w143`] candidates.
    ///
    /// Drops a candidate when the document itself supplies the command:
    ///
    /// * **it defines it** — a `proc ::tcl::dict::mine`, a class, an
    ///   `interp alias`, a `rename` target, or an ensemble namespace at the
    ///   qualified name, resolved through the shared
    ///   [`UserResolutionFacts`] with the same namespace / load-order rules
    ///   the W002 and arity flushes use.  A `namespace eval ::tcl::dict {
    ///   proc mine … }` lands in `all_procs` fully qualified, so it is
    ///   covered by the same check;
    /// * **it requires a package that owns it** — a `package require
    ///   tcl::chan::memchan` (or of any namespace prefix of the call) means
    ///   the name belongs to that package, not to Tcl's internals.  Without
    ///   this, a file could draw W120 ("needs `package require X`") and W143
    ///   ("this is Tcl-private") for the same command, which cannot both be
    ///   true.
    ///
    /// Idempotent: drains `pending_w143`, so a second call is a no-op.
    pub(in crate::analyser) fn flush_w143_diagnostics(&mut self) {
        if self.pending_w143.is_empty() {
            return;
        }
        let facts = UserResolutionFacts::build(self);
        let required: Vec<String> = self
            .result
            .package_requires
            .iter()
            .map(|pr| pr.name.trim_start_matches(':').to_string())
            .collect();
        let pending = std::mem::take(&mut self.pending_w143);
        for (cmd_name, ns, enforce_order, diag) in pending {
            let path = crate::analyser::scope::implicit_command_namespace_path_at(
                &self.result.global_scope,
                diag.span.start(),
            );
            if facts.resolves_to_user(&cmd_name, &ns, path, enforce_order, diag.span.start()) {
                continue;
            }
            let bare = cmd_name.trim_start_matches(':');
            if required
                .iter()
                .any(|pkg| bare == pkg || bare.starts_with(&format!("{pkg}::")))
            {
                continue;
            }
            self.result.diagnostics.push(diag);
        }
    }

    /// **IRULE2001.** Warn that `matchclass` is deprecated — use
    /// `class match` instead.  Only fires under the `f5-irules` dialect.
    /// This fires *alongside* IRULE2002 at the same span (the
    /// command head): `matchclass` carries both a `deprecated_replacement`
    /// (→ IRULE2002) and a dedicated rule (→ IRULE2001).
    pub(in crate::analyser) fn emit_irule2001_matchclass(
        &mut self,
        cmd_name: &str,
        arg_tokens: &[tcl_lexer::Token],
        cmd_tok: tcl_lexer::Token,
    ) {
        if !self.profile.is_irules() || cmd_name != "matchclass" {
            return;
        }
        // Auto-fix `matchclass` → `class match`, a 1:1 rename (same argument
        // order).  The iRules forms are:
        //   * 3-arg `matchclass <item> <operator> <class>` → preserve all three
        //     verbatim as `class match <item> <operator> <class>`.
        //   * 2-arg shorthand `matchclass <item> <class>` → expand with the
        //     default operator: `class match <item> equals <class>`.
        // Any other arity is ambiguous, so we still warn but offer NO quick-fix
        // rather than corrupt the command.  (Gating on `>= 2` and always forcing
        // `equals` mangled the 3-arg form — e.g. `matchclass [HTTP::uri]
        // starts_with $::admin_paths` became `class match [HTTP::uri] equals
        // starts_with`, dropping the real class and operator.)  The raw source
        // slices preserve `$var` / `[cmd]` substitutions verbatim (the
        // substituted `args` values would drop them).  The lexer reports
        // representative spans for `[cmd …]` / `${name}` / `"…"` words without
        // their closing delimiter, so each slice — and the whole-command fix
        // range — is widened through trailing closers; otherwise
        // `[HTTP::uri]` would round-trip as `[HTTP::uri`.
        let word_end = |t: &tcl_lexer::Token| {
            crate::optimiser::helpers::spans::full_rewrite_span(&self.source, t.span).end()
        };
        // One unusable span drops the whole rewrite: a fix assembled from a
        // partial argument list would corrupt the command.
        let raw = |t: &tcl_lexer::Token| {
            Analyser::source_slice(&self.source, t.span.start() as usize, word_end(t) as usize)
                .map(str::to_owned)
        };
        let raws: Option<Vec<String>> = arg_tokens.iter().map(raw).collect();
        let new_text = match raws.as_deref() {
            Some([item, cls]) => Some(format!("class match {item} equals {cls}")),
            Some([item, operator, cls]) => Some(format!("class match {item} {operator} {cls}")),
            _ => None,
        };
        let fixes = new_text.map_or_default(|new_text| {
            let end = arg_tokens.last().map_or(cmd_tok.span.end(), word_end);
            vec![super::types::CodeFix {
                span: tcl_lexer::Span::new(cmd_tok.span.start(), end),
                new_text,
                description: "Replace with 'class match'".to_string(),
                // IRULE2001: the rewrite restructures the argument list (it supplies
                // the `equals` operator the two-word `matchclass` form defaults to) —
                // exactly the case the registry's `deprecated_replacement_drop_in`
                // contract excludes from mechanical swapping.
                safety: crate::irules_checks::FixSafety::RequiresReview,
            }]
        });
        self.result.diagnostics.push(
            crate::analyser::types::Diagnostic::new(
                DiagCode::Irule2001,
                cmd_tok.span,
                "'matchclass' is deprecated since BIG-IP v10. \
Use 'class match <item> <operator> <class>' instead."
                    .to_string(),
                Severity::Warning,
            )
            .with_fixes(fixes),
        );
    }

    /// Classify the positional value for W304: tristate severity,
    /// human-readable message, and an optional "origin" diagnostic
    /// for the constant-propagated INFO path.  Split out of
    /// [`Self::emit_w304_missing_option_terminator`] to keep that
    /// method's body within the clippy `too_many_lines` budget.
    fn classify_w304(
        &self,
        tok: tcl_lexer::Token,
        is_dynamic: bool,
        looks_like_option: bool,
        command_label: &str,
    ) -> (Severity, String, Option<super::types::Diagnostic>) {
        if is_dynamic && !looks_like_option {
            if matches!(tok.kind, tcl_lexer::TokenType::Var) {
                let var_name = self.var_name_from_token(tok);
                let resolved = var_name.and_then(|name| {
                    last_literal_set_value_for_var(
                        &self.source,
                        &name,
                        tok.span.start(),
                        self.lexer_config(),
                    )
                });
                if let Some((resolved_text, resolved_span, var_text)) = resolved {
                    if resolved_text.starts_with('-') {
                        let message = format!(
                            "'{command_label}' parses leading '-' as options. \
This value currently resolves to '{resolved_text}', so add '--' to force \
data parsing."
                        );
                        return (Severity::Warning, message, None);
                    }
                    let message = format!(
                        "'{command_label}' parses leading '-' as options. \
This value is reported at INFO because '{var_text}' currently resolves to \
static literal '{resolved_text}'. Keep '--' to guard against future \
option-injection regressions if the variable changes."
                    );
                    let origin = crate::analyser::types::Diagnostic::new(
                        DiagCode::W304,
                        resolved_span,
                        format!(
                            "'{var_text}' is currently assigned static \
literal '{resolved_text}' here; this is why the diagnostic is INFO."
                        ),
                        Severity::Suggestion,
                    );
                    return (Severity::Suggestion, message, Some(origin));
                }
            }
            // Command substitution / unresolved variable — INFO
            // with the substituted-input message.
            let message = format!(
                "'{command_label}' parses leading '-' as options. \
Insert '--' before substituted input to reduce option-injection risk."
            );
            return (Severity::Suggestion, message, None);
        }
        // ALWAYS: literal value that starts with `-`.
        let message = format!(
            "'{command_label}' argument starts with '-'. Add '--' \
before this value so it is treated as data, not an option."
        );
        (Severity::Warning, message, None)
    }

    /// Extract the variable name for a `Var` token using the
    /// lexer-provided token-text semantics
    /// ([`tcl_lexer::SourceMap::token_text`]).  Preserves the
    /// `Var`-specific normalisation rules (notably the trailing
    /// `}` strip for the `${}` degenerate case where the lexer
    /// extends the span by one byte to cover the closing brace),
    /// so this stays in sync with the rest of the analyser's
    /// token-text usage and avoids edge-case mismatches that a
    /// raw `self.source[..]` slice would introduce.  Returns
    /// `None` when the extracted text is empty.
    pub(super) fn var_name_from_token(&self, tok: tcl_lexer::Token) -> Option<String> {
        let sm = Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let text = sm.token_text(tok);
        if text.is_empty() {
            return None;
        }
        Some(text.to_string())
    }

    /// Compute the W304 code-fix span and diagnostic end position.
    ///
    /// For `Cmd` tokens (`[…]`) the lexer span excludes the closing
    /// `]`; we extend the span by one byte when the next character
    /// is `]` so the prepended ``-- `` doesn't split the bracket
    /// pair.  All other token kinds use the lexer span directly.
    fn compute_w304_fix_span(&self, tok: tcl_lexer::Token) -> (tcl_lexer::Span, u32) {
        let span_start = tok.span.start();
        let span_end = tok.span.end();
        if matches!(tok.kind, tcl_lexer::TokenType::Cmd) {
            let after = span_end as usize;
            if after < self.source.len() && self.source.as_bytes()[after] == b']' {
                let extended = span_end + 1;
                return (tcl_lexer::Span::new(span_start, extended), extended);
            }
        }
        (tcl_lexer::Span::new(span_start, span_end), span_end)
    }

    /// Resolve which option table an option scan should use for this call,
    /// and how its dispatch treats prefixes.
    ///
    /// `None` = abstain: the registry does not know the command, the call has
    /// no arguments, an ensemble's subcommand word is dynamic or
    /// `{*}`-expanded, the subcommand does not resolve, or the resolved table
    /// is empty.
    fn option_scan_context(
        &self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
    ) -> Option<OptionScanContext> {
        let registry = self.registry.as_deref()?;
        if args.is_empty() || arg_tokens.is_empty() {
            return None;
        }
        let spec = registry.get(cmd_name)?;
        // A `-prefixes 0` ensemble in this file turns prefix matching off for
        // its option table too, so abbreviations there are plain unknown
        // options rather than ambiguities.
        let prefix_matching = if self.result.prefixless_ensembles.contains(cmd_name) {
            tcl_registry::abbrev::PrefixMatching::Strict
        } else {
            spec.prefix_matching
        };
        let (options, parent_surface, start_idx, sub_name, reserved_trailing_words) =
            if spec.subcommands.is_empty() {
                (
                    spec.options,
                    spec.surface,
                    0usize,
                    None::<String>,
                    spec.reserved_trailing_words,
                )
            } else {
                // Ensemble-shaped: index 0 is always the subcommand word.  A
                // `{*}`-expanded or substituted word resolves to an unknown name
                // at runtime; abstain rather than guess.
                if arg_expand.first().copied().unwrap_or(false) {
                    return None;
                }
                if arg_tokens
                    .first()
                    .is_some_and(|tok| has_substitution(&args[0], tok))
                {
                    return None;
                }
                let sub = spec.resolve_subcommand_for_dialect(
                    &args[0],
                    Some(self.analysis_context().context().authoring_query()),
                )?;
                // A two-level ensemble dispatches once more on the next word, and
                // its operations can carry genuinely different option tables
                // (`namespace ensemble create` vs `configure`). Read
                // that word only when it is a literal: a `{*}`-expanded or
                // substituted dispatch word resolves at run time, and
                // `option_scope` keeps the subcommand's wider table for it rather
                // than guessing which operation is meant.
                let dispatch = args.get(1).filter(|_| {
                    !arg_expand.get(1).copied().unwrap_or(false)
                        && !arg_tokens
                            .get(1)
                            .is_some_and(|tok| has_substitution(&args[1], tok))
                });
                let scope = sub.option_scope(
                    dispatch.map(String::as_str),
                    Some(self.analysis_context().context().authoring_query()),
                    None,
                    spec.surface,
                );
                let name = match scope.sub_subcommand {
                    Some(op) => format!("{} {op}", sub.name),
                    None => sub.name.to_owned(),
                };
                // No subcommand declares a reserved trailing operand today,
                // the same convention `resolve_option_terminator` keeps: the
                // field lives on `CommandSpec`, and an ensemble's parent
                // reservation describes the parent's argument positions, not
                // a subcommand's.
                (scope.options, scope.surface, 1usize, Some(name), 0usize)
            };
        (!options.is_empty()).then_some(OptionScanContext {
            options,
            parent_surface,
            start_idx,
            sub_name,
            prefix_matching,
            reserved_trailing_words,
        })
    }

    /// **W004.** Emit "Command option is not available in the active
    /// dialect" warning for option-bearing commands invoked with an
    /// option whose registry entry restricts it to a dialect that
    /// doesn't include the active one.
    ///
    /// Examples:
    /// `lsearch -stride` on Tcl 8.4 / 8.5 (option is 8.6+),
    /// `regsub -command` / `clock scan -validate` /
    /// `fconfigure -nodelay` on Tcl 8.x (options are 9.0+).
    ///
    /// Walks args looking for `-foo`-shaped flags, asks the registry
    /// for the matching `OptionSpec`, and fires when
    /// `OptionSpec::supports_dialect` returns false.  Substituted
    /// flag values (`-foo $bar`, `-foo [cmd]`) are skipped because
    /// the dispatching is only on the *flag name*; we don't have to
    /// inspect the value.  `--` terminates the scan.
    ///
    /// Subcommand-scoped options resolve the first arg against the
    /// registry's own [`tcl_registry::CommandSpec::resolve_subcommand_for_dialect`]
    /// — the same unique-prefix-abbreviation resolver `string le` (⇒
    /// `length`) relies on elsewhere — rather than an exact-name match, so
    /// an abbreviated subcommand (`chan conf -inputmode` ⇒ `configure`) is
    /// still checked. An ensemble-shaped command (non-empty `subcommands`)
    /// always dispatches on its first word, so when that word can't be
    /// statically resolved (dynamic, `{*}`-expanded, unknown, or an
    /// ambiguous prefix) this abstains entirely rather than falling back to
    /// the parent `CommandSpec`'s own `options` — that table describes a
    /// different argument position and is never reachable at index 0 of a
    /// real ensemble call.
    ///
    /// Candidates are queued onto [`Analyser::pending_arity`] rather than
    /// pushed directly, so a call whose `cmd_name` resolves to a same-file
    /// user proc / class / alias / ensemble / stub — which really does
    /// dispatch to that definition, not the registry builtin the option
    /// table describes — is suppressed post-walk by
    /// [`Self::flush_arity_diagnostics`] exactly like an arity candidate.
    pub(in crate::analyser) fn emit_w004_dialect_invalid_option(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        arg_expand: &[bool],
        scope_path: &[usize],
    ) {
        let Some(context) = self.option_scan_context(cmd_name, args, arg_tokens, arg_expand) else {
            return;
        };
        let OptionScanContext {
            options,
            parent_surface,
            start_idx,
            sub_name,
            prefix_matching,
            reserved_trailing_words,
        } = context;

        // The command's mandatory trailing operands are never option
        // candidates — `subst -commands` is `subst`'s *string* operand, and
        // tclsh 8.6.18 prints `-commands` for `puts [subst -commands]` rather
        // than rejecting a 9.1-only switch. Same rule, same owner field, as
        // the registry's own `source_option_layout_is_proven` (#2136).
        let scan_end = args.len().saturating_sub(reserved_trailing_words);
        let mut i = start_idx;
        while i < scan_end {
            let arg = args[i].as_str();
            if arg == "--" {
                break;
            }
            if !arg.starts_with('-') || arg.len() < 2 {
                i += 1;
                continue;
            }
            // Skip negative number literals (`-1`, `-1.5`).
            let rest = &arg[1..].trim_start_matches('-');
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.') {
                i += 1;
                continue;
            }
            // Skip dynamic-value args (Var / Cmd tokens).  The flag
            // name itself comes from the arg text, but if the
            // representative token is a substitution we can't know
            // it's actually `-foo`.
            if i < arg_tokens.len() {
                let tok = arg_tokens[i];
                if matches!(
                    tok.kind,
                    tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
                ) {
                    i += 1;
                    continue;
                }
            }
            // Find a matching OptionSpec (canonical name or alias).  When it is
            // dialect-gated out, emit W004.  Either way, skip the value word(s)
            // it consumes, so a value that itself looks like a flag
            // (`-command -bar`) is not mistakenly tested as an option.
            if let Some(opt) = options.iter().find(|o| o.matches(arg)) {
                // Profile gating (§5.2): surface_admits(gate, &mask) plus the
                // version ceiling — an inherited option on a vendor command
                // resolves under that vendor's composed profile, and a
                // later-version option never leaks below its ceiling.
                if !self
                    .analysis_context()
                    .context()
                    .option_available(opt, parent_surface)
                    && i < arg_tokens.len()
                {
                    let span = arg_tokens[i].span;
                    // Message exactly: `Option 'X' on 'cmd'[ sub] is not
                    // available in the active dialect (D).`
                    let sub_suffix = sub_name
                        .as_deref()
                        .map_or(String::new(), |n| format!(" {n}"));
                    let consumed = 1 + opt.value_word_count(args, i);
                    let fixes = self.w004_remove_option_fix(arg, arg_tokens, i, consumed);
                    let diag = crate::analyser::types::Diagnostic::new(
                        DiagCode::W004,
                        span,
                        format!(
                            "Option '{arg}' on '{cmd_name}'{sub_suffix} is not available \
in the active dialect ({}).",
                            self.dialect()
                        ),
                        Severity::Warning,
                    )
                    .with_fixes(fixes);
                    let ns = self.command_resolution_namespace(scope_path);
                    let enforce_order = !self.scope_path_in_proc_body(scope_path);
                    self.pending_arity
                        .push((cmd_name.to_string(), ns, enforce_order, diag));
                }
                i += 1 + opt.value_word_count(args, i);
                continue;
            }
            // No exact spelling or declared alias: the word may still be an
            // abbreviation. A unique prefix is legal and is left to the
            // canonical-option handling above once resolved; an ambiguous one
            // is a guaranteed runtime error (W145).
            let generation = self.analysis_context();
            let table = option_keyword_table(
                options,
                |opt| generation.context().option_available(opt, parent_surface),
                prefix_matching,
            );
            match table.resolve(arg) {
                tcl_registry::abbrev::KeywordMatch::Ambiguous(candidates)
                    if i < arg_tokens.len() =>
                {
                    let candidates: Vec<String> =
                        candidates.iter().map(|s| (*s).to_string()).collect();
                    let span = arg_tokens[i].span;
                    self.emit_w145_ambiguous_option(
                        cmd_name,
                        sub_name.as_deref(),
                        arg,
                        &candidates,
                        span,
                    );
                }
                tcl_registry::abbrev::KeywordMatch::Unique(canonical) => {
                    // A unique abbreviation consumes exactly what the
                    // canonical option consumes.
                    if let Some(opt) = options.iter().find(|o| o.name == canonical) {
                        i += 1 + opt.value_word_count(args, i);
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    /// **W145** at an option word. Same contract as the subcommand form:
    /// name the matching candidates and offer one manual-pick fix each.
    fn emit_w145_ambiguous_option(
        &mut self,
        cmd_name: &str,
        sub_name: Option<&str>,
        word: &str,
        candidates: &[String],
        span: tcl_lexer::Span,
    ) {
        let sub_suffix = sub_name.map_or(String::new(), |n| format!(" {n}"));
        let listed = candidates
            .iter()
            .map(|c| format!("'{c}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let fixes: Vec<super::types::CodeFix> = candidates
            .iter()
            .map(|candidate| super::types::CodeFix {
                span,
                new_text: candidate.clone(),
                description: format!("Expand to '{candidate}'"),
                safety: crate::irules_checks::FixSafety::RequiresReview,
            })
            .collect();
        self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
    DiagCode::W145,
    span,
    format!(
                "Ambiguous abbreviation '{word}' for '{cmd_name}{sub_suffix}': matches {listed}."
            ),
    Severity::Warning,
).with_fixes(fixes));
    }

    /// Build the "remove option" fix for a W004 candidate: deletes the flag
    /// token at `flag_idx` through the last of its `consumed` words (the
    /// flag plus any value word(s)).  Extends through the start of the
    /// following argument token when one exists, so the result reads
    /// cleanly with no doubled separator; otherwise ends at the last
    /// consumed token's true closing delimiter via
    /// [`tcl_lexer::word_closer_offset`] so a braced/quoted flag or value
    /// (`{-stride}`, `"-stride"`) doesn't leave a stray `}` / `"` behind —
    /// see `docs/design/contracts/lexing.md`.
    fn w004_remove_option_fix(
        &self,
        arg: &str,
        arg_tokens: &[tcl_lexer::Token],
        flag_idx: usize,
        consumed: usize,
    ) -> Vec<super::types::CodeFix> {
        let Some(&flag_tok) = arg_tokens.get(flag_idx) else {
            return Vec::new();
        };
        let last_idx = flag_idx + consumed - 1;
        let Some(&last_tok) = arg_tokens.get(last_idx) else {
            return Vec::new();
        };
        let end = if let Some(next_tok) = arg_tokens.get(flag_idx + consumed) {
            next_tok.span.start()
        } else {
            let sm = Analyser::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            tcl_lexer::word_closer_offset(&sm, last_tok).map_or(last_tok.span.end(), |c| c + 1)
        };
        vec![super::types::CodeFix {
            span: tcl_lexer::Span::new(flag_tok.span.start(), end),
            new_text: String::new(),
            description: format!("Remove '{arg}'"),
            // W004: deleting an option the active dialect lacks drops whatever
            // the author wanted it to do.
            safety: crate::irules_checks::FixSafety::RequiresReview,
        }]
    }

    /// **W003.** Emit "Expression operator not available in active
    /// dialect" warnings for an EXPR-role argument that uses a Tcl
    /// 9.0 string-comparison operator (`lt` / `le` / `gt` / `ge`,
    /// TIP 461) in a pre-9.0 dialect, or `in` / `ni` (TIP 201, Tcl
    /// 8.5+) in an earlier one. One diagnostic is emitted per
    /// offending operator *occurrence*, anchored at that operator's
    /// own token span rather than the whole argument, so the
    /// squiggle stays tight around the actual problem even inside a
    /// large compound expression.
    ///
    /// `content_span` is the argument's inner content: the caller has
    /// already stripped any wrapping `{}` / `""` / `$` via the
    /// token's `content_offset`, so this slices `self.source`
    /// directly instead of trusting a possibly-reconstructed text —
    /// a quoted `"$x lt $y"` argument's word text is canonicalised to
    /// `"${x} lt ${y}"` by the segmenter, which would misalign any
    /// offset computed from it.
    pub(in crate::analyser) fn emit_w003_dialect_invalid_expr_operator(
        &mut self,
        content_span: tcl_lexer::Span,
    ) {
        let start = content_span.start() as usize;
        let end = content_span.end() as usize;
        let Some(expr_text) = Analyser::source_slice(&self.source, start, end) else {
            return;
        };
        // Quick lexical bail-out — the gated operators are short
        // word-shaped keywords; if none appear as a whole word we
        // can skip the parse.  Boundary check uses ASCII identifier
        // continuation so `tab`-, `newline`-, and start/end-of-text
        // boundaries all count (mirrors Tcl expr's whitespace
        // tolerance — `$x\tlt\t$y` and a wrapped `in` expression
        // both qualify).
        if !contains_gated_word(expr_text) {
            return;
        }
        let Some((base, f5_words)) = self.w003_gates() else {
            return;
        };

        // Both the parse and the re-tokenise below force the `f5-irules`
        // dialect rather than the active one: the lexer's
        // iRules word-operator recognition (`contains`, `and`, …) is
        // itself gated on the tokenisation dialect, so under any other
        // dialect these words would lex as plain `Word` tokens, the parse
        // below would never see a `Binary`/`Unary` application of them,
        // and it would fall back to `ExprNode::Raw` — silently hiding the
        // exact misuse this check exists to catch. `f5-irules` is a
        // strict superset of every other dialect's operator vocabulary
        // (it recognises everything `lt`/`in`/`**`/etc. does, plus the 9
        // iRules words), so forcing it here never misparses an expression
        // that would otherwise parse; the real pass/fail gate decision
        // below still keys on the active dialect's actual `(base,
        // f5_words)` facts, not this parsing dialect.
        let trimmed = expr_text.trim();
        let parsed = crate::parse_expr(trimmed, Some("f5-irules"));
        if matches!(parsed, ExprNode::Raw { .. }) {
            return;
        }

        // Re-tokenise the same (trimmed) text at the flat lexical
        // level: every gated-keyword `Operator` token here
        // corresponds 1:1 to a `Binary` node the parse above just
        // confirmed is real (a successful parse consumes the whole
        // token stream, and `in`/`ni`/`lt`/`le`/`gt`/`ge`/the iRules
        // words are not valid prefix/atom tokens — the only way one is
        // consumed is as a genuine infix application). This gives an
        // exact per-occurrence span directly from `ExprToken::start/end`
        // without adding source-position fields to `ExprNode::Binary`
        // (which recursive/optimiser/codegen consumers across the
        // compiler pattern-match on by name, not span).
        let (tokens, _) = tcl_lexer::tokenise_expr_checked(trimmed, Some("f5-irules"));
        let gated: Vec<(&tcl_lexer::ExprToken, &'static str)> = tokens
            .iter()
            .filter(|t| t.kind == tcl_lexer::ExprTokenType::Operator)
            .filter_map(|t| gated_operator_name(&t.text, base, f5_words).map(|name| (t, name)))
            .collect();
        if gated.is_empty() {
            return;
        }

        // A mechanical rewrite is only safe to offer when the whole
        // argument IS exactly the one gated application (`2 in {1 2
        // 3}`, `$x lt $y`) with plain operands: the operator nested
        // inside a larger expression, more than one gated occurrence,
        // or an operand that isn't a single bare-word-safe atom
        // (`Binary`/`Unary`/`Ternary`/`Call` — e.g. `max($a, $b)`
        // contains an unprotected space) can't be reduced to one
        // local text replacement.
        let fix_text = (gated.len() == 1)
            .then_some(&parsed)
            .and_then(|node| match node {
                ExprNode::Binary { op, left, right }
                    if is_simple_operand(left) && is_simple_operand(right) =>
                {
                    rewrite_gated_operator(op.as_str(), &render_expr(left), &render_expr(right))
                }
                _ => None,
            });

        // Leading whitespace `expr_text.trim()` stripped, needed to
        // translate a `trimmed`-local offset back to an
        // `expr_text`-local (and then absolute source) offset.
        let trim_base = u32::try_from(expr_text.len() - expr_text.trim_start().len()).unwrap_or(0);

        for (tok, op_name) in gated {
            let op_span = tcl_lexer::Span::new(
                content_span.start() + trim_base + tok.start,
                // `ExprToken::end` is inclusive; `Span` is exclusive.
                content_span.start() + trim_base + tok.end + 1,
            );
            let mut fixes = Vec::new();
            if let Some(new_text) = fix_text.clone() {
                fixes.push(super::types::CodeFix {
                    span: tcl_lexer::Span::new(
                        content_span.start() + trim_base,
                        content_span.start()
                            + trim_base
                            + u32::try_from(trimmed.len()).unwrap_or(0),
                    ),
                    new_text,
                    description: format!(
                        "Rewrite to a form supported by dialect '{}'",
                        self.dialect()
                    ),
                    // W003: the older-dialect spelling of an operator is rarely exact —
                    // `lt` compares as strings where `<` coerces numerically.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                });
            }
            self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
    DiagCode::W003,
    op_span,
    format!(
                    "Expression operator '{op_name}' is not available in dialect '{}'; requires {}.",
                    self.dialect(),
                    w003_tip_citation(op_name)
                ),
    Severity::Warning,
).with_fixes(fixes));
        }
    }

    /// **W002** for a math function used before its introducing release —
    /// `min(…)` under 8.4, an `is*(…)` classification under 8.6.  The function
    /// dispatches to `::tcl::mathfunc::<name>`, a command that simply does not
    /// exist in the older core, so the same disabled-in-dialect diagnostic the
    /// command path emits applies to the function token in the expression.
    pub(in crate::analyser) fn emit_expr_function_dialect_diagnostics(
        &mut self,
        expr_tok: tcl_lexer::Token,
    ) {
        let Some(ceiling) = crate::tcl_expr_eval::math_func_ceiling_for_dialect(self.profile)
        else {
            return;
        };
        for (name, span, _argc) in self.expr_function_calls(expr_tok) {
            let Some(since) = tcl_syntax::expr::mathfunc::added_in(&name) else {
                continue;
            };
            if since > ceiling {
                self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
    DiagCode::W002,
    span,
    format!(
                        "'::tcl::mathfunc::{name}' is disabled in the active dialect profile ('{}')",
                        self.dialect()
                    ),
    Severity::Warning,
));
            }
        }
    }

    /// **W003** for the multi-word `expr a b c …` form. Tcl's `expr`
    /// is the only EXPR-role command whose expression can be spread
    /// across several unbraced words (`if`/`while`/`for` require
    /// their condition to be a single Tcl word — an unbraced
    /// multi-word condition is a Tcl arity error, not valid syntax).
    /// Written this way, a gated operator keyword is necessarily its
    /// own standalone Tcl word, so its `arg_tokens` entry is already
    /// an exact, tight span — no text-offset remapping needed, unlike
    /// the single-argument path above.
    pub(in crate::analyser) fn emit_w003_dialect_invalid_expr_words(
        &mut self,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        joined_text: &str,
    ) {
        if !contains_gated_word(joined_text) {
            return;
        }
        let Some((base, f5_words)) = self.w003_gates() else {
            return;
        };
        // Forced to `f5-irules` for the same reason as the braced-argument
        // path: under any other dialect the tokeniser lexes
        // the iRules words (`contains`, `and`, …) as plain `Word`s rather
        // than operators, so the parse below would never see a valid
        // infix application and would fall back to `ExprNode::Raw`,
        // silently skipping this whole check. The real gate decision below
        // still uses the active dialect's actual `(base, f5_words)`.
        let parsed = crate::parse_expr(joined_text.trim(), Some("f5-irules"));
        if matches!(parsed, ExprNode::Raw { .. }) {
            return;
        }
        for (word, tok) in args.iter().zip(arg_tokens.iter()) {
            let Some(op_name) = gated_operator_name(word, base, f5_words) else {
                continue;
            };
            self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
    DiagCode::W003,
    tok.span,
    format!(
                    "Expression operator '{op_name}' is not available in dialect '{}'; requires {}.",
                    self.dialect(),
                    w003_tip_citation(op_name)
                ),
    Severity::Warning,
).with_fixes(// The unbraced multi-word form has no single local
                // span to rewrite in place without also re-bracing
                // the whole expression (W100's concern, not this
                // one) — left unfixed.
Vec::new()));
        }
    }

    /// The active dialect's `expr`-grammar base version and F5-family
    /// word-operator acceptance, or `None` when the dialect string has no
    /// documented base version (nothing for W003 to check — see
    /// [`gated_operator_name`], which does the real per-operator gate
    /// comparison against this).
    ///
    /// The second half follows the **family fact**, not the iRules name:
    /// the word-form operators are an `f5-tcl` trunk fact, measured valid
    /// in tmsh and iApp `expr` too
    /// (`docs/design/f5/bigip-irule-parser-measurements.md` §4a), so any
    /// F5Tcl-cored profile passes the word-operator gate.
    fn w003_gates(&self) -> Option<(tcl_dialect::TclVersion, bool)> {
        let profile = self.profile;
        profile
            .expr_grammar_base
            .map(|base| (base, profile.f5_core_expr_grammar().is_some()))
    }
}

/// Whether `name` is a built-in `expr` math function (`sin`, `max`, the TIP
/// 745 C99 batch, …) in *any* dialect — used by the W117 stub-shadow check,
/// which doesn't have (and doesn't need) a specific dialect to check against
/// here since a stub shadowing a function that exists in some other dialect
/// is still worth flagging. Derived from
/// [`tcl_syntax::expr::mathfunc::added_in`] rather than a hand-typed list,
/// which drifts (a list claiming the TIP 745 batch before `dispatch()`
/// implements it).
fn is_builtin_math_function(name: &str) -> bool {
    tcl_syntax::expr::mathfunc::added_in(name).is_some()
}

/// Whether `name` is a built-in `expr` operator spelling **not** gated to
/// iRules only (`+`, `in`, `**`, `eq`, …) — used by the W117 stub-shadow
/// check. Derived from [`tcl_syntax::expr::operators`] rather than a
/// hand-typed list: a `BinOp`/`UnaryOp` whose
/// `dialects` isn't exactly `Some(SpecSurface::IRULES)` is available outside
/// iRules (`None` = ungated, `Some(TCL90_PLUS)` etc. = version-gated but not
/// dialect-*identity*-gated — both count as "built-in" here; only the nine
/// iRules word operators are excluded).
fn is_builtin_expr_op(name: &str) -> bool {
    tcl_syntax::expr::operators::ALL_BIN_OPS.iter().any(|op| {
        let spec = op.spec();
        spec.spelling == name && spec.surface != Some(SpecSurface::IRULES)
    }) || tcl_syntax::expr::operators::ALL_UNARY_OPS.iter().any(|op| {
        let spec = op.spec();
        spec.spelling == name && spec.surface != Some(SpecSurface::IRULES)
    })
}

/// Whether `name` is one of the nine iRules-only word operators (`and`,
/// `contains`, `not`, …) — see [`is_builtin_expr_op`]'s doc for the
/// derivation and why these are excluded there.
fn is_irules_only_expr_op(name: &str) -> bool {
    tcl_syntax::expr::operators::ALL_BIN_OPS.iter().any(|op| {
        let spec = op.spec();
        spec.spelling == name && spec.surface == Some(SpecSurface::IRULES)
    }) || tcl_syntax::expr::operators::ALL_UNARY_OPS.iter().any(|op| {
        let spec = op.spec();
        spec.spelling == name && spec.surface == Some(SpecSurface::IRULES)
    })
}

/// Scan `args` for the first positional argument that lacks a
/// preceding `--` terminator.
///
/// Skips option words (text starts with `-`); skips an additional
/// argument when the option's [`OptionSpec`](tcl_registry::prelude::OptionSpec)
/// in [`ResolvedTerminator::options`](tcl_registry::ResolvedTerminator)
/// has `takes_value == true`.  Linear scan over the borrowed
/// option slice — per-command option counts are small (≤ a dozen
/// for the largest specs in practice), so this is cheaper than a
/// per-resolve `HashSet` allocation on the analyser hot path.
/// Returns `None` when a `--` is encountered (positional arguments
/// after `--` are explicitly terminated).
///
/// Never scans into a command's `reserved_trailing_words` (e.g.
/// `switch`'s trailing `string` + pattern-list, which C Tcl's own
/// option-scanning loop excludes structurally, regardless of shape — see
/// [`tcl_registry::spec::CommandSpec::reserved_trailing_words`]).
fn first_positional_without_terminator(
    args: &[String],
    profile: &tcl_registry::ResolvedTerminator,
) -> Option<usize> {
    let mut i = profile.scan_start;
    let n = args.len().saturating_sub(profile.reserved_trailing_words);
    while i < n {
        let arg = args[i].as_str();
        if arg == "--" {
            return None;
        }
        if arg.starts_with('-') {
            // Skip the option and the value word(s) it consumes (arity-aware).
            let consumed = profile
                .options
                .iter()
                .find(|o| o.matches(arg))
                .map_or(0, |o| o.value_word_count(args, i));
            i += 1 + consumed;
            continue;
        }
        return Some(i);
    }
    None
}

/// Locate the most-recent literal `set var value` assignment whose
/// command-head precedes `before_offset`.
///
/// Returns `Some((value_text, value_span, var_text))` when the
/// nearest preceding `set` is a fully-literal three-arg form.
/// Returns `None` when the latest assignment is dynamic / multi-
/// token (the runtime value cannot be proven statically).
pub(super) fn last_literal_set_value_for_var(
    source: &str,
    var_name: &str,
    before_offset: u32,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, tcl_lexer::Span, String)> {
    if var_name.is_empty() || before_offset == 0 {
        return None;
    }
    let head = before_offset as usize;
    if head > source.len() {
        return None;
    }
    let prefix = &source[..head];
    let segments = crate::segmenter::segment_commands_with_offset_and_config(prefix, 0, config);

    for cmd in segments.iter().rev() {
        // Cross-scope guard: stop the backward scan at a `proc NAME
        // {PARAMS} BODY` whose body *contains* the use offset and whose
        // params include `var_name` — the parameter shadows any outer
        // scope, so an outer `set` must not be attributed to the inner
        // use.  The use is inside the proc body iff that proc is the one
        // left unclosed by the truncation at `before_offset`: its span
        // then reaches the last truncated byte (`end + 1 >= head`).  A
        // *complete* proc before the use ends well before that and does
        // not shadow.
        let use_inside_proc = cmd.span.end() as usize + 1 >= head;
        if use_inside_proc
            && cmd.texts.first().map(String::as_str) == Some("proc")
            && cmd.texts.len() >= 4
            && cmd.texts[2].contains(var_name)
        {
            let shadows = crate::tcl_expr_eval::split_tcl_list(
                &cmd.texts[2],
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
            )
            .iter()
            .any(|el| el.split_whitespace().next() == Some(var_name));
            if shadows {
                return None;
            }
        }

        if cmd.texts.first().map(String::as_str) != Some("set") {
            continue;
        }
        if cmd.texts.len() < 3 {
            continue;
        }
        if cmd.texts[1] != var_name {
            continue;
        }
        // Most recent assignment wins.  If it's dynamic, the
        // runtime value can't be proven statically.
        if cmd.single_token_word.get(2).copied() != Some(true) {
            return None;
        }
        if cmd.argv.len() < 3 {
            return None;
        }
        let value_tok = cmd.argv[2];
        if !matches!(
            value_tok.kind,
            tcl_lexer::TokenType::Esc | tcl_lexer::TokenType::Str
        ) {
            return None;
        }
        return Some((cmd.texts[2].clone(), value_tok.span, var_name.to_string()));
    }
    None
}

/// A version-gated `expr` operator: its text, whether it is word-shaped, the
/// minimum Tcl version it needs, and the TIP citation for the W003 message.
///
/// Single source for the three W003 steps — the prefilter
/// ([`contains_gated_word`]), the per-token gate check ([`gated_operator_name`]),
/// and the message ([`w003_tip_citation`]). `op`/`word_shaped`/`min_version`
/// are derived from [`tcl_syntax::expr::operators`] — only the TIP citation
/// number is local prose (two
/// operators can share a minimum version but not a TIP: `**` is TIP 123,
/// `in`/`ni` is TIP 201, both Tcl 8.5). Three separate hardcoded matches
/// drift from each other instead — with the symbolic `**` in none of them,
/// `expr {2 ** 3}` under tcl8.4 is a false negative.
struct GatedExprOp {
    /// The operator text as the expr lexer emits it (`in`, `**`).
    op: &'static str,
    /// Word-shaped (`in`/`lt`) operators need identifier-boundary matching in
    /// the prefilter; symbolic ones (`**`) match on any occurrence.
    word_shaped: bool,
    /// What must hold for this operator to be valid: a minimum `expr`-grammar
    /// version, or iRules dialect identity.
    gate: ExprOpGate,
    /// The TIP citation surfaced in the W003 message.
    tip: &'static str,
}

/// What a [`GatedExprOp`] requires of the active dialect.
#[derive(Clone, Copy)]
enum ExprOpGate {
    /// The dialect's `expr`-grammar base version must be at least this.
    MinVersion(tcl_dialect::TclVersion),
    /// The dialect must *be* iRules (identity, not a version threshold) —
    /// these 9 word operators (`contains`, `and`, …) have no
    /// `::tcl::mathop` form and exist in no other dialect at any version.
    IrulesOnly,
}

/// The TIP citation string for `spelling`'s W003 message — the one fact a
/// gated operator's `tcl_syntax::expr::operators::OperatorSpec` doesn't
/// carry (see [`GatedExprOp`]'s docs for why).
fn w003_tip_string(spelling: &str) -> &'static str {
    match spelling {
        "**" => "Tcl 8.5+ (TIP 123)",
        "in" | "ni" => "Tcl 8.5+ (TIP 201)",
        "and" | "or" | "not" | "contains" | "starts_with" | "ends_with" | "equals" | "matches"
        | "matches_glob" | "matches_regex" => "the iRules/BIG-IP Tcl dialect",
        // "lt" | "le" | "gt" | "ge", and the fallback `gated_expr_ops()`
        // itself guarantees no other spelling ever reaches this function.
        _ => "Tcl 9.0+ (TIP 461)",
    }
}

/// The dialect-gated `expr` operators: version-gated (`in`/`ni`/`**` from
/// 8.5; the string comparison words `lt`/`le`/`gt`/`ge` from 9.0) — every
/// `BinOp` whose
/// [`tcl_syntax::expr::operators::OperatorSpec::expr_grammar_min_version`]
/// is `Some(_)` — plus the 9 iRules-only word operators, every
/// `BinOp`/`UnaryOp` whose `OperatorSpec::dialects` is exactly
/// `Some(SpecSurface::IRULES)`. Computed once (not `const`: `OperatorSpec`
/// isn't cheaply iterable in a const context) and cached for the process
/// lifetime — W003 only calls into this after its own text prefilter narrows
/// to expressions that already contain a gated keyword, so this never runs
/// on a hot path.
fn gated_expr_ops() -> &'static [GatedExprOp] {
    static TABLE: std::sync::OnceLock<Vec<GatedExprOp>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let version_gated = tcl_syntax::expr::operators::ALL_BIN_OPS
            .iter()
            .filter_map(|op| {
                let spec = op.spec();
                let min_version = spec.expr_grammar_min_version?;
                Some(GatedExprOp {
                    op: spec.spelling,
                    word_shaped: spec.spelling.as_bytes()[0].is_ascii_alphabetic(),
                    gate: ExprOpGate::MinVersion(min_version),
                    tip: w003_tip_string(spec.spelling),
                })
            });
        let irules_bin = tcl_syntax::expr::operators::ALL_BIN_OPS
            .iter()
            .filter_map(|op| {
                let spec = op.spec();
                (spec.surface == Some(SpecSurface::IRULES)).then(|| GatedExprOp {
                    op: spec.spelling,
                    word_shaped: true,
                    gate: ExprOpGate::IrulesOnly,
                    tip: w003_tip_string(spec.spelling),
                })
            });
        let irules_un = tcl_syntax::expr::operators::ALL_UNARY_OPS
            .iter()
            .filter_map(|op| {
                let spec = op.spec();
                (spec.surface == Some(SpecSurface::IRULES)).then(|| GatedExprOp {
                    op: spec.spelling,
                    word_shaped: true,
                    gate: ExprOpGate::IrulesOnly,
                    tip: w003_tip_string(spec.spelling),
                })
            });
        version_gated.chain(irules_bin).chain(irules_un).collect()
    })
}

/// Return `true` if `text` contains any dialect-gated expression operator (a
/// word-shaped one as a whole word, or a symbolic one such as `**` anywhere).
/// Used as a fast prefilter to skip the expression parse for expressions that
/// obviously can't trigger W003. Word-boundary matching is whitespace-aware:
/// any non-identifier byte (parentheses, operators, …) counts as a boundary,
/// matching Tcl expr's tolerance for arbitrary whitespace between tokens.
pub(in crate::analyser) fn contains_gated_word(text: &str) -> bool {
    let bytes = text.as_bytes();
    for g in gated_expr_ops() {
        let needle = g.op.as_bytes();
        let n = needle.len();
        let mut i = 0;
        while i + n <= bytes.len() {
            if &bytes[i..i + n] == needle {
                let word_ok = !g.word_shaped
                    || ((i == 0 || !is_ident_continue(bytes[i - 1]))
                        && (i + n == bytes.len() || !is_ident_continue(bytes[i + n])));
                if word_ok {
                    return true;
                }
            }
            i += 1;
        }
    }
    false
}

/// The gated operator name for `word` under a dialect whose `expr`-grammar
/// base version is `base` and whose F5-family word-operator acceptance is
/// `f5_words` — `None` when `word` isn't one of the dialect-gated keywords,
/// or the active dialect already satisfies its gate (version threshold met,
/// or the dialect is F5Tcl-cored for a word-form operator — a trunk fact,
/// measured valid in tmsh/iApp expr too, measurements §4a).
fn gated_operator_name(
    word: &str,
    base: tcl_dialect::TclVersion,
    f5_words: bool,
) -> Option<&'static str> {
    gated_expr_ops()
        .iter()
        .find(|g| {
            g.op == word
                && match g.gate {
                    ExprOpGate::MinVersion(min) => base < min,
                    ExprOpGate::IrulesOnly => !f5_words,
                }
        })
        .map(|g| g.op)
}

/// The TIP citation to surface in the W003 message for `op_name`.
fn w003_tip_citation(op_name: &str) -> &'static str {
    gated_expr_ops()
        .iter()
        .find(|g| g.op == op_name)
        .map_or("Tcl 9.0+ (TIP 461)", |g| g.tip)
}

/// Whether `node` is safe to splice as a bare Tcl word into a
/// rewritten command (`lsearch` / `string compare`) with no extra
/// quoting: it never contains an unprotected top-level space. Plain
/// atoms are always safe (`Literal` is bare digits, `String` already
/// carries its own `{}`/`""` delimiters, `Var` is `$name`/`${name}`,
/// `Command` is bracket-delimited); `Binary`/`Unary`/`Ternary` would
/// need re-parenthesising and `Call` (`max($a, $b)`) contains an
/// unprotected space after the comma, so none of those are rewritten.
fn is_simple_operand(node: &ExprNode) -> bool {
    matches!(
        node,
        ExprNode::Literal { .. }
            | ExprNode::String { .. }
            | ExprNode::Var { .. }
            | ExprNode::Command { .. }
    )
}

/// Build the portable rewrite for a dialect-gated `expr` operator
/// application, or `None` if `op_name` isn't one of the six gated
/// keywords. `left`/`right` must already be safe bare-word text (see
/// [`is_simple_operand`]) — the caller is responsible for checking
/// that before rendering them.
fn rewrite_gated_operator(op_name: &str, left: &str, right: &str) -> Option<String> {
    Some(match op_name {
        "in" => format!("([lsearch -exact {right} {left}] >= 0)"),
        "ni" => format!("([lsearch -exact {right} {left}] < 0)"),
        "lt" => format!("([string compare {left} {right}] < 0)"),
        "le" => format!("([string compare {left} {right}] <= 0)"),
        "gt" => format!("([string compare {left} {right}] > 0)"),
        "ge" => format!("([string compare {left} {right}] >= 0)"),
        _ => return None,
    })
}

#[cfg(test)]
mod w117_tests {
    use super::{is_builtin_expr_op, is_builtin_math_function, is_irules_only_expr_op};

    /// The W117 stub-shadow check's `is_builtin_*` helpers are derived from
    /// `tcl_syntax`; these lists are the hand-typed sets they replace
    /// (`BUILTIN_MATH_FUNCTIONS` / `BUILTIN_EXPR_OPS` / `IRULES_EXPR_OPS`),
    /// kept here to prove the derived helpers recognise exactly the same
    /// names.
    const OLD_BUILTIN_MATH_FUNCTIONS: &[&str] = &[
        "abs",
        "acos",
        "asin",
        "atan",
        "atan2",
        "bool",
        "ceil",
        "cos",
        "cosh",
        "double",
        "entier",
        "exp",
        "floor",
        "fmod",
        "hypot",
        "int",
        "isinf",
        "isnan",
        "isqrt",
        "log",
        "log10",
        "max",
        "min",
        "pow",
        "rand",
        "round",
        "sin",
        "sinh",
        "sqrt",
        "srand",
        "tan",
        "tanh",
        "wide",
        "acosh",
        "asinh",
        "atanh",
        "cbrt",
        "copysign",
        "dim",
        "erf",
        "erfc",
        "exp2",
        "expm1",
        "fma",
        "gamma",
        "ldexp",
        "lgamma",
        "log1p",
        "log2",
        "logb",
        "nextafter",
        "remainder",
        "signbit",
        "trunc",
    ];
    const OLD_BUILTIN_EXPR_OPS: &[&str] = &[
        "!", "!=", "%", "&", "&&", "*", "**", "+", "-", "/", "<", "<<", "<=", "==", ">", ">=",
        ">>", "^", "eq", "ge", "gt", "in", "le", "lt", "ne", "ni", "|", "||", "~",
    ];
    const OLD_IRULES_EXPR_OPS: &[&str] = &[
        "and",
        "contains",
        "ends_with",
        "equals",
        "matches_glob",
        "matches_regex",
        "not",
        "or",
        "starts_with",
    ];

    #[test]
    fn is_builtin_math_function_matches_the_old_hand_list_exactly() {
        for name in OLD_BUILTIN_MATH_FUNCTIONS {
            assert!(
                is_builtin_math_function(name),
                "{name}: was in the old list"
            );
        }
        // A handful of names that were never math functions.
        for name in ["puts", "expr", "+", "in", "notafunction"] {
            assert!(
                !is_builtin_math_function(name),
                "{name}: not a math function"
            );
        }
    }

    #[test]
    fn is_builtin_expr_op_matches_the_old_hand_list_exactly() {
        for name in OLD_BUILTIN_EXPR_OPS {
            assert!(is_builtin_expr_op(name), "{name}: was in the old list");
        }
        for name in OLD_IRULES_EXPR_OPS {
            assert!(
                !is_builtin_expr_op(name),
                "{name}: is iRules-only, must not count as a plain built-in"
            );
        }
        assert!(!is_builtin_expr_op("notanoperator"));
    }

    #[test]
    fn is_irules_only_expr_op_matches_the_old_hand_list_exactly() {
        for name in OLD_IRULES_EXPR_OPS {
            assert!(is_irules_only_expr_op(name), "{name}: was in the old list");
        }
        for name in OLD_BUILTIN_EXPR_OPS {
            assert!(
                !is_irules_only_expr_op(name),
                "{name}: is a plain built-in, must not count as iRules-only"
            );
        }
        assert!(!is_irules_only_expr_op("notanoperator"));
    }
}
