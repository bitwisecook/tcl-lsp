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

//! `lsearch` — search a list for an element that matches a pattern.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "lsearch ?options? list pattern",
    ..FormSpec::DEFAULT
}];

/// Option table for `lsearch`. Cross-checked against the TclCmd/lsearch
/// manpages for Tcl 8.4, 8.5, 8.6, 9.0, and 9.1 (the synopsis itself —
/// `lsearch ?options? list pattern` — is identical in all five):
/// - `-all`, `-ascii`, `-decreasing`, `-dictionary`, `-exact`, `-glob`,
///   `-increasing`, `-inline`, `-integer`, `-not`, `-real`, `-regexp`,
///   `-sorted`, `-start` are documented in every version (8.4-9.1),
///   unchanged in shape — though `-start`'s accepted index syntax widens
///   in 8.5 (see its `detail` below).
/// - `-index`, `-nocase`, `-subindices` first appear in the Tcl 8.5
///   manpage (absent from 8.4's option list).
/// - `-bisect` first appears in the Tcl 8.6 manpage (absent from both 8.4
///   and 8.5).
/// - `-stride` was added to `lsearch` in Tcl 9.0 (TIP 351 — NOT 8.6; the
///   8.6 `lsort -stride` is the separate, earlier TIP 326, and tclsh8.6
///   rejects `lsearch -stride`), and is dialect-gated so W004 fires on
///   `lsearch -stride` in pre-9.0 dialects.
static OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-all",
        value: OptionValue::flag(),
        detail: "Return every matching index (ascending order) instead of just the first; with -inline, every matching value.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-ascii",
        value: OptionValue::flag(),
        detail: "Compare as Unicode text (the flag name is historical, not literally ASCII-only); the default contents style, meaningful only with -exact or -sorted.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `-bisect` first appears in the Tcl 8.6 manpage — absent from both
    // the 8.4 and 8.5 option lists.
    OptionSpec {
        name: "-bisect",
        value: OptionValue::flag(),
        detail: "Binary search for an inexact match: the last index <= pattern (increasing list) or >= pattern (decreasing list), or -1 if none qualify. Implies -sorted; cannot combine with -all or -not.",
        surface: Some(SpecSurface::TCL86_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-decreasing",
        value: OptionValue::flag(),
        detail: "List is sorted in decreasing order (with -sorted).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-dictionary",
        value: OptionValue::flag(),
        detail: "Dictionary-style comparison (with -exact/-sorted); differs from -ascii only under -sorted, since values are only dictionary-equal when exactly equal.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-exact",
        value: OptionValue::flag(),
        detail: "Exact equality match.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: Some(match_style(OptionEffectKind::Disables(GLOB))),
    },
    OptionSpec {
        name: "-glob",
        value: OptionValue::flag(),
        detail: "Glob-pattern match (default).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: Some(match_style(OptionEffectKind::Selects(GLOB))),
    },
    OptionSpec {
        name: "-increasing",
        value: OptionValue::flag(),
        detail: "List is sorted in increasing order (with -sorted; the default sort order).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `-index`, `-nocase`, `-subindices` were added to `lsearch` in Tcl 8.5
    // (absent from the 8.4 manpage's option list).
    OptionSpec {
        name: "-index",
        value: OptionValue::value("indexList"),
        detail: "Search/compare a nested sub-element addressed by indexList (a path of lindex/lset-style indices) instead of the whole element.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-inline",
        value: OptionValue::flag(),
        detail: "Return the matching value(s) instead of index(es); empty string if nothing matches.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-integer",
        value: OptionValue::flag(),
        detail: "Integer comparison (with -exact/-sorted).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-nocase",
        value: OptionValue::flag(),
        detail: "Case-insensitive comparison (with -exact/-sorted); has no effect combined with -dictionary, -integer, or -real.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-not",
        value: OptionValue::flag(),
        detail: "Invert the match: return the first non-matching element's index (or value) instead of the first match.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-real",
        value: OptionValue::flag(),
        detail: "Floating-point comparison (with -exact/-sorted).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-regexp",
        value: OptionValue::flag(),
        detail: "Regular-expression match.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: Some(match_style(OptionEffectKind::Selects(REGEX))),
    },
    OptionSpec {
        name: "-sorted",
        value: OptionValue::flag(),
        detail: "List is sorted; use a faster search. Mutually exclusive with -glob/-regexp, and behaves like -exact when combined with -all or -not.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: Some(match_style(OptionEffectKind::Disables(GLOB))),
    },
    OptionSpec {
        name: "-start",
        value: OptionValue::value("index"),
        detail: "Start the search at index. Tcl 8.4 accepts a literal integer, end, or end-N; Tcl 8.5+ accepts full string-index arithmetic (the same rules as `string index`).",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `lsearch -stride` is Tcl 9.0-only, TIP 351 (tclsh8.6 rejects it with
    // "bad option -stride"; the 8.6 `lsort -stride` is the separate TIP 326).
    OptionSpec {
        name: "-stride",
        value: OptionValue::Takes(OptionArg {
            integer: Some(IntegerDomain::Range(1, i64::MAX)),
            hint: "strideLength",
            ..OptionArg::DEFAULT
        }),
        detail: "Treat the list as fixed-size groups of strideLength elements, matching each group's first element (or, with -index, the element -index selects within it); the reported index always points to the group's first element. strideLength must be >= 1 (default 1, no grouping) and evenly divide the list length.",
        surface: Some(SpecSurface::TCL90_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-subindices",
        value: OptionValue::flag(),
        detail: "With -index, report the full index path (usable with lindex/lset) to a match instead of just the top-level index; no effect without -index.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // NOTE: `lsearch` does NOT declare `--` in its option table.
    // This keeps W304 (missing-option-terminator) silent for
    // `lsearch -exact $x pattern` — the existing
    // `analyse_no_w304_for_lsearch` regression test depends on this.
];

/// The match styles are one family over the pattern-language axis: glob by
/// default, and the last style Tcl accepts decides — `-glob` and `-regexp`
/// select their language, `-exact` and `-sorted` compare without one. The
/// pattern operand is the last of the two reserved operands, so its language
/// is [`CommandSpec::option_effects`]'s projection, not a resolver.
const FAMILIES: &[OptionEffectFamily] = &[OptionEffectFamily {
    name: MATCH,
    base: FamilyBase::Only(GLOB),
    combine: FamilyCombine::LastWins,
    surface: None,
}];

const MATCH: &str = "match";
const GLOB: EffectAxis = EffectAxis::PatternLanguage(PatternType::Glob);
const REGEX: EffectAxis = EffectAxis::PatternLanguage(PatternType::Regex);

/// A match-style switch.
const fn match_style(kind: OptionEffectKind) -> OptionEffect {
    OptionEffect {
        kind,
        family: MATCH,
    }
}

/// Fold the default search on ASCII words with a literal (non-glob) pattern.
/// A selected C release supplies the list grammar and the result kernel.
fn fold_default_search(args: &[&str], release: Option<TclVersion>) -> Option<String> {
    use tcl_registry::value_transfer::{AnalysisContext, Budget, ConstOps, ConstValue, Needs};

    let release = release?;
    let [list, pattern] = args else {
        return None;
    };
    if !list.is_ascii()
        || list.contains(['\0', '\\'])
        || !pattern.is_ascii()
        || pattern.contains(['\0', '\\', '*', '?', '['])
    {
        return None;
    }
    let profile = tcl_dialect::DialectProfile::find(release.dialect_profile_name())?;
    let context = AnalysisContext::detached(Some(profile));
    let mut budget = Budget::evaluation();
    budget
        .charge_work(u64::try_from(list.len().saturating_add(pattern.len())).ok()?)
        .ok()?;
    let mut ops = ConstOps::admit(&context, &mut budget, Needs::LIST_RENDERING).ok()?;
    let operands = [ConstValue::text(list), ConstValue::text(pattern)];
    let result = tcl_cmd_core::lsearch::lsearch::<_, tcl_regex::cmd_core::AreEngine>(
        &mut ops, &operands, release,
    )
    .ok()?;
    String::from_utf8(ops.take(result).ok()?.bytes).ok()
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        // Reached native value handler has no callbacks or variable-name writes.
        successful_handler: Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf),
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::exact(&[
                tcl_registry::completion::CompletionCode::Ok,
                tcl_registry::completion::CompletionCode::Error,
            ]),
        ),
        name: "lsearch",
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("lsearch"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::FRAMELESS_RUNTIME | Traits::BYTE_COMPILED | Traits::CSE_CANDIDATE,
        arity: Arity::exact(2).with_positionals(),
        const_fold_versioned: Some(fold_default_search),
        return_type: Some(TclType::Int),
        // `-all`, `-inline` and `-subindices` each move the result shape, and
        // they interact (`-inline` beats `-subindices`), so the rule is a
        // program rather than a table — see `return_type::lsearch`.
        return_type_hook: Some(ReturnTypeHookId::Lsearch),
        // Default matching style is glob (`-glob`) in every version;
        // `PatternType::Glob`'s own doc comment names `lsearch` as the
        // canonical example. `-exact`/`-regexp` select a different style per
        // call through their option rows' effects; `pattern_type` records the
        // default.
        pattern_type: Some(PatternType::Glob),
        options: OPTIONS,
        option_effect_families: FAMILIES,
        // `Tcl_LsearchObjCmd` scans outer options with `i < objc - 2` in
        // Tcl 8.4, 8.6, and 9.0's generic/tclCmdIL.c. The mandatory list and
        // pattern operands are therefore never option candidates, even when
        // source substitution will produce their runtime values.
        reserved_trailing_words: 2,
        hover: Some(HoverSnippet {
            summary: "Search a list for an element matching a pattern.",
            synopsis: &["lsearch ?options? list pattern"],
            snippet: "Returns the index of the first element of list that matches pattern, or -1 if none match. -exact, -glob (the default), -regexp, and -sorted select the matching style; when more than one is given, the last one wins. -sorted assumes an increasing, ASCII-ordered list unless -decreasing/-dictionary/-integer/-real/-nocase say otherwise, and behaves like -exact whenever -all or -not is also given. -all returns every matching index instead of just the first, and -inline returns the matching value(s) instead of index(es) — with either, a search that finds nothing returns the empty string rather than -1. -index (Tcl 8.5+) searches a nested sub-element of each list element instead of the whole element, and -bisect (Tcl 8.6+) turns a sorted search into an inexact nearest-match lookup. -stride (Tcl 9.0+) treats list as fixed-size groups, matching only against each group's first (or -index-selected) element.",
            source: "Tcl lsearch(n)",
            examples: "lsearch {a b c d e} c\nlsearch -all -inline -not -exact {a b c a d e a f g a} a\nlsearch -sorted -bisect {1 3 5 7 9} 6\nlsearch -index 1 -inline {{a20 red} {b35 blue} {c47 green}} b*",
            return_value: "The index of the first matching element, or -1 if none match. With -all, every matching index (or, combined with -inline, every matching value) instead of just the first — empty instead of -1 when nothing matches. With -inline alone, the matching value itself instead of its index.",
        }),
        forms: FORMS,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}
