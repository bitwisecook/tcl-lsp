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

//! AI-enhanced data-group extraction scan.
//!
//! Scans iRules source for `if`/`switch` patterns that could become
//! data-groups and returns structured context (pattern type, inferred value
//! type, CIDR detection, body-shape analysis, confidence) for an LLM to
//! refine. Static extraction is advertised only when the actual current
//! analysis independently selects lexical editing advice and the deterministic
//! extractor ([`extract_to_datagroup_with_analysis`]) accepts the construct.
//!
//! Syntax traversal retains the actual source and selected grammar. Switch
//! subjects and case layouts use Core's shared original source receipt; body
//! descriptions remain heuristic advice with independent edit eligibility.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde_json::{Value, json};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::refactor::equality_source::{scalar_string_disjunction, scalar_string_equality};
use tcl_ide_edit::refactor::extract_to_datagroup_with_analysis;
use tcl_ide_edit::refactor::source_subject::{
    OriginalExactSwitchSource, original_exact_switch_source_at_analysis,
};
use tcl_ide_model::source_structure::SourceSyntaxStructure;
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_registry::ArgRole;
use tcl_source::segment::segment_script_image_with_offset_and_config;

const DIALECT: &str = "f5-irules";

/// MCP handler: `{candidates:[…], total:int}` for the `source` argument.
pub fn suggest_datagroup_extractions(args: &Value) -> Value {
    let source: &str = &crate::tools::analysis_source(args);
    let candidates = suggest(source);
    json!({ "candidates": candidates, "total": candidates.len() })
}

/// A structured extraction candidate — the wire entry (minus the
/// non-serialisable `static_result`, replaced by `has_static_extraction`).
struct Candidate {
    line: u32,
    pattern_type: &'static str,
    variable: String,
    values: Vec<String>,
    inferred_type: &'static str,
    has_cidr: bool,
    body_shape: &'static str,
    suggested_name: String,
    confidence: &'static str,
    value_count: usize,
    has_static_extraction: bool,
}

impl Candidate {
    fn into_json(self) -> Value {
        json!({
            "line": self.line,
            "pattern_type": self.pattern_type,
            "variable": self.variable,
            "values": self.values,
            "inferred_type": self.inferred_type,
            "has_cidr": self.has_cidr,
            "body_shape": self.body_shape,
            "suggested_name": self.suggested_name,
            "confidence": self.confidence,
            "value_count": self.value_count,
            "has_static_extraction": self.has_static_extraction,
        })
    }
}

/// Scan `source` for `if`/`switch` patterns extractable to data-groups.
fn suggest(source: &str) -> Vec<Value> {
    let analysis = crate::tools::analyse(source, DIALECT);
    suggest_for_analysis(source, &analysis)
}

/// Heuristic report candidates and independent current extraction eligibility.
fn suggest_for_analysis(source: &str, analysis: &AnalysisResult) -> Vec<Value> {
    let Some((_, config)) =
        tcl_binding::command_binding::body_report::current_analysis(source, analysis)
    else {
        return Vec::new();
    };
    let Some(input) = analysis.resolved_input.as_ref() else {
        return Vec::new();
    };
    let context = input.context_registry();
    let mut expression =
        tcl_syntax::expr::parser::ExprParseContext::for_profile(input.unit_profile());
    expression.lexer_grammar = config.grammar_over(expression.lexer_grammar);
    let line_index = LineIndex::new(source);
    let mut out = Vec::new();

    let Some(structure) = SourceSyntaxStructure::capture(source, analysis) else {
        return out;
    };
    for command in structure.commands() {
        let Some(head) = command.argv.first() else {
            continue;
        };
        let cursor = head.span.start();
        let line = line_index.position_at_utf16(cursor, source).line;
        let mut cand = original_exact_switch_source_at_analysis(source, analysis, cursor)
            .and_then(|original| analyse_switch(&original, line, config));
        if cand.is_none() {
            let words = tcl_binding::registry_invocation::source_structure::source_registry_words(
                source, analysis, command,
            );
            let plan = words.as_ref().filter(|words| {
                words.origins().len() == command.texts.len() && words.origins().iter().enumerate().skip(1).all(|(index, origin)| {
                    matches!(origin, tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) if *written == index)
                })
            }).and_then(|words| {
                words.with_source_schema(&context, |schema| {
                    (schema.semantics.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::If))
                        .then(|| schema.clause_plan()).flatten()
                }).flatten()
            });
            if let Some(plan) = plan {
                cand = analyse_if_chain(&command.texts, line, &plan, config, &expression);
            }
        }
        if let Some(c) = cand.as_mut() {
            c.has_static_extraction =
                extract_to_datagroup_with_analysis(source, cursor, "", analysis, &line_index)
                    .is_some();
        }
        if let Some(c) = cand {
            out.push(c.into_json());
        }
    }
    out
}

// ── Value-type inference ──────────────────────────────────────────────

/// `true` when `value` looks like an IPv4/IPv6 address or CIDR range,
/// reproducing `ipaddress.ip_network` / `ip_address` acceptance.
fn is_ip_or_cidr(value: &str) -> bool {
    let v = value.trim();
    is_ip_network(v) || is_ip_address(v)
}

fn is_ip_address(v: &str) -> bool {
    v.parse::<Ipv4Addr>().is_ok() || v.parse::<Ipv6Addr>().is_ok()
}

/// Parse an `addr/prefix` CIDR (host bits allowed, matching `strict=False`),
/// validating the address family and prefix width.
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

/// Infer the data-group value type: `ip` if every value is an address/CIDR,
/// else `integer` if every value parses as an integer, else `string`.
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

/// `true` when any address/CIDR value carries a `/` (i.e. is a range).
fn any_cidr(values: &[String]) -> bool {
    values
        .iter()
        .filter(|v| is_ip_or_cidr(v))
        .any(|v| v.contains('/'))
}

// ── Equality-condition parsing ────────────────────────────────────────

fn parse_eq(
    condition: &str,
    config: LexerConfig,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> Option<(String, String, bool)> {
    let (subject, value, negated) =
        scalar_string_equality(condition, config, context)?.into_parts();
    Some((subject.name().to_owned(), value, negated))
}

fn try_or_chain(
    condition: &str,
    config: LexerConfig,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> Option<(String, Vec<String>)> {
    let (subject, values) = scalar_string_disjunction(condition, config, context)?;
    Some((subject.name().to_owned(), values))
}

// ── Body-shape analysis ───────────────────────────────────────────────

/// A single-command arm body parsed as `set var val` or `return val`.
enum SetOrReturn {
    Set(String),
    Return,
}

/// Parse a single-command arm body via the segmenter (like the Rust static
/// extractor's `parse_set_or_return`, keeping only the kind + `set` variable).
fn parse_set_or_return(text: &str, config: LexerConfig) -> Option<SetOrReturn> {
    // The checked script entry: the editor segmenter keeps an unterminated
    // word whole, so it cannot say that the body is one complete command.
    let image = tcl_lexer::SourceImage::document(text);
    let script = segment_script_image_with_offset_and_config(&image, 0, config.nested()).ok()?;
    if script.fatal_tail.is_some() {
        return None;
    }
    let [command] = script.commands.as_slice() else {
        return None;
    };
    if command.is_partial || command.texts.is_empty() {
        return None;
    }
    let texts = &command.texts;
    // registry-axis-ok: irreducible — `set` and `return` are recognised as
    // Tcl's own primitive syntax for this one-command-body shape, not as a
    // pack-authorable command; until never
    if texts[0] == "set" && texts.len() == 3 {
        return Some(SetOrReturn::Set(texts[1].clone()));
    }
    // registry-axis-ok: irreducible — same primitive-syntax reason; until
    // never
    if texts[0] == "return" && texts.len() == 2 {
        return Some(SetOrReturn::Return);
    }
    None
}

/// Classify a set of arm bodies as `set_mapping`, `return_mapping`, or
/// `complex`.
fn classify_body_shape(bodies: &[String], config: LexerConfig) -> &'static str {
    let mut target_var: Option<String> = None;
    let mut use_return: Option<bool> = None;

    for body in bodies {
        match parse_set_or_return(body, config) {
            Some(SetOrReturn::Set(var)) => match &target_var {
                None => {
                    target_var = Some(var);
                    use_return = Some(false);
                }
                Some(v) if *v != var || use_return == Some(true) => return "complex",
                _ => {}
            },
            Some(SetOrReturn::Return) => match use_return {
                None => use_return = Some(true),
                Some(true) => {}
                Some(false) => return "complex",
            },
            None => return "complex",
        }
    }

    if use_return == Some(true) {
        "return_mapping"
    } else if target_var.is_some() {
        "set_mapping"
    } else {
        "complex"
    }
}

/// The body shape: `identical` when every body is the same trimmed text, else
/// the [`classify_body_shape`] result.
fn body_shape(bodies: &[String], config: LexerConfig) -> &'static str {
    let set: std::collections::BTreeSet<&str> = bodies.iter().map(|b| b.trim()).collect();
    if set.len() == 1 {
        "identical"
    } else {
        classify_body_shape(bodies, config)
    }
}

fn confidence_for(shape: &str) -> &'static str {
    if matches!(shape, "identical" | "set_mapping" | "return_mapping") {
        "high"
    } else {
        "medium"
    }
}

// ── Pattern analysis ──────────────────────────────────────────────────

/// Analyse an `if`/`elseif` chain (or single OR-chain condition) comparing one
/// variable to literals — through `if`'s own clause grammar rather than
/// comparing keyword spellings by hand.
fn analyse_if_chain(
    texts: &[String],
    line: u32,
    plan: &tcl_registry::ClausePlan,
    config: LexerConfig,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> Option<Candidate> {
    if texts.len() < 3 {
        return None;
    }
    let args: Vec<&str> = texts[1..].iter().map(String::as_str).collect();
    if plan.defect.is_some() {
        return None;
    }

    let mut target_var: Option<String> = None;
    let mut values: Vec<String> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();

    if plan.clauses.len() == 1
        && let Some(clause) = plan.clauses.first()
        && !clause.is_default
        && let Some(condition) = clause.operand(ArgRole::Expr)
        && let Some(body) = clause.operand(ArgRole::Body)
        && let Some((var, or_values)) = try_or_chain(args[condition], config, context)
    {
        target_var = Some(var);
        values = or_values;
        bodies.push(args[body].to_owned());
    } else {
        for clause in &plan.clauses {
            if clause.is_default {
                break;
            }
            let body = args[clause.operand(ArgRole::Body)?].to_owned();
            let condition = args[clause.operand(ArgRole::Expr)?];

            let (var, value, negated) = parse_eq(condition, config, context)?;
            if negated {
                return None;
            }
            match &target_var {
                None => target_var = Some(var),
                Some(v) if *v != var => return None,
                _ => {}
            }
            values.push(value);
            bodies.push(body);
        }
    }

    let target_var = target_var?;
    if values.len() < 2 {
        return None;
    }

    let value_type = infer_value_type(&values);
    let has_cidr = any_cidr(&values);
    let shape = body_shape(&bodies, config);
    let value_count = values.len();

    Some(Candidate {
        line,
        pattern_type: "if_chain",
        suggested_name: tcl_syntax::naming::suggested_data_group_name(&format!(
            "{target_var}_whitelist"
        )),
        variable: target_var,
        values,
        inferred_type: value_type,
        has_cidr,
        body_shape: shape,
        confidence: confidence_for(shape),
        value_count,
        has_static_extraction: false,
    })
}

/// Analyse a `switch -exact` over literal patterns.
fn analyse_switch(
    original: &OriginalExactSwitchSource,
    line: u32,
    config: LexerConfig,
) -> Option<Candidate> {
    let subject_var = original.subject().name().to_owned();
    let pairs = original.pairs();

    let regular: Vec<&(String, String)> = pairs
        .iter()
        // registry-axis-ok: clause_grammar — a switch case list's fallthrough arm and body marker; until the case-list query names the fallthrough arm
        .filter(|(pat, body)| pat != "default" && body.trim() != "-")
        .collect();
    if regular.len() < 3 {
        return None;
    }

    let keys: Vec<String> = regular.iter().map(|(p, _)| p.clone()).collect();
    let value_type = infer_value_type(&keys);
    let has_cidr = any_cidr(&keys);
    let bodies: Vec<String> = regular.iter().map(|(_, b)| b.trim().to_owned()).collect();
    let shape = body_shape(&bodies, config);
    let value_count = regular.len();

    Some(Candidate {
        line,
        pattern_type: "switch",
        suggested_name: tcl_syntax::naming::suggested_data_group_name(&format!(
            "{subject_var}_map"
        )),
        variable: subject_var,
        values: keys,
        inferred_type: value_type,
        has_cidr,
        body_shape: shape,
        confidence: confidence_for(shape),
        value_count,
        has_static_extraction: false,
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn selected_if_suggestions_share_actual_scalar_reference_grammar() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.selected-if-scalar-source-syntax
        // docs/design/analysis/name-resolution-proofs/selected-if-scalar-source-syntax.md
        for (dialect, subject, root) in [
            ("tcl8.6", "${a b}", "a b"),
            ("tcl9.1", "${a{b}c}", "a{b}c"),
            ("f5-irules", "\"${café}\"", "café"),
            ("jim", "$café", "café"),
            ("tcl8.6", "${a(k)tail}", "a(k)tail"),
            ("tcl8.6", "${literal$name}", "literal$name"),
        ] {
            let source = format!("if {{{subject} eq \"a\" || {subject} eq \"b\"}} {{drop}}");
            let analysis = crate::tools::analyse(&source, dialect);
            let candidates = suggest_for_analysis(&source, &analysis);
            assert_eq!(candidates.len(), 1, "{dialect}: {source}");
            assert_eq!(candidates[0]["variable"], root);
            assert_eq!(candidates[0]["value_count"], 2);
            assert_eq!(candidates[0]["has_static_extraction"], false);
        }
        for subject in [
            "$a(k)",
            "${a(k)}",
            "$café",
            "\"$x[set y]\"",
            "{$x}",
            "$x.tail",
        ] {
            let source = format!(
                "if {{{subject} eq \"a\"}} {{drop}} elseif {{{subject} eq \"b\"}} {{drop}}"
            );
            let analysis = crate::tools::analyse(&source, "tcl8.6");
            assert!(
                suggest_for_analysis(&source, &analysis).is_empty(),
                "{subject:?}"
            );
        }
        let first = LexerConfig::for_dialect("tcl8.6");
        let jim = LexerConfig::for_dialect("jim");
        let first_context = tcl_syntax::expr::parser::ExprParseContext::for_profile(
            tcl_registry::model::resolve_environment("tcl8.6").analyser_profile(),
        );
        let jim_context = tcl_syntax::expr::parser::ExprParseContext::for_profile(
            tcl_registry::model::resolve_environment("jim").analyser_profile(),
        );
        assert!(parse_eq(r#"$café eq "one""#, first, &first_context).is_none());
        assert_eq!(
            parse_eq("\"one\"\teq\t$café", jim, &jim_context).unwrap().0,
            "café"
        );
        assert!(parse_eq(r#"${missing eq "one""#, first, &first_context).is_none());
        assert!(try_or_chain(r#"$x eq "one" || $y eq "two""#, first, &first_context).is_none());
        assert!(try_or_chain(r#"$x eq "one" || !($x eq "two")"#, first, &first_context).is_none());
    }

    use super::*;

    fn candidates(source: &str) -> Vec<Value> {
        suggest(source)
    }

    #[test]
    fn if_chain_string_membership() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {\n    pool p\n} elseif {$host eq \"b.com\"} {\n    pool p\n} elseif {$host eq \"c.com\"} {\n    pool p\n}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["pattern_type"], "if_chain");
        assert_eq!(c[0]["variable"], "host");
        assert_eq!(c[0]["inferred_type"], "string");
        assert_eq!(c[0]["body_shape"], "identical");
        assert_eq!(c[0]["confidence"], "high");
        assert_eq!(c[0]["value_count"], 3);
        assert_eq!(c[0]["suggested_name"], "host_whitelist");
        assert_eq!(c[0]["has_static_extraction"], false);
    }

    #[test]
    fn if_chain_ip_cidr() {
        crate::install_surfaces();
        let source = "if {$addr eq \"10.0.0.0/8\"} {\n    drop\n} elseif {$addr eq \"172.16.0.0/12\"} {\n    drop\n}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["inferred_type"], "ip");
        assert_eq!(c[0]["has_cidr"], true);
    }

    #[test]
    fn or_chain() {
        crate::install_surfaces();
        let source =
            "if {$host eq \"a.com\" || $host eq \"b.com\" || $host eq \"c.com\"} {\n    pool p\n}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["value_count"], 3);
    }

    #[test]
    fn switch_mapping() {
        crate::install_surfaces();
        let source = "switch -exact -- $method {\n    GET { set h a }\n    POST { set h b }\n    PUT { set h c }\n}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["pattern_type"], "switch");
        assert_eq!(c[0]["variable"], "method");
        assert_eq!(c[0]["body_shape"], "set_mapping");
        assert_eq!(c[0]["suggested_name"], "method_map");
    }

    #[test]
    fn switch_membership_integers() {
        crate::install_surfaces();
        let source = "switch -exact -- $port {\n    80 { set x a }\n    443 { set x a }\n    8080 { set x a }\n}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["inferred_type"], "integer");
        assert_eq!(c[0]["body_shape"], "identical");
    }

    #[test]
    fn too_few_values() {
        crate::install_surfaces();
        assert_eq!(
            candidates("if {$x eq \"a\"} { puts ok }"),
            [] as [serde_json::Value; 0]
        );
        assert_eq!(
            candidates("switch -exact -- $x {\n    a { puts 1 }\n    b { puts 2 }\n}"),
            [] as [serde_json::Value; 0]
        );
    }

    #[test]
    fn glob_switch_declined() {
        crate::install_surfaces();
        let source =
            "switch -glob -- $x {\n    a* { set y 1 }\n    b* { set y 2 }\n    c* { set y 3 }\n}";
        assert_eq!(candidates(source), [] as [serde_json::Value; 0]);
    }

    #[test]
    fn original_datagroup_suggestions_separate_heuristics_from_current_edit_eligibility() {
        // Implementation contract: naming.mcp.original-datagroup-suggestion-eligibility
        // docs/design/analysis/name-resolution-proofs/original-datagroup-suggestion-eligibility.md
        const OUTPUTS: &[tcl_registry::SubCommand] = &[
            tcl_registry::SubCommand {
                name: "match",
                arity: tcl_registry::Arity::exact(3),
                ..tcl_registry::SubCommand::DEFAULT
            },
            tcl_registry::SubCommand {
                name: "lookup",
                arity: tcl_registry::Arity::exact(2),
                ..tcl_registry::SubCommand::DEFAULT
            },
        ];
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {pool p} elseif {$host eq \"b.com\"} {pool p} elseif {$host eq \"c.com\"} {pool p}";
        let hosted = crate::tools::analyse(source, DIALECT);
        let native = crate::tools::analyse(source, "tcl8.6");
        for analysis in [&hosted, &native] {
            let candidates = suggest_for_analysis(source, analysis);
            assert_eq!(candidates.len(), 1);
            assert_eq!(candidates[0]["has_static_extraction"], false);
            assert_eq!(
                suggest_for_analysis(&format!("# changed\n{source}"), analysis),
                [] as [serde_json::Value; 0]
            );
        }

        // Static extraction writes `class match` / `class lookup`, so it is
        // offered only where a `class` with those members is available at the
        // analysed point. iRules' own `class` is not on a Tcl 9.0 line, so the
        // fixture authors one there, as the extractor's own tests do.
        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.insert(tcl_registry::CommandSpec {
            name: "class",
            surface: Some(tcl_dialect::model::SpecSurface::TCL90_PLUS),
            subcommands: OUTPUTS,
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let context = tcl_registry::model::ingress::static_context_for("tcl9.0")
            .with_command_store(std::sync::Arc::new(registry));
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(context),
            LexerConfig::from_grammar(profile.grammar),
        );
        let mut lexical = tcl_diagnostics::analyser::Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        assert!(lexical.allows_lexical_declaration_advice());
        let candidates = suggest_for_analysis(source, &lexical);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0]["has_static_extraction"], true);
        // The shared supplied-source extractor checks the output handler at
        // this source horizon. A report candidate alone cannot restore it.
        let replaced_source = format!("proc class args {{}}; {source}");
        let replaced = tcl_diagnostics::analyser::Analyser::new()
            .with_resolved_input(lexical.resolved_input.as_ref().unwrap().clone())
            .analyse(&replaced_source, profile.name);
        let replaced_candidates = suggest_for_analysis(&replaced_source, &replaced);
        assert_eq!(replaced_candidates.len(), 1);
        assert_eq!(replaced_candidates[0]["has_static_extraction"], false);
        let config = lexical.body_lexer_config.as_mut().unwrap();
        config.strict_quoting = !config.strict_quoting;
        assert_eq!(
            suggest_for_analysis(source, &lexical),
            [] as [serde_json::Value; 0]
        );
    }

    #[test]
    fn wire_shape() {
        crate::install_surfaces();
        let source =
            "if {$host eq \"a.com\"} {\n    pool p\n} elseif {$host eq \"b.com\"} {\n    pool p\n}";
        let out = suggest_datagroup_extractions(&json!({ "source": source }));
        assert_eq!(out["total"], 1);
        assert!(out["candidates"].is_array());
    }

    #[test]
    fn original_switch_suggestions_share_scalar_subject_and_literal_case_values() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-datagroup-variable-subject
        // docs/design/analysis/name-resolution-proofs/original-datagroup-variable-subject.md
        for (subject, name) in [
            ("${café}", "café"),
            ("\"${a b}\"", "a b"),
            ("${literal$name}", "literal$name"),
            (r"${a\b}", r"a\b"),
            ("${a(}", "a("),
            ("${a(k)tail}", "a(k)tail"),
        ] {
            let source =
                format!("switch -exact -- {subject} {{GET {{drop}} POST {{drop}} PUT {{drop}}}}");
            let c = candidates(&source);
            assert_eq!(c.len(), 1, "{subject}");
            assert_eq!(c[0]["variable"], name);
            assert_eq!(c[0]["values"], json!(["GET", "POST", "PUT"]));
            assert_eq!(c[0]["has_static_extraction"], false);
        }
        for subject in [
            "{$x}", "{${x}}", r"\$x", "$x-tail", "$a(k)", "${a(k)}", "[get]", "$café",
        ] {
            let source =
                format!("switch -exact -- {subject} {{GET {{drop}} POST {{drop}} PUT {{drop}}}}");
            assert!(candidates(&source).is_empty(), "{subject}");
        }
        let source = "switch -exact -- $x {{\"quoted\"} {drop} plain {drop} third {drop}}";
        let c = candidates(source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["values"], json!(["\"quoted\"", "plain", "third"]));
    }

    #[test]
    fn original_switch_suggestions_keep_selected_alias_and_current_analysis() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-datagroup-variable-subject
        // docs/design/analysis/name-resolution-proofs/original-datagroup-variable-subject.md
        // The rule loader refuses `interp` (`IRULES_COMPILER_REFUSED`), so
        // a rule cannot hold this alias; the document is Tcl 8.6.
        let source = "interp alias {} select {} switch -exact --\nselect ${café} {GET {drop} POST {drop} PUT {drop}}";
        let mut analysis = crate::tools::analyse(source, "tcl8.6");
        let c = suggest_for_analysis(source, &analysis);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["variable"], "café");
        assert_eq!(c[0]["line"], 1);
        assert_eq!(c[0]["has_static_extraction"], false);
        assert_eq!(
            suggest_for_analysis(&format!("# changed\n{source}"), &analysis),
            [] as [serde_json::Value; 0]
        );
        analysis.resolved_input = None;
        assert_eq!(
            suggest_for_analysis(source, &analysis),
            [] as [serde_json::Value; 0]
        );
        let shadow =
            "proc switch {args} {}\nswitch -exact -- $x {GET {drop} POST {drop} PUT {drop}}";
        assert_eq!(candidates(shadow), [] as [serde_json::Value; 0]);
        for options in ["-nocase --", "-glob --", "$options --", "{*}$options --"] {
            let source = format!("switch {options} $x {{GET {{drop}} POST {{drop}} PUT {{drop}}}}");
            assert!(candidates(&source).is_empty(), "{options}");
        }
        let source = "switch -exact -- $x {GET {drop} POST {drop} PUT {drop}}";
        let mut analysis = crate::tools::analyse(source, DIALECT);
        assert_eq!(suggest_for_analysis(source, &analysis).len(), 1);
        let config = analysis.body_lexer_config.as_mut().unwrap();
        config.strict_quoting = !config.strict_quoting;
        assert_eq!(
            suggest_for_analysis(source, &analysis),
            [] as [serde_json::Value; 0]
        );
    }
}

#[cfg(test)]
mod original_arm_parser_purpose_tests {
    use super::*;

    #[test]
    fn original_datagroup_arm_parser_preserves_body_bom_and_actual_grammar_overrides() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Heuristic body shape only; static edit eligibility is independent.
        let config_for = |release| {
            let profile = tcl_registry::model::ingress::resolve_environment(release).unit_profile();
            LexerConfig::for_file_grammar(profile.grammar)
        };
        let config = config_for("tcl9.0");
        assert!(
            matches!(parse_set_or_return("set x value", config), Some(SetOrReturn::Set(name)) if name == "x")
        );
        assert!(parse_set_or_return("\u{feff}set x value", config).is_none());
        assert_eq!(
            tcl_source::segment::segment_commands_with_offset_and_config(
                "\u{feff}set x value",
                0,
                config
            )[0]
            .name(),
            "set"
        );
        // `${a{b}` names `a{b` on Tcl 8.4.20 and 8.6.18 (the first close
        // brace ends it); 9.0.4 and 9.1.0 nest and report "missing
        // close-brace for variable name".
        for (release, complete) in [
            ("tcl8.4", true),
            ("tcl8.6", true),
            ("tcl9.0", false),
            ("tcl9.1", false),
        ] {
            assert_eq!(
                matches!(
                    parse_set_or_return("return ${a{b}", config_for(release)),
                    Some(SetOrReturn::Return)
                ),
                complete,
                "{release}"
            );
        }
    }
    #[test]
    fn if_suggestions_use_actual_selected_source_schema_and_refuse_shadowed_heads() {
        crate::install_surfaces();
        for head in ["if", "::if", "\"if\""] {
            // A bare word is no expr operand (Tcl 8.6.18, 9.0.4: `invalid
            // bareword "a"`), so the operands are braced.
            let source = format!("{head} {{$host eq {{a}} || $host eq {{b}}}} {{drop}}");
            let analysis = crate::tools::analyse(&source, "tcl8.6");
            let found = suggest_for_analysis(&source, &analysis);
            assert_eq!(found.len(), 1, "{source}");
            assert_eq!(found[0]["variable"], "host");
            assert_eq!(found[0]["values"], json!(["a", "b"]));
            let mut labels = analysis.clone();
            for invocation in &mut labels.command_invocations {
                invocation.name = "changed presentation".into();
            }
            assert_eq!(suggest_for_analysis(&source, &labels), found);
            assert_eq!(
                suggest_for_analysis(&format!("{source} "), &analysis),
                [] as [serde_json::Value; 0]
            );
            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert_eq!(
                suggest_for_analysis(&source, &missing),
                [] as [serde_json::Value; 0]
            );
        }
        for source in [
            "proc if args {return NOOP}; if {$host eq {a} || $host eq {b}} {drop}",
            "rename if original_if; proc if args {return NOOP}; if {$host eq {a} || $host eq {b}} {drop}",
            "{*}{if {$host eq {a} || $host eq {b}} {drop}}",
        ] {
            let analysis = crate::tools::analyse(source, "tcl8.6");
            assert!(
                suggest_for_analysis(source, &analysis).is_empty(),
                "{source}"
            );
        }
    }
}

#[cfg(test)]
mod shared_expression_report_tests {
    use super::*;

    #[test]
    fn data_group_reports_use_completed_literal_data_and_actual_or_nodes() {
        crate::install_surfaces();
        for dialect in ["tcl8.6", "tcl9.1", "jim"] {
            let source = r#"if {($x eq "a||b") || ($x eq {$literal})} {puts SAME}"#;
            let analysis = crate::tools::analyse(source, dialect);
            let reports = suggest_for_analysis(source, &analysis);
            assert_eq!(reports.len(), 1, "{dialect}");
            assert_eq!(reports[0]["variable"], "x");
            assert_eq!(reports[0]["values"], json!(["a||b", "$literal"]));
            assert_eq!(reports[0]["value_count"], 2);
            let source = r#"if {$x eq {"80"} || $x eq { 80 }} {puts SAME}"#;
            let analysis = crate::tools::analyse(source, dialect);
            let reports = suggest_for_analysis(source, &analysis);
            assert_eq!(reports.len(), 1, "{dialect}");
            assert_eq!(reports[0]["values"], json!(["\"80\"", " 80 "]));
            assert_eq!(reports[0]["inferred_type"], "string");
            for source in [
                r#"if {$x == "01" || $x == "02"} {puts SAME}"#,
                r#"if {$x eq "$dynamic" || $x eq "two"} {puts SAME}"#,
                r#"if {$x eq "one" || $x eq "two"} {puts FIRST} elseif {$x eq "three"} {puts SECOND}"#,
            ] {
                let analysis = crate::tools::analyse(source, dialect);
                assert!(
                    suggest_for_analysis(source, &analysis).is_empty(),
                    "{dialect}: {source}"
                );
            }
        }
        assert_eq!(
            classify_body_shape(
                &["{return one}".to_owned(), "return two".to_owned()],
                LexerConfig::for_dialect("tcl8.6")
            ),
            "complex"
        );
        assert_eq!(
            classify_body_shape(
                &["return one".to_owned(), "return two".to_owned()],
                LexerConfig::for_dialect("tcl8.6")
            ),
            "return_mapping"
        );
    }
}
