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

//! Convert a constant-mapping `switch` to a `dict` lookup.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, LineIndex};
#[cfg(test)]
use tcl_source::segment::segment_commands_with_offset_and_config;

use super::source_rewrite::{RewriteObligation, select};
use super::{RefactorEdit, Refactoring};
use crate::code_actions::ActionKind;

/// A parsed single-command arm body.
enum BranchBody {
    /// `set var value` → `(var, raw_value)`.
    Set(String, String),
    /// `return value` → `raw_value`.
    Return(String),
}

/// Parse a single-command switch-branch body via the tokeniser: the
/// value keeps its original source span (quotes / braces intact) so the
/// generated dict preserves the literal.
///
/// `config` is the document's [`LexerConfig`]; this extracted arm selects
/// its nested projection without changing the retained parent input.
#[cfg(test)]
fn parse_branch_assignment(body_text: &str, config: LexerConfig) -> Option<BranchBody> {
    let commands = segment_commands_with_offset_and_config(body_text, 0, config.nested());
    if commands.len() != 1 || commands[0].texts.is_empty() {
        return None;
    }
    let cmd = &commands[0];
    let words = super::configured_command_words(body_text, cmd, config.nested())?;
    let raw = |index: usize| -> Option<String> {
        body_text
            .get(words.get(index)?.span().as_range())
            .map(str::to_owned)
    };
    if cmd.texts[0] == "set" && cmd.texts.len() == 3 {
        return Some(BranchBody::Set(cmd.texts[1].clone(), raw(2)?));
    }
    if cmd.texts[0] == "return" && cmd.texts.len() == 2 {
        return Some(BranchBody::Return(raw(1)?));
    }
    None
}

/// Convert a `switch` where every arm sets the same variable / returns a
/// constant into a `dict` lookup at byte offset `cursor`.
///
/// Source and Registry axes come from the complete current analysis. An
/// original handler receipt does not grant inserted stores or evaluation
/// movement; unavailable permissions return a disabled action without edits.
#[must_use]
pub fn switch_to_dict(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
    let config = current.config();
    let (cmd, obligation) = select(
        source,
        cursor,
        analysis,
        tcl_registry::hooks::LoweringHookId::Switch,
        RewriteObligation::FreshStoreAndInsertion,
    )?;
    let original = super::original_exact_case_source_at_analysis(
        source,
        analysis,
        cmd.argv.first()?.span.start(),
    )?;
    if let Some(obligation) = obligation {
        return Some(obligation.refusal("Convert to dict lookup"));
    }
    let subject = original.subject().try_text().ok()?;
    let walk = super::FrameWalk::new(source, analysis)?;
    let selected = super::source_rewrite::mapping_arms(&walk, source, &cmd)?;
    if selected.len() != original.pairs().len() {
        return None;
    }
    let pairs = original
        .pairs()
        .iter()
        .zip(&selected)
        .map(|((pattern, body), selected)| {
            (selected.body_text()? == body).then_some(())?;
            let (target, value) = selected.assignment()?;
            Some((
                pattern.clone(),
                match target {
                    Some(target) => BranchBody::Set(target, value),
                    None => BranchBody::Return(value),
                },
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let arms = assemble_arms(pairs)?;
    if arms.dict_entries.len() < 2 {
        return None;
    }

    let indent = source
        .split('\n')
        .nth(line_index.line_at(cmd.span.start()) as usize)
        .map_or("", super::line_indent);
    let replacement = build_dict_replacement(&arms, subject, indent, config)?;
    let (start, end) =
        super::FrameWalk::new(source, analysis)?.command_span_offsets(source, &cmd)?;
    let title = if arms.use_return {
        "Convert to dict lookup".to_owned()
    } else {
        format!("Convert to dict lookup on '{}'", arms.target_var)
    };
    let proposal = Refactoring {
        title,
        edits: vec![RefactorEdit {
            start,
            end,
            new_text: replacement,
        }],
        kind: ActionKind::RefactorRewrite,
        data_group: None,
        disabled: None,
    };
    let final_head = if arms.default_value.is_some() {
        "if"
    } else if arms.use_return {
        "return"
    } else {
        "set"
    };
    proposal.check_replacement(source, |postimage| {
        check_dict_replacement(postimage, final_head, config)
    })?;
    Some(proposal)
}

fn check_dict_replacement(source: &str, final_head: &str, config: LexerConfig) -> Option<()> {
    use super::source_rewrite::script_word_spellings;
    let words = script_word_spellings(source, config)?;
    let [initialiser, branch] = words.as_slice() else {
        return None;
    };
    let ["set", _, expression] = initialiser.as_slice() else {
        return None;
    };
    let body = expression.strip_prefix('[')?.strip_suffix(']')?;
    let commands = script_word_spellings(body, config.nested())?;
    let [create] = commands.as_slice() else {
        return None;
    };
    (create.starts_with(&["dict", "create"]) && branch.first() == Some(&final_head)).then_some(())
}

/// The arms of a convertible switch, all of one shape.
struct ParsedArms {
    target_var: String,
    use_return: bool,
    dict_entries: Vec<(String, String)>,
    default_value: Option<String>,
}

/// Parse every arm, requiring a single uniform `set VAR …` / `return …`
/// shape.  Returns `None` on a fallthrough marker, a body that is neither
/// form, or a mixed shape.
#[cfg(test)]
fn parse_arms(pairs: &[(String, String)], config: LexerConfig) -> Option<ParsedArms> {
    assemble_arms(
        pairs
            .iter()
            .map(|(pattern, body)| Some((pattern.clone(), parse_branch_assignment(body, config)?)))
            .collect::<Option<Vec<_>>>()?,
    )
}

fn assemble_arms(pairs: Vec<(String, BranchBody)>) -> Option<ParsedArms> {
    let mut target_var: Option<String> = None;
    let mut use_return = false;
    let mut dict_entries: Vec<(String, String)> = Vec::new();
    let mut default_value: Option<String> = None;

    for (pattern, body) in pairs {
        let value = match body {
            BranchBody::Set(var, value) => {
                match &target_var {
                    None => {
                        target_var = Some(var);
                        use_return = false;
                    }
                    Some(v) if *v != var => return None,
                    _ => {}
                }
                if use_return {
                    return None;
                }
                value
            }
            BranchBody::Return(value) => {
                match &target_var {
                    None => {
                        target_var = Some("__return__".to_owned());
                        use_return = true;
                    }
                    Some(_) if !use_return => return None,
                    _ => {}
                }
                value
            }
        };
        if pattern == "default" {
            default_value = Some(value);
        } else {
            dict_entries.push((pattern.clone(), value));
        }
    }

    Some(ParsedArms {
        target_var: target_var?,
        use_return,
        dict_entries,
        default_value,
    })
}

/// Completed literal keys enter proposed Tcl source through the shared list
/// renderer, then the same selected source grammar verifies one literal word.
fn literal_pattern_source(value: &str, config: LexerConfig) -> Option<String> {
    let proposed = tcl_syntax::list::list_element(value);
    tcl_syntax::word_rules::lexical_unicode_source_word_matches(&proposed, value, config.nested())
        .then_some(proposed)
}

/// Build the `dict create` + lookup replacement from the parsed arms.
fn build_dict_replacement(
    arms: &ParsedArms,
    subject: &str,
    indent: &str,
    config: LexerConfig,
) -> Option<String> {
    let dict_items = arms
        .dict_entries
        .iter()
        .map(|(k, v)| Some(format!("{} {v}", literal_pattern_source(k, config)?)))
        .collect::<Option<Vec<_>>>()?
        .join(" ");
    let dict_name = if arms.use_return {
        "result_map".to_owned()
    } else {
        format!("{}_map", arms.target_var)
    };
    let target_var = literal_pattern_source(&arms.target_var, config)?;
    let dict_word = literal_pattern_source(&dict_name, config)?;
    let dict_reference = tcl_syntax::naming::scalar_source_reference(&dict_name, config, false)?;

    let mut parts: Vec<String> = vec![format!("set {dict_word} [dict create {dict_items}]")];
    if let Some(default) = &arms.default_value {
        parts.push(format!(
            "{indent}if {{[dict exists {dict_reference} {subject}]}} {{"
        ));
        if arms.use_return {
            parts.push(format!(
                "{indent}    return [dict get {dict_reference} {subject}]"
            ));
            parts.push(format!("{indent}}} else {{"));
            parts.push(format!("{indent}    return {default}"));
        } else {
            parts.push(format!(
                "{indent}    set {target_var} [dict get {dict_reference} {subject}]"
            ));
            parts.push(format!("{indent}}} else {{"));
            parts.push(format!("{indent}    set {target_var} {default}"));
        }
        parts.push(format!("{indent}}}"));
    } else if arms.use_return {
        parts.push(format!(
            "{indent}return [dict get {dict_reference} {subject}]"
        ));
    } else {
        parts.push(format!(
            "{indent}set {target_var} [dict get {dict_reference} {subject}]"
        ));
    }
    Some(parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_dictionary_initialisation_and_result_command() {
        let config = LexerConfig::default();
        assert!(
            check_dict_replacement(
                "set map [dict create a 1]; return [dict get $map $x]",
                "return",
                config
            )
            .is_some()
        );
        assert!(
            check_dict_replacement(
                "set map [list a 1]; return [dict get $map $x]",
                "return",
                config
            )
            .is_none()
        );
        assert!(
            check_dict_replacement(
                "set map [dict create a 1]; puts [dict get $map $x]",
                "return",
                config
            )
            .is_none()
        );
    }
}

#[cfg(test)]
mod original_arm_value_geometry_tests {
    use super::*;

    #[test]
    fn switch_branch_values_keep_complete_original_variable_and_compound_words() {
        let config = LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
        for value in [
            "${value}",
            "prefix${value}suffix",
            "\"prefix ${value} suffix\"",
            "{}",
        ] {
            let body = format!("return {value}");
            let Some(BranchBody::Return(raw)) = parse_branch_assignment(&body, config) else {
                panic!("complete original return proposal");
            };
            assert_eq!(raw, value);
            let body = format!("set output {value}");
            let Some(BranchBody::Set(name, raw)) = parse_branch_assignment(&body, config) else {
                panic!("complete original set proposal");
            };
            assert_eq!(name, "output");
            assert_eq!(raw, value);
        }
        assert!(parse_branch_assignment("return ${unterminated", config).is_none());
    }
}
