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

//! Keyword normalisation for the formatter.
//!
//! Two rewrites, both driven by the registry's abbreviation model
//! ([`tcl_registry::abbrev`]) so the formatter can only ever change a word
//! the analyser already resolved the same way:
//!
//! * **expand abbreviations** — `string le` → `string length`,
//!   `lsearch -noc` → `lsearch -nocase`, for subcommand and option words
//!   whose table resolves `Unique`;
//! * **canonical boolean form** — every word at a boolean-role consumption
//!   site becomes the configured pair (`true`/`false` by default), so
//!   `-nocase 1`, `-strict yes`, and `-underline on` stop reading as three
//!   conventions.
//!
//! Both are word-for-word replacements computed per command; the caller
//! substitutes them at emit time so the formatter's span bookkeeping is
//! untouched.
//!
//! # Safety
//!
//! * Ambiguous and unknown words are left byte-for-byte alone — the
//!   formatter never guesses. `string l` keeps its bytes and its W145.
//! * Strict tables are never touched.
//! * Command names are never touched: Tcl does not prefix-match them.
//! * A dynamic word (`$sub`, `[pick]`, `{*}`-expanded) abstains.
//! * A boolean word is rewritten **only** where the registry declares the
//!   role — [`tcl_registry::ArgRole::consumes_boolean`] is the single query,
//!   so every option that declares
//!   [`tcl_registry::ArgRole::Boolean`] is covered and a new one is covered
//!   the day it is declared. The word is consumed through
//!   `Tcl_GetBooleanFromObj` and its bytes are never otherwise observable. A
//!   value-definition site (`set flag yes`) keeps its bytes, because `$flag`
//!   may later meet `eq "yes"`, a `switch` arm, or a log line — `true` and
//!   `yes` are different strings even though both are truthy.
//! * `0`/`1` are also valid integers, so a
//!   [`tcl_registry::ArgRole::NumericOrBoolean`] position rewrites only the
//!   spellings that are unambiguously boolean: `-validate yes` normalises,
//!   `-validate 0` keeps its bytes because the command reads it as a number,
//!   and the `0/1` form has nothing safe to write there at all.
//! * The rewrite must hold across the document's target release range as
//!   well: the option word has to name the *same* option, carrying
//!   the *same* boolean role, in every release of the range. An option a
//!   later release removes, renames the prefix of, or re-roles is left alone.
//!
//! Both rewrites are idempotent: a canonical spelling resolves to itself, and
//! the configured boolean form maps to itself.

use tcl_registry::{ArgRole, ResolvedInvocation};

use super::config::{BooleanForm, FormatterConfig};

/// A word the formatter would rewrite: the argument index (0-based, after the
/// command name) and the replacement text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeywordRewrite {
    /// 0-based index into the command's argument list.
    pub index: usize,
    /// The canonical text to emit in place of the written word.
    pub text: String,
}

/// Whether `word` is a plain literal the formatter may rewrite — no
/// substitution, no expansion, non-empty.
fn is_static_word(word: &str) -> bool {
    !word.is_empty()
        && !word.contains('$')
        && !word.contains('[')
        && !word.starts_with("{*}")
        && !word.contains('\\')
}

/// How much of the boolean vocabulary the formatter may rewrite at a value
/// position — decided by the position's **declared** [`ArgRole`], never by
/// what its value set happens to enumerate.
///
/// Ordered least- to most-permissive so a range check can `min` the releases'
/// verdicts and land on the most conservative one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BooleanSite {
    /// Not a boolean position at all: the bytes are data.
    None,
    /// Only the spellings that are unambiguously boolean. The position also
    /// accepts a number ([`ArgRole::NumericOrBoolean`]), so `0` and `1` belong
    /// to both languages and keep their bytes — and a numeric target form has
    /// nothing safe to write here.
    WordFormsOnly,
    /// Every spelling of the same truth value is interchangeable
    /// ([`ArgRole::Boolean`]): the word goes through `Tcl_GetBooleanFromObj`
    /// and its bytes are never otherwise observable.
    Interchangeable,
}

impl BooleanSite {
    /// The site a declared role describes.
    ///
    /// [`ArgRole::consumes_boolean`] is the single query for "is this word
    /// consumed as a boolean" — reading it here is what makes
    /// every declared boolean option a rewrite site, and a newly declared one
    /// a site the day it lands, with no list to keep in step.
    fn of(role: Option<ArgRole>) -> Self {
        match role {
            Some(role) if role.consumes_boolean() => Self::Interchangeable,
            Some(ArgRole::NumericOrBoolean) => Self::WordFormsOnly,
            _ => Self::None,
        }
    }
}

/// Whether `word`'s bytes read as a number — the half of the boolean
/// vocabulary a [`BooleanSite::WordFormsOnly`] position consumes as a count
/// rather than a truth value.
///
/// Deliberately generous about what counts as numeric: only the boolean
/// table's own spellings ever reach here, of which `0` and `1` are the
/// numeric ones, and erring towards "numeric" errs towards leaving bytes
/// alone.
fn is_numeric_spelling(word: &str) -> bool {
    let digits = word.strip_prefix(['-', '+']).unwrap_or(word);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The canonical spelling of a boolean `word` under `form` at `site`, or
/// `None` when the word is not an unambiguous boolean, already has the target
/// spelling, or the site does not license the rewrite.
///
/// tclsh-proof (8.6.14): `string is boolean tru` → `1` and `expr {tru ? 1 :
/// 0}` → `1`, so `tru` is the same truth value as `true`; `string is boolean
/// o` → `0` (and `expr {o ? 1 : 0}` is an error), so the one ambiguous prefix
/// is not a boolean at all and keeps its bytes.
fn canonical_boolean(word: &str, form: BooleanForm, site: BooleanSite) -> Option<String> {
    if site == BooleanSite::None {
        return None;
    }
    let (yes, no) = form.pair()?;
    let value = tcl_registry::abbrev::resolve_boolean(word)?;
    let target = if value { yes } else { no };
    // A numeric-or-boolean position reads `0`/`1` as an integer, so neither
    // the written word nor the replacement may be one: rewriting `-validate 0`
    // to `false`, or `-validate yes` to `1`, would move the value between the
    // two languages the position accepts.
    if site == BooleanSite::WordFormsOnly
        && (is_numeric_spelling(word) || is_numeric_spelling(target))
    {
        return None;
    }
    (target != word).then(|| target.to_owned())
}

/// Recheck the complete actual argv under every declared release. Each
/// release selects its own descriptor, form, option placement and roles.
fn across_selected_releases(
    selected: &ResolvedInvocation<'_, '_>,
    config: &FormatterConfig,
    mut agrees: impl FnMut(&ResolvedInvocation<'_, '_>) -> bool,
) -> bool {
    let Some(count) = selected.words.arguments().exact_argv_len() else {
        return false;
    };
    let Some(arguments) = (0..count)
        .map(|index| selected.words.arguments().get(index))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    tcl_registry::version_range::core_releases_in(config.target_range())
        .into_iter()
        .all(|release| {
            let registry = tcl_registry::model::static_context_for(release).commands();
            let words = tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal(selected.canonical_command),
                &arguments,
            );
            registry
                .resolve_structured_invocation(
                    words,
                    Some(
                        tcl_registry::model::static_document_context_for(release).authoring_query(),
                    ),
                )
                .resolved()
                .is_some_and(|current| agrees(&current))
        })
}

/// Boolean source role at one effective ordinal of the same selected form.
/// Selected option values cannot be reclassified as unrelated positionals.
fn selected_boolean_site(selected: &ResolvedInvocation<'_, '_>, index: usize) -> BooleanSite {
    let (roles, complete) = selected.authored_source_argument_roles();
    if !complete {
        return BooleanSite::None;
    }
    let Some(scan) = selected.authored_source_diagnostic_options() else {
        return BooleanSite::None;
    };
    for option in &scan.options {
        let Some(values) = option.values.as_ref() else {
            return BooleanSite::None;
        };
        if values.contains(&index) && (!option.available || values.len() != 1) {
            return BooleanSite::None;
        }
    }
    roles
        .into_iter()
        .filter(|(ordinal, _)| usize::from(*ordinal) == index)
        .map(|(_, role)| BooleanSite::of(Some(role)))
        .max()
        .unwrap_or(BooleanSite::None)
}

/// Candidates from one genuine selected full-argv source schema. This supplies
/// positions only; the caller retains transform-purpose and written-word gates.
pub(crate) fn rewrites_for_selected_invocation(
    selected: &ResolvedInvocation<'_, '_>,
    config: &FormatterConfig,
) -> Vec<KeywordRewrite> {
    if !config.expand_abbreviations && config.boolean_form == BooleanForm::Preserve {
        return Vec::new();
    }
    let Some(count) = selected.words.arguments().exact_argv_len() else {
        return Vec::new();
    };
    let Some(scan) = selected.authored_source_diagnostic_options() else {
        return Vec::new();
    };
    let touchable = |index| {
        selected
            .words
            .arguments()
            .literal_at(index)
            .filter(|word| is_static_word(word))
    };
    let mut out = Vec::new();
    if config.expand_abbreviations {
        for (index, &canonical) in scan.subcommands.iter().enumerate() {
            let Some(_word) = touchable(index).filter(|word| *word != canonical) else {
                continue;
            };
            if selected.source_literal_replacement_keeps_selection(index, canonical)
                && across_selected_releases(selected, config, |current| {
                    current.source_literal_replacement_keeps_selection(index, canonical)
                        && current
                            .authored_source_diagnostic_options()
                            .is_some_and(|scan| {
                                scan.subcommands.get(index).copied() == Some(canonical)
                            })
                })
            {
                out.push(KeywordRewrite {
                    index,
                    text: canonical.to_owned(),
                });
            }
        }
        for option in &scan.options {
            if !option.available || option.values.is_none() {
                continue;
            }
            let Some(word) = touchable(option.argument) else {
                continue;
            };
            let Some(canonical) = selected
                .semantics
                .options
                .keyword_table()
                .resolve(word)
                .unique()
                .filter(|canonical| *canonical != word)
            else {
                continue;
            };
            if selected.source_literal_replacement_keeps_selection(option.argument, canonical)
                && across_selected_releases(selected, config, |current| {
                    current.source_literal_replacement_keeps_selection(option.argument, canonical)
                        && current
                            .authored_source_diagnostic_options()
                            .is_some_and(|scan| {
                                scan.options.iter().any(|other| {
                                    other.argument == option.argument
                                        && other.available
                                        && other.values == option.values
                                        && other.option.name == option.option.name
                                        && current
                                            .semantics
                                            .options
                                            .keyword_table()
                                            .resolve(word)
                                            .unique()
                                            == Some(canonical)
                                })
                            })
                })
            {
                out.push(KeywordRewrite {
                    index: option.argument,
                    text: canonical.to_owned(),
                });
            }
        }
    }
    if config.boolean_form != BooleanForm::Preserve {
        extend_selected_boolean_rewrites(selected, config, count, &touchable, &mut out);
    }
    out.sort_by_key(|rewrite| rewrite.index);
    let mut retained: Vec<KeywordRewrite> = Vec::new();
    retain_joint_selected_rewrites(selected, config, out, &mut retained);
    retained
}

fn extend_selected_boolean_rewrites<'a>(
    selected: &ResolvedInvocation<'_, '_>,
    config: &FormatterConfig,
    count: usize,
    touchable: &impl Fn(usize) -> Option<&'a str>,
    out: &mut Vec<KeywordRewrite>,
) {
    for index in 0..count {
        let Some(word) = touchable(index) else {
            continue;
        };
        let mut site = selected_boolean_site(selected, index);
        if site == BooleanSite::None {
            continue;
        }
        if !across_selected_releases(selected, config, |current| {
            site = site.min(selected_boolean_site(current, index));
            site != BooleanSite::None
        }) {
            continue;
        }
        if let Some(text) = canonical_boolean(word, config.boolean_form, site)
            && selected.source_literal_replacement_keeps_selection(index, &text)
            && across_selected_releases(selected, config, |current| {
                current.source_literal_replacement_keeps_selection(index, &text)
            })
        {
            out.push(KeywordRewrite { index, text });
        }
    }
}

fn retain_joint_selected_rewrites(
    selected: &ResolvedInvocation<'_, '_>,
    config: &FormatterConfig,
    out: Vec<KeywordRewrite>,
    retained: &mut Vec<KeywordRewrite>,
) {
    for candidate in out {
        let replacements = retained
            .iter()
            .chain(std::iter::once(&candidate))
            .map(|rewrite| (rewrite.index, rewrite.text.as_str()))
            .collect::<Vec<_>>();
        if selected.source_literal_replacements_keep_selection(&replacements)
            && across_selected_releases(selected, config, |current| {
                current.source_literal_replacements_keep_selection(&replacements)
            })
        {
            retained.push(candidate);
        }
    }
}

/// Validate the exact batch that survives caller lexical/origin filtering.
/// A subset of a selection-stable batch need not itself retain that selection.
pub(crate) fn emitted_replacements_keep_selection(
    selected: &ResolvedInvocation<'_, '_>,
    config: &FormatterConfig,
    replacements: &[(usize, &str)],
) -> bool {
    selected.source_literal_replacements_keep_selection(replacements)
        && across_selected_releases(selected, config, |current| {
            current.source_literal_replacements_keep_selection(replacements)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boolean_words_normalise_to_the_configured_form() {
        let site = BooleanSite::Interchangeable;
        for (form, yes, no) in [
            (BooleanForm::TrueFalse, "true", "false"),
            (BooleanForm::YesNo, "yes", "no"),
            (BooleanForm::OnOff, "on", "off"),
            (BooleanForm::ZeroOne, "1", "0"),
        ] {
            assert_eq!(
                canonical_boolean("t", form, site).as_deref(),
                Some(yes),
                "{form:?}"
            );
            assert_eq!(
                canonical_boolean("fals", form, site).as_deref(),
                Some(no),
                "{form:?}"
            );
            // Already in the target form — idempotent.
            assert_eq!(canonical_boolean(yes, form, site), None, "{form:?}");
            assert_eq!(canonical_boolean(no, form, site), None, "{form:?}");
        }
        // `preserve` never rewrites.
        assert_eq!(canonical_boolean("yes", BooleanForm::Preserve, site), None);
        // A non-boolean, and the one ambiguous boolean prefix, abstain.
        assert_eq!(canonical_boolean("x", BooleanForm::TrueFalse, site), None);
        assert_eq!(canonical_boolean("o", BooleanForm::TrueFalse, site), None);
        // A position that is not a boolean site at all never rewrites.
        assert_eq!(
            canonical_boolean("yes", BooleanForm::TrueFalse, BooleanSite::None),
            None
        );
    }

    #[test]
    fn the_site_comes_from_the_declared_role() {
        assert_eq!(
            BooleanSite::of(Some(ArgRole::Boolean)),
            BooleanSite::Interchangeable
        );
        assert_eq!(
            BooleanSite::of(Some(ArgRole::NumericOrBoolean)),
            BooleanSite::WordFormsOnly
        );
        assert_eq!(BooleanSite::of(Some(ArgRole::Value)), BooleanSite::None);
        assert_eq!(BooleanSite::of(None), BooleanSite::None);
        // The whole role space is covered: exactly one role is a boolean
        // consumption site, and it is the one `consumes_boolean()` names.
        for role in ArgRole::ALL {
            assert_eq!(
                BooleanSite::of(Some(*role)) == BooleanSite::Interchangeable,
                role.consumes_boolean(),
                "{role:?}"
            );
        }
        // Most conservative wins when releases disagree.
        assert_eq!(
            BooleanSite::Interchangeable.min(BooleanSite::WordFormsOnly),
            BooleanSite::WordFormsOnly
        );
        assert_eq!(
            BooleanSite::WordFormsOnly.min(BooleanSite::None),
            BooleanSite::None
        );
    }

    /// A numeric-or-boolean position rewrites the word spellings and leaves
    /// the numeric ones alone.
    ///
    /// tclsh-proof (8.6.14): `expr {yes ? 1 : 0}` → `1`, so `yes` at such a
    /// position can only be the truth value — while `0` there is equally a
    /// count, and `string is integer 0` → `1`. Moving a value between the two
    /// languages the position accepts is the one thing the rewrite must not
    /// do, in either direction.
    #[test]
    fn a_numeric_or_boolean_site_rewrites_only_word_spellings() {
        let site = BooleanSite::WordFormsOnly;
        // TP: an unambiguously boolean spelling normalises.
        assert_eq!(
            canonical_boolean("yes", BooleanForm::TrueFalse, site).as_deref(),
            Some("true")
        );
        assert_eq!(
            canonical_boolean("of", BooleanForm::TrueFalse, site).as_deref(),
            Some("false")
        );
        // TN: `1`/`0` are numbers here — byte-identical round trip.
        assert_eq!(canonical_boolean("1", BooleanForm::TrueFalse, site), None);
        assert_eq!(canonical_boolean("0", BooleanForm::TrueFalse, site), None);
        // TN: the `0/1` form has nothing safe to write at such a position, so
        // even a word spelling is left alone.
        for word in ["yes", "no", "true", "off"] {
            assert_eq!(
                canonical_boolean(word, BooleanForm::ZeroOne, site),
                None,
                "{word}"
            );
        }
        // The same words at a purely boolean position do rewrite, including
        // to the numeric form.
        assert_eq!(
            canonical_boolean("1", BooleanForm::TrueFalse, BooleanSite::Interchangeable).as_deref(),
            Some("true")
        );
        assert_eq!(
            canonical_boolean("yes", BooleanForm::ZeroOne, BooleanSite::Interchangeable).as_deref(),
            Some("1")
        );
    }
}
