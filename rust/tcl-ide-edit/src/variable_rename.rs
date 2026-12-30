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

//! Atomic source edits for independently selected original variable symbols.

use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_core_types::NameBytes;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{LineIndex, SourceImage};

use tcl_ide_model::positions::{TextEdit, span_to_range};
use tcl_ide_names::variable_symbol::occurrences;
use tcl_ide_names::variable_symbols::VariableSymbolMap;
use tcl_model::input::ResolvedAnalysisInput;

use crate::RenameRefusal;
use crate::named_variable_rename::{TAKEN, UNACCOUNTED, name_is_taken};

/// Plan every source occurrence of a selected variable. Actual naming inputs,
/// receiver purposes, complete source currency and alias coverage precede any
/// edit. Independent upvar local spellings remain unchanged. This proves source
/// correspondence, without granting current cells, values or frame execution.
/// The host analyses any proposed source under the exact supplied input.
///
/// # Errors
/// Refuses incomplete coverage, collisions, readonly computed inputs or edits
/// that change lexical delimiters, selected indices or unrelated list children.
pub fn original_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
    analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
) -> Result<Vec<TextEdit>, RenameRefusal> {
    original_variable_rename_edits_impl(source, analysis, symbol, new_tail, false, analyse)
        .map(|output| output.edits)
}

/// Conditional source edits and the exact regenerated source they were checked against.
pub struct ConditionalVariableRenameEdits {
    /// The individually authenticated written-name changes.
    pub edits: Vec<TextEdit>,
    /// The complete generated source retained by the conditional intent.
    pub generated_source: String,
}

#[derive(Clone, Copy)]
struct ReanalysisMode {
    conditional: bool,
    global_fallback: bool,
}

struct VariableRenameOutput {
    edits: Vec<TextEdit>,
    generated_source: Option<String>,
}

/// Conditional source-only edit proposal. The host must surface the runtime
/// obligations before offering these edits to the user.
///
/// # Errors
/// Refuses incomplete source coverage, collisions, unsupported inputs or a
/// generated source that cannot be authenticated.
pub fn conditional_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
    analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
) -> Result<ConditionalVariableRenameEdits, RenameRefusal> {
    let output =
        original_variable_rename_edits_impl(source, analysis, symbol, new_tail, true, analyse)?;
    Ok(ConditionalVariableRenameEdits {
        edits: output.edits,
        generated_source: output.generated_source.ok_or_else(|| RenameRefusal {
            reason: "conditional generated source is unavailable".to_owned(),
            range: None,
        })?,
    })
}

fn names_a_proved_variable(
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
) -> bool {
    analysis
        .original_variable_symbols
        .iter()
        .any(|row| row.symbol() == symbol)
}

/// Whether a word names `symbol` without a proved occurrence of its own.
fn has_unproved_word(analysis: &AnalysisResult, symbol: &SignatureSourceVariableSymbol) -> bool {
    tcl_ide_names::named_variables::named_occurrences(analysis)
        .iter()
        .filter(|occurrence| occurrence.symbol() == symbol)
        .any(|occurrence| {
            !analysis
                .original_variable_symbols
                .iter()
                .any(|proved| proved.span() == occurrence.span() && proved.symbol() == symbol)
        })
}

/// Whether a command alias passes the symbol's name to its target, as
/// `interp alias {} assign {} set total` does. Each call of the alias then uses
/// the variable, and no occurrence stands for that word.
fn is_bound_by_command_alias(
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
) -> bool {
    let Some(name) = symbol
        .rename_tail()
        .and_then(|name| std::str::from_utf8(name).ok())
    else {
        return false;
    };
    analysis.command_aliases.values().any(|alias| {
        alias
            .extras
            .iter()
            .any(|word| tcl_syntax::naming::key_tail(word) == name)
    })
}

/// Whether a frame that uses `symbol` has a variable `new_tail` by name.
fn is_taken_beside(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
) -> bool {
    let words = occurrences(analysis, symbol)
        .map(|occurrence| (occurrence.span().start(), occurrence.span().end()))
        .collect();
    name_is_taken(source, analysis, symbol, &words, new_tail)
}

fn original_variable_rename_edits_impl(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
    conditional: bool,
    analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
) -> Result<VariableRenameOutput, RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    let image = SourceImage::document(source);
    let config = analysis
        .body_lexer_config
        .ok_or_else(|| refuse("the variable document has no retained complete grammar"))?;
    if !analysis.matches_original_source_image(&image, config) {
        return Err(refuse(
            "the variable document no longer matches its complete original source owner",
        ));
    }
    let tail = tcl_syntax::backslash::native_source_literal_bytes(
        new_tail.as_bytes(),
        image.channel(),
        symbol.policy().string_protocol(),
    )
    .map_err(|_| refuse("the replacement variable has no selected source channel recipe"))?;
    let proposed = symbol
        .renamed(&tail)
        .ok_or_else(|| refuse("the replacement must remain one unqualified variable root"))?;
    if conditional
        && !analysis
            .resolved_input
            .as_ref()
            .is_some_and(ResolvedAnalysisInput::has_logical_source_name_context)
    {
        return Err(refuse(
            "conditional source rename requires the original Logical source input",
        ));
    }
    if !conditional
        && (!analysis.original_variable_rename_is_complete_for(symbol, &proposed)
            || has_unproved_word(analysis, symbol)
            || is_bound_by_command_alias(analysis, symbol))
    {
        return Err(refuse(UNACCOUNTED));
    }
    if proposed != *symbol
        && (names_a_proved_variable(analysis, &proposed)
            || (!conditional && is_taken_beside(source, analysis, symbol, new_tail)))
    {
        return Err(refuse(TAKEN));
    }
    let mut requests = Vec::<(SignatureSourceNameInput, NameBytes)>::new();
    let mut roots = Vec::new();
    // Item 191: under C8's TIP 278 global fallback, whether an unqualified
    // name in a namespace frame writes `ns::name` or `::name` depends on the
    // cells that exist at that point. A rename of such an occurrence, or to
    // the name such an occurrence holds, is proved only by re-analysing the
    // renamed source.
    let mut global_fallback = global_fallback_name_holder(analysis, &proposed);
    for occurrence in occurrences(analysis, symbol) {
        let (input, wanted) = variable_rename_wanted_input(source, analysis, occurrence, &tail)?;
        global_fallback |= occurrence.may_take_global_fallback();
        if wanted == input.bytes() {
            continue;
        }
        if let SignatureSourceNameInput::OriginalVariableRoot(root) = input {
            roots.push(variable_root_name_edit(
                &image, root, symbol, new_tail, &wanted,
            )?);
        } else {
            require_original_variable_container(input)?;
            requests.push((input.clone(), wanted.into()));
        }
    }
    let mut edits = tcl_ide_names::original_name_edit::original_name_input_edits(&image, &requests)
        .ok_or_else(|| {
            refuse("the replacement does not preserve its original source containers")
        })?;
    edits.extend(roots);
    edits.sort_by_key(|edit| (edit.span().start(), edit.span().end()));
    edits.dedup();
    require_disjoint_variable_edits(&edits)?;
    let (edits, generated_source) = reanalysed_variable_rename_edits(
        source,
        analysis,
        symbol,
        &tail,
        edits,
        ReanalysisMode {
            conditional,
            global_fallback,
        },
        analyse,
    )?;
    let index = LineIndex::new(source);
    Ok(VariableRenameOutput {
        edits: edits
            .into_iter()
            .map(|edit| variable_name_text_edit(source, &index, &edit))
            .collect(),
        generated_source,
    })
}

/// Edits checked against the renamed source's own analysis where the
/// rename needs it: every Logical source input, and native C renames whose
/// renamed or same-named occurrences could take the TIP 278 global fallback
/// (item 191). Other renames keep the planned edits without a second analysis.
fn reanalysed_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    tail: &[u8],
    edits: Vec<tcl_ide_names::original_name_edit::OriginalNameSourceEdit>,
    mode: ReanalysisMode,
    analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
) -> Result<
    (
        Vec<tcl_ide_names::original_name_edit::OriginalNameSourceEdit>,
        Option<String>,
    ),
    RenameRefusal,
> {
    if !mode.global_fallback
        && !analysis
            .resolved_input
            .as_ref()
            .is_some_and(ResolvedAnalysisInput::has_logical_source_name_context)
    {
        return Ok((edits, None));
    }
    ReanalysedVariableRenameIntent::capture(source, analysis, symbol, tail, edits, mode, analyse)
        .and_then(|intent| intent.into_edits(source, analysis))
        .map(|(edits, after)| (edits, Some(after)))
        .ok_or_else(|| RenameRefusal {
            reason: crate::named_variable_rename::UNCONFIRMED.to_owned(),
            range: None,
        })
}

fn variable_root_name_edit(
    image: &SourceImage,
    root: &tcl_binding::signature_scan::variable_name::SignatureSourceVariableRoot,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
    wanted: &[u8],
) -> Result<tcl_ide_names::original_name_edit::OriginalNameSourceEdit, RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    let (raw, extent) = variable_root_tail_extent(image, root, symbol)?;
    let mut after = std::str::from_utf8(raw)
        .map_err(|_| refuse("the editor variable source is not Unicode"))?
        .to_owned();
    after.replace_range(extent, new_tail);
    let produced = root
        .source_literal_bytes(after.as_bytes())
        .ok_or_else(|| refuse("the lexical replacement has no source string recipe"))?;
    if produced.as_ref() != wanted {
        return Err(refuse(
            "the replacement changes unrelated lexical variable units",
        ));
    }
    tcl_ide_names::original_name_edit::original_variable_root_name_edit(image, root, &after)
        .ok_or_else(|| {
            refuse("the replacement changes variable delimiters or its root/index boundary")
        })
}

fn require_disjoint_variable_edits(
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> Result<(), RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    if edits
        .windows(2)
        .any(|pair| pair[0].span().end() > pair[1].span().start())
    {
        return Err(refuse(
            "variable edits overlap independent original source containers",
        ));
    }
    Ok(())
}

fn require_original_variable_container(
    input: &SignatureSourceNameInput,
) -> Result<(), RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    if input.original_static_list_container().is_none() {
        return Err(refuse(
            "the variable is supplied by a readonly computed value without an editable original container",
        ));
    }
    Ok(())
}

/// Whether an occurrence that could take the TIP 278 global fallback already
/// holds the proposed name: renaming to it can move that occurrence's write.
fn global_fallback_name_holder(
    analysis: &AnalysisResult,
    proposed: &SignatureSourceVariableSymbol,
) -> bool {
    use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSlot;
    let SignatureSourceVariableSlot::C { simple: wanted, .. } = proposed.slot() else {
        return false;
    };
    analysis.original_variable_symbols.iter().any(|occurrence| {
        occurrence.may_take_global_fallback()
            && matches!(
                occurrence.symbol().slot(),
                SignatureSourceVariableSlot::C { simple, .. } if simple == wanted
            )
    })
}

/// The occurrence's replacement input. A TIP 278 global-fallback cell offers
/// only a candidate, which the renamed source's analysis must confirm.
fn variable_rename_wanted_input<'a>(
    source: &str,
    analysis: &AnalysisResult,
    occurrence: &'a tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence,
    tail: &[u8],
) -> Result<(&'a SignatureSourceNameInput, Vec<u8>), RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    let input = occurrence.original_name_input();
    if !tcl_ide_names::original_name_edit::original_input_matches_source(
        source,
        analysis,
        input,
        occurrence.span(),
    ) {
        return Err(refuse(
            "a variable occurrence has no current original source correspondence",
        ));
    }
    let wanted = occurrence
        .renamed_input(tail)
        .or_else(|| occurrence.global_fallback_rename_candidate(tail))
        .ok_or_else(|| {
            refuse("the variable receiver cannot preserve its selected root and index")
        })?;
    Ok((input, wanted))
}

fn variable_root_tail_extent<'a>(
    image: &'a SourceImage,
    root: &tcl_binding::signature_scan::variable_name::SignatureSourceVariableRoot,
    symbol: &SignatureSourceVariableSymbol,
) -> Result<(&'a [u8], std::ops::Range<usize>), RenameRefusal> {
    let refuse = |reason: &str| RenameRefusal {
        reason: reason.to_owned(),
        range: None,
    };
    let name = root
        .name_span()
        .ok_or_else(|| refuse("the lexical variable has no original name extent"))?;
    let raw = image
        .bytes()
        .get(name.as_range())
        .ok_or_else(|| refuse("the lexical variable is outside its original source"))?;
    let form = if root.is_separate_array_root() {
        tcl_syntax::naming::NativeVariableInputForm::Separate {
            root: root.bytes(),
            element: None,
        }
    } else {
        tcl_syntax::naming::NativeVariableInputForm::Combined(root.bytes())
    };
    let value_extent = symbol
        .policy()
        .recipe()
        .variable_root_tail_extent(form)
        .ok_or_else(|| refuse("the lexical variable has no selected original root tail"))?;
    let extent = root
        .source_literal_extent(raw, value_extent)
        .ok_or_else(|| refuse("the variable root tail crosses a source unit boundary"))?;
    Ok((raw, extent))
}

fn variable_name_text_edit(
    source: &str,
    index: &LineIndex,
    edit: &tcl_ide_names::original_name_edit::OriginalNameSourceEdit,
) -> TextEdit {
    let span = edit.span();
    // A plain `$name` read is rewritten as the whole `$name` token, so
    // the edit reads as the substitution it replaces (`$x` -> `$y`).
    // The resulting text is identical; braced `${name}` and
    // qualified tails keep their minimal edit.
    let dollar = span
        .start()
        .checked_sub(1)
        .filter(|start| source.as_bytes().get(*start as usize) == Some(&b'$'))
        .filter(|_| source.as_bytes().get(span.start() as usize) != Some(&b'{'));
    match dollar {
        Some(start) => TextEdit {
            range: span_to_range(source, index, tcl_lexer::Span::new(start, span.end())),
            new_text: format!("${}", edit.text()),
        },
        None => TextEdit {
            range: span_to_range(source, index, span),
            new_text: edit.text().to_owned(),
        },
    }
}

fn variable_occurrence_changed(
    original: &tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence,
    proposed: &tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence,
    expected: &[u8],
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> bool {
    proposed.original_name_input().bytes() != expected
        || original.receiver() != proposed.receiver()
        || original.is_declaration() != proposed.is_declaration()
        || original.rename_changes_spelling() != proposed.rename_changes_spelling()
        || std::mem::discriminant(original.original_name_input())
            != std::mem::discriminant(proposed.original_name_input())
        || original.symbol().policy() != proposed.symbol().policy()
        || !mapped_occurrence(original.span(), proposed.span(), edits)
        || !same_source_scope(original.symbol(), proposed.symbol(), edits)
}

/// Intentional source alpha-renaming, not a physical-cell or observer proof.
/// Exact generated owners and the original capture remain held until the
/// existing atomic edit consumer rechecks its full current source/input.
///
/// It serves Logical source inputs and native C renames that could move a
/// TIP 278 global-fallback write (item 191): the renamed source is analysed
/// again and every occurrence must keep its variable identity, so a fallback
/// that would now land elsewhere refuses.
struct ReanalysedVariableRenameIntent {
    image: SourceImage,
    input: ResolvedAnalysisInput,
    original: Vec<tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence>,
    after: String,
    generated: AnalysisResult,
    edits: Vec<tcl_ide_names::original_name_edit::OriginalNameSourceEdit>,
}

fn conditional_source_correspondence(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    after: &str,
    generated: &AnalysisResult,
    selected_after: &SignatureSourceVariableSymbol,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> Option<()> {
    let input = analysis.resolved_input.as_ref()?;
    let alpha_edits = edits
        .iter()
        .map(
            |edit| tcl_diagnostics::analyser::logical_variable_alpha::ConditionalNameEdit {
                span: edit.span(),
                replacement: edit.text().as_bytes(),
            },
        )
        .collect::<Vec<_>>();
    let certificate =
        tcl_diagnostics::analyser::logical_variable_alpha::conditional_source_plan_correspondence(
            tcl_diagnostics::analyser::logical_variable_alpha::ConditionalSourcePlanRequest {
                before_source: source,
                before_analysis: analysis,
                before_symbol: symbol,
                after_source: after,
                after_analysis: generated,
                after_symbol: selected_after,
                edits: &alpha_edits,
            },
        )?;
    certificate
        .matches(source, after, input, symbol, selected_after, &alpha_edits)
        .then_some(())?;
    Some(())
}

fn preserved_formal_topology(
    source: &str,
    analysis: &AnalysisResult,
    after: &str,
    generated: &AnalysisResult,
    input: &ResolvedAnalysisInput,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> Option<SourceImage> {
    // A formal renamed to or from the reserved rest name must not silently
    // change positional/default/rest topology while its token still parses.
    let image = SourceImage::document(source);
    let after_image = SourceImage::document(after);
    let before_headers = analysis
        .logical_source_procedure_declarations()
        .collect::<Vec<_>>();
    let after_headers = generated
        .logical_source_procedure_declarations()
        .collect::<Vec<_>>();
    (before_headers.len() == after_headers.len()).then_some(())?;
    for header in before_headers {
        let old_body = header.original_body_word(&image, input)?.span();
        let start = mapped_boundary(old_body.start(), edits)?;
        let end = mapped_boundary(old_body.end(), edits)?;
        let mut matching = after_headers.iter().filter(|candidate| {
            candidate
                .original_body_word(&after_image, input)
                .is_some_and(|body| body.span().start() == start && body.span().end() == end)
        });
        let matched = matching.next()?;
        (matching.next().is_none()
            && header.source_candidate_coordinate() == matched.source_candidate_coordinate()
            && header.formal_count_projection() == matched.formal_count_projection())
        .then_some(())?;
    }
    Some(image)
}

impl ReanalysedVariableRenameIntent {
    fn capture(
        source: &str,
        analysis: &AnalysisResult,
        symbol: &SignatureSourceVariableSymbol,
        tail: &[u8],
        edits: Vec<tcl_ide_names::original_name_edit::OriginalNameSourceEdit>,
        mode: ReanalysisMode,
        analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
    ) -> Option<Self> {
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
        let input = analysis.resolved_input.as_ref()?;
        (mode.global_fallback || input.has_logical_source_name_context()).then_some(())?;
        let mut after = source.to_owned();
        for edit in edits.iter().rev() {
            let span = edit.span().as_range();
            source.get(span.clone())?;
            after.replace_range(span, edit.text());
        }
        let generated = analyse(&after, input);
        tcl_ide_model::original_context::CurrentSourceContext::capture(&after, &generated)?;
        let mut before = analysis
            .original_variable_symbols
            .iter()
            .collect::<Vec<_>>();
        let mut next = generated
            .original_variable_symbols
            .iter()
            .collect::<Vec<_>>();
        let order = |row: &&tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence| (row.span().start(), row.span().end(), row.is_declaration());
        before.sort_by_key(order);
        next.sort_by_key(order);
        (before.len() == next.len()).then_some(())?;
        let mut groups = VariableSymbolMap::default();
        let mut inverse = VariableSymbolMap::default();
        for (original, proposed) in before.into_iter().zip(next) {
            let expected = if original.symbol() == symbol {
                original.renamed_input(tail).or_else(|| {
                    mode.global_fallback
                        .then(|| original.global_fallback_rename_candidate(tail))
                        .flatten()
                })?
            } else {
                original.original_name_input().bytes().to_vec()
            };
            if variable_occurrence_changed(original, proposed, &expected, &edits) {
                return None;
            }
            if groups
                .insert(original.symbol().clone(), proposed.symbol().clone())
                .is_some_and(|previous| &previous != proposed.symbol())
                || inverse
                    .insert(proposed.symbol().clone(), original.symbol().clone())
                    .is_some_and(|previous| &previous != original.symbol())
            {
                return None;
            }
            match (
                original.original_local_alias(),
                proposed.original_local_alias(),
            ) {
                (Some((old_frame, old_name)), Some((new_frame, new_name)))
                    if old_name == new_name
                        || original.rename_changes_spelling() && new_name.as_bytes() == tail =>
                {
                    if !same_source_frame(old_frame, new_frame, &edits) {
                        return None;
                    }
                }
                (None, None) => {}
                _ => return None,
            }
        }
        let selected_after = groups.get(symbol)?;
        if mode.conditional {
            conditional_source_correspondence(
                source,
                analysis,
                symbol,
                &after,
                &generated,
                selected_after,
                &edits,
            )?;
        } else {
            generated
                .original_variable_rename_is_complete(selected_after)
                .then_some(())?;
        }
        let image = preserved_formal_topology(source, analysis, &after, &generated, input, &edits)?;
        Some(Self {
            image,
            input: input.clone(),
            original: analysis.original_variable_symbols.clone(),
            after,
            generated,
            edits,
        })
    }

    fn into_edits(
        self,
        source: &str,
        analysis: &AnalysisResult,
    ) -> Option<(
        Vec<tcl_ide_names::original_name_edit::OriginalNameSourceEdit>,
        String,
    )> {
        (self.image == SourceImage::document(source)
            && analysis.resolved_input.as_ref() == Some(&self.input)
            && analysis.original_variable_symbols == self.original
            && tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)
                .is_some()
            && self.generated.resolved_input.as_ref() == Some(&self.input)
            && tcl_ide_model::original_context::CurrentSourceContext::capture(
                &self.after,
                &self.generated,
            )
            .is_some())
        .then_some((self.edits, self.after))
    }
}

fn mapped_boundary(
    offset: u32,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> Option<u32> {
    let mut delta = 0_i64;
    for edit in edits {
        let span = edit.span();
        if offset < span.start() {
            break;
        }
        if offset == span.start() {
            return u32::try_from(i64::from(offset) + delta).ok();
        }
        if offset < span.end() {
            return None;
        }
        delta += i64::try_from(edit.text().len()).ok()? - i64::from(span.end() - span.start());
    }
    u32::try_from(i64::from(offset) + delta).ok()
}

fn mapped_occurrence(
    old: tcl_lexer::Span,
    new: tcl_lexer::Span,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> bool {
    match (
        mapped_boundary(old.start(), edits),
        mapped_boundary(old.end(), edits),
    ) {
        (Some(start), Some(end)) => new.start() == start && new.end() == end,
        _ => edits.iter().any(|edit| {
            let span = edit.span();
            span.start() <= old.start()
                && old.end() <= span.end()
                && mapped_boundary(span.start(), edits)
                    .zip(mapped_boundary(span.end(), edits))
                    .is_some_and(|(start, end)| start <= new.start() && new.end() <= end)
        }),
    }
}

fn same_source_scope(
    old: &SignatureSourceVariableSymbol,
    new: &SignatureSourceVariableSymbol,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> bool {
    use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSlot;
    match (old.slot(), new.slot()) {
        (
            SignatureSourceVariableSlot::C { namespace: old, .. },
            SignatureSourceVariableSlot::C { namespace: new, .. },
        ) => old == new,
        (SignatureSourceVariableSlot::Jim(_), SignatureSourceVariableSlot::Jim(_)) => true,
        (
            SignatureSourceVariableSlot::Local { frame: old, .. },
            SignatureSourceVariableSlot::Local { frame: new, .. },
        ) => same_source_frame(old, new, edits),
        _ => false,
    }
}

fn same_source_frame(
    old: &tcl_binding::command_binding::SourceOriginalVariableFrame,
    new: &tcl_binding::command_binding::SourceOriginalVariableFrame,
    edits: &[tcl_ide_names::original_name_edit::OriginalNameSourceEdit],
) -> bool {
    let Some(old_end) = u32::try_from(old.source().text.bytes().len())
        .ok()
        .and_then(|len| old.source().base().checked_add(len))
    else {
        return false;
    };
    let Some(new_end) = u32::try_from(new.source().text.bytes().len())
        .ok()
        .and_then(|len| new.source().base().checked_add(len))
    else {
        return false;
    };
    old.lexer_config() == new.lexer_config()
        && std::mem::discriminant(old.frame()) == std::mem::discriminant(new.frame())
        && old.frame().namespace_identity() == new.frame().namespace_identity()
        && old
            .source()
            .origin
            .source_image()
            .bytes()
            .get(old.source().base() as usize..old_end as usize)
            == Some(old.source().text.bytes())
        && new
            .source()
            .origin
            .source_image()
            .bytes()
            .get(new.source().base() as usize..new_end as usize)
            == Some(new.source().text.bytes())
        && mapped_boundary(old.source().base(), edits) == Some(new.source().base())
        && mapped_boundary(old_end, edits) == Some(new_end)
}
