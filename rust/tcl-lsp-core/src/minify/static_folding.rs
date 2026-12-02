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

//! The aggressive tier's folding of quoted strings whose value is statically proven.

use super::{SourceEdit, apply_edits, original};
use std::collections::BTreeMap;
use tcl_compiler::analyses::{ConstValue, LatticeValue};
use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit};
use tcl_compiler::taint::TaintColour;
use tcl_lexer::LexerConfig;
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::NumericValue;

// Static-substring folding: the aggressive tier's pass between the
// optimiser rewrites and name compaction.

/// Taint colours that prove a fixed-form value, so folding stays
/// safe even when the underlying value is tainted.
fn safe_taint_colours() -> TaintColour {
    TaintColour::IP_ADDRESS
        | TaintColour::PORT
        | TaintColour::FQDN
        | TaintColour::LIST_CANONICAL
        | TaintColour::REGEX_LITERAL
}

/// Fold only original quoted words whose exact reads have independent erasure proof.
pub(super) fn fold_original_static_substrings(
    source: &str,
    input: &tcl_compiler::analyser::ResolvedAnalysisInput,
) -> (String, usize, BTreeMap<String, String>) {
    let analysis = original::analysis_with_input(source, input);
    let context = input.context_registry();
    let registry = context.commands();
    let Some(unit) =
        crate::original_invocation::source_compilation_unit(source, &analysis, registry.facts())
    else {
        return (source.to_owned(), 0, BTreeMap::new());
    };
    if unit.ir_module.source_metadata_input.as_ref() != Some(input) {
        return (source.to_owned(), 0, BTreeMap::new());
    }
    let mut edits = BTreeMap::new();
    let mut folds = BTreeMap::new();
    for function in unit.all_body_function_units() {
        if function
            .invocation_metadata_context_for_module(registry.facts(), &unit.ir_module)
            .is_none()
        {
            continue;
        }
        for (&block, body) in &function.ssa.blocks {
            if !function.sccp.executable_blocks.contains(&block) {
                continue;
            }
            for index in 0..body.statements.len() {
                let view =
                    tcl_compiler::ssa::SsaSourceView::at_statement(&function.ssa, block, index);
                let Some(tokens) = view.source_tokens() else {
                    continue;
                };
                let Some(original) = tcl_compiler::ssa::original_analysis_words_for_statement(
                    &unit,
                    function,
                    block,
                    index,
                    registry.facts(),
                ) else {
                    continue;
                };
                let config = original.config();
                for word in tokens.words().iter().skip(1) {
                    let tcl_source::words::WordExpr::Template {
                        parts,
                        rejected: None,
                        ..
                    } = word
                    else {
                        continue;
                    };
                    let span = function.abs_span(word.source().span);
                    if !original
                        .words()
                        .iter()
                        .any(|source_word| source_word.span() == span)
                    {
                        continue;
                    }
                    let Some(inner_text) = source
                        .get(span.as_range())
                        .and_then(|source_text| source_text.strip_prefix('"'))
                        .and_then(|source_text| source_text.strip_suffix('"'))
                    else {
                        continue;
                    };
                    let Some(value) = fold_original_word_parts(
                        &unit,
                        function,
                        view,
                        parts,
                        registry.facts(),
                        config,
                    ) else {
                        continue;
                    };
                    let Some(replacement) =
                        tcl_syntax::word_rules::lexical_unicode_source_word(&value, config)
                    else {
                        continue;
                    };
                    edits.insert((span.start(), span.end()), replacement);
                    folds.insert(inner_text.to_owned(), value);
                }
            }
        }
    }
    let count = edits.len();
    let edits: Vec<_> = edits
        .into_iter()
        .map(|((start, end), text)| SourceEdit {
            span: start as usize..end as usize,
            text,
        })
        .collect();
    apply_edits(source, &edits).map_or_else(
        |_| (source.to_owned(), 0, BTreeMap::new()),
        |result| (result, count, folds),
    )
}

fn fold_original_word_parts(
    unit: &CompilationUnit,
    function: &FunctionUnit,
    view: tcl_compiler::ssa::SsaSourceView<'_>,
    parts: &[tcl_source::words::WordPart],
    registry: FactView<'_>,
    config: LexerConfig,
) -> Option<String> {
    let mut value = String::new();
    let mut substituted = false;
    for part in parts {
        match part {
            tcl_source::words::WordPart::Text { text, .. } => {
                value.push_str(&tcl_lexer::backslash_subst_in(text, config.escapes));
            }
            tcl_source::words::WordPart::Variable { spelling, source } => {
                let physical = view.replaceable_read_at(source, spelling, registry)?;
                let version = physical.version?;
                let original = tcl_compiler::ssa::original_source_read_at_unit(
                    unit,
                    function.abs_span(source.span),
                    registry,
                )?;
                if !std::ptr::eq(original.function(), function)
                    || original.symbol() != physical.symbol
                    || original.version() != Some(version)
                {
                    return None;
                }
                let key = (physical.symbol, version);
                if function.taints.get(&key).is_some_and(|taint| {
                    taint.is_tainted() && !taint.colours.intersects(safe_taint_colours())
                }) {
                    return None;
                }
                let LatticeValue::Const(constant) = function.sccp.values.get(&key)? else {
                    return None;
                };
                value.push_str(&const_to_string(constant)?);
                substituted = true;
            }
            tcl_source::words::WordPart::CommandSubstitution { .. }
            | tcl_source::words::WordPart::Opaque { .. } => return None,
        }
    }
    substituted.then_some(value)
}

/// Render an integer / string SCCP constant; `None` for boolean /
/// float (rendering is ambiguous, so folding bails for safety).
fn const_to_string(cv: &ConstValue) -> Option<String> {
    match cv {
        ConstValue::Number(NumericValue::Int(n)) => Some(n.to_string()),
        ConstValue::String(s) => Some(s.as_str().to_owned()),
        ConstValue::Number(NumericValue::Bool(_) | NumericValue::Float(_)) => None,
    }
}

/// Fixture scalar eligibility uses the shared reference extent and grammar.
#[cfg(test)]
fn scalar_reference_at(text: &str, pos: usize, config: LexerConfig) -> (usize, Option<&str>) {
    if text.as_bytes().get(pos) != Some(&b'$') {
        return (pos.saturating_add(1), None);
    }
    let Ok(Some(reference)) = tcl_lexer::scan_var_ref(text.as_bytes(), pos, config) else {
        return (pos.saturating_add(1), None);
    };
    if reference.index.is_some() {
        return (reference.next, None);
    }
    (reference.next, std::str::from_utf8(reference.name).ok())
}

#[cfg(test)]
pub(super) fn parse_var_ref(
    text: &str,
    pos: usize,
    style: tcl_dialect::BracedVarStyle,
) -> (usize, Option<&str>) {
    scalar_reference_at(
        text,
        pos,
        LexerConfig {
            braced_var: style,
            ..LexerConfig::default()
        },
    )
}
