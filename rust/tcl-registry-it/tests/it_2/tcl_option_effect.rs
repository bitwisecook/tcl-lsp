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

use tcl_registry::option_effect::*;
use tcl_registry::spec::CaseMatchMode;
use tcl_registry::substitution::SubstitutionKinds;
use tcl_registry::{ArgRole, InvocationArguments, PatternType};

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::invocation_words::InvocationWord;

/// A shipped spec, through the registry every consumer reads.
fn shipped(name: &str) -> &'static tcl_registry::CommandSpec {
    tcl_registry::CommandRegistry::build_default()
        .get(name)
        .unwrap_or_else(|| panic!("`{name}` is a shipped command"))
}

fn subst() -> &'static tcl_registry::CommandSpec {
    shipped("subst")
}

/// The kinds `subst` performs for `args`, under every release.
fn kinds(args: &[&str]) -> SubstitutionKinds {
    let spec = subst();
    substitution_kinds(
        spec.options,
        spec.option_effect_families,
        InvocationArguments::literals(args),
        spec.reserved_trailing_words,
        None,
    )
}

fn effects(spec: &tcl_registry::CommandSpec, args: &[&str]) -> OptionEffects {
    option_effects_with(
        spec.options,
        spec.option_effect_families,
        InvocationArguments::literals(args),
        spec.reserved_trailing_words,
        None,
        spec.prefix_matching,
    )
}

const SUBSTITUTION_ONLY: fn(SubstitutionKind) -> SubstitutionKinds = |kind| SubstitutionKinds {
    backslashes: kind == SubstitutionKind::Backslashes,
    commands: kind == SubstitutionKind::Commands,
    variables: kind == SubstitutionKind::Variables,
};

#[test]
fn tp_no_switches_runs_every_substitution() {
    super::install_surfaces();
    assert_eq!(kinds(&["hello $name"]), SubstitutionKinds::ALL);
    let spec = subst();
    let answer = effects(spec, &["hello $name"]);
    assert!(answer.complete);
    assert_eq!(answer.option_end, 0);
}

#[test]
fn tp_a_negated_switch_turns_off_only_its_own_kind() {
    super::install_surfaces();
    assert_eq!(
        kinds(&["-novariables", "hello $name"]),
        SubstitutionKinds {
            variables: false,
            ..SubstitutionKinds::ALL
        }
    );
    assert_eq!(
        kinds(&["-nocommands", "hello $name"]),
        SubstitutionKinds {
            commands: false,
            ..SubstitutionKinds::ALL
        }
    );
    // A switch may repeat, and the negated family accumulates.
    assert_eq!(
        kinds(&["-nocommands", "-nocommands", "-novariables", "x"]),
        SUBSTITUTION_ONLY(SubstitutionKind::Backslashes)
    );
}

/// The Tcl 9.1 positive family names the *only* kinds that run.
#[test]
fn tp_a_positive_switch_turns_on_only_its_own_kind() {
    super::install_surfaces();
    assert_eq!(
        kinds(&["-variables", "hello $name"]),
        SUBSTITUTION_ONLY(SubstitutionKind::Variables)
    );
    assert_eq!(
        kinds(&["-backslashes", "-commands", "x"]),
        SubstitutionKinds {
            variables: false,
            ..SubstitutionKinds::ALL
        }
    );
}

/// tclsh 9.1b0: `subst -nocommands -variables x` → `cannot combine
/// positive and negative options`. The mixed call is unreadable, so every
/// kind is on; the error is the option relation's finding (W147).
#[test]
fn fp_the_two_families_mixed_are_unreadable_and_every_kind_is_on() {
    super::install_surfaces();
    let spec = subst();
    let answer = effects(spec, &["-novariables", "-commands", "x"]);
    assert!(!answer.complete);
    assert!(answer.axes.iter().all(|&(_, on)| on), "{answer:?}");
    assert_eq!(
        kinds(&["-novariables", "-commands", "x"]),
        SubstitutionKinds::ALL
    );
}

/// tclsh 8.4–9.1: `subst -no x` → `ambiguous option "-no"`; `subst -novar
/// {$x}` prints `$x` — a unique prefix resolves, an ambiguous one cannot.
#[test]
fn fp_an_abbreviation_the_table_cannot_resolve_is_unreadable() {
    super::install_surfaces();
    let spec = subst();
    let ambiguous = effects(spec, &["-no", "x"]);
    assert!(!ambiguous.complete);
    assert_eq!(kinds(&["-no", "x"]), SubstitutionKinds::ALL);
    assert_eq!(
        kinds(&["-novar", "x"]),
        SubstitutionKinds {
            variables: false,
            ..SubstitutionKinds::ALL
        }
    );
    // A spelling the target release does not have is not an option there.
    let tcl90 = option_effects(
        spec.options,
        spec.option_effect_families,
        InvocationArguments::literals(&["-variables", "x"]),
        spec.reserved_trailing_words,
        Some(SurfaceQuery::core(Family::Tcl, "9.0")),
    );
    assert!(!tcl90.complete);
}

#[test]
fn partial_native_option_values_keep_the_effect_walk_unreadable() {
    super::install_surfaces();
    // Software value-carrier contract: opaque counted bytes and a partial
    // array-name root do not become logical option syntax or a worker grant.
    let spec = subst();
    for word in [
        InvocationWord::KnownBytes(b"-nocommands"),
        InvocationWord::KnownBytes(&[0xff]),
        InvocationWord::ArrayElementName {
            root: "-nocommands",
        },
    ] {
        let words = [word, InvocationWord::Literal("$value")];
        let answer = option_effects(
            spec.options,
            spec.option_effect_families,
            InvocationArguments::structured(&words),
            spec.reserved_trailing_words,
            None,
        );
        assert!(!answer.complete);
        assert_eq!(answer.substitution_kinds(), SubstitutionKinds::ALL);
    }
    assert!(effects(spec, &["-nocommands", "$value"]).complete);
}

#[test]
fn fp_a_computed_switch_word_is_unreadable() {
    super::install_surfaces();
    let spec = subst();
    let words = [InvocationWord::Dynamic, InvocationWord::Literal("x")];
    let answer = option_effects(
        spec.options,
        spec.option_effect_families,
        InvocationArguments::structured(&words),
        spec.reserved_trailing_words,
        None,
    );
    assert!(!answer.complete);
    assert_eq!(answer.substitution_kinds(), SubstitutionKinds::ALL);
    // A spelling-only caller passes the computed word's source text; it
    // is not an option, and every word before the operand must be one.
    assert_eq!(kinds(&["$opt", "x"]), SubstitutionKinds::ALL);
    assert_eq!(kinds(&["-nocommands", "$opt", "x"]), SubstitutionKinds::ALL);
    // An expansion where an option could have been.
    let expanded = [
        InvocationWord::Literal("-nocommands"),
        InvocationWord::Expanded,
    ];
    assert!(
        !option_effects(
            spec.options,
            spec.option_effect_families,
            InvocationArguments::structured(&expanded),
            spec.reserved_trailing_words,
            None,
        )
        .complete
    );
    // No operand at all: nothing is scanned, so nothing narrows.
    assert_eq!(kinds(&[]), SubstitutionKinds::ALL);
    assert_eq!(kinds(&["-nocommands"]), SubstitutionKinds::ALL);
}

fn lsearch() -> &'static tcl_registry::CommandSpec {
    shipped("lsearch")
}

#[test]
fn lsearch_last_style_wins() {
    super::install_surfaces();
    let spec = lsearch();
    let language = |args: &[&str]| effects(spec, args).pattern_language();
    assert_eq!(language(&["{a b}", "a*"]), Some(PatternType::Glob));
    assert_eq!(
        language(&["-regexp", "{a b}", "a+"]),
        Some(PatternType::Regex)
    );
    assert_eq!(language(&["-exact", "{a b}", "a+"]), None);
    assert_eq!(language(&["-sorted", "{a b}", "a+"]), None);
    assert_eq!(
        language(&["-regexp", "-glob", "{a b}", "a*"]),
        Some(PatternType::Glob)
    );
    assert_eq!(language(&["-regexp", "-exact", "{a b}", "a+"]), None);
    assert_eq!(
        language(&["-exact", "-regexp", "{a b}", "a+"]),
        Some(PatternType::Regex)
    );
    // A value-taking option consumes its value word, abbreviated or not.
    let answer = effects(spec, &["-sta", "2", "{a b c}", "b*"]);
    assert_eq!(answer.option_end, 2);
    assert_eq!(answer.pattern_language(), Some(PatternType::Glob));
}

/// `lsearch -regexp -glob` searches the list `-regexp` for the glob
/// pattern `-glob`: Tcl scans options only while both operands remain.
#[test]
fn lsearch_regexp_glob_scans_no_option_past_the_reserved_words() {
    super::install_surfaces();
    let spec = lsearch();
    let answer = effects(spec, &["-regexp", "-glob"]);
    assert!(answer.complete);
    assert_eq!(answer.option_end, 0);
    assert_eq!(answer.pattern_language(), Some(PatternType::Glob));
    // The unsupported `--` and an unknown switch are unreadable.
    assert!(!effects(spec, &["--", "{a b}", "a+"]).complete);
    assert!(!effects(spec, &["-unknown", "{a b}", "a+"]).complete);
}

fn switch() -> &'static tcl_registry::CommandSpec {
    shipped("switch")
}

#[test]
fn switch_dash_dash_ends_options() {
    super::install_surfaces();
    let spec = switch();
    let answer = effects(spec, &["-glob", "--", "-x", "{a b}"]);
    assert!(answer.complete);
    assert_eq!(answer.option_end, 2);
    assert!(answer.ended_by_marker);
    assert_eq!(answer.selection(), Some(CaseMatchMode::Glob));
    assert_eq!(answer.value(EffectAxis::CaseSensitivity), Some(false));
    // Without `--` the scan stops at the first non-option word.
    let plain = effects(spec, &["-regexp", "-nocase", "subject", "{a b}"]);
    assert_eq!(plain.option_end, 2);
    assert_eq!(plain.selection(), Some(CaseMatchMode::Regexp));
    assert_eq!(plain.value(EffectAxis::CaseSensitivity), Some(true));
    // With no mode option the family's base decides.
    let default = effects(spec, &["subject", "{a b}"]);
    assert_eq!(default.selection(), Some(CaseMatchMode::Exact));
}

#[test]
fn regexp_layout_effects_are_reported_as_shifts() {
    super::install_surfaces();
    // Implementation contract: naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    for (provider, supports_about) in [
        ("tcl8.4", true),
        ("tcl8.5", true),
        ("tcl8.6", true),
        ("tcl9.0", true),
        ("tcl9.1", true),
        ("jim", false),
    ] {
        let generation = tcl_registry::model::ingress::resolve_known_environment(provider)
            .expect("selected provider is known")
            .default_context_registry();
        let context = generation.context();
        let registry = generation.commands();
        let spec = context
            .resolve_spec(registry.facts(), "regexp")
            .expect("provider has regexp metadata");
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            registry.profile().expect("provider owns its profile"),
        );
        let effects = |arguments: &[&str]| {
            option_effects_with(
                spec.options,
                spec.option_effect_families,
                InvocationArguments::literals(arguments).with_dialect(dialect),
                spec.reserved_trailing_words,
                Some(context.authoring_query()),
                spec.prefix_matching,
            )
        };
        let inline = effects(&["-inline", "a(b)", "ab"]);
        assert!(inline.complete, "{provider}: {inline:?}");
        assert!(inline.suppresses(ArgRole::VarWrite));
        assert_eq!(inline.reserved_trailing_words(), None);

        let about = effects(&["-about", "a(b)"]);
        assert_eq!(about.complete, supports_about, "{provider}: {about:?}");
        assert!(!about.suppresses(ArgRole::VarWrite));
        assert_eq!(
            about.reserved_trailing_words(),
            supports_about.then_some(1),
            "{provider}: {about:?}"
        );
        if supports_about {
            assert_eq!(about.option_end, 1);
        }

        // After the selected terminator, -inline is the pattern.
        let ended = effects(&["--", "-inline", "s", "v"]);
        assert!(ended.complete, "{provider}: {ended:?}");
        assert!(ended.ended_by_marker);
        assert_eq!(ended.shifts.len(), 0);
        assert_eq!(ended.option_end, 1);
    }
}
