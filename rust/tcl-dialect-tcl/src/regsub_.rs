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

//! `regsub` — perform substitutions based on regular expression matching.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "regsub ?switches? exp string subSpec ?varName?",
    ..FormSpec::DEFAULT
}];

/// Fold the value-returning form of `regsub` for literal arguments under
/// `version`: the declared route ([`REGSUB`])
/// over literal words, as `string range`'s folder is — or, with no version,
/// the answer every release gives, declining where they differ.
///
/// The route runs the same Tcl ARE command plumbing the native runtime does,
/// on its analysis path. Calls carrying a result variable are deliberately
/// not folds: their command result is a replacement count and the text is a
/// write-side effect. The `-command` form has no route, so a callback never
/// runs during analysis.
pub(crate) fn fold_regsub_versioned(args: &[&str], version: Option<TclVersion>) -> Option<String> {
    tcl_registry::value_transfer::evaluate_literal(&REGSUB, "regsub", None, args, version)
}

/// [`fold_regsub_versioned`] for a caller with no release fact: the same
/// route, answering what every release gives and declining where they differ.
pub(crate) fn fold_regsub(args: &[&str]) -> Option<String> {
    fold_regsub_versioned(args, None)
}

/// `regsub`'s direct value route.
static REGSUB: tcl_registry::value_transfer::regex::RegsubSemantics =
    tcl_registry::value_transfer::regex::RegsubSemantics::new(names_a_callback::<String>);

/// Whether `args`' option run names `-command`: the callback form, whose
/// substitution runs a script (`regsub -command {a} abc {string toupper}` is
/// `Abc` from 9.0). The option table is the same one the role and prefix
/// resolvers read, so the value route and the resolvers agree on the form.
fn names_a_callback<S: AsRef<str>>(args: &[S]) -> bool {
    let i = first_positional_index(OPTIONS, args, 0);
    args[..i.min(args.len())]
        .iter()
        .any(|arg| arg.as_ref() == "-command")
}

/// `regsub ?switches? exp string subSpec ?varName?` — after skipping leading
/// options (`-start` consumes a value; `--` terminates), the positional args
/// are `exp` (0), `string` (1), `subSpec` (2), and the optional `varName` (3).
/// When `varName` is present it names the variable the result is written to;
/// resolve it as `VarWrite` dynamically (the leading-option shift means a
/// static slot cannot place it).  `varName` has always been optional — the
/// fetched 8.4 through 9.1 manpages agree verbatim ("... or returns *string*
/// if *varName* is not present") that omitting it returns the substituted
/// string directly instead of writing a variable and returning the
/// replacement count — so omitting it simply yields no `VarWrite` index,
/// with no dialect/version gating of its own.
///
/// Structured native roles use only the actual prefix and cardinality.
fn regsub_layout_roles(
    arguments: tcl_registry::InvocationArguments<'_>,
    options: tcl_registry::resolved_invocation::InvocationOptions<'_, '_>,
) -> Option<Vec<(u8, ArgRole)>> {
    let count = arguments.exact_argv_len()?;
    if count > usize::from(u8::MAX) + 1 {
        return None;
    }
    let first = options.leading_word_count(arguments)?;
    let mut roles = Vec::new();
    let mut push = |index: usize, role| {
        if index < count {
            roles.push((u8::try_from(index).ok()?, role));
        }
        Some(())
    };
    push(first, ArgRole::Pattern)?;
    if !options.prefix_contains(arguments, "-command")? {
        push(first + 2, ArgRole::FormatString)?;
    }
    push(first + 3, ArgRole::VarWrite)?;
    Some(roles)
}

/// `regsub -command ?switches? exp string cmdPrefix ?varName?` (Tcl 9.0+, TIP
/// 463 "Command-Driven Substitutions for regsub"): with `-command` present,
/// the `subSpec` positional (index `i+2` after the leading switches) is not
/// a replacement template but a command prefix called once per match with
/// the whole match + capture-group substrings appended — a variadic count
/// (`AtLeast(1)`: the whole match is always passed; the number of capture
/// groups, and hence the exact total, depends on `exp`). Without
/// `-command`, `subSpec` is an ordinary string (no prefix). `-command` is
/// confirmed absent from the fetched 8.4, 8.5, and 8.6 switch lists and
/// present, identically, in the fetched 9.0 and 9.1 manpages.
fn regsub_command_prefixes(args: CommandPrefixArguments<'_>) -> Vec<(u8, AppendedArity)> {
    let words = args.words();
    let options = tcl_registry::resolved_invocation::InvocationOptions {
        availability: tcl_registry::resolved_invocation::InvocationAvailability {
            query: words
                .dialect()
                .and_then(tcl_native_model::InvocationDialect::authoring_query),
            package_version: None,
        },
        parent_surface: Some(SpecSurface::ALL_TCL),
        form_surface: None,
        prefix_matching: tcl_registry::abbrev::PrefixMatching::Strict,
        placement: tcl_registry::spec::OptionPlacement::Leading,
        positional_prefix_words: 0,
        reserved_trailing_words: 0,
        case_list: None,
        base: OPTIONS,
        form: &[],
    };
    let Some(index) = options
        .leading_word_count(words)
        .and_then(|index| index.checked_add(2))
    else {
        return Vec::new();
    };
    if options.prefix_contains(words, "-command") == Some(true)
        && words.exact_argv_len().is_some_and(|count| index < count)
    {
        u8::try_from(index).map_or_default(|index| vec![(index, AppendedArity::AtLeast(1))])
    } else {
        Vec::new()
    }
}

/// A boolean switch (`-flag`) — takes no value, available in all dialects
/// (the common case for this file's switches; `-command` below overrides).
const fn flag(name: &'static str, detail: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        value: OptionValue::flag(),
        detail,
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    }
}

/// The `regsub` switches — confirmed byte-for-byte stable (same names, same
/// value-taking shape, same documented behaviour) across the fetched Tcl
/// 8.4, 8.5, 8.6, 9.0, and 9.1 manpages, with exactly one exception:
/// `-command`, added in 9.0 (TIP 463) and absent from 8.4/8.5/8.6. `-start`
/// is the only *universal* switch that takes a value (an `index`), but its
/// value *grammar* is a genuine behavioural change, not merely added prose
/// (the 8.4 manpage lacks the "same manner as ... string index" sentence
/// 8.5 onward adds): `generic/tclCmdMZ.c`'s `Tcl_RegsubObjCmd` parses the
/// value with plain `Tcl_GetIntFromObj` (a literal non-negative integer
/// only; `end`/`end-N` fails) in Tcl 8.4 (`core-8-4-20`), and with
/// `TclGetIntForIndexM` (the same `end`/`end-N` grammar `string index`
/// uses) from 8.5 (`core-8-5-19`) through 9.1 (`core-9-1-b0`) — confirmed
/// directly against the fetched C source at all five tags, mirroring
/// `regexp`'s identical `-start` split (see `regexp_.rs`). See the
/// `-start` `OptionSpec`'s `detail` text below. Every other switch besides
/// `-command` is a boolean flag. `--` terminates option parsing.
const OPTIONS: &[OptionSpec] = &[
    flag(
        "-nocase",
        "Match case-insensitively: upper-case characters in string are treated as lower case when matching against exp; substitutions written into subSpec still use the original, unconverted text of string.",
    ),
    flag(
        "-expanded",
        "Ignore whitespace and # comments in exp (the (?x) embedded flag).",
    ),
    flag(
        "-line",
        "Enable newline-sensitive matching: equivalent to giving both -linestop and -lineanchor together (the (?n) embedded flag).",
    ),
    flag(
        "-linestop",
        "Make . and [^...] bracket expressions stop at a newline instead of matching through it (the (?p) embedded flag).",
    ),
    flag(
        "-lineanchor",
        "Make ^ and $ also match immediately after/before a newline, not just the start/end of the whole string (the (?w) embedded flag).",
    ),
    flag(
        "-all",
        "Replace every non-overlapping match of exp in string instead of only the first; & and \\n backreferences in subSpec are recomputed independently for each match.",
    ),
    OptionSpec {
        name: "-start",
        value: OptionValue::value("index"),
        detail: "Character index into string to start matching at. Tcl 8.4 accepts only a plain non-negative integer; Tcl 8.5 and later accept the fuller index syntax used by string index (e.g. end, end-N). ^ no longer anchors to the string's real start there, though \\A still does; index is clamped to the string's bounds.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `regsub -command` is Tcl 9.0+ (TIP 463): absent from the fetched
    // 8.4/8.5/8.6 manpages' switch lists, present — identically worded —
    // in the fetched 9.0 and 9.1 manpages and measured Jim 0.84.
    OptionSpec {
        name: "-command",
        value: OptionValue::flag(),
        detail: "Treat subSpec as a command prefix (a non-empty list) instead of a substitution template: & and \\n lose their special meaning. The whole match, then each capturing subexpression's match (like regexp -inline), are appended to the prefix, and the completed list is evaluated as a Tcl command whose result becomes the replacement text. Invoked once per match with -all, otherwise at most once; any error or exception from the callback becomes an error from regsub itself.",
        surface: Some(tcl_dialect::surface![
            SpecSurface::core_in(tcl_dialect::model::Family::Tcl, &[("9.0", None)]),
            SpecSurface::core_in(tcl_dialect::model::Family::Jim, &[("0.84", None)]),
        ]),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    flag(
        "--",
        "Ends switch parsing; the next word is treated as exp even if it begins with -.",
    ),
];

/// Command spec for `regsub`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "regsub",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Regsub,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("regsub"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        byte_array_effect: ByteArrayEffect::Coerces,
        traits: Traits::BYTE_COMPILED
            | Traits::FRAME_HASH_BUILTIN
            | Traits::UNCONDITIONAL_VARIABLE_WRITE,
        // Positional floor/ceiling — `exp`, `string`, `subSpec` required
        // (3), optional `varName` (4). Confirmed identical in the fetched
        // 8.4, 8.5, 8.6, 9.0, and 9.1 manpages' `regsub ?switches? exp
        // string subSpec ?varName?` synopsis; `-command` (9.0+) changes how
        // `subSpec` is interpreted, not the word count, so the range is
        // unaffected by it.
        arity: Arity::new(3, 4).with_positionals(),
        // Documented return is the int replacement count (the `varName`
        // form). The `varName`-omitted form — equally idiomatic, e.g.
        // `set new [regsub $pat $orig $repl]` — actually returns the
        // substituted *string* instead: a per-form refinement deferred the
        // same way `scan`'s inline (no-`varName`) form is (see
        // `commands/tcl/scan_.rs`). True in every fetched release from 8.4
        // through 9.1 alike — the manpage's "returns *string* if *varName*
        // is not present" sentence is unchanged across all five.  The
        // hook below is that deferred per-form refinement.
        return_type: Some(TclType::Int),
        // Three positionals (`exp string subSpec`) is the `varName`-omitted
        // form, which returns the substituted string; four is the counting
        // form already typed by `return_type`.
        return_type_hook: Some(ReturnTypeHookId::Regsub),
        // The `varName` form writes the substituted *string* to its target
        // while returning the replacement *count*.  The result is always a
        // string (not a format-/element-dependent piece like `scan`/`lassign`),
        // so type it `String` — that keeps real string-in-arithmetic shimmer
        // diagnostics while avoiding a bogus `Int`.
        var_write_typing: VarWriteTyping::Fixed(TclType::String),
        // A result target exists only after exp, string, and subSpec. Leading
        // switches can consume more argv words but cannot make the optional
        // varName appear before the fourth post-head word.
        variable_write_min_args: Some(4),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::Variable,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        options: OPTIONS,
        // A metacharacter-escaping substitution returns a literal pattern:
        // `regsub -all {[][{}()*+?.\\^$|]} $s {\\&}` (tclsh 8.6 and 9.0:
        // `a.b` -> `a\.b`, which no longer matches `axb`).
        taint_transform: Some(TaintColour::REGEX_LITERAL),
        // Quoting an already-escaped value escapes its backslashes again.
        taint_double_encode_colour: Some(TaintColour::REGEX_LITERAL),
        taint_transform_when: Some(
            tcl_registry::taint::TaintTransformCondition::RegsubQuotesRegexMetacharacters,
        ),
        // `Tcl_RegsubObjCmd` resolves this table with `TCL_EXACT`: unlike
        // `switch`, neither `-c` nor any other unique prefix is a valid
        // `regsub` switch. Keep the source-aware layout proof and the legacy
        // resolver on the same exact-spelling grammar.
        prefix_matching: PrefixMatching::Strict,
        hover: Some(HoverSnippet {
            summary: "Perform substitutions based on regular expression pattern matching.",
            synopsis: &["regsub ?switches? exp string subSpec ?varName?"],
            snippet: "Matches the regular expression exp (an ARE — see re_syntax) against string and replaces the matched text with subSpec. Only the first match is replaced unless -all is given, which replaces every non-overlapping match instead. Within subSpec, & or \\0 stands for the whole match and \\1 through \\9 for the text of the corresponding parenthesized subexpression; extra backslashes escape these forms, and enclosing subSpec in braces is usually safest when it needs to contain backslashes of its own.\n\nWhen varName is supplied, the substituted text is stored there and the command returns the number of replacements made; when it is omitted, the substituted string is returned directly instead. Since Tcl 9.0 (TIP 463), -command changes subSpec from a template into a command prefix: the whole match plus each capturing group's text are appended to it (as regexp -inline would return them), and the prefix is evaluated as a Tcl command whose result becomes the replacement text — useful when the substitution needs computation a plain template can't express.\n\n**Security**: put -- before exp when it comes from an untrusted variable so a leading - can't be parsed as a switch. Avoid patterns with nested unbounded quantifiers (e.g. (a+)+) against attacker-controlled input — they can trigger catastrophic backtracking (ReDoS).",
            source: "Tcl regsub(n)",
            examples: "regsub -all {\\mfoo\\M} $text bar text\nregsub -nocase {\\yinteresting\\y} $text {\"&\"} text\nset trimmed [regsub -all {^\\s+|\\s+$} $line {}]\nregsub -all -command {\\w+} $message {string totitle}",
            return_value: "The substituted string, or the count of replacements made when varName is given.",
        }),
        // `exp` is an ARE pattern — drives regex sub-tokens and
        // pattern validation.
        pattern_type: Some(PatternType::Regex),
        arg_role_layout_resolver: Some(regsub_layout_roles),
        arg_role_resolver_roles: &[ArgRole::Pattern, ArgRole::FormatString, ArgRole::VarWrite],
        // The `subSpec` replacement template's own mini-language; the
        // `ArgRole::FormatString` the resolver puts on that word locates it.
        format_string_type: Some(FormatType::Regsub),
        command_prefix_resolver: Some(regsub_command_prefixes),
        forms: FORMS,
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::RegexPatternCapture),
        const_fold: Some(fold_regsub),
        const_fold_versioned: Some(fold_regsub_versioned),
        semantics: SemanticsDeclaration::Declared(&REGSUB),
        // tclsh 8.4-9.1: bad patterns, arity and options raise errors, a write
        // trace returning any other code surfaces as an error, and a 9.x
        // `-command` callback's code never escapes, so the command completes
        // only normally or with an error.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::exact(&[
                tcl_registry::completion::CompletionCode::Ok,
                tcl_registry::completion::CompletionCode::Error,
            ]),
        ),
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_arity_counts_positionals_and_retains_raw_argument_cardinality() {
        crate::install_test_surface();
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
            let dialect =
                tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
            for (arguments, positional_count, accepted) in [
                (&["-all", "x", "xxx", "y"][..], 3, true),
                (&["-all", "-nocase", "x", "xxx", "y", "out"][..], 4, true),
                (&["-all", "x", "xxx", "y", "out", "extra"][..], 5, false),
                (&["-start", "1", "--", "x", "xxx", "y"][..], 3, true),
            ] {
                let resolution = registry.resolve_structured_invocation(
                    tcl_registry::InvocationWords::literals("regsub", arguments)
                        .with_dialect(dialect),
                    dialect.authoring_query(),
                );
                let invocation = resolution.resolved().expect("selected native descriptor");
                let facts = invocation.facts();
                assert_eq!(
                    facts.arity_argument_count,
                    Some(positional_count),
                    "{profile}: {arguments:?}"
                );
                assert_eq!(facts.frozen_argument_count, Some(arguments.len()));
                assert_eq!(facts.arity_accepts_frozen_arguments(), Some(accepted));
            }
        }
    }

    #[test]
    fn value_returning_regsub_const_fold_uses_the_tcl_are_engine() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        let spec = registry.get("regsub").unwrap();
        assert_eq!(
            spec.run_const_fold(
                &["-all", "::+", "::::clay", "::"],
                Some(tcl_dialect::TclVersion::V9_0)
            ),
            Some("::clay".to_owned())
        );
        assert_eq!(
            spec.run_const_fold(
                &["::+", "::clay", "::", "out"],
                Some(tcl_dialect::TclVersion::V9_0)
            ),
            None,
            "the variable-writing form is not a pure value fold"
        );
        assert_eq!(
            spec.run_const_fold(
                &["-command", ".", "x", "callback"],
                Some(tcl_dialect::TclVersion::V9_0)
            ),
            None,
            "analysis must never run a regsub callback"
        );
    }

    /// Membership pin against Tcl 9.0.4 `Tcl_RegsubObjCmd`
    /// (`generic/tclCmdMZ.c` options table): the exact switch set, with
    /// `-start` the only value-taking switch (`-command` is a flag that
    /// changes how `subSpec` is interpreted).
    #[test]
    fn options_match_tcl9_regsub_switch_table() {
        crate::install_test_surface();
        let s = spec();
        let mut names: Vec<&str> = s.options.iter().map(|o| o.name).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "--",
                "-all",
                "-command",
                "-expanded",
                "-line",
                "-lineanchor",
                "-linestop",
                "-nocase",
                "-start",
            ]
        );
        for option in s.options {
            assert_eq!(
                option.takes_value(),
                option.name == "-start",
                "{}",
                option.name
            );
        }
    }

    /// `regsub`'s option table is resolved with `Tcl_GetIndexFromObj(...,
    /// TCL_EXACT, ...)` (Tcl 9.0.4 `generic/tclCmdMZ.c`
    /// `Tcl_RegsubObjCmd`) — confirmed live against tclsh 8.6.14, where
    /// `regsub -noc {a} aaa X y` errors with `bad option "-noc"` rather
    /// than matching `-nocase`. `-command` gets no special treatment: an
    /// abbreviation must NOT flip `regsub_command_prefixes` into
    /// command-prefix mode, only the exact spelling may.
    #[test]
    fn command_prefix_resolver_requires_exact_command_spelling() {
        crate::install_test_surface();
        assert_eq!(
            spec().prefix_matching,
            PrefixMatching::Strict,
            "the CommandSpec option table must agree with this resolver's exact spellings"
        );
        assert!(
            spec()
                .options
                .iter()
                .all(|option| option.aliases.is_empty()),
            "regsub has no option aliases that could provide an alternate exact spelling"
        );
        // Exact `-command` at the front: `subSpec` (index 3: -command, exp,
        // string, subSpec) is a command prefix appending >= 1 arg.
        assert_eq!(
            regsub_command_prefixes(CommandPrefixArguments::literals(&[
                "-command", "exp", "string", "prefix",
            ])),
            vec![(3, AppendedArity::AtLeast(1))]
        );
        // Any abbreviation of `-command` is a distinct (invalid-in-real-Tcl)
        // switch spelling, not `-command` itself, so it must resolve no
        // command prefix at all -- an over-eager prefix match here would
        // mismodel a script real Tcl rejects with "bad option".
        for abbrev in ["-c", "-co", "-com", "-comm", "-comma", "-comman"] {
            assert_eq!(
                regsub_command_prefixes(CommandPrefixArguments::literals(&[
                    abbrev, "exp", "string", "prefix",
                ])),
                Vec::new(),
                "{abbrev} must not enable command-prefix mode"
            );
        }
    }
}
