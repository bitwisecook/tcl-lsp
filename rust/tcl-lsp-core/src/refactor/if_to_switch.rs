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

//! Convert an `if`/`elseif` equality chain to a `switch` statement.

use crate::original_invocation::schema_clause_plan;
use tcl_compiler::analyser::AnalysisResult;
use tcl_dialect::model::SurfaceQuery;
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_registry::ArgRole;
use tcl_registry::option_effect::{EffectAxis, OptionEffectKind};
use tcl_registry::spec::{CaseMatchMode, PatternWords};

use super::datagroup::ScalarVariableSourceSyntax;
use super::equality_source::scalar_string_equality as parse_eq_test;

use super::{RefactorEdit, Refactoring};
use crate::code_actions::ActionKind;
use tcl_ide_edit::refactor::source_rewrite::{
    RewriteObligation, generated_script_words, reindent_script, script_word_spellings, select,
    selected_proposed_spec,
};

/// Render literal pattern data through the shared list and source-word owners.
fn render_switch_pattern(value: &str, config: LexerConfig) -> Option<String> {
    let spelling = tcl_syntax::list::list_element(value);
    let container = format!("{{{spelling}}}");
    if !tcl_syntax::word_rules::lexical_unicode_source_word_matches(
        &container,
        &spelling,
        config.nested(),
    ) {
        return None;
    }
    let values = tcl_syntax::word_rules::WordValueRules::from_config(&config)
        .split_list(&spelling)
        .ok()?;
    (values.len() == 1 && values[0].as_ref() == value).then_some(spelling)
}

/// Convert an `if`/`elseif` chain at byte offset `cursor` to a `switch`.
///
/// The complete current analysis supplies Registry and source grammar axes.
/// Changing branch evaluation requires its own independent permission.
#[must_use]
pub fn if_to_switch(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    let (cmd, obligation) = select(
        source,
        cursor,
        analysis,
        tcl_registry::hooks::LoweringHookId::If,
        RewriteObligation::ControlFlowEvaluation,
    )?;
    if let Some(obligation) = obligation {
        return Some(obligation.refusal("Convert if chain to switch"));
    }
    let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
    let config = current.config();
    let spec = selected_proposed_spec(analysis, current.registry(), cmd.span.start(), "switch")?;
    let availability = analysis.resolved_input.as_ref()?.availability_context();
    let layout = ExactSwitchLayout::for_spec(spec, Some(availability.authoring_query()))?;
    let mut expression = tcl_syntax::expr::parser::ExprParseContext::for_profile(
        analysis.resolved_input.as_ref()?.unit_profile(),
    );
    expression.lexer_grammar = config.grammar_over(expression.lexer_grammar);
    // Walk the chain through `if`'s own clause grammar — the condition and
    // body of each `if` / `elseif` clause, and the default (`else`, or its
    // optional-keyword bare final body) — rather than comparing keyword
    // spellings by hand; a structural defect (a stray word, a chain the
    // grammar cannot parse) declines the conversion.
    let context = current.context();
    let original = crate::original_invocation::source_registry_words(source, analysis, &cmd)?;
    let plan = original.with_source_schema(&context, schema_clause_plan)??;
    if plan.defect.is_some() {
        return None;
    }

    // Parse the if/elseif chain: `if cond body ?elseif cond body?... ?else body?`.
    let mut branches: Vec<(String, String)> = Vec::new(); // (value, body)
    let mut else_body: Option<String> = None;
    let mut target_var: Option<ScalarVariableSourceSyntax> = None;

    let literal_operand = |role: usize| {
        let word = original.operands.get(role)?.as_ref()?.word.as_ref()?;
        String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
            word,
        )?)
        .ok()
    };
    for clause in &plan.clauses {
        let body = literal_operand(clause.operand(ArgRole::Body)?)?;
        if clause.is_default {
            else_body = Some(body);
            continue;
        }
        let condition = literal_operand(clause.operand(ArgRole::Expr)?)?;
        let parsed = parse_eq_test(&condition, config, &expression)?;
        match &target_var {
            None => target_var = Some(parsed.subject.clone()),
            Some(v) if v.name() != parsed.subject.name() => return None,
            _ => {}
        }
        if parsed.negated {
            return None;
        }
        branches.push((parsed.value, body));
    }

    let target_var = target_var?;
    if branches.len() < 2 {
        return None;
    }

    // Build the switch statement.
    let lines: Vec<&str> = source.split('\n').collect();
    let cmd_line = line_index.line_at(cmd.span.start());
    let indent = lines
        .get(cmd_line as usize)
        .map_or("", |l| super::line_indent(l));
    let replacement = render_switch(
        layout,
        &target_var,
        &branches,
        else_body.as_deref(),
        indent,
        config,
    )?;

    let (start, end) =
        super::FrameWalk::new(source, analysis)?.command_span_offsets(source, &cmd)?;
    let proposal = Refactoring {
        title: format!("Convert to switch on {}", target_var.reference()),
        edits: vec![RefactorEdit {
            start,
            end,
            new_text: replacement,
        }],
        kind: ActionKind::RefactorRewrite,
        data_group: None,
        disabled: None,
    };
    proposal.check_replacement(source, |replacement| {
        check_switch(
            layout,
            replacement,
            &target_var,
            &branches,
            else_body.as_deref(),
            config,
        )
    })?;
    Some(proposal)
}

#[derive(Clone, Copy)]
struct ExactSwitchLayout {
    head: &'static str,
    exact: &'static str,
    end_options: &'static str,
    fallback: &'static str,
    fallthrough: Option<&'static str>,
}

impl ExactSwitchLayout {
    fn for_spec(
        spec: &tcl_registry::CommandSpec,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<Self> {
        let case = spec.case_list?;
        let [fallback] = case.exhaustive_keyword_patterns else {
            return None;
        };
        if spec.lowering_hook != Some(tcl_registry::hooks::LoweringHookId::Switch)
            || case.subject_args != 1
            || !case.clause_flags.is_empty()
            || !case.keyword_patterns_require_final
            || case.pattern_words != PatternWords::Single
        {
            return None;
        }
        let options = spec.option_specs(dialect);
        let select = |kind| {
            options
                .iter()
                .find(|option| option.effect.is_some_and(|effect| effect.kind == kind))
                .map(|option| option.name)
        };
        Some(Self {
            head: spec.name,
            exact: select(OptionEffectKind::Selects(EffectAxis::Selection(
                CaseMatchMode::Exact,
            )))?,
            end_options: select(OptionEffectKind::EndsOptions)?,
            fallback,
            fallthrough: case.fallthrough_body,
        })
    }

    fn default_script<'a>(
        self,
        branches: &[(String, String)],
        else_body: Option<&'a str>,
    ) -> Option<&'a str> {
        else_body.or_else(|| {
            branches
                .last()
                .is_some_and(|(pattern, _)| pattern == self.fallback)
                .then_some("")
        })
    }
}

fn render_switch(
    layout: ExactSwitchLayout,
    subject: &ScalarVariableSourceSyntax,
    branches: &[(String, String)],
    else_body: Option<&str>,
    indent: &str,
    config: LexerConfig,
) -> Option<String> {
    let inner = format!("{indent}    ");
    let fallback = layout.default_script(branches, else_body);

    let mut parts: Vec<String> = vec![format!(
        "{} {} {} {} {{",
        layout.head,
        layout.exact,
        layout.end_options,
        subject.reference(),
    )];
    for (value, body) in branches {
        let body_trimmed = reindent_script(body, &format!("{inner}    "), config.nested())?;
        parts.push(format!(
            "{inner}{} {{",
            render_switch_pattern(value, config)?
        ));
        parts.push(body_trimmed);
        parts.push(format!("{inner}}}"));
    }
    if let Some(eb) = fallback {
        let body_trimmed = reindent_script(eb, &format!("{inner}    "), config.nested())?;
        parts.push(format!("{inner}{} {{", layout.fallback));
        parts.push(body_trimmed);
        parts.push(format!("{inner}}}"));
    }
    parts.push(format!("{indent}}}"));
    Some(parts.join("\n"))
}

fn check_switch(
    layout: ExactSwitchLayout,
    replacement: &str,
    subject: &ScalarVariableSourceSyntax,
    branches: &[(String, String)],
    else_body: Option<&str>,
    config: LexerConfig,
) -> Option<()> {
    use tcl_syntax::word_rules::original_static_word_unicode_value;

    let parsed = generated_script_words(replacement, config)?;
    let [command] = parsed.as_slice() else {
        return None;
    };
    let [head, mode, end_options, operand, body] = command.words.as_slice() else {
        return None;
    };
    if [
        head.bytes(),
        mode.bytes(),
        end_options.bytes(),
        operand.bytes(),
    ] != [
        layout.head.as_bytes(),
        layout.exact.as_bytes(),
        layout.end_options.as_bytes(),
        subject.reference().as_bytes(),
    ] {
        return None;
    }
    let data = String::from_utf8(original_static_word_unicode_value(body)?).ok()?;
    let values = tcl_syntax::word_rules::WordValueRules::from_config(&config)
        .split_list(&data)
        .ok()?;
    let fallback = layout.default_script(branches, else_body);
    let expected = branches
        .iter()
        .map(|(pattern, body)| (pattern.as_str(), body.as_str()))
        .chain(fallback.map(|body| (layout.fallback, body)));
    if values.len() != 2 * expected.clone().count() {
        return None;
    }
    values
        .as_chunks::<2>()
        .0
        .iter()
        .zip(expected)
        .try_for_each(|(actual, (pattern, body))| {
            (actual[0].as_ref() == pattern
                && layout.fallthrough != Some(actual[1].as_ref())
                && script_word_spellings(actual[1].as_ref(), config.nested())?
                    == script_word_spellings(body, config.nested())?)
            .then_some(())
        })
}

#[cfg(test)]
mod shared_expression_equality_tests {
    use super::*;

    #[test]
    fn recheck_preserves_words_and_the_last_literal_default_pattern() {
        let config = LexerConfig::for_dialect("tcl8.6");
        let layout = super::ExactSwitchLayout {
            head: "switch",
            exact: "-exact",
            end_options: "--",
            fallback: "default",
            fallthrough: Some("-"),
        };
        let subject = crate::refactor::scalar_variable_source_syntax("$x", config).unwrap();
        let branches = [
            ("a".to_owned(), "puts {line one\n line two}".to_owned()),
            ("default".to_owned(), "puts last".to_owned()),
        ];
        let proposal = super::render_switch(layout, &subject, &branches, None, "", config).unwrap();
        assert!(
            proposal.contains("puts {line one\n line two}"),
            "{proposal}"
        );
        assert_eq!(proposal.matches("default {").count(), 2, "{proposal}");
        assert!(
            super::check_switch(layout, &proposal, &subject, &branches, None, config).is_some()
        );
        let corrupt = proposal.replace(" line two", "  line two");
        assert!(super::check_switch(layout, &corrupt, &subject, &branches, None, config).is_none());
    }

    #[test]
    fn switch_conditions_use_original_expression_topology_and_literal_values() {
        let jim = tcl_dialect::DialectProfile::projected_from_point(
            "jim",
            &[],
            "Jim",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        );
        let profiles = tcl_dialect::TclVersion::ALL
            .into_iter()
            .map(|version| {
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap()
            })
            .chain(std::iter::once(&jim));
        for profile in profiles {
            let dialect = profile.name;
            let config = LexerConfig::from_grammar(profile.grammar);
            let context = tcl_syntax::expr::parser::ExprParseContext::for_profile(profile);
            for (condition, value, negated) in [
                (r#"$x eq "a||b""#, "a||b", false),
                (r"$x eq {$value}", "$value", false),
                (r"$x eq {{a}}", "{a}", false),
                (r#""a" eq "$x""#, "a", false),
                (r"!($x ne {a})", "a", false),
                (r"$x ne {a}", "a", true),
                (r#"$x == "GET""#, "GET", false),
                (r#"$x != "GET""#, "GET", true),
            ] {
                let parsed = parse_eq_test(condition, config, &context)
                    .expect("scalar and fixed original string operands");
                assert_eq!(parsed.subject.name(), "x", "{dialect}: {condition}");
                assert_eq!(parsed.value, value);
                assert_eq!(parsed.negated, negated);
                let pattern = render_switch_pattern(value, config).unwrap();
                let values = tcl_syntax::word_rules::WordValueRules::from_config(&config)
                    .split_list(&pattern)
                    .unwrap();
                assert_eq!(values[0].as_ref(), value);
            }
            for condition in [
                r"$x == 1",
                r"$x != 1",
                r#"$x == "01""#,
                r#"$x == " 1 ""#,
                r#"$x == "1e0""#,
                r#"{$x eq "a"}"#,
                r#"$x eq "$y""#,
                r#""$x.tail" eq "a""#,
                r#"$a(k) eq "a""#,
            ] {
                assert!(
                    parse_eq_test(condition, config, &context).is_none(),
                    "{dialect}: {condition}"
                );
            }
        }
    }
}
