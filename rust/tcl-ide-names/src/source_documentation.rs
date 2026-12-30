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

//! Markdown cards from retained procedure and class declarations.

use tcl_binding::declarations::{ClassDef, ProcDef};
use tcl_diagnostics::analyser::AnalysisResult;

use crate::written_call::{WrittenPlace, WrittenScript};

fn formal_words(params: &[tcl_model::procedure::ParamDef]) -> String {
    let words: Vec<String> = params
        .iter()
        .map(|p| {
            if p.has_default {
                format!(
                    "{{{} {}}}",
                    p.name,
                    p.default_value.as_deref().unwrap_or("")
                )
            } else {
                p.name.clone()
            }
        })
        .collect();
    words.join(" ")
}

/// The comment above the command that declares `member` in `source`.
fn member_comment(
    source: &str,
    analysis: &AnalysisResult,
    member: &tcl_binding::declarations::MethodDef,
) -> Option<String> {
    let script = WrittenScript {
        source,
        registry: analysis.resolved_registry()?,
        config: analysis.body_lexer_config?,
    };
    match script.place_at(member.name_span.start())? {
        WrittenPlace::Call(call) => call.command.preceding_comment,
        WrittenPlace::Member(_) => None,
    }
}

/// The declaration and comment of a class member of the document `source`,
/// below its card's heading.
#[must_use]
pub fn member_declaration_text(
    keyword: &str,
    member: &tcl_binding::declarations::MethodDef,
    (source, analysis): (&str, &AnalysisResult),
) -> String {
    let mut text = String::new();
    if !member.params_computed {
        let name = if member.name.is_empty() || member.is_declared_by_keyword(keyword) {
            String::new()
        } else {
            format!(" {}", member.name)
        };
        text = format!(
            "\n\n```tcl\n{keyword}{name} {{{}}} {{...}}\n```",
            formal_words(&member.params)
        );
    }
    let comment = if member.doc.is_empty() {
        member_comment(source, analysis, member)
    } else {
        Some(member.doc.clone())
    };
    if let Some(comment) = comment {
        text.push_str("\n\n");
        text.push_str(&format_docstring(&comment));
    }
    text
}

/// Render a procedure declaration and its harvested documentation.
#[must_use]
pub fn proc_hover_text(proc_def: &ProcDef) -> String {
    let sig = format!(
        "proc {} {{{}}} {{...}}",
        proc_def.qualified_name,
        formal_words(&proc_def.params)
    );
    let mut parts = vec![format!("```tcl\n{sig}\n```")];
    if !proc_def.doc.is_empty() {
        // Render `@param` / `@return` /
        // `@brief` tagged docstrings as structured Markdown
        // sections rather than the raw harvested text.  Lines
        // that don't carry a tag fall through into the
        // description block, preserving free-form comments
        // for procs that don't use Doxygen-style tags.
        parts.push(format_docstring(&proc_def.doc));
    }
    parts.join("\n\n")
}

/// Parse a raw docstring and render it as Markdown for LSP
/// hover.
///
/// Recognised tags:
///
/// * `@brief <text>` — short summary surfaced before the
///   description block.
/// * `@param <name> <text>` — parameter docs rendered as a
///   bulleted **Parameters** list.
/// * `@return <text>` / `@returns <text>` — return-value
///   description surfaced as a **Returns** line.
///
/// Other lines accumulate into the description block.  Pure-
/// decoration lines (a run of `.`, `-`, `=`, `*`, `~`, `#`)
/// are dropped.
#[must_use]
pub fn format_docstring(text: &str) -> String {
    let mut brief = String::new();
    let mut description_lines: Vec<String> = Vec::new();
    let mut params: Vec<(String, String)> = Vec::new();
    let mut returns_parts: Vec<String> = Vec::new();

    for line in text.lines() {
        let stripped = line.trim();
        let low = stripped.to_ascii_lowercase();
        if let Some(rest) = low
            .strip_prefix("@param ")
            .or_else(|| low.strip_prefix("@param\t"))
        {
            // Use the original `stripped` slice for body extract
            // so we preserve case on the parameter name and
            // description.  Find the offset of `rest` within
            // `low` (always 7 — `@param ` length).
            let body = &stripped[7..].trim();
            let mut iter = body.splitn(2, char::is_whitespace);
            let Some(name) = iter.next() else {
                continue;
            };
            let name = name.trim_end_matches(['-', ' ']);
            let desc = iter
                .next()
                .map_or_default(|s| s.trim_start_matches(['-', ' ']).to_string());
            params.push((name.to_string(), desc));
            let _ = rest;
            continue;
        }
        if low.starts_with("@return ")
            || low.starts_with("@return\t")
            || low.starts_with("@returns ")
            || low.starts_with("@returns\t")
        {
            let body = stripped
                .split_once(char::is_whitespace)
                .map_or("", |x| x.1)
                .trim();
            returns_parts.push(body.trim_start_matches(['-', ' ']).to_string());
            continue;
        }
        if let Some(rest) = low
            .strip_prefix("@brief ")
            .or_else(|| low.strip_prefix("@brief\t"))
        {
            brief = stripped[7..].trim().to_string();
            let _ = rest;
            continue;
        }
        // Drop decoration-only lines.
        if !stripped.is_empty()
            && stripped
                .chars()
                .all(|c| matches!(c, '.' | '-' | '=' | '*' | '~' | '#'))
        {
            continue;
        }
        description_lines.push(stripped.to_string());
    }

    let description = description_lines.join("\n");
    let description = description.trim().to_string();
    let returns_text = returns_parts.join(" ");

    let mut parts: Vec<String> = Vec::new();
    if !brief.is_empty() {
        parts.push(brief);
    }
    if !description.is_empty() {
        parts.push(description);
    }
    if !params.is_empty() {
        let mut lines = vec!["**Parameters:**".to_string()];
        for (name, desc) in &params {
            if desc.is_empty() {
                lines.push(format!("- **{name}**"));
            } else {
                lines.push(format!("- **{name}** \u{2014} {desc}"));
            }
        }
        parts.push(lines.join("\n"));
    }
    if !returns_text.is_empty() {
        parts.push(format!("**Returns:** {returns_text}"));
    }
    parts.join("\n\n")
}

fn append_class_hierarchy_details(
    analysis: &AnalysisResult,
    class_def: &ClassDef,
    details: &mut Vec<String>,
) {
    // MRO chain + direct subclasses from the class hierarchy — surfaces
    // the inheritance shape inline. Only shown when non-trivial.
    if let Some(source_name) = &class_def.source_name {
        let mut records = analysis.original_class_declarations().filter(|record| {
            record.name() == source_name && record.metadata().name_span == class_def.name_span
        });
        if let Some(record) = records.next().filter(|_| records.next().is_none()) {
            use tcl_binding::command_binding::class_metadata::original_instance_metadata_order;
            if let Some(order) =
                original_instance_metadata_order(analysis, record).filter(|order| order.len() > 1)
            {
                details.push(format!(
                    "**MRO**: {}",
                    order
                        .iter()
                        .map(|provider| provider.metadata().qualified_name.as_str())
                        .collect::<Vec<_>>()
                        .join(" → ")
                ));
            }
            let mut subclasses = analysis
                .original_class_declarations()
                .filter_map(|candidate| {
                    use tcl_binding::declarations::OriginalSourceClassRelationKind;
                    use tcl_model::class_members::MemberSide;
                    let parents = candidate.metadata().original_relations.resolve(
                        MemberSide::Instance,
                        OriginalSourceClassRelationKind::Superclass,
                        |relation| {
                            let selected = relation.lookup().first_matching_publications(
                                analysis
                                    .original_class_declarations()
                                    .map(|record| (record.name(), record)),
                            );
                            match selected.as_slice() {
                                [record] => Some(*record),
                                _ => None,
                            }
                        },
                    )?;
                    parents
                        .iter()
                        .any(|parent| parent.declaration_site() == record.declaration_site())
                        .then_some(candidate.metadata().qualified_name.as_str())
                })
                .collect::<Vec<_>>();
            subclasses.sort_unstable();
            if !subclasses.is_empty() {
                details.push(format!("**Subclasses**: {}", subclasses.join(", ")));
            }
        }
    } else if analysis.allows_lexical_declaration_advice() {
        let hierarchy = analysis.class_hierarchy();
        let qname = &class_def.qualified_name;
        if let Some(mro) = hierarchy.mro_map.get(qname).filter(|mro| mro.len() > 1) {
            details.push(format!("**MRO**: {}", mro.join(" → ")));
        }
        if let Some(subs) = hierarchy
            .subclasses
            .get(qname)
            .filter(|subs| !subs.is_empty())
        {
            let mut names = subs.iter().map(String::as_str).collect::<Vec<_>>();
            names.sort_unstable();
            details.push(format!("**Subclasses**: {}", names.join(", ")));
        }
    }
}

/// Render a class declaration and its current source hierarchy details.
#[must_use]
pub fn class_hover_text(analysis: &AnalysisResult, class_def: &ClassDef) -> String {
    let original_word = class_def.source_name.as_ref().and_then(|name| {
        let mut records = analysis.original_class_declarations().filter(|record| {
            record.name() == name && record.metadata().name_span == class_def.name_span
        });
        let record = records.next()?;
        if records.next().is_some() || record.name_input().display().is_some() {
            return None;
        }
        tcl_syntax::naming::native_command_source_word(
            name.policy().recipe(),
            name.slot(),
            record.name_input().source_image().channel(),
            record.name_input().lexer_config(),
        )
    });
    let mut sig = format!(
        "{} create {}",
        class_def.metaclass,
        original_word
            .as_deref()
            .unwrap_or(&class_def.qualified_name)
    );
    if !class_def.superclasses.is_empty() {
        use std::fmt::Write as _;
        let _ = write!(sig, " (superclass: {})", class_def.superclasses.join(", "));
    }
    if !class_def.mixins.is_empty() {
        use std::fmt::Write as _;
        let _ = write!(sig, " (mixin: {})", class_def.mixins.join(", "));
    }
    let mut parts = vec![format!("```tcl\n{sig}\n```")];
    let mut details: Vec<String> = Vec::new();
    for (side, title) in [
        (tcl_model::class_members::MemberSide::Instance, "Methods"),
        (
            tcl_model::class_members::MemberSide::ClassObject,
            "Class methods",
        ),
    ] {
        let names = if class_def.source_name.is_some() {
            crate::original_oo::own_method_labels(class_def, side)
        } else if analysis.allows_lexical_declaration_advice() {
            let table = match side {
                tcl_model::class_members::MemberSide::Instance => &class_def.methods,
                tcl_model::class_members::MemberSide::ClassObject => &class_def.class_methods,
            };
            let mut names = table.keys().cloned().collect::<Vec<_>>();
            names.sort();
            Some(names)
        } else {
            None
        };
        if let Some(names) = names.filter(|names| !names.is_empty()) {
            details.push(format!("**{title}**: {}", names.join(", ")));
        }
    }
    if !class_def.variables.is_empty() {
        details.push(format!(
            "**Instance variables**: {}",
            class_def.variables.join(", ")
        ));
    }
    append_class_hierarchy_details(analysis, class_def, &mut details);
    if !details.is_empty() {
        parts.push(details.join("  \n"));
    }
    if !class_def.doc.is_empty() {
        parts.push(class_def.doc.clone());
    }
    parts.join("\n\n")
}
