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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::refactor::{Refactoring, inline_variable};
use tcl_lexer::LineIndex;

fn run(source: &str, cursor: u32) -> Option<String> {
    let reg = tcl_registry::model::resolve_environment("tcl8.6").default_context_registry();
    let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
    let li = LineIndex::new(source);
    inline_variable(source, cursor, &analysis, reg.commands().facts(), &li)
        .map(|r| r.try_apply(source).unwrap())
}

fn authored(source: &str) -> Option<Refactoring> {
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    inline_variable(
        source,
        0,
        &analysis,
        analysis.resolved_registry()?,
        &LineIndex::new(source),
    )
}

#[test]
fn logical_inline_keeps_original_value_and_reference_component_extents() {
    crate::install_surfaces();
    for (source, expected) in [
        ("set held ${other}\nputs ${held}", Some("puts ${other}")),
        (
            "set held VALUE\nputs pre-${held}-post",
            Some("puts pre-VALUE-post"),
        ),
        ("set held VALUE\nputs $array($held)", None),
        ("set held {literal $inert}\nputs \"$held\"", None),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let registry = analysis.resolved_registry().unwrap();
        let index = LineIndex::new(source);
        let action = inline_variable(source, 0, &analysis, registry, &index);
        if let Some(expected) = expected {
            assert_eq!(action.unwrap().try_apply(source).unwrap(), expected);
        } else {
            assert!(action.is_none());
        }
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(inline_variable(source, 0, &missing, registry, &index).is_none());
    }
}

#[test]
fn logical_inline_edits_require_current_source_and_complete_metadata_owner() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "set held VALUE\nputs $held";
    let analysis = Analyser::new().analyse(source, "tcl");
    let registry = analysis.resolved_registry().unwrap();
    let index = LineIndex::new(source);
    assert_eq!(
        inline_variable(source, 0, &analysis, registry, &index)
            .unwrap()
            .try_apply(source)
            .unwrap(),
        "puts VALUE"
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting =
        !analysis.body_lexer_config.unwrap().strict_quoting;
    let mut foreign = analysis.clone();
    let input = analysis.resolved_input.as_ref().unwrap();
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
        input.lexer_config(),
    ));
    for unavailable in [missing, stale, foreign] {
        assert!(inline_variable(source, 0, &unavailable, registry, &index).is_none());
    }
    assert!(
        inline_variable("set held OTHER\nputs $held", 0, &analysis, registry, &index).is_none()
    );
}

#[test]
fn original_inline_variable_requires_exact_definition_and_unobserved_read() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.original-variable-inline-permission
    // docs/design/analysis/name-resolution-proofs/original-variable-inline-permission.md
    // Native proof: naming.refactor.variable-inline-literal-source-values
    // docs/design/analysis/name-resolution-proofs/inline-variable-literal-source-values.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let source = "set café 7\nputs ${café}";
        let analysis = Analyser::new().analyse(source, dialect);
        let registry = analysis.resolved_registry().unwrap();
        let index = LineIndex::new(source);
        let change = inline_variable(source, 0, &analysis, registry, &index).expect(dialect);
        assert_eq!(change.try_apply(source).unwrap(), "puts 7", "{dialect}");
        assert!(inline_variable("# stale source", 0, &analysis, registry, &index).is_none());
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(inline_variable(source, 0, &missing, registry, &index).is_none());
    }
}

#[test]
fn original_inline_variable_rejects_reassigned_cells_observers_and_value_effect_movement() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.original-variable-inline-permission
    // docs/design/analysis/name-resolution-proofs/original-variable-inline-permission.md
    // Native proof: naming.refactor.variable-inline-reassignment-read
    // docs/design/analysis/name-resolution-proofs/inline-variable-reassignment-read.md
    // Native proof: naming.refactor.variable-inline-callee-upvar-read
    // docs/design/analysis/name-resolution-proofs/inline-variable-callee-upvar-read.md
    // Native proof: naming.refactor.variable-inline-modern-read-observer
    // docs/design/analysis/name-resolution-proofs/inline-variable-modern-read-observer.md
    // Native proof: naming.refactor.variable-inline-legacy-read-observer
    // docs/design/analysis/name-resolution-proofs/inline-variable-legacy-read-observer.md
    for source in [
        "set x 1; set x 2; puts $x",
        "set x [incr counter]; puts $x",
        "set x 1; unset x; set x 2; puts $x",
        "proc observer {args} {puts observed}; trace variable x r observer; set x 1; puts $x",
        "set x 1; upvar #0 x alias; set alias 2; puts $x",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let cursor = u32::try_from(source.find("set x").unwrap()).unwrap();
        assert!(
            inline_variable(
                source,
                cursor,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(source)
            )
            .is_none(),
            "{source}"
        );
    }
}

#[test]
fn no_inline_non_set() {
    crate::install_surfaces();
    assert!(run("puts \"hello\"", 0).is_none());
}

#[test]
fn logical_inline_selects_the_exact_name_operand_and_same_scope_reference() {
    crate::install_surfaces();
    let source =
        "proc first {} {set held FIRST; puts $held}; proc second {} {set held SECOND; puts $held}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let registry = analysis.resolved_registry().unwrap();
    let cursor = u32::try_from(source.find("set held SECOND").unwrap()).unwrap();
    let action = inline_variable(source, cursor, &analysis, registry, &LineIndex::new(source))
        .expect("the declaration in the selected procedure");
    assert_eq!(
        action.try_apply(source).unwrap(),
        "proc first {} {set held FIRST; puts $held}; proc second {} {; puts SECOND}"
    );

    let repeated = "set held FIRST; set held SECOND; puts $held";
    let analysis = Analyser::new().analyse(repeated, "tcl");
    let cursor = u32::try_from(repeated.find("set held SECOND").unwrap()).unwrap();
    assert!(
        inline_variable(
            repeated,
            cursor,
            &analysis,
            analysis.resolved_registry().unwrap(),
            &LineIndex::new(repeated)
        )
        .is_none()
    );

    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(
        inline_variable(
            repeated,
            0,
            &missing,
            analysis.resolved_registry().unwrap(),
            &LineIndex::new(repeated)
        )
        .is_none()
    );
    assert!(
        inline_variable(
            "# changed",
            0,
            &analysis,
            analysis.resolved_registry().unwrap(),
            &LineIndex::new("# changed")
        )
        .is_none()
    );
}

#[test]
fn logical_inline_quote_proposals_keep_the_current_binding_and_source_gates() {
    crate::install_surfaces();
    let source = "set held \"a\\\"b\"\nputs \"v:$held\"";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    assert!(analysis.allows_lexical_declaration_advice());
    let registry = analysis.resolved_registry().unwrap();
    let lines = LineIndex::new(source);
    assert_eq!(
        inline_variable(source, 0, &analysis, registry, &lines)
            .unwrap()
            .try_apply(source)
            .unwrap(),
        "puts \"v:a\\\"b\""
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(inline_variable(source, 0, &missing, registry, &lines).is_none());
    assert!(
        inline_variable(
            "set held CHANGED\nputs \"v:$held\"",
            0,
            &analysis,
            registry,
            &lines
        )
        .is_none()
    );
}

#[test]
fn conditional_intent_retains_original_rhs_and_complete_postimage() {
    crate::install_surfaces();
    let source = "set held ${other}\nputs ${held}";
    assert_eq!(
        authored(source).unwrap().try_apply(source).unwrap(),
        "puts ${other}"
    );
    let source = "set held VALUE\nputs pre-${held}-post";
    assert_eq!(
        authored(source).unwrap().try_apply(source).unwrap(),
        "puts pre-VALUE-post"
    );
}

#[test]
fn source_intent_refuses_future_reflection_and_unknown_history() {
    crate::install_surfaces();
    assert!(authored("set held VALUE\nputs $held\ninfo locals").is_none());
    assert!(authored("set held VALUE\nputs $held\nunknown_observer").is_none());
}

#[test]
fn source_intent_does_not_cross_statements_or_earlier_dynamic_operands() {
    crate::install_surfaces();
    assert!(authored("set held ${other}\nset other CHANGED\nputs $held").is_none());
    assert!(authored("set held ${other}\nputs [set other CHANGED] $held").is_none());
}

#[test]
fn conditional_inline_reborrows_nested_substitution_ancestry() {
    crate::install_surfaces();
    for source in [
        "set n 2\nputs [format %d [string repeat x $n]]",
        "proc p {} {set n 2; puts [format %d [string repeat x $n]]}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = u32::try_from(source.find("set n").unwrap()).unwrap();
        let action = inline_variable(
            source,
            cursor,
            &analysis,
            analysis.resolved_registry().unwrap(),
            &LineIndex::new(source),
        )
        .expect("conditional source intent retains genuine nested ancestry");
        assert!(
            action
                .try_apply(source)
                .unwrap()
                .contains("[string repeat x 2]")
        );
    }
}

#[test]
fn substitution_ancestry_cannot_cross_prior_commands_or_dynamic_operands() {
    crate::install_surfaces();
    for source in [
        "set n 2; puts [puts before; list $n]",
        "set n 2; puts $other [list $n]",
        "set n 2; puts [list $other] [list $n]",
        "set n 2; puts [format %d [puts before; list $n]]",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(
            inline_variable(
                source,
                0,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(source)
            )
            .is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_inline_fragments_keep_components_and_complete_receiver_words() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::resolve_environment("tcl").default_context_registry();
    for dialect in ["tcl8.6", "tcl9.1", "jim"] {
        let config = tcl_lexer::LexerConfig::for_dialect(dialect);
        for (value, receiver, expected) in [
            (r#""a\"b""#, r#""v:$held""#, Some(r#""v:a\"b""#)),
            ("{a b}", r#""v:$held""#, Some(r#""v:a b""#)),
            ("{a $b}", r#""v:$held""#, None),
            ("{a [cmd]}", r#""v:$held""#, None),
            ("{a b}", "prefix${held}", None),
            ("$other", r#""v:${held}""#, Some(r#""v:$other""#)),
            ("$other", r#""${held}suffix""#, None),
            (
                "${other}",
                r#""${held}suffix""#,
                Some(r#""${other}suffix""#),
            ),
        ] {
            let source = format!("set held {value}\nputs {receiver}");
            let input = tcl_model::input::ResolvedAnalysisInput::new(
                profile,
                profile,
                context.clone(),
                config,
            );
            let analysis = Analyser::new()
                .with_resolved_input(input)
                .analyse(&source, "tcl");
            let action = inline_variable(
                &source,
                0,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(&source),
            );
            assert_eq!(
                action.map(|action| action.try_apply(&source).unwrap()),
                expected.map(|word| format!("puts {word}")),
                "{dialect}: {source}"
            );
        }
    }
}
