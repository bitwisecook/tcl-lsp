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

//! Possible original body names retain source geometry without entering a frame.

use std::collections::HashSet;
use tcl_lexer::NativeWord;
use tcl_registry::facts::FactView;
use tcl_registry::{ArgRole, InvocationWord, InvocationWords};

pub(crate) struct OriginalBodyNameCandidates {
    pub(crate) names: HashSet<String>,
    pub(crate) unknown_residual: bool,
}

pub(crate) fn original_authored_body_name_candidates(
    tokens: &crate::command_binding::ir::CommandTokens,
    registry: FactView<'_>,
) -> Option<OriginalBodyNameCandidates> {
    let source = super::original_authored_source_structure(tokens, registry)?;
    let bodies = source.with_source_schema(registry, |schema| {
        Some(
            schema
                .authored_source_plain_script_arguments()?
                .into_iter()
                .filter(|&argument| {
                    schema.authored_source_script_timing_at(argument)
                        == Some(tcl_registry::ScriptTiming::SameInvocation)
                })
                .collect::<Vec<_>>(),
        )
    })?;
    if bodies.is_empty() {
        return None;
    }
    let mut result = OriginalBodyNameCandidates {
        names: HashSet::new(),
        unknown_residual: true,
    };
    for argument in bodies {
        if let Some(body) = source.original_argument_word(argument) {
            collect(
                body,
                registry,
                source.dialect(),
                source.realm(),
                0,
                &mut result,
            );
        }
    }
    Some(result)
}

fn collect(
    body: &NativeWord,
    registry: FactView<'_>,
    dialect: Option<tcl_native_model::InvocationDialect>,
    realm: tcl_dialect::model::InvocationRealm,
    depth: u32,
    result: &mut OriginalBodyNameCandidates,
) {
    if tcl_core_types::RecursionLimit(32).exceeded(depth) {
        return;
    }
    let Some(span) = super::source_scoped_body::original_written_script_body_span(body) else {
        return;
    };
    let Ok(text) = body.image().try_text() else {
        return;
    };
    let Some(content) = text.get(span.as_range()) else {
        return;
    };
    let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
        crate::var_refs::VarScanOptions::default(),
        body.config(),
    );
    result
        .names
        .extend(scanner.scan_lexical_word(content, registry));
    let Ok(plan) = tcl_lexer::native_script_words_in_with_purpose(
        body.image().clone(),
        span,
        body.config(),
        tcl_lexer::SourceSegmentationPurpose::NestedScript,
    ) else {
        return;
    };
    for command in plan.commands {
        let original = command.words;
        if original.is_empty() {
            continue;
        }
        let values = original
            .iter()
            .map(tcl_syntax::word_rules::original_static_word_unicode_value)
            .collect::<Vec<_>>();
        let word = |at: usize| {
            if original[at].group().expand {
                return InvocationWord::Expanded;
            }
            values[at]
                .as_deref()
                .map_or(InvocationWord::Dynamic, |bytes| {
                    super::source_structure::source_schema_word(InvocationWord::KnownBytes(bytes))
                })
        };
        let arguments = (1..original.len()).map(word).collect::<Vec<_>>();
        let mut words = InvocationWords::structured(word(0), &arguments);
        if let Some(dialect) = dialect {
            words = words.with_dialect(dialect);
        }
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                registry, None, words, realm,
            );
        let Some(schema) = selected.resolved() else {
            continue;
        };
        let facts = schema.facts();
        let (roles, _) = schema.authored_source_argument_roles();
        for (ordinal, role) in roles {
            let argument = facts.argument_offset + usize::from(ordinal);
            let Some(value) = values
                .get(argument + 1)
                .and_then(Option::as_deref)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
            else {
                continue;
            };
            match role {
                ArgRole::VarRead | ArgRole::VarWrite => {
                    result.names.insert(value.to_owned());
                }
                ArgRole::LoopVarList | ArgRole::StaticVarList => {
                    if let Ok(names) =
                        tcl_syntax::word_rules::WordValueRules::from_config(&body.config())
                            .split_list(value)
                    {
                        result
                            .names
                            .extend(names.into_iter().map(std::borrow::Cow::into_owned));
                    }
                }
                _ => {}
            }
        }
        if let Some(bodies) = schema.authored_source_plain_script_arguments() {
            for argument in bodies {
                if schema.authored_source_script_timing_at(argument)
                    == Some(tcl_registry::ScriptTiming::SameInvocation)
                    && let Some(child) = original.get(argument + 1)
                {
                    collect(child, registry, dialect, realm, depth + 1, result);
                }
            }
        }
    }
}
