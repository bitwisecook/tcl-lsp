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

use std::collections::HashSet;
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_lexer::{LexerConfig, LineIndex, TokenType, word_span_at};

use tcl_registry::CommandRegistry;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::spec::{CaseInvocation, CaseMatchMode};
use tcl_syntax::list::{list_element, split_list_in};
use tcl_syntax::naming::is_bare_var_name;

use super::{RefactorEdit, Refactoring, find_command_at};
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
/// `config` is the document's [`LexerConfig`].
fn parse_branch_assignment(
    body: &str,
    is_default: bool,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<BranchBody> {
    let commands = segment_commands_with_offset_and_config(body, 0, config);
    let [cmd] = commands.as_slice() else {
        return None;
    };
    if cmd.is_partial || cmd.expand_word.is_some() || !word_is_literal(cmd, 0) {
        return None;
    }
    let hook = registry.get(cmd.name())?.lowering_hook?;
    let raw = |index: usize| -> Option<String> {
        if !is_default && !word_is_literal(cmd, index) {
            return None;
        }
        let token = *cmd.argv.get(index)?;
        body.get(word_span_at(body, token.span).as_range())
            .map(str::to_owned)
    };
    match (hook, cmd.texts.as_slice()) {
        (LoweringHookId::Set, [_, name, _])
            if is_bare_var_name(name) && word_is_literal(cmd, 1) =>
        {
            Some(BranchBody::Set(name.clone(), raw(2)?))
        }
        (LoweringHookId::Return, [_, _]) => Some(BranchBody::Return(raw(1)?)),
        _ => None,
    }
}

fn word_is_literal(command: &SegmentedCommand, index: usize) -> bool {
    command.word_fragments.get(index).is_some_and(|fragments| {
        fragments
            .iter()
            .all(|fragment| matches!(fragment.token.kind, TokenType::Str | TokenType::Esc))
    })
}

/// Convert a `switch` where every arm sets the same variable / returns a
/// constant into a `dict` lookup at byte offset `cursor`.
///
/// `config` is the document's [`LexerConfig`], threaded into every
/// re-segmentation this transform performs.
#[must_use]
pub fn switch_to_dict(
    source: &str,
    cursor: u32,
    registry: &CommandRegistry,
    line_index: &LineIndex,
    config: LexerConfig,
) -> Option<Refactoring> {
    let cmd = find_command_at(
        source,
        cursor,
        Some(LoweringHookId::Switch.as_str()),
        registry,
        config,
    )?;
    if registry.get(cmd.name())?.lowering_hook != Some(LoweringHookId::Switch)
        || cmd.is_partial
        || cmd.expand_word.is_some()
    {
        return None;
    }

    let dictionary = LoweringHookId::Dict.as_str();
    if let Some(profile) = registry.profile() {
        crate::document_context_for_profile(profile).resolve_spec(registry, dictionary)?;
    } else {
        registry.get(dictionary)?;
    }

    let args: Vec<&str> = cmd.args().iter().map(String::as_str).collect();
    let (case, layout) =
        registry.case_invocation(cmd.name(), &args, registry.own_surface_query())?;
    if layout.mode != CaseMatchMode::Exact || layout.nocase {
        return None;
    }
    let subject_token = cmd.argv[layout.subject_index? + 1];
    let subject = source.get(word_span_at(source, subject_token.span).as_range())?;
    let pairs = literal_case_pairs(source, &cmd, layout, config)?;
    let arms = parse_arms(
        &pairs,
        case.fallthrough_body,
        case.keyword_patterns,
        registry,
        config,
    )?;
    if arms.dict_entries.len() < 2 {
        return None;
    }

    let indent = source
        .split('\n')
        .nth(line_index.line_at(cmd.span.start()) as usize)
        .map_or("", super::line_indent);
    let stem = if arms.use_return {
        "result"
    } else {
        &arms.target_var
    };
    let dict_name = format!("{stem}_map");
    let key_name = format!("{stem}_key");
    if source.contains(&dict_name) || source.contains(&key_name) {
        return None;
    }
    let replacement = build_dict_replacement(&arms, subject, &dict_name, &key_name, indent);

    let (start, end) = super::command_span_offsets(source, &cmd);
    let title = if arms.use_return {
        "Convert to dict lookup".to_owned()
    } else {
        format!("Convert to dict lookup on '{}'", arms.target_var)
    };
    Some(Refactoring {
        title,
        edits: vec![RefactorEdit {
            start,
            end,
            new_text: replacement,
        }],
        kind: ActionKind::RefactorRewrite,
        data_group: None,
        disabled: None,
    })
}

/// Read patterns and scripts as Tcl values before comparing or quoting them.
fn literal_case_pairs(
    source: &str,
    command: &SegmentedCommand,
    layout: CaseInvocation,
    config: LexerConfig,
) -> Option<Vec<(String, String)>> {
    let words = if let Some(index) = layout.clause_list_index {
        let token = command.argv[index + 1];
        if token.kind != TokenType::Str {
            return None;
        }
        split_list_in(&command.texts[index + 1], config.escapes).ok()?
    } else {
        let start = layout.inline_clause_start? + 1;
        command.argv[start..]
            .iter()
            .enumerate()
            .map(|(index, token)| {
                if !word_is_literal(command, start + index) {
                    return None;
                }
                let written = source.get(word_span_at(source, token.span).as_range())?;
                let mut words = split_list_in(written, config.escapes).ok()?;
                (words.len() == 1).then(|| words.remove(0))
            })
            .collect::<Option<Vec<_>>>()?
    };
    let (pairs, remainder) = words.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    Some(
        pairs
            .iter()
            .map(|[key, body]| (key.to_string(), body.to_string()))
            .collect(),
    )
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
fn parse_arms(
    pairs: &[(String, String)],
    fallthrough: Option<&str>,
    keywords: &[&str],
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<ParsedArms> {
    let mut target_var: Option<String> = None;
    let mut use_return = false;
    let mut dict_entries: Vec<(String, String)> = Vec::new();
    let mut default_value: Option<String> = None;

    let mut keys = HashSet::new();
    for (index, (key, body)) in pairs.iter().enumerate() {
        let is_default = keywords.contains(&key.as_str()) && index + 1 == pairs.len();
        if !is_default && !keys.insert(key) {
            return None;
        }
        if Some(body.as_str()) == fallthrough {
            return None;
        }
        let value = match parse_branch_assignment(body, is_default, registry, config)? {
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
        if is_default {
            default_value = Some(value);
        } else {
            dict_entries.push((list_element(key), value));
        }
    }

    Some(ParsedArms {
        target_var: target_var?,
        use_return,
        dict_entries,
        default_value,
    })
}

/// Build the `dict create` + lookup replacement from the parsed arms.
fn build_dict_replacement(
    arms: &ParsedArms,
    subject: &str,
    dict_name: &str,
    key_name: &str,
    indent: &str,
) -> String {
    let dict_items = arms
        .dict_entries
        .iter()
        .map(|(key, value)| format!("{key} {value}"))
        .collect::<Vec<_>>()
        .join(" ");
    let action = if arms.use_return {
        "return".to_owned()
    } else {
        format!("set {}", arms.target_var)
    };
    // Evaluate the subject once, even when a read trace supplies its value.
    let mut parts = vec![
        format!("set {key_name} {subject}"),
        format!("{indent}set {dict_name} [dict create {dict_items}]"),
        format!("{indent}if {{[dict exists ${dict_name} ${key_name}]}} {{"),
        format!("{indent}    {action} [dict get ${dict_name} ${key_name}]"),
    ];
    if let Some(default) = &arms.default_value {
        parts.push(format!("{indent}}} else {{"));
        parts.push(format!("{indent}    {action} {default}"));
    }
    parts.push(format!("{indent}}}"));
    parts.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::model::{Family, SurfaceLayer};

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let reg = super::super::test_registry();
        let li = LineIndex::new(source);
        switch_to_dict(source, cursor, &reg, &li, LexerConfig::default())
    }

    #[test]
    fn set_pattern() {
        let source = "switch -exact -- $method {\n    GET { set handler handle_get }\n    POST { set handler handle_post }\n    PUT { set handler handle_put }\n}";
        let r = run(source, 0).expect("result");
        assert!(r.title.to_lowercase().contains("dict"));
        let applied = r.apply(source);
        // #2641: Tcl 8.6 and 9.0 return an empty result for a switch miss.
        assert_eq!(
            applied,
            "set handler_key $method\nset handler_map [dict create GET handle_get POST handle_post PUT handle_put]\nif {[dict exists $handler_map $handler_key]} {\n    set handler [dict get $handler_map $handler_key]\n}"
        );
        assert!(applied.contains("dict create"), "{applied:?}");
        assert!(applied.contains("dict get"), "{applied:?}");
    }

    #[test]
    fn return_pattern() {
        let source = "switch -exact -- $code {\n    200 { return \"OK\" }\n    404 { return \"Not Found\" }\n    500 { return \"Server Error\" }\n}";
        let applied = run(source, 0).expect("result").apply(source);
        assert!(applied.contains("dict create"), "{applied:?}");
    }

    #[test]
    fn glob_mode_returns_none() {
        let source = "switch -glob -- $path {\n    /api/* { set handler api }\n    /web/* { set handler web }\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn too_few_arms_returns_none() {
        assert!(run("switch -exact -- $x {\n    a { set y 1 }\n}", 0).is_none());
    }

    #[test]
    fn mixed_bodies_returns_none() {
        let source = "switch -exact -- $x {\n    a { set y 1 }\n    b { puts \"hello\" }\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn rewrite_covers_entire_switch_command() {
        let source = "switch -exact -- $m {\n    a { set out 1 }\n    b { set out 2 }\n    c { set out 3 }\n}";
        let applied = run(source, 0).expect("result").apply(source);
        let applied = applied.trim();
        // #2641: the closing brace belongs to the lookup guard. Tcl 8.6
        // and 9.0 report a missing key for the old unguarded lookup.
        assert!(applied.ends_with("]\n}"), "{applied:?}");
        assert!(!applied.ends_with("}}"), "{applied:?}");
    }

    #[test]
    fn indented_switch_does_not_double_indent_first_line() {
        let source = "    switch -exact -- $method {\n        GET { set handler get_h }\n        POST { set handler post_h }\n        PUT { set handler put_h }\n    }";
        // Cursor at col 4 (offset 4) — on the `switch` keyword.
        let applied = run(source, 4).expect("result").apply(source);
        let first_line = applied.split('\n').next().unwrap();
        assert!(first_line.starts_with("    set "), "{first_line:?}");
        assert!(!first_line.starts_with("        set "), "{first_line:?}");
    }

    #[test]
    fn inside_when_body() {
        let source = "when HTTP_REQUEST {\n    switch -exact -- $method {\n        GET { set handler get_h }\n        POST { set handler post_h }\n        PUT { set handler put_h }\n    }\n}";
        // `when`'s body role lives in the iRules dialect.
        let mut reg = CommandRegistry::build_default();
        reg.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        let li = LineIndex::new(source);
        let cursor = u32::try_from(source.find("switch").unwrap()).unwrap();
        let r = switch_to_dict(source, cursor, &reg, &li, LexerConfig::default())
            .expect("nested result");
        assert!(r.title.to_lowercase().contains("dict"));
    }
}
