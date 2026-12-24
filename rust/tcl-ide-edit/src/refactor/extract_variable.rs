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

//! Extract one original value word with the document's actual analysis axes.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::executable_regions;
use tcl_ide_model::original_context::CurrentSourceContext;
use tcl_lexer::{LexerConfig, LineIndex, SourceImage, Span};
use tcl_registry::facts::FactView;
use tcl_registry::{SemanticOperationId, hooks::LoweringHookId};

use super::{RefactorEdit, Refactoring};
use crate::ActionKind;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;

/// Extract `[selection.0, selection.1)` using the retained full source grammar
/// and Registry. Native naming proposals supply only name availability and
/// current setter selection; missing insertion, store or movement authority
/// returns a disabled action with no edits. The existing explicit Logical
/// authoring feature proposes conditional source edits, not runtime cell,
/// observer, store or evaluation equivalence. Its retained recipe checks source
/// occupancy, original word ordering and insertion geometry independently of
/// source-advice eligibility. Hosted lexical compatibility remains separate.
#[must_use]
pub fn extract_variable(
    source: &str,
    selection: (u32, u32),
    var_name: &str,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    let (start, end) = selection;
    let current = CurrentSourceContext::capture(source, analysis)?;
    let config = current.config();
    let image = SourceImage::document(source);
    if end <= start {
        return None;
    }
    let selected = source.get(start as usize..end as usize)?;
    if selected.trim().is_empty() {
        return None;
    }
    if var_name.is_empty() || !var_name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let registry = current.registry();
    // Structural source selection precedes purpose-specific advice. An
    // unavailable edit licence does not make a malformed selection a candidate.
    let value = logical_value_word(selected, config.nested())?;
    let command = super::find_original_command_at(source, start, analysis)?;
    let walk = super::FrameWalk::new(source, analysis)?;
    let (command_start, command_end) = walk.command_span_offsets(source, &command)?;
    if start < command_start || end > command_end {
        return None;
    }
    let command_words =
        tcl_lexer::native_script_words_in(image, Span::new(command_start, command_end), config)
            .ok()?;
    if command_words.fatal_tail.is_some()
        || !command_words
            .commands
            .iter()
            .flat_map(|command| command.words.iter().skip(1))
            .any(|word| word.word_span() == Span::new(start, end))
    {
        return None;
    }
    if !analysis.allows_lexical_declaration_advice() {
        let written = WrittenExtraction {
            commands: &command_words.commands,
            selected: Span::new(start, end),
            command_start,
            value: &value,
            setter: unshadowed_command(registry, analysis, LoweringHookId::Set),
            config,
        };
        return Some(
            written_extraction(source, &written, var_name).unwrap_or_else(|| {
                refused_extraction(source, written.selected, var_name, analysis)
            }),
        );
    }
    if analysis
        .resolved_input
        .as_ref()?
        .has_logical_source_name_context()
    {
        return LogicalVariableExtractionRecipe::capture(
            source,
            analysis,
            &command,
            Span::new(start, end),
            var_name,
            value,
        )?
        .into_source_action(source, analysis, line_index);
    }
    if !crate::is_safe_symbol_name(var_name) {
        return None;
    }
    let proposed_reference = tcl_syntax::naming::scalar_source_reference(var_name, config, false)?;
    let setter = unique_logical_command(registry, analysis, LoweringHookId::Set)?;
    match analysis
        .retained_command_realm()?
        .binding_at(setter, command_start)
    {
        tcl_binding::realm::RealmBindingFact::Unchanged => {}
        tcl_binding::realm::RealmBindingFact::Command(name)
            if registry
                .get(name)
                .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Set)) => {}
        _ => return None,
    }
    let line_start = line_index.line_start(line_index.line_at(command_start));
    let before = source.get(line_start as usize..command_start as usize)?;
    let (insertion, assignment) = if before.trim().is_empty() {
        (line_start, format!("{before}{setter} {var_name} {value}\n"))
    } else {
        // A one-line body or a preceding command stays in its actual body;
        // column zero could place the new assignment outside that frame.
        (command_start, format!("{setter} {var_name} {value}; "))
    };
    extracted_variable_action(
        source,
        (setter, var_name),
        Span::new(start, end),
        insertion,
        assignment,
        proposed_reference,
        config,
    )
}

/// The command and argument word an extraction moves.
struct WrittenExtraction<'a> {
    commands: &'a [tcl_lexer::NativeScriptCommandWords],
    selected: Span,
    command_start: u32,
    value: &'a str,
    setter: Option<&'a str>,
    config: LexerConfig,
}

fn refused_extraction(
    source: &str,
    selected: Span,
    var_name: &str,
    analysis: &AnalysisResult,
) -> Refactoring {
    let reason = original_assignment_candidate(source, selected, var_name, analysis)
        .err()
        .unwrap_or_else(|| {
            "Variable extraction requires an independently proved inserted store and evaluation movement"
                .to_owned()
        });
    Refactoring {
        title: format!("Extract into variable '{var_name}'"),
        edits: Vec::new(),
        kind: ActionKind::RefactorExtract,
        data_group: None,
        disabled: Some(reason),
    }
}

/// Assign the word just before its command, in the same script, so a loop body
/// still evaluates it on each pass. The value may only move over words that
/// evaluate nothing.
fn written_extraction(
    source: &str,
    extraction: &WrittenExtraction<'_>,
    var_name: &str,
) -> Option<Refactoring> {
    let &WrittenExtraction {
        commands,
        selected,
        command_start,
        value,
        setter,
        config,
    } = extraction;
    let setter = setter?;
    let command = commands.iter().find(|command| {
        command
            .words
            .iter()
            .any(|word| word.word_span() == selected)
    })?;
    if command.words.iter().any(|word| word.group().expand)
        || command
            .words
            .iter()
            .take_while(|word| word.word_span() != selected)
            .any(|word| tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none())
    {
        return None;
    }
    let name = unused_variable_name(source, var_name)?;
    let reference = tcl_syntax::naming::scalar_source_reference(&name, config, false)?;
    let line_start = source[..command_start as usize]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let before = source.get(line_start..command_start as usize)?;
    let (insertion, assignment) = if before.trim().is_empty() {
        (
            u32::try_from(line_start).ok()?,
            format!("{before}{setter} {name} {value}\n"),
        )
    } else {
        (command_start, format!("{setter} {name} {value}; "))
    };
    extracted_variable_action(
        source,
        (setter, &name),
        selected,
        insertion,
        assignment,
        reference,
        config,
    )
}

/// `name`, or its first `name_N` that no word of the source spells, so the
/// assignment cannot overwrite a variable.
fn unused_variable_name(source: &str, name: &str) -> Option<String> {
    let is_name_byte = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii();
    let bytes = source.as_bytes();
    let mut taken = false;
    let mut used = std::collections::HashSet::new();
    for (start, _) in source.match_indices(name) {
        if start > 0 && is_name_byte(bytes[start - 1]) {
            continue;
        }
        let tail = &source[start + name.len()..];
        let word = tail.bytes().take_while(|&byte| is_name_byte(byte)).count();
        if word == 0 {
            taken = true;
        } else if let Some(Ok(suffix)) = tail[..word].strip_prefix('_').map(str::parse::<u32>) {
            used.insert(suffix);
        }
    }
    if !taken {
        return Some(name.to_owned());
    }
    let last = u32::try_from(used.len()).ok()?.checked_add(2)?;
    let suffix = (2..=last).find(|suffix| !used.contains(suffix))?;
    Some(format!("{name}_{suffix}"))
}

fn extracted_variable_action(
    source: &str,
    binding: (&str, &str),
    selection: Span,
    insertion: u32,
    assignment: String,
    reference: String,
    config: tcl_lexer::LexerConfig,
) -> Option<Refactoring> {
    let (_, var_name) = binding;
    let proposal = Refactoring {
        title: format!("Extract into variable '${var_name}'"),
        edits: vec![
            RefactorEdit {
                start: insertion,
                end: insertion,
                new_text: assignment,
            },
            RefactorEdit {
                start: selection.start(),
                end: selection.end(),
                new_text: reference,
            },
        ],
        kind: ActionKind::RefactorExtract,
        data_group: None,
        disabled: None,
    };
    check_variable_extraction(source, &proposal, binding, config)?;
    Some(proposal)
}

fn check_variable_extraction(
    source: &str,
    proposal: &Refactoring,
    (setter, variable): (&str, &str),
    config: tcl_lexer::LexerConfig,
) -> Option<()> {
    let [assignment, reference] = proposal.edits.as_slice() else {
        return None;
    };
    let after = proposal.try_apply(source).ok()?;
    let added = assignment.new_text.len();
    let start = assignment.start as usize;
    let inserted = after.get(start..start.checked_add(added)?)?;
    let words = super::source_rewrite::script_word_spellings(inserted, config.nested())?;
    let [command] = words.as_slice() else {
        return None;
    };
    let [head, destination, _] = command.as_slice() else {
        return None;
    };
    let start = (reference.start as usize).checked_add(added)?;
    let fragment = after.get(start..start.checked_add(reference.new_text.len())?)?;
    let read = super::source_subject::scalar_variable_source_syntax(fragment, config.nested())?;
    (*head == setter && *destination == variable && read.name() == variable).then_some(())
}

/// The existing Logical extraction feature proposes an authored edit, not an
/// execution-equivalence promise. This recipe owns actual source, invocation,
/// scalar spelling, ordering and insertion data; unresolved runtime observers,
/// inserted-cell/store semantics and reached-frame obligations remain separate.
struct LogicalVariableExtractionRecipe {
    image: SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    invocation: tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    selected: tcl_lexer::NativeWord,
    name: String,
    setter: String,
    value: String,
    reference: String,
    command_start: u32,
}

impl LogicalVariableExtractionRecipe {
    fn capture(
        source: &str,
        analysis: &AnalysisResult,
        command: &tcl_source::segment::SegmentedCommand,
        selected: Span,
        name: &str,
        value: String,
    ) -> Option<Self> {
        let current = CurrentSourceContext::capture(source, analysis)?;
        let input = analysis.resolved_input.as_ref()?;
        if !input.has_logical_source_name_context() || !crate::is_safe_symbol_name(name) {
            return None;
        }
        let config = current.config();
        let walk = super::FrameWalk::new(source, analysis)?;
        let (command_start, command_end) = walk.command_span_offsets(source, command)?;
        let invocation = walk.source_words(source, command)?;
        let mut selected_words = (0..invocation.arguments().len()).filter_map(|argument| {
            invocation
                .original_argument_word(argument)
                .filter(|word| word.word_span() == selected)
        });
        let word = selected_words.next()?.clone();
        if selected_words.any(|other| *other != word) {
            return None;
        }
        // Preserve the source's left-to-right operand evaluation order: only
        // static, unexpanded words may precede the extracted word. This does
        // not prove that an added setter/read is invisible to runtime observers.
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(command_start, command_end),
            config,
        )
        .ok()?;
        if plan.fatal_tail.is_some() {
            return None;
        }
        let [original] = plan.commands.as_slice() else {
            return None;
        };
        for before in original
            .words
            .iter()
            .take_while(|before| before.word_span() != selected)
        {
            if before.group().expand
                || tcl_syntax::word_rules::original_static_word_unicode_value(before).is_none()
            {
                return None;
            }
        }
        if !Self::source_spelling_available(source, analysis, name, &walk) {
            return None;
        }
        let setter = unique_logical_command(current.registry(), analysis, LoweringHookId::Set)?;
        match analysis
            .retained_command_realm()?
            .binding_at(setter, command_start)
        {
            tcl_binding::realm::RealmBindingFact::Unchanged => {}
            tcl_binding::realm::RealmBindingFact::Command(selected)
                if current
                    .registry()
                    .get(selected)
                    .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Set)) => {}
            _ => return None,
        }
        Some(Self {
            image: SourceImage::document(source),
            input: input.clone(),
            invocation,
            selected: word,
            name: name.to_owned(),
            setter: setter.to_owned(),
            value,
            reference: tcl_syntax::naming::scalar_source_reference(name, config, false)?,
            command_start,
        })
    }

    fn source_spelling_available(
        source: &str,
        analysis: &AnalysisResult,
        name: &str,
        walk: &super::FrameWalk<'_>,
    ) -> bool {
        let mut unoccupied = true;
        let coverage = executable_regions::visit_checked_analysis_executable_commands(
            source,
            analysis,
            &mut |command, _, _| {
                let names = super::extract_proc::logical_source_variable_spellings(
                    source, analysis, command, walk,
                );
                if names.as_ref().is_none_or(|names| names.contains(name)) {
                    unoccupied = false;
                }
                let traits = walk.source_traits(source, command);
                let observers = tcl_registry::Traits::INTROSPECTS_BY_NAME
                    | tcl_registry::Traits::CURRENT_FRAME_INTROSPECTION
                    | tcl_registry::Traits::TARGETS_VARIABLE_BY_NAME
                    | tcl_binding::command_binding::trace_registrations::TRACE_REGISTRATION_TRAITS
                    | tcl_registry::Traits::CREATES_SCOPE_ALIAS
                    | tcl_registry::Traits::DYNAMIC_EVAL_BODY;
                if traits.is_none_or(|traits| traits.intersects(observers)) {
                    unoccupied = false;
                }
                false
            },
        );
        unoccupied
            && walk.complete()
            && coverage == executable_regions::PotentialSourceVisit::Complete
    }

    fn into_source_action(
        self,
        source: &str,
        analysis: &AnalysisResult,
        line_index: &LineIndex,
    ) -> Option<Refactoring> {
        let current = CurrentSourceContext::capture(source, analysis)?;
        if self.image.bytes() != source.as_bytes()
            || analysis.resolved_input.as_ref() != Some(&self.input)
            || !self
                .invocation
                .matches_source(&self.image, current.config())
            || self.selected.image() != &self.image
            || self.selected.config() != current.config()
        {
            return None;
        }
        let line_start = line_index.line_start(line_index.line_at(self.command_start));
        let before = source.get(line_start as usize..self.command_start as usize)?;
        let (insertion, assignment) = if before.trim().is_empty() {
            (
                line_start,
                format!("{before}{} {} {}\n", self.setter, self.name, self.value),
            )
        } else {
            (
                self.command_start,
                format!("{} {} {}; ", self.setter, self.name, self.value),
            )
        };
        extracted_variable_action(
            source,
            (&self.setter, &self.name),
            self.selected.word_span(),
            insertion,
            assignment,
            self.reference,
            current.config(),
        )
    }
}

fn unique_logical_command<'a>(
    registry: FactView<'a>,
    analysis: &AnalysisResult,
    hook: LoweringHookId,
) -> Option<&'a str> {
    let context = tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
        registry,
        analysis.resolved_input.as_ref()?,
        analysis.body_lexer_config?,
        analysis.resolved_profile(),
    )?;
    let mut names = registry
        .command_names_for_semantic_operation(SemanticOperationId::StructuredLowering(hook))
        .filter(|name| {
            context
                .context()
                .resolve_spec(registry, name)
                .is_some_and(|spec| spec.lowering_hook == Some(hook))
        });
    let first = names.next()?;
    names.next().is_none().then_some(first)
}

/// The only builtin for `hook`, unless the source gives some command its name.
pub(super) fn unshadowed_command<'a>(
    registry: FactView<'a>,
    analysis: &AnalysisResult,
    hook: LoweringHookId,
) -> Option<&'a str> {
    unique_logical_command(registry, analysis, hook).filter(|command| {
        !analysis
            .all_procs
            .keys()
            .chain(analysis.command_aliases.keys())
            .chain(analysis.renamed_commands.keys())
            .chain(analysis.renamed_commands.values())
            .any(|name| tcl_syntax::naming::key_tail(name) == *command)
    })
}

/// A complete word uses original lexical geometry; multiple value words need
/// a complete checked expression from the actual independently selected parser.
/// Recovery ASTs and operator substring guesses cannot issue that structure.
fn logical_value_word(selected: &str, config: LexerConfig) -> Option<String> {
    let image = SourceImage::document(selected);
    let plan = tcl_lexer::native_script_words_in(
        image,
        Span::new(0, u32::try_from(selected.len()).ok()?),
        config,
    )
    .ok()?;
    if plan.fatal_tail.is_some() {
        return None;
    }
    let [command] = plan.commands.as_slice() else {
        return None;
    };
    if command.words.len() == 1 {
        return Some(selected.to_owned());
    }
    // This entry has no independently installed logical expression parser
    // facet. A compatible profile cannot supply that separate capability.
    // Multiword expression extraction stays unavailable until its checked
    // logical parser and selected evaluator are retained by the same owner.
    None
}

/// Retain the independently selected point-owned naming proposal. Even a
/// successful proposal does not authorise an inserted store or source motion.
fn original_assignment_candidate(
    source: &str,
    selected: Span,
    var_name: &str,
    analysis: &AnalysisResult,
) -> Result<(), String> {
    use tcl_lowering::ssa::SsaSourceView;
    let unavailable =
        || "No current original scalar availability and setter proposal is retained".to_owned();
    let config = analysis.body_lexer_config.ok_or_else(unavailable)?;
    let registry = analysis.resolved_registry().ok_or_else(unavailable)?;
    let input = analysis.resolved_input.as_ref().ok_or_else(unavailable)?;
    tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
        registry,
        input,
        config,
        analysis.resolved_profile(),
    )
    .ok_or_else(unavailable)?;
    let image = SourceImage::document(source);
    let unit = assignment_candidate_unit(source, registry, config, input);
    let mut found = false;
    for function in unit.analysable_body_function_units() {
        if function.complexity_guarded || function.dynamic_barrier_blocks_value_motion() {
            continue;
        }
        for (&block, body) in &function.ssa.blocks {
            for index in 0..body.statements.len() {
                let view = SsaSourceView::at_statement(&function.ssa, block, index);
                let Some(tokens) = view.source_tokens() else {
                    continue;
                };
                let Some(binding) = tokens.source_binding() else {
                    continue;
                };
                for written in 1..tokens.words().len() {
                    let Some(input) = binding.original_written_name_input(tokens, written) else {
                        continue;
                    };
                    let Some(key) = input.original_word_key() else {
                        continue;
                    };
                    if key.source_image() != &image
                        || key.lexer_config() != config
                        || key.original_word().word_span() != selected
                    {
                        continue;
                    }
                    if found {
                        return Err(
                            "The selected word has multiple source operation owners".to_owned()
                        );
                    }
                    let policy = input.policy();
                    let native_name = tcl_syntax::backslash::native_source_literal_bytes(
                        var_name.as_bytes(),
                        image.channel(),
                        policy.string_protocol(),
                    )
                    .map_err(|_| unavailable())?;
                    tcl_syntax::naming::native_scalar_source_spelling(
                        &native_name,
                        image.channel(),
                        config,
                        policy.recipe(),
                    )
                    .ok_or_else(|| {
                        "The proposed name has no exact scalar source spelling".to_owned()
                    })?;
                    let proposal = view
                        .fresh_scalar_assignment_proposal(&native_name, registry)
                        .ok_or_else(unavailable)?;
                    if proposal.variable().policy() != policy
                        || proposal.variable().lexer_config() != config
                        || proposal.command().lexer_config() != config
                        || !proposal.command().matches_original_point(binding)
                    {
                        return Err(unavailable());
                    }
                    require_assignment_name_coverage(function, &native_name)?;
                    found = true;
                }
            }
        }
    }
    if found {
        Ok(())
    } else {
        Err(
            "The selection is not a pure original complete word at a reached local source point"
                .to_owned(),
        )
    }
}

fn assignment_candidate_unit(
    source: &str,
    registry: FactView<'_>,
    config: LexerConfig,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> tcl_unit::compilation_unit::CompilationUnit {
    use tcl_unit::compilation_unit::{CompilationUnit, UnitBuildOptions};
    CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry,
            config,
            dialect: Some(input.unit_profile()),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    )
}

fn require_assignment_name_coverage(
    function: &tcl_unit::compilation_unit::FunctionUnit,
    native_name: &[u8],
) -> Result<(), String> {
    use tcl_names::variable::VariableCellKey;
    // Missing locations cannot certify future-name coverage, even when a
    // separate source-symbol projection is unavailable.
    if function
        .ssa
        .variable_symbols()
        .any(|symbol| function.ssa.cell_key(symbol).is_none())
    {
        return Err("Future local-name coverage is unavailable".to_owned());
    }
    // Location inventory includes future represented uses and definitions;
    // its labels cannot prove that introducing this local avoids capture.
    for cell in function.ssa.cell_keys() {
        match cell.root() {
            VariableCellKey::Authored(_) => {
                return Err("Future local-name coverage is unavailable".to_owned());
            }
            VariableCellKey::Activation { simple, .. } if simple.as_bytes() == native_name => {
                return Err(
                    "The proposed local is named elsewhere in the complete function".to_owned(),
                );
            }
            _ => {}
        }
    }
    Ok(())
}
