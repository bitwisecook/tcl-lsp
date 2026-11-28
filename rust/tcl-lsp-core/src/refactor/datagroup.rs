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

//! Extract to data-group — convert inline if/switch membership /
//! mapping patterns to iRules `class match` / `class lookup` against a
//! generated data-group.

use std::net::{Ipv4Addr, Ipv6Addr};

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_registry::{ArgRole, CommandRegistry};
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands_with_offset_and_config;

use super::equality_source::scalar_string_disjunction as try_or_chain;
use super::source_rewrite::{generated_script_words, reindent_script, selected_proposed_spec};
use super::{
    RefactorEdit, Refactoring, configured_command_span_offsets, find_command_at, line_indent,
};
use crate::code_actions::ActionKind;

mod source_subject;
pub use source_subject::{
    OriginalExactCaseSource, OriginalExactSwitchSource, OriginalScalarVariableSubject,
    ScalarVariableSourceSyntax, original_exact_case_source_at_analysis,
    original_exact_switch_source_at_analysis, scalar_variable_source_syntax,
};

/// A generated data-group artefact (separate from the iRule edits).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataGroupDefinition {
    /// Data-group name.
    pub name: String,
    /// Value type: `"string"`, `"ip"`, or `"integer"`.
    pub value_type: String,
    /// `(key, value)` records (value empty for a pure membership group).
    pub records: Vec<(String, String)>,
}

/// Render a [`DataGroupDefinition`] as a BIG-IP tmsh definition.
#[must_use]
pub fn data_group_tcl(dg: &DataGroupDefinition) -> String {
    let mut lines = vec![format!("ltm data-group internal {} {{", dg.name)];
    if !dg.records.is_empty() {
        lines.push("    records {".to_owned());
        for (key, value) in &dg.records {
            if value.is_empty() {
                lines.push(format!("        {key} {{ }}"));
            } else {
                lines.push(format!("        {key} {{"));
                lines.push(format!("            data {value}"));
                lines.push("        }".to_owned());
            }
        }
        lines.push("    }".to_owned());
    }
    lines.push(format!("    type {}", dg.value_type));
    lines.push("}".to_owned());
    lines.join("\n")
}

// Value-type inference

/// `true` when `value` looks like an IPv4/IPv6 address or CIDR range.
///
/// The caller supplies completed literal data; whitespace is tolerated by
/// this type heuristic without decoding source delimiters.
fn is_ip_or_cidr(value: &str) -> bool {
    let v = value.trim();
    is_ip_address(v) || is_ip_network(v)
}

fn is_ip_address(v: &str) -> bool {
    v.parse::<Ipv4Addr>().is_ok() || v.parse::<Ipv6Addr>().is_ok()
}

/// Parse a `addr/prefix` CIDR (host bits allowed), validating the
/// address family and prefix width.
fn is_ip_network(v: &str) -> bool {
    let Some((addr, prefix)) = v.split_once('/') else {
        return false;
    };
    let Ok(width) = prefix.parse::<u32>() else {
        return false;
    };
    if addr.parse::<Ipv4Addr>().is_ok() {
        width <= 32
    } else if addr.parse::<Ipv6Addr>().is_ok() {
        width <= 128
    } else {
        false
    }
}

fn is_integer(value: &str) -> bool {
    let v = value.trim();
    !v.is_empty() && v.parse::<i64>().is_ok()
}

/// Infer the data-group value type from a list of keys/values.
///
/// Values are completed literal data. Quote characters that belong to a
/// record remain part of its value and cannot supply another decoding layer.
fn infer_value_type(values: &[String]) -> &'static str {
    if values.is_empty() {
        return "string";
    }
    if values.iter().all(|v| is_ip_or_cidr(v)) {
        return "ip";
    }
    if values.iter().all(|v| is_integer(v)) {
        return "integer";
    }
    "string"
}

// Equality-condition parsing

fn parse_eq(
    condition: &str,
    config: LexerConfig,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> Option<(ScalarVariableSourceSyntax, String, bool)> {
    super::equality_source::scalar_string_equality(condition, config, context)
        .map(super::equality_source::ScalarStringEquality::into_parts)
}

// set/return body parsing

/// Parsed single-command arm body.
enum SetOrReturn {
    Set(String, String),
    Return(String),
}

/// Parse a single-command arm body via the tokeniser.
///
/// `config` is the document's [`LexerConfig`]; this extracted arm selects
/// its nested projection without changing the retained parent input.
fn parse_set_or_return(text: &str, config: LexerConfig) -> Option<SetOrReturn> {
    let commands = segment_commands_with_offset_and_config(text, 0, config.nested());
    if commands.len() != 1 || commands[0].texts.is_empty() {
        return None;
    }
    let cmd = &commands[0];
    let words = super::configured_command_words(text, cmd, config.nested())?;
    let raw = |index: usize| -> Option<String> {
        text.get(words.get(index)?.span().as_range())
            .map(str::to_owned)
    };
    // registry-axis-ok: irreducible — this renderer accepts the literal proposal
    // template syntax. The actual-document route independently validates each
    // original arm's selected Set/Return operation before calling it; these
    // spellings establish no command identity or effects; until never
    if cmd.texts[0] == "set" && cmd.texts.len() == 3 {
        return Some(SetOrReturn::Set(cmd.texts[1].clone(), raw(2)?));
    }
    // registry-axis-ok: irreducible — same proposal-template boundary; until never
    if cmd.texts[0] == "return" && cmd.texts.len() == 2 {
        return Some(SetOrReturn::Return(raw(1)?));
    }
    None
}

/// Extract `(target_var, use_return, values)` from arm bodies.
fn extract_set_or_return_values(
    pairs: &[(String, String)],
    config: LexerConfig,
) -> Option<(String, bool, Vec<String>)> {
    let mut target_var: Option<String> = None;
    let mut use_return: Option<bool> = None;
    let mut values = Vec::new();
    for (_pattern, body) in pairs {
        // This is an already-decoded script value, not another source word.
        let text = body.as_str();
        match parse_set_or_return(text, config) {
            Some(SetOrReturn::Set(var, val)) => {
                match &target_var {
                    None => {
                        target_var = Some(var);
                        use_return = Some(false);
                    }
                    Some(v) if *v != var || use_return == Some(true) => return None,
                    _ => {}
                }
                values.push(val);
            }
            Some(SetOrReturn::Return(val)) => {
                match use_return {
                    None => {
                        use_return = Some(true);
                        target_var = Some("__return__".to_owned());
                    }
                    Some(false) => return None,
                    Some(true) => {}
                }
                values.push(val);
            }
            None => return None,
        }
    }
    let target_var = target_var?;
    if values.is_empty() {
        return None;
    }
    Some((target_var, use_return.unwrap_or(false), values))
}

/// Extract the value from a single arm body.
fn extract_single_value(
    body: &str,
    use_return: bool,
    target_var: &str,
    config: LexerConfig,
) -> Option<String> {
    match parse_set_or_return(body, config)? {
        SetOrReturn::Return(val) if use_return => Some(val),
        SetOrReturn::Set(var, val) if !use_return && var == target_var => Some(val),
        _ => None,
    }
}

// The output words are explicitly authored proposals, not original source
// inputs. Availability is selected by this Registry; it does not prove their
// current command-table implementation or permit Native insertion/movement.
fn emitted_forms_available(registry: &CommandRegistry) -> bool {
    [
        ["match", "ITEM", "equals", "GROUP"].as_slice(),
        ["lookup", "ITEM", "GROUP"].as_slice(),
    ]
    .iter()
    .all(|arguments| {
        registry
            .resolve_invocation("class", arguments, registry.own_surface_query())
            .is_some_and(|selected| selected.subcommand.is_resolved())
    })
}

// if-chain extraction

/// Extract an if/elseif chain comparing one variable to literals.
#[must_use]
pub fn extract_to_datagroup_from_if(
    source: &str,
    cursor: u32,
    dg_name: &str,
    registry: &CommandRegistry,
    line_index: &LineIndex,
    config: LexerConfig,
) -> Option<Refactoring> {
    if !emitted_forms_available(registry) {
        return None;
    }
    let cmd = find_command_at(source, cursor, Some("if"), registry, config)?;
    let chain = parse_if_chain(&cmd.texts, registry, config)?;
    render_if_extraction(
        DataGroupRenderSource {
            source,
            command: &cmd,
            extent: configured_command_span_offsets(source, &cmd, config)?,
            config,
        },
        &chain,
        dg_name,
        line_index,
        || Some(()),
    )
}

/// Rendering inputs; the analysis entry supplies independently checked
/// original extents, while standalone convenience calls retain their own syntax.
#[derive(Clone, Copy)]
struct DataGroupRenderSource<'a> {
    source: &'a str,
    command: &'a SegmentedCommand,
    extent: (u32, u32),
    config: LexerConfig,
}

fn render_if_extraction(
    rendering: DataGroupRenderSource<'_>,
    chain: &IfChain,
    dg_name: &str,
    line_index: &LineIndex,
    mapping_selected: impl FnOnce() -> Option<()>,
) -> Option<Refactoring> {
    let DataGroupRenderSource {
        source,
        command: cmd,
        extent,
        config,
    } = rendering;
    if chain.values.len() < 2 {
        return None;
    }

    let keys = chain.values.clone();
    let value_type = infer_value_type(&keys);
    let dg_name = resolve_dg_name(dg_name, &format!("{}_whitelist", chain.target_var.name()));

    let indent = command_indent(source, cmd, line_index).to_owned();
    let bodies_identical = {
        let set: std::collections::BTreeSet<&str> = chain.bodies.iter().map(|b| b.trim()).collect();
        set.len() <= 1
    };

    let (data_group, replacement) = if bodies_identical && !chain.bodies.is_empty() {
        membership_extraction(
            &keys,
            value_type,
            &dg_name,
            chain.target_var.reference(),
            &MembershipArms {
                body: &chain.bodies[0],
                else_body: chain.else_body.as_deref(),
                indent: &indent,
            },
            config,
        )?
    } else {
        mapping_selected()?;
        let pairs: Vec<(String, String)> = chain
            .values
            .iter()
            .cloned()
            .zip(chain.bodies.iter().cloned())
            .collect();
        let (set_var, use_return, value_entries) = extract_set_or_return_values(&pairs, config)?;
        let records = zip_records(&keys, &value_entries, config)?;
        let dg = DataGroupDefinition {
            name: dg_name.clone(),
            value_type: "string".to_owned(),
            records,
        };
        let lookup = class_lookup_command(chain.target_var.reference(), &dg_name, config)?;
        let replacement = if use_return {
            format!("return [{lookup}]")
        } else {
            set_command(&set_var, &format!("[{lookup}]"), config)?
        };
        (dg, replacement)
    };

    build_result(
        source,
        extent,
        &dg_name,
        value_type,
        replacement,
        data_group,
        config,
    )
}

/// One generated command whose words at `expected` indices carry exactly the
/// intended literal values — an operand-value check on top of the syntax
/// check, so a supplied name with spaces, braces or `$` is still the one word
/// it was meant to be. No command availability or execution follows.
fn generated_operand_values(
    command: &str,
    config: LexerConfig,
    expected: &[(usize, &str)],
) -> Option<()> {
    let generated = generated_script_words(command, config)?;
    let [parsed] = generated.as_slice() else {
        return None;
    };
    expected.iter().try_for_each(|&(index, value)| {
        let word = parsed.words.get(index)?;
        (!word.group().expand
            && tcl_syntax::word_rules::original_static_word_unicode_value(word)?.as_slice()
                == value.as_bytes())
        .then_some(())
    })
}

/// An authored operand: one literal source word whose value is exactly the
/// supplied data (a data-group name stays verbatim — it is never sanitised).
fn literal_operand(value: &str, config: LexerConfig) -> Option<String> {
    tcl_syntax::word_rules::lexical_unicode_source_word(value, config)
}

/// `class match <subject> equals <data-group>`, its data-group operand
/// checked to be exactly `dg_name`.
fn class_match_command(
    subject_reference: &str,
    dg_name: &str,
    config: LexerConfig,
) -> Option<String> {
    let command = format!(
        "class match {subject_reference} equals {}",
        literal_operand(dg_name, config)?
    );
    generated_operand_values(&command, config, &[(4, dg_name)])?;
    Some(command)
}

/// `class lookup <subject> <data-group>`, its data-group operand checked to
/// be exactly `dg_name`.
fn class_lookup_command(
    subject_reference: &str,
    dg_name: &str,
    config: LexerConfig,
) -> Option<String> {
    let command = format!(
        "class lookup {subject_reference} {}",
        literal_operand(dg_name, config)?
    );
    generated_operand_values(&command, config, &[(3, dg_name)])?;
    Some(command)
}

/// `set <variable> <value>`, the variable operand checked to be exactly the
/// decoded name the original arms assigned; `value_source` is source text.
fn set_command(variable: &str, value_source: &str, config: LexerConfig) -> Option<String> {
    let command = format!("set {} {value_source}", literal_operand(variable, config)?);
    generated_operand_values(&command, config, &[(1, variable)])?;
    Some(command)
}

/// Proposed syntax is checked independently of scalar grammar and permissions.
fn complete_single_command_source(source: &str, config: LexerConfig) -> Option<()> {
    (generated_script_words(source, config)?.len() == 1).then_some(())
}

/// A parsed if/elseif equality chain.
struct IfChain {
    target_var: ScalarVariableSourceSyntax,
    values: Vec<String>,
    bodies: Vec<String>,
    else_body: Option<String>,
}

/// Parse the if/elseif chain (OR-chain in a single condition, or an
/// `elseif` ladder) through `if`'s own clause grammar — the condition and
/// body of each clause, and the default (`else`, or its optional-keyword
/// bare final body) — rather than comparing keyword spellings by hand.
fn parse_if_chain(
    texts: &[String],
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<IfChain> {
    let args: Vec<&str> = texts.get(1..)?.iter().map(String::as_str).collect();
    let resolved = registry.resolve_call("if", &args, None)?;
    let plan = resolved.clause_plan(&args, None)?;
    let mut context = tcl_syntax::expr::parser::ExprParseContext::for_profile(registry.profile()?);
    context.lexer_grammar = config.grammar_over(context.lexer_grammar);
    if_chain_from_plan(texts, &plan, config, &context)
}

fn if_chain_from_plan(
    texts: &[String],
    plan: &tcl_registry::clause_grammar::ClausePlan,
    config: LexerConfig,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> Option<IfChain> {
    let args: Vec<&str> = texts.get(1..)?.iter().map(String::as_str).collect();
    if plan.defect.is_some() {
        return None;
    }

    // A single-clause OR chain supplies one shared body. Mixed clause shapes
    // require their own control-flow treatment and remain unsupported here.
    if plan.clauses.len() == 1
        && let Some(head) = plan.clauses.first()
        && !head.is_default
        && let Some(cond_idx) = head.operand(ArgRole::Expr)
        && let Some(body_idx) = head.operand(ArgRole::Body)
        && let Some((target_var, values)) = try_or_chain(args[cond_idx], config, context)
    {
        return Some(IfChain {
            target_var,
            values,
            bodies: vec![args[body_idx].to_owned()],
            else_body: None,
        });
    }

    let mut target_var: Option<ScalarVariableSourceSyntax> = None;
    let mut values: Vec<String> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();
    let mut else_body: Option<String> = None;
    for clause in &plan.clauses {
        let body = args[clause.operand(ArgRole::Body)?].to_owned();
        if clause.is_default {
            else_body = Some(body);
            continue;
        }
        let condition = args[clause.operand(ArgRole::Expr)?];
        let (var, value, negated) = parse_eq(condition, config, context)?;
        if negated {
            return None;
        }
        match &target_var {
            None => target_var = Some(var),
            Some(v) if v.name() != var.name() => return None,
            _ => {}
        }
        values.push(value);
        bodies.push(body);
    }
    Some(IfChain {
        target_var: target_var?,
        values,
        bodies,
        else_body,
    })
}

/// Build a membership-test (`class match`) extraction.
/// The shared arm body a membership extraction keeps, its optional `else`
/// body and the command's indent.
struct MembershipArms<'a> {
    body: &'a str,
    else_body: Option<&'a str>,
    indent: &'a str,
}

fn membership_extraction(
    keys: &[String],
    value_type: &str,
    dg_name: &str,
    subject_reference: &str,
    arms: &MembershipArms<'_>,
    config: LexerConfig,
) -> Option<(DataGroupDefinition, String)> {
    let MembershipArms {
        body,
        else_body,
        indent,
    } = *arms;
    let records: Vec<(String, String)> = keys.iter().map(|v| (v.clone(), String::new())).collect();
    let dg = DataGroupDefinition {
        name: dg_name.to_owned(),
        value_type: value_type.to_owned(),
        records,
    };
    let matches = class_match_command(subject_reference, dg_name, config)?;
    let body_text = reindent_script(body, &format!("{indent}    "), config.nested())?;
    let replacement = if let Some(eb) = else_body {
        let else_text = reindent_script(eb, &format!("{indent}    "), config.nested())?;
        format!("if {{ [{matches}] }} {{\n{body_text}\n{indent}}} else {{\n{else_text}\n{indent}}}")
    } else {
        format!("if {{ [{matches}] }} {{\n{body_text}\n{indent}}}")
    };
    Some((dg, replacement))
}

/// Pair completed keys with independently decoded literal record values.
fn zip_records(
    keys: &[String],
    values: &[String],
    config: LexerConfig,
) -> Option<Vec<(String, String)>> {
    if keys.len() != values.len() {
        return None;
    }
    keys.iter()
        .zip(values)
        .map(|(key, value)| Some((key.clone(), literal_record_value(value, config.nested())?)))
        .collect()
}

fn literal_record_value(source: &str, config: LexerConfig) -> Option<String> {
    let parsed = generated_script_words(source, config)?;
    let [command] = parsed.as_slice() else {
        return None;
    };
    let [word] = command.words.as_slice() else {
        return None;
    };
    if word.bytes() != source.as_bytes() {
        return None;
    }
    String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
        word,
    )?)
    .ok()
}

/// Resolve a possibly-empty `dg_name` against a generated default.
fn resolve_dg_name(dg_name: &str, default_descriptor: &str) -> String {
    if dg_name.is_empty() {
        tcl_syntax::naming::suggested_data_group_name(default_descriptor)
    } else {
        dg_name.to_owned()
    }
}

/// Indent of the command's first line.
fn command_indent<'a>(
    source: &'a str,
    cmd: &tcl_source::segment::SegmentedCommand,
    line_index: &LineIndex,
) -> &'a str {
    let cmd_line = line_index.line_at(cmd.span.start());
    source
        .split('\n')
        .nth(cmd_line as usize)
        .map_or("", line_indent)
}

/// Assemble the final [`Refactoring`] from the computed replacement.
fn build_result(
    source: &str,
    extent: (u32, u32),
    dg_name: &str,
    value_type: &str,
    replacement: String,
    data_group: DataGroupDefinition,
    config: LexerConfig,
) -> Option<Refactoring> {
    let (start, end) = extent;
    let proposal = Refactoring {
        title: format!("Extract to data-group '{dg_name}' ({value_type})"),
        edits: vec![RefactorEdit {
            start,
            end,
            new_text: replacement,
        }],
        kind: ActionKind::RefactorExtract,
        data_group: Some(data_group),
        disabled: None,
    };
    proposal.check_replacement(source, |postimage| {
        complete_single_command_source(postimage, config)
    })?;
    Some(proposal)
}

// switch extraction

/// Extract a switch statement with many literal arms to a data-group.
#[must_use]
pub fn extract_to_datagroup_from_switch(
    source: &str,
    cursor: u32,
    dg_name: &str,
    registry: &CommandRegistry,
    line_index: &LineIndex,
    config: LexerConfig,
) -> Option<Refactoring> {
    if !emitted_forms_available(registry) {
        return None;
    }
    let cmd = find_command_at(source, cursor, Some("switch"), registry, config)?;
    let original = source_subject::standalone_exact_switch_source(source, &cmd, registry, config)?;
    let case_list = registry.get("switch").and_then(|spec| spec.case_list)?;
    render_switch_extraction(
        DataGroupRenderSource {
            source,
            command: &cmd,
            extent: configured_command_span_offsets(source, &cmd, config)?,
            config,
        },
        dg_name,
        line_index,
        &SwitchExtraction {
            original,
            default_word: case_list
                .keyword_patterns
                .first()
                .map(|word| (*word).to_owned()),
            fallthrough_word: case_list.fallthrough_body.map(str::to_owned),
        },
        || Some(()),
    )
}

struct SwitchExtraction {
    original: OriginalExactSwitchSource,
    default_word: Option<String>,
    fallthrough_word: Option<String>,
}

fn render_switch_extraction(
    rendering: DataGroupRenderSource<'_>,
    dg_name: &str,
    line_index: &LineIndex,
    selected: &SwitchExtraction,
    mapping_selected: impl FnOnce() -> Option<()>,
) -> Option<Refactoring> {
    let DataGroupRenderSource {
        source,
        command: cmd,
        extent,
        config,
    } = rendering;
    let subject = selected.original.subject();
    let pairs = selected.original.pairs();
    if pairs.len() < 3 {
        return None;
    }
    let default_word = selected.default_word.as_deref();
    let fallthrough_word = selected.fallthrough_word.as_deref();

    // Separate default from regular arms.
    let mut default_body: Option<String> = None;
    let mut regular_pairs: Vec<(String, String)> = Vec::new();
    for (pattern, body) in pairs {
        if Some(pattern.as_str()) == default_word {
            default_body = Some(body.clone());
        } else if fallthrough_word.is_some_and(|marker| body.trim() == marker) {
            return None; // fallthrough — can't map
        } else {
            regular_pairs.push((pattern.clone(), body.clone()));
        }
    }
    if regular_pairs.len() < 3 {
        return None;
    }

    let keys: Vec<String> = regular_pairs.iter().map(|(p, _)| p.clone()).collect();
    let value_type = infer_value_type(&keys);
    let dg_name = resolve_dg_name(dg_name, &format!("{}_map", subject.name()));
    let indent = command_indent(source, cmd, line_index).to_owned();

    let all_same = {
        let set: std::collections::BTreeSet<&str> =
            regular_pairs.iter().map(|(_, b)| b.trim()).collect();
        set.len() == 1
    };

    let (data_group, replacement) = if all_same {
        membership_extraction(
            &keys,
            value_type,
            &dg_name,
            subject.reference(),
            &MembershipArms {
                body: &regular_pairs[0].1,
                else_body: default_body.as_deref(),
                indent: &indent,
            },
            config,
        )?
    } else {
        mapping_selected()?;
        switch_mapping_extraction(
            &regular_pairs,
            &keys,
            subject.reference(),
            &dg_name,
            default_body.as_deref(),
            &indent,
            config,
        )?
    };

    build_result(
        source,
        extent,
        &dg_name,
        value_type,
        replacement,
        data_group,
        config,
    )
}

/// Build the value-mapping (`class lookup`) extraction for a switch.
fn switch_mapping_extraction(
    regular_pairs: &[(String, String)],
    keys: &[String],
    subject_reference: &str,
    dg_name: &str,
    default_body: Option<&str>,
    indent: &str,
    config: LexerConfig,
) -> Option<(DataGroupDefinition, String)> {
    let (target_var, use_return, value_entries) =
        extract_set_or_return_values(regular_pairs, config)?;
    let records = zip_records(keys, &value_entries, config)?;
    let dg = DataGroupDefinition {
        name: dg_name.to_owned(),
        value_type: "string".to_owned(),
        records,
    };
    let lookup = class_lookup_command(subject_reference, dg_name, config)?;
    let replacement = if let Some(default) = default_body {
        // A default that is not a clean value mapping in the same form/target
        // (it sets a *different* variable, or runs a command) cannot be
        // represented as the `else` value without changing semantics — e.g.
        // `default { set other zzz }` would become `set h { set other zzz }`,
        // assigning the literal string instead of running the command. Decline
        // the refactor rather than emit a lossy, semantics-changing edit.
        let default_val = extract_single_value(default, use_return, &target_var, config)?;
        let matches = class_match_command(subject_reference, dg_name, config)?;
        if use_return {
            format!(
                "if {{ [{matches}] }} {{\n{indent}    return [{lookup}]\n{indent}}} else {{\n{indent}    return {default_val}\n{indent}}}"
            )
        } else {
            let found = set_command(&target_var, &format!("[{lookup}]"), config)?;
            let fallback = set_command(&target_var, &default_val, config)?;
            format!(
                "if {{ [{matches}] }} {{\n{indent}    {found}\n{indent}}} else {{\n{indent}    {fallback}\n{indent}}}"
            )
        }
    } else if use_return {
        format!("return [{lookup}]")
    } else {
        set_command(&target_var, &format!("[{lookup}]"), config)?
    };
    Some((dg, replacement))
}

/// Try all static extraction patterns at the cursor — if/elseif first,
/// then switch.
#[must_use]
pub fn extract_to_datagroup(
    source: &str,
    cursor: u32,
    dg_name: &str,
    registry: &CommandRegistry,
    line_index: &LineIndex,
    config: LexerConfig,
) -> Option<Refactoring> {
    extract_to_datagroup_from_if(source, cursor, dg_name, registry, line_index, config).or_else(
        || extract_to_datagroup_from_switch(source, cursor, dg_name, registry, line_index, config),
    )
}

// A free function retains the higher-ranked source-word lifetime required by
// with_source_schema; the inherent method item fixes that lifetime too early.
fn selected_clause_plan(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::ClausePlan> {
    schema.clause_plan()
}

/// Compatibility proposal from a complete current Logical document. The
/// selected source descriptor supplies layout only; Native insertion, movement
/// and execution permissions remain outside this authoring API.
#[must_use]
pub fn extract_to_datagroup_with_analysis(
    source: &str,
    cursor: u32,
    dg_name: &str,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    if !analysis.allows_retained_logical_declaration_advice() {
        return None;
    }
    let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
    let walk = super::FrameWalk::new(source, analysis)?;
    let cmd = super::find_original_command_at(source, cursor, analysis)?;
    let words = walk.source_words(source, &cmd)?;
    // These proposal parsers retain written clause/arm spelling. An alias may
    // rename the head; captured operands cannot borrow those written positions.
    if !written_operands_match(&words)
        || !selected_output_forms_available(analysis, current.registry(), cmd.span.start())
    {
        return None;
    }
    let hook =
        words.with_source_schema(&current.context(), |schema| schema.semantics.lowering_hook)??;
    let mapping = || original_mapping_arms(&walk, source, &cmd);
    let rendering = DataGroupRenderSource {
        source,
        command: &cmd,
        extent: walk.command_span_offsets(source, &cmd)?,
        config: current.config(),
    };
    match hook {
        tcl_registry::hooks::LoweringHookId::If => {
            let plan = words.with_source_schema(&current.context(), selected_clause_plan)??;
            let mut expression = tcl_syntax::expr::parser::ExprParseContext::for_profile(
                analysis.resolved_input.as_ref()?.unit_profile(),
            );
            expression.lexer_grammar = current.config().grammar_over(expression.lexer_grammar);
            let chain = if_chain_from_plan(&cmd.texts, &plan, current.config(), &expression)?;
            render_if_extraction(rendering, &chain, dg_name, line_index, mapping)
        }
        tcl_registry::hooks::LoweringHookId::Switch => {
            let original =
                original_exact_switch_source_at_analysis(source, analysis, cmd.span.start())?;
            let (default_word, fallthrough_word) =
                words.with_source_schema(&current.context(), |schema| {
                    let cases = schema.semantics.options.case_list?;
                    Some((
                        cases
                            .keyword_patterns
                            .first()
                            .map(|word| (*word).to_owned()),
                        cases.fallthrough_body.map(str::to_owned),
                    ))
                })??;
            render_switch_extraction(
                rendering,
                dg_name,
                line_index,
                &SwitchExtraction {
                    original,
                    default_word,
                    fallthrough_word,
                },
                mapping,
            )
        }
        _ => None,
    }
}

fn written_operands_match(
    words: &tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords,
) -> bool {
    words.origins().iter().enumerate().skip(1).all(|(index, origin)| {
        matches!(origin, tcl_compiler::registry_invocation::InvocationWordOrigin::Written(written) if *written == index)
    })
}

fn selected_output_forms_available(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    at: u32,
) -> bool {
    let Some(input) = analysis.resolved_input.as_ref() else {
        return false;
    };
    if selected_proposed_spec(analysis, registry, at, "class").is_none()
        || !selected_proposed_spec(analysis, registry, at, "if").is_some_and(|selected| {
            selected.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::If)
        })
    {
        return false;
    }
    [
        ["match", "ITEM", "equals", "GROUP"].as_slice(),
        ["lookup", "ITEM", "GROUP"].as_slice(),
    ]
    .iter()
    .all(|arguments| {
        tcl_registry::model::resolve_invocation_in_context(
            registry,
            Some(input.availability_context()),
            "class",
            arguments,
        )
        .is_some_and(|selected| selected.subcommand.is_resolved())
    })
}

/// Mapping syntax may name a primitive only after every genuine original arm
/// selects that operation at its own horizon. Matching text is insufficient.
fn original_mapping_arms(
    walk: &super::FrameWalk<'_>,
    source: &str,
    command: &SegmentedCommand,
) -> Option<()> {
    super::source_rewrite::mapping_arms(walk, source, command).map(|_| ())
}

#[cfg(test)]
mod tests {

    #[test]
    fn data_group_extraction_refuses_an_invalid_replacement() {
        let source = "puts x";
        let extent = (0, u32::try_from(source.len()).unwrap());
        let make = |new_text: &str| {
            build_result(
                source,
                extent,
                "values",
                "string",
                new_text.to_owned(),
                DataGroupDefinition {
                    name: "values".to_owned(),
                    value_type: "string".to_owned(),
                    records: vec![("a".to_owned(), String::new())],
                },
                LexerConfig::default(),
            )
        };
        assert!(make("if {[class match $x equals values]} {puts x}").is_some());
        assert!(make("if {[class match $x equals values]} {puts x").is_none());
    }

    #[test]
    fn selected_if_scalar_conditions_keep_eq_and_or_shape_under_actual_config() {
        // Implementation contract: naming.refactor.selected-if-scalar-source-syntax
        // docs/design/analysis/name-resolution-proofs/selected-if-scalar-source-syntax.md
        let first = LexerConfig::for_dialect("tcl8.6");
        let nested = LexerConfig::for_dialect("tcl9.1");
        let jim_profile = tcl_dialect::DialectProfile::projected_from_point(
            "jim",
            &[],
            "Jim",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        );
        let jim = LexerConfig::from_grammar(jim_profile.grammar);
        let first_context = tcl_syntax::expr::parser::ExprParseContext::for_profile(
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
        );
        let nested_context = tcl_syntax::expr::parser::ExprParseContext::for_profile(
            tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
        );
        let jim_context = tcl_syntax::expr::parser::ExprParseContext::for_profile(&jim_profile);
        assert!(parse_eq(r#"${a{b}c} eq "one""#, first, &first_context).is_none());
        assert_eq!(
            parse_eq(r#"${a{b}c} eq "one""#, nested, &nested_context)
                .unwrap()
                .0
                .name(),
            "a{b}c"
        );
        assert!(parse_eq(r#"$café eq "one""#, first, &first_context).is_none());
        assert_eq!(
            parse_eq(r#""one" eq $café"#, jim, &jim_context)
                .unwrap()
                .0
                .name(),
            "café"
        );
        let (subject, values) = try_or_chain(
            r#"${a b} eq "one" || "${a b}" eq "two""#,
            first,
            &first_context,
        )
        .unwrap();
        assert_eq!(subject.name(), "a b");
        assert_eq!(subject.reference(), "${a b}");
        assert_eq!(values, ["one", "two"]);
        assert!(try_or_chain(r#"$x eq "one" || $y eq "two""#, first, &first_context).is_none());
        assert!(try_or_chain(r#"$x eq "one" || !($x eq "two")"#, first, &first_context).is_none());
        for subject in ["$a(k)", "${a(k)}", "${missing", "\"$x[set y]\""] {
            assert!(parse_eq(&format!("{subject} eq \"one\""), first, &first_context).is_none());
        }
    }

    use super::*;

    /// Completed record data keeps literal quotes and cannot be decoded again
    /// to infer a numeric type from different bytes.
    #[test]
    fn infer_value_type_does_not_restrip() {
        assert_eq!(
            infer_value_type(&["80".to_owned(), "443".to_owned()]),
            "integer"
        );
        assert_eq!(
            infer_value_type(&["\"80\"".to_owned(), "\"443\"".to_owned()]),
            "string"
        );
        assert_eq!(
            infer_value_type(&["10.0.0.0/8".to_owned(), "192.168.0.0/16".to_owned()]),
            "ip"
        );
        assert_eq!(
            infer_value_type(&["\"10.0.0.0/8\"".to_owned(), "\"192.168.0.0/16\"".to_owned()]),
            "string"
        );
        // Whitespace remains completed data; the type heuristics tolerate it.
        assert_eq!(infer_value_type(&[" 80 ".to_owned()]), "integer");
        assert_eq!(infer_value_type(&[" 10.0.0.0/8 ".to_owned()]), "ip");
    }
}

#[cfg(test)]
mod original_arm_parser_tests {
    use super::*;
    #[test]
    fn original_datagroup_arm_parsing_keeps_nested_marks_and_literal_extents() {
        // naming.refactor.selected-if-scalar-source-syntax
        // docs/design/analysis/name-resolution-proofs/selected-if-scalar-source-syntax.md
        // Proposal shape only; selected source handlers and edits remain separate.
        let config = LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Skip,
            ..LexerConfig::default()
        };
        let Some(SetOrReturn::Set(name, raw)) =
            parse_set_or_return("set answer {\u{feff}ONE}", config)
        else {
            panic!("nested set shape");
        };
        assert_eq!(name, "answer");
        assert_eq!(raw, "{\u{feff}ONE}");
        let Some(SetOrReturn::Return(raw)) = parse_set_or_return("return \"\u{feff}TWO\"", config)
        else {
            panic!("nested return shape");
        };
        assert_eq!(raw, "\"\u{feff}TWO\"");
        for body in ["\u{feff}set answer ONE", "\u{feff}return TWO"] {
            assert!(parse_set_or_return(body, config).is_none());
            assert!(
                extract_set_or_return_values(
                    &[
                        ("a".into(), body.into()),
                        ("b".into(), "return OTHER".into())
                    ],
                    config
                )
                .is_none()
            );
        }
    }
}

#[cfg(test)]
mod original_arm_value_geometry_tests {
    use super::*;

    #[test]
    fn data_group_arm_values_keep_complete_original_variable_and_compound_words() {
        let config = LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
        for value in [
            "${value}",
            "prefix${value}suffix",
            "\"prefix ${value} suffix\"",
            "{}",
        ] {
            let body = format!("return {value}");
            let Some(SetOrReturn::Return(raw)) = parse_set_or_return(&body, config) else {
                panic!("complete original return proposal");
            };
            assert_eq!(raw, value);
            let body = format!("set output {value}");
            let Some(SetOrReturn::Set(name, raw)) = parse_set_or_return(&body, config) else {
                panic!("complete original set proposal");
            };
            assert_eq!(name, "output");
            assert_eq!(raw, value);
        }
        assert!(parse_set_or_return("return ${unterminated", config).is_none());
    }
}

#[cfg(test)]
mod completed_literal_record_tests {
    use super::*;

    #[test]
    fn data_group_record_values_decode_original_literal_words_without_losing_data() {
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let config = LexerConfig::for_dialect(dialect);
            for (source, expected) in [
                (r#""80""#, "80"),
                (r#"{"80"}"#, r#""80""#),
                ("{ 80 }", " 80 "),
                ("{$value[missing]}", "$value[missing]"),
                (r"\u0038\u0030", "80"),
                ("{}", ""),
            ] {
                let records = zip_records(&["key".into()], &[source.into()], config).unwrap();
                assert_eq!(
                    records,
                    [("key".into(), expected.into())],
                    "{dialect}: {source}"
                );
            }
            for source in [
                "$value",
                "[list computed]",
                "prefix${value}",
                "{*}{value}",
                "first second",
                "first; second",
                "{missing",
            ] {
                assert!(
                    zip_records(&["key".into()], &[source.into()], config).is_none(),
                    "{dialect}: {source}"
                );
            }
        }
    }
}
