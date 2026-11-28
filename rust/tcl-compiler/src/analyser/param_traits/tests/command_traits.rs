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

//! The trait each command gives a parameter: evaluation, loops, `upvar`, dynamic-name locals, command substitutions, reference components and value copies.

use super::*;

fn lexical_reference_values<'p>(
    source_word: &str,
    parameters: &[&'p str],
    config: LexerConfig,
) -> ArgumentValues<'p> {
    let registry = CommandRegistry::build_default();
    let source = format!("command {source_word}");
    let commands = segment_commands_with_offset_and_config(&source, 0, config);
    assert_eq!(commands.len(), 1);
    let parameters = parameters.iter().copied().collect();
    ArgumentValues::lexical(
        &source,
        &commands[0],
        &parameters,
        &Aliases::default(),
        config,
        &registry,
    )
}

#[test]
fn extract_var_name_simple() {
    let parameters = ["foo", "1abc"];
    let whole =
        |source| lexical_reference_values(source, &parameters, LexerConfig::default()).argument(0);
    assert_eq!(whole("$foo"), Some("foo"));
    assert_eq!(whole("${foo}"), Some("foo"));
    assert_eq!(whole("foo"), None);
    assert_eq!(whole("$"), None);
    assert_eq!(whole("$1abc"), Some("1abc"));
}

/// The *deep* pass
/// (`infer_param_traits_deep`, which alone recurses into braced body
/// arguments) must reach real commands *inside* an `apply` lambda body,
/// not misread the whole `{argList} {body}` blob as one script (which
/// would treat the parameter word as a command name and never find the
/// `eval` at all) — mirrors `declarations_deep_recurse_through_declared_body_args`,
/// swapping the registry-known `apply`/`LambdaLiteral` shape in for a
/// stub-declared `Body` shape. The lambda's own param is `x`, bound to
/// the literal `1` — an enclosing `body` param is neither the lambda's
/// param nor forwarded into the call, so it must record nothing: a lambda
/// body runs in a fresh frame, and a same-named enclosing param is not
/// implicitly in scope there.
#[test]
fn eval_inside_apply_lambda_body_does_not_leak_to_unrelated_enclosing_param() {
    let registry = CommandRegistry::build_default();
    let traits = infer_param_traits_deep(
        &["body"],
        "apply {x {eval $body}} 1",
        env_for(&registry, LexerConfig::default()),
    );
    assert!(
        !traits
            .get("body")
            .is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "an apply lambda's fresh frame must not leak a same-named \
             enclosing param's trait when that param is never forwarded \
             into the call; got {traits:?}"
    );
}

#[test]
fn trait_inference_is_dialect_aware_via_expand_syntax() {
    // `extract_commands` / `scan_deep` re-segment under the document
    // dialect, so the body's `{*}` is the expansion operator on 8.5+
    // but a literal brace word on 8.4.  `eval {*}$p` is therefore
    // `eval $p` (→ `p` is Eval) on 9.0 but `eval` of the single
    // composite word `{*}$p` (no clean `$p`, no trait) on 8.4.
    let registry = CommandRegistry::build_default();
    let on = infer(&["p"], "eval {*}$p");
    assert!(
        on.get("p").is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "9.0 expands `{{*}}` → eval $p → Eval: {on:?}",
    );
    let off = infer_param_traits(
        &["p"],
        "eval {*}$p",
        env_for(&registry, LexerConfig::for_dialect("tcl8.4")),
    );
    assert!(
        off.get("p")
            .is_none_or(|s| !s.contains(&ProcArgTrait::Eval)),
        "8.4 treats `{{*}}` as literal → no clean $p → no Eval: {off:?}",
    );
}

#[test]
fn var_substitutions_finds_compound_components() {
    let parameters = ["v", "k", "escaped", "1backref"];
    let components = |source| {
        lexical_reference_values(source, &parameters, LexerConfig::default())
            .components
            .remove(1)
    };
    assert_eq!(components("$v"), vec!["v"]);
    assert_eq!(components("${v}($k)"), vec!["v", "k"]);
    assert_eq!(components("$v($k)"), vec!["v", "k"]);
    assert_eq!(components("arr($k)"), vec!["k"]);
    assert_eq!(components("literal"), Vec::<&str>::new());
    assert_eq!(components("\\$escaped"), Vec::<&str>::new());
    assert_eq!(components("$1backref"), vec!["1backref"]);
}

#[test]
fn original_parameter_reference_parts_keep_configured_names_and_literal_indices() {
    let parameters = [
        "1abc", "", "odd name", "caf", "café", "a{b", "a{b}c", "v", "k", "arr",
    ];
    for (dialect, unicode, nested) in [
        ("tcl8.6", false, false),
        ("tcl9.1", false, true),
        ("jim", true, false),
    ] {
        let profile = tcl_registry::model::ingress::resolve_known_environment(dialect)
            .expect("selected original reference grammar environment")
            .unit_profile();
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let values = |word| lexical_reference_values(word, &parameters, config);
        for (word, expected) in [
            ("$1abc", Some("1abc")),
            ("${}", Some("")),
            ("${odd name}", Some("odd name")),
            ("\"$1abc\"", Some("1abc")),
            ("{$1abc}", None),
            ("\\$1abc", None),
        ] {
            assert_eq!(values(word).argument(0), expected, "{dialect}/{word}");
        }
        assert_eq!(values("$café").argument(0), unicode.then_some("café"));
        assert_eq!(
            values("$café").argument_components(0),
            if unicode {
                &["café"][..]
            } else {
                &["caf"][..]
            }
        );
        assert_eq!(values("${a{b}c}").argument(0), nested.then_some("a{b}c"));
        assert_eq!(
            values("${a{b}c}").argument_components(0),
            if nested { &["a{b}c"][..] } else { &["a{b"][..] }
        );
        assert_eq!(values("$arr($k)").argument_components(0), &["arr", "k"]);
        assert_eq!(values("${arr($k)}").argument_components(0), [] as [&str; 0]);
        assert_eq!(
            values("[set $café]").argument_components(0),
            if unicode {
                &["café"][..]
            } else {
                &["caf"][..]
            },
        );
        assert_eq!(
            values("[set ${a{b}c}]").argument_components(0),
            if nested { &["a{b}c"][..] } else { &["a{b"][..] },
        );
        assert!(values("${arr($k)}").argument(0).is_none());
        assert_eq!(values("{$arr($k)}").argument_components(0), [] as [&str; 0]);
    }
}

#[test]
fn original_parameter_reference_components_keep_lexical_scalar_names() {
    let parameters = ["p", "p(key)", "p($k)", "k", "after"];
    for dialect in ["tcl8.6", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_known_environment(dialect)
            .unwrap()
            .unit_profile();
        let config = LexerConfig::for_file_grammar(profile.grammar);
        for (source, expected) in [
            ("${p(key)}", vec!["p(key)"]),
            ("${p($k)}", vec!["p($k)"]),
            ("$p(key)", vec!["p"]),
            ("$p($k)", vec!["p", "k"]),
            ("prefix-${p(key)}", vec!["p(key)"]),
            ("[set ${p(key)}]", vec!["p(key)"]),
            ("[set ${p($k)}]", vec!["p($k)"]),
            ("[set $p($k)]", vec!["p", "k"]),
            ("$p([set ${p(key)}])", vec!["p", "p(key)"]),
            ("[set ${p(key)}]$after", vec!["p(key)", "after"]),
            ("[set [set [set ${p(key)}]]]", vec!["p(key)"]),
            ("[set {${p(key)}}]", vec![]),
            ("{${p(key)}}", vec![]),
            ("\\${p(key)}", vec![]),
        ] {
            let values = lexical_reference_values(source, &parameters, config);
            assert_eq!(
                values.argument_components(0),
                expected,
                "{dialect}/{source}"
            );
        }
        assert!(
            lexical_reference_values("${p(key)}", &parameters, config)
                .argument(0)
                .is_none()
        );
    }
}

#[test]
fn original_parameter_reference_parts_refuse_changed_segment_presentations() {
    let config = LexerConfig::default();
    let registry = CommandRegistry::build_default();
    let original = "command $old";
    let commands = segment_commands_with_offset_and_config(original, 0, config);
    let parameters = HashSet::from(["old", "new"]);
    let aliases = Aliases::default();
    let valid = ArgumentValues::lexical(
        original,
        &commands[0],
        &parameters,
        &aliases,
        config,
        &registry,
    );
    assert_eq!(valid.argument(0), Some("old"));
    let changed = ArgumentValues::lexical(
        "command $new",
        &commands[0],
        &parameters,
        &aliases,
        config,
        &registry,
    );
    assert!(changed.argument(0).is_none());
    assert_eq!(changed.argument_components(0), [] as [&str; 0]);
    let literal = lexical_reference_values("{$old}", &["old"], config);
    assert!(literal.argument(0).is_none());
    assert_eq!(literal.argument_components(0), [] as [&str; 0]);
}
