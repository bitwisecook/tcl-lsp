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

//! Variable-name candidates: visible locals, cross-namespace names and array elements.

use super::{
    CompletionEdit, CompletionItem, CompletionKind, FilteredCandidates, char_col_to_utf16,
    decorate_fuzzy_items, filter_candidates,
};
use rustc_hash::{FxHashMap, FxHashSet};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::CurrentSourceContext;
use tcl_ide_model::positions::byte_offset_at;
use tcl_ide_model::positions::utf16_col_to_char_col;

/// `::`-qualify a global variable name reached from a local (proc / nested
/// namespace) context; leave already-qualified names and locals untouched.
/// `qualify_globals` is the set of root-scope names that need it (`None` at
/// global scope, where bare names are correct).
fn qualified_var_name(name: &str, qualify_globals: Option<&FxHashSet<String>>) -> String {
    match qualify_globals {
        Some(globals)
            if globals.contains(name) && tcl_syntax::naming::unroot_rooted_key(name).is_none() =>
        {
            tcl_syntax::naming::root_unrooted_key(name)
        }
        _ => name.to_owned(),
    }
}

pub(super) fn variable_completions_in_source(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    prefix: &tcl_lexer::word_parts::VariableCursorPrefix,
) -> Vec<CompletionItem> {
    let line_text = source.split('\n').nth(line as usize).unwrap_or("");
    let line_index = tcl_lexer::LineIndex::new(source);
    let byte_offset = byte_offset_at(&line_index, source, line, character);
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let Some(image) = analysis
        .retained_command_realm()
        .and_then(|realm| realm.original_source_image())
    else {
        return Vec::new();
    };
    if image.bytes() != source.as_bytes()
        || !analysis.matches_original_source_image(image, config)
        || !prefix.matches_source(image, config)
        || prefix.reference_span().end() != byte_offset
    {
        return Vec::new();
    }
    let Some(partial) = source.get(prefix.partial_span().as_range()) else {
        return Vec::new();
    };
    let begin = line_index.position_at_utf16(prefix.reference_span().start(), source);
    let finish = line_index.position_at_utf16(prefix.completion_replacement_span().end(), source);
    if begin.line != line || finish.line != line {
        return Vec::new();
    }
    let has_open_brace = prefix.is_braced();
    let edit_start = Some(begin.character.get());
    let edit_end = finish.character.get();
    let end = utf16_col_to_char_col(line_text, edit_end);

    let Some(advice) = analysis.variable_scopes_by_name(image, config, byte_offset) else {
        return Vec::new();
    };

    // An explicit index is distinct from parentheses inside a braced name.
    if prefix.index_span().is_some() {
        return array_element_completions(
            line_text,
            &advice,
            partial,
            end,
            edit_start,
            has_open_brace,
        );
    }

    // Source visibility and rooted insertion share the checked scope selector.
    let mut names = visible_variable_names(&advice, partial);
    names.extend(
        dictionary_key_names(source, analysis, byte_offset)
            .filter(|name| name.starts_with(partial)),
    );
    names.sort_unstable();
    names.dedup();

    let qualify_globals =
        tcl_ide_names::variable_queries::global_vars_needing_qualification(&advice);

    let edit = VarEdit {
        start: edit_start,
        end: edit_end,
        has_open_brace,
        config,
    };
    let mut items = Vec::new();
    push_local_var_items(&mut items, names, qualify_globals.as_ref(), edit);
    // Cross-namespace candidates — variables in *other* namespaces, offered in
    // fully-qualified `::ns::var` form (vars in the cursor's own namespace
    // chain are already above as bare names).
    push_cross_namespace_vars(&mut items, &advice, partial, edit);
    if !items.is_empty() {
        return items;
    }

    // Fuzzy fallback for the whole variable response: nothing
    // prefix-matched the fragment, so re-enumerate every candidate
    // (local and cross-namespace) and offer the closest names.
    let mut universe = Vec::new();
    push_local_var_items(
        &mut universe,
        visible_variable_names(&advice, ""),
        qualify_globals.as_ref(),
        edit,
    );
    push_cross_namespace_vars(&mut universe, &advice, "", edit);
    let FilteredCandidates {
        candidates: mut fallback,
        fuzzy,
    } = filter_candidates(partial, universe, |item| {
        item.label.strip_prefix('$').unwrap_or(&item.label)
    });
    if fuzzy {
        // The on-screen fragment (sigil included) — the text editors
        // match the replaced range against.
        let typed = if has_open_brace {
            format!("${{{partial}")
        } else {
            format!("${partial}")
        };
        decorate_fuzzy_items(&mut fallback, &typed);
    }
    fallback
}

/// The keys `dict with NAME` turns into variables around `at`, where `NAME`
/// was last given a braced dictionary.
fn dictionary_key_names(
    source: &str,
    analysis: &AnalysisResult,
    at: u32,
) -> impl Iterator<Item = String> {
    use tcl_ide_names::variable_queries::source_frame_extent;
    use tcl_registry::{ArgRole, Traits, hooks::AnalyserHookId};
    use tcl_syntax::word_rules::WordValueRules;

    let mut opened: Vec<Option<String>> = Vec::new();
    let mut written: FxHashMap<String, Option<String>> = FxHashMap::default();
    let mut rules = None;
    if let Some(current) = CurrentSourceContext::capture(source, analysis) {
        let registry = current.registry();
        rules = Some(WordValueRules::from_config(&current.config()));
        let frame = source_frame_extent(analysis, at);
        tcl_ide_model::executable_regions::visit_analysis_executable_commands(
            source,
            analysis,
            &mut |command, _, _| {
                let span = command.span;
                let arguments: Vec<&str> = command.args().iter().map(String::as_str).collect();
                if span.start() >= at || source_frame_extent(analysis, span.start()) != frame {
                    return false;
                }
                let Some(spec) = registry.get(command.name()) else {
                    return false;
                };
                let writes =
                    registry.arg_indices_for_role(command.name(), &arguments, ArgRole::VarWrite);
                let replaces = spec.subcommands.is_empty()
                    && !spec
                        .traits
                        .intersects(Traits::READS_BEFORE_WRITE.union(Traits::WHOLE_ARRAY_ARG));
                if let [operation, name, _] = arguments.as_slice()
                    && at <= span.end()
                    && spec
                        .resolve_subcommand(operation)
                        .is_some_and(|row| row.analyser_hook == Some(AnalyserHookId::DictWith))
                {
                    opened.push(written.get(*name).cloned().flatten());
                }
                for index in &writes {
                    let braced = command
                        .argv
                        .get(index + 2)
                        .is_some_and(|word| word.kind == tcl_lexer::TokenType::Str);
                    let value =
                        (replaces && writes.len() == 1 && braced && arguments.len() == index + 2)
                            .then(|| arguments[index + 1].to_owned());
                    written.insert(arguments[*index].to_owned(), value);
                }
                false
            },
        );
    }
    opened.into_iter().flatten().flat_map(move |dictionary| {
        let elements = rules
            .and_then(|rules| rules.split_list(&dictionary).ok())
            .unwrap_or_default();
        let pairs = elements.as_chunks::<2>();
        let whole = pairs.1.is_empty();
        pairs
            .0
            .iter()
            .filter(|_| whole)
            .map(|[key, _]| key.to_string())
            .collect::<Vec<_>>()
    })
}

/// Whether a procedure takes the place of a command that writes variables, as
/// `proc dict args {}` does. The named scopes still hold what `dict for` binds.
fn redefines_a_writer(analysis: &AnalysisResult) -> bool {
    use tcl_registry::ArgRole;
    let Some(registry) = analysis.resolved_registry() else {
        return false;
    };
    analysis.all_procs.keys().any(|name| {
        let Some(bare) = tcl_syntax::naming::unroot_rooted_key(name) else {
            return false;
        };
        registry.get(bare).is_some_and(|spec| {
            let writes = |role: &ArgRole| matches!(role, ArgRole::VarWrite | ArgRole::LoopVarList);
            spec.arg_roles.iter().any(|(_, role)| writes(role))
                || spec
                    .subcommands
                    .iter()
                    .any(|row| row.arg_roles.iter().any(|(_, role)| writes(role)))
        })
    })
}

/// Add the variables that the scope at the cursor holds by name to the proved
/// list. A script that `uplevel` runs in another frame sees only its own.
pub(super) fn with_named_variables(
    source: &str,
    (line, character): (u32, u32),
    analysis: &AnalysisResult,
    prefix: &tcl_lexer::word_parts::VariableCursorPrefix,
    proved: Vec<CompletionItem>,
) -> Vec<CompletionItem> {
    let (Some(config), Some(partial)) = (
        analysis.body_lexer_config,
        source.get(prefix.partial_span().as_range()),
    ) else {
        return proved;
    };
    if prefix.index_span().is_some()
        || analysis.has_original_vendor_source_names()
        || redefines_a_writer(analysis)
    {
        return proved;
    }
    let image = tcl_lexer::SourceImage::document(source);
    let at = prefix.reference_span().end();
    let Some(advice) = analysis.variable_scopes_by_name(&image, config, at) else {
        return proved;
    };
    let named = variable_completions_in_source(source, line, character, analysis, prefix);
    if advice.is_uplevel_script() {
        return named;
    }
    let proved_labels: FxHashSet<String> = proved.iter().map(|item| item.label.clone()).collect();
    let mut items = proved;
    for item in named {
        if !items.iter().any(|known| known.label == item.label) {
            items.push(item);
        }
    }
    // A name that only resembles the fragment is a last resort.
    let matches = |item: &CompletionItem| {
        item.label
            .trim_start_matches(['$', '{'])
            .starts_with(partial)
    };
    if items.iter().any(matches) {
        items.retain(matches);
    }
    // A local hides the global of its name until `::` is typed. Two proved
    // spellings are of one variable, as after `global x`.
    if tcl_syntax::naming::unroot_rooted_key(partial).is_none() {
        let bare: FxHashSet<String> = items.iter().map(|item| item.label.clone()).collect();
        items.retain(|item| {
            item.label
                .strip_prefix('$')
                .and_then(tcl_syntax::naming::unroot_rooted_key)
                .is_none_or(|name| {
                    let bare_label = format!("${name}");
                    !bare.contains(&bare_label)
                        || (proved_labels.contains(&bare_label)
                            && proved_labels.contains(&item.label))
                })
        });
    }
    items.sort_by(|left, right| left.label.cmp(&right.label));
    items
}

/// Complete registry-owned globals and their known keys from the document's
/// selected release and genuine global lexical context.
pub(super) fn extend_special_variable_completions(
    source: &str,
    analysis: &AnalysisResult,
    prefix: &tcl_lexer::word_parts::VariableCursorPrefix,
    index: &tcl_lexer::LineIndex,
    items: &mut Vec<CompletionItem>,
) {
    use tcl_registry::special_vars::SpecialVarKind;
    use tcl_syntax::naming::{
        array_source_reference, array_variable_completion_prefix, scalar_source_reference,
    };

    let Some(current) = CurrentSourceContext::capture(source, analysis) else {
        return;
    };
    let config = current.config();
    let image = tcl_lexer::SourceImage::document(source);
    let reference = prefix.reference_span().start();
    let Some(partial) = source
        .get(prefix.partial_span().as_range())
        .filter(|text| !text.is_empty())
    else {
        return;
    };
    if !variable_in_document_root(analysis, &image, config, reference) {
        return;
    }
    let context = current.context();
    let query = Some(context.context().authoring_query());
    let begin = index.position_at_utf16(prefix.reference_span().start(), source);
    let finish = index.position_at_utf16(prefix.completion_replacement_span().end(), source);
    if begin.line != finish.line {
        return;
    }
    let mut append = |label: String, new_text: String| {
        if items.iter().any(|item| item.label == label) {
            return;
        }
        items.push(CompletionItem {
            label,
            insert_text: new_text.clone(),
            kind: CompletionKind::Variable,
            text_edit: Some(CompletionEdit {
                start_char: begin.character.get(),
                end_char: finish.character.get(),
                new_text,
            }),
            ..CompletionItem::default()
        });
    };
    if prefix.index_span().is_some() {
        if let Some((root, partial_index)) = array_variable_completion_prefix(partial)
            && let Some(spec) = current.registry().special_var_in_dialect(root, query)
        {
            for key in spec
                .keys_in(query)
                .filter(|key| key.key.starts_with(partial_index))
            {
                if let Some(reference) =
                    array_source_reference(root, key.key, config, prefix.is_braced())
                {
                    append(format!("${root}({})", key.key), reference);
                }
            }
        }
    } else {
        for spec in current
            .registry()
            .special_vars_for_dialect(query)
            .filter(|spec| spec.kind != SpecialVarKind::Namespace && spec.name.starts_with(partial))
        {
            if let Some(reference) = scalar_source_reference(spec.name, config, prefix.is_braced())
            {
                append(format!("${}", spec.name), reference);
            }
        }
    }
    items.sort_by(|left, right| left.label.cmp(&right.label));
}

fn variable_in_document_root(
    analysis: &AnalysisResult,
    image: &tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    reference: u32,
) -> bool {
    use tcl_names::variable::VariableExecutionFrame;

    let logical_root = analysis
        .logical_variable_scope_advice(image, config, reference)
        .is_some_and(|advice| {
            advice
                .eligible_scopes()
                .last()
                .is_some_and(|scope| std::ptr::eq(scope, advice.root()))
        });
    logical_root
        || analysis
            .original_variable_frame_in_source(image, config, reference)
            .map_or_else(
                || {
                    // Native source retains body frames separately from the
                    // document root. Require its retained outermost namespace.
                    analysis
                        .original_namespace_scope_at(reference)
                        .is_some_and(tcl_names::namespace::SignatureNamespaceScope::is_root)
                        && !analysis.global_scope.children.iter().any(|child| {
                            child.body_span.is_some_and(|span| {
                                span.start() <= reference && reference <= span.end()
                            })
                        })
                },
                |frame| matches!(frame.frame(), VariableExecutionFrame::Global),
            )
}

/// Sorted current source names matching the fragment before insertion validation.
pub(super) fn visible_variable_names(
    advice: &tcl_diagnostics::analyser::scope::LogicalVariableScopeAdvice<'_>,
    partial: &str,
) -> Vec<String> {
    let mut names: Vec<String> = tcl_ide_names::variable_queries::visible_variable_names(advice)
        .into_iter()
        .filter(|n| n.starts_with(partial))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Append `$name` / `${name}` items for `names` (already sorted and
/// deduplicated), `::`-qualifying globals reached from a local
/// context and forcing the `${…}` form when the user already typed
/// `${` or the bare `$name` syntax can't carry the name (hyphens,
/// dots, …).
pub(super) fn push_local_var_items(
    items: &mut Vec<CompletionItem>,
    names: Vec<String>,
    qualify_globals: Option<&FxHashSet<String>>,
    edit: VarEdit,
) {
    for name in names {
        // `::`-qualify a global reached from a local context; leave already
        // qualified names and locals untouched.
        let qname = qualified_var_name(&name, qualify_globals);
        let Some(new_text) =
            tcl_syntax::naming::scalar_source_reference(&qname, edit.config, edit.has_open_brace)
        else {
            continue;
        };
        let text_edit = edit.start.map(|start_char| CompletionEdit {
            start_char,
            end_char: edit.end,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label: format!("${qname}"),
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: None,
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
}

/// Edit-range + brace-form parameters shared by the variable-name builders.
#[derive(Clone, Copy)]
pub(super) struct VarEdit {
    pub(super) start: Option<u32>,
    pub(super) end: u32,
    pub(super) has_open_brace: bool,
    pub(super) config: tcl_lexer::LexerConfig,
}

/// Append fully-qualified `::ns::var` candidates from namespaces outside the
/// cursor's own lexical chain, deduped against the labels already in `items`.
fn push_cross_namespace_vars(
    items: &mut Vec<CompletionItem>,
    advice: &tcl_diagnostics::analyser::scope::LogicalVariableScopeAdvice<'_>,
    partial: &str,
    edit: VarEdit,
) {
    let mut seen: FxHashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    for qname in advice.cross_namespace_variable_names() {
        if !qname.starts_with(partial) {
            continue;
        }
        // A local already offered as `$foo` hides the global until the author
        // starts to type `$::`.
        if partial.is_empty()
            && tcl_syntax::naming::unroot_rooted_key(&qname)
                .is_some_and(|bare| seen.contains(&format!("${bare}")))
        {
            continue;
        }
        let label = format!("${qname}");
        if !seen.insert(label.clone()) {
            continue;
        }
        let Some(new_text) =
            tcl_syntax::naming::scalar_source_reference(&qname, edit.config, edit.has_open_brace)
        else {
            continue;
        };
        let text_edit = edit.start.map(|start_char| CompletionEdit {
            start_char,
            end_char: edit.end,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label,
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: Some("namespace variable".to_string()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
}

/// Build `$arr(index)` completions for the recorded indices of `arr` when
/// the partial contains `(`.  Always returns (suggestions or empty) —
/// preventing command completion from replacing an array-element response.
fn array_element_completions(
    line_text: &str,
    advice: &tcl_diagnostics::analyser::scope::LogicalVariableScopeAdvice<'_>,
    partial: &str,
    end: usize,
    edit_start: Option<u32>,
    has_open_brace: bool,
) -> Vec<CompletionItem> {
    // The caller dispatches here exactly when `partial` contains a `(`.
    let Some((arr_name, elem_prefix)) =
        tcl_syntax::naming::array_variable_completion_prefix(partial)
    else {
        return Vec::new();
    };
    let candidates = advice.array_index_candidates(arr_name);
    let arr_edit_end = char_col_to_utf16(line_text, end);
    let FilteredCandidates {
        candidates: elems,
        fuzzy,
    } = filter_candidates(elem_prefix, candidates, |candidate| candidate.index());
    let mut items = Vec::new();
    for candidate in elems {
        let Some(new_text) = candidate.source_reference(has_open_brace) else {
            continue;
        };
        let elem = candidate.index();
        let text_edit = edit_start.map(|start_char| CompletionEdit {
            start_char,
            end_char: arr_edit_end,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label: format!("${arr_name}({elem})"),
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: None,
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
    if fuzzy {
        // The on-screen fragment runs from the `$` to the cursor (the
        // partial spans `arr(prefix`), sigil included.
        decorate_fuzzy_items(&mut items, &format!("${partial}"));
    } else {
        items.sort_by(|a, b| a.label.cmp(&b.label));
    }
    items
}
