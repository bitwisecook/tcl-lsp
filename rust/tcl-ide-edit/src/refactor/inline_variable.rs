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

//! Inline variable — replace a single-use variable with its value.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::SourceSyntaxCoverage;
use tcl_ide_model::executable_regions;
use tcl_ide_model::original_context::CurrentSourceContext;
use tcl_lexer::{LexerConfig, LineIndex, Span};
use tcl_registry::facts::FactView;
use tcl_source::segment::SegmentedCommand;

use super::{RefactorEdit, Refactoring};
use crate::ActionKind;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;

/// Inline the variable defined by the `set` command at byte offset
/// `cursor`.
///
/// The explicit Logical route is a conditional source-authoring proposal with
/// retained original syntax/history and unresolved runtime observer, frame and
/// erasure/motion obligations; it is not a runtime-equivalence certificate.
/// The Native route retains its independent completed store/read proof.
///
/// Only inlines when the cursor is on a `set var value` command and the
/// variable has exactly one reference after the definition; returns
/// `None` otherwise.
///
/// A procedure local's assignment is deleted. A global or namespace
/// variable outlives the script, so its assignment is deleted only when the
/// document proves nothing else reads it; otherwise the use is inlined and
/// the assignment kept. This document-only form treats the document as the
/// whole program; [`inline_variable_in_program`] takes the workspace view.
#[must_use]
pub fn inline_variable(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    inline_variable_in_program(source, cursor, analysis, registry, line_index, None)
}

/// [`inline_variable`] inside a workspace. Another workspace file may
/// `source` this one and read its globals afterwards, which the export view
/// cannot rule out, so with a program present a global's assignment is kept.
#[must_use]
pub fn inline_variable_in_program(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    _registry: FactView<'_>,
    _line_index: &LineIndex,
    program: Option<tcl_ide_names::call_resolution::ProgramExports<'_>>,
) -> Option<Refactoring> {
    let current = CurrentSourceContext::capture(source, analysis)?;
    let walk = super::FrameWalk::new(source, analysis)?;
    let cmd = super::find_original_command_at(source, cursor, analysis)?;
    let (var_name, ref_span, value_index, outlives_frame) =
        if analysis.allows_lexical_declaration_advice() {
            logical_inline_binding(source, analysis, &current, &walk, &cmd)?
        } else {
            // Proving the store and its one read takes a whole compilation.
            may_store_a_literal(source, &walk, &cmd).then_some(())?;
            original_inline_binding(source, analysis, &cmd)?
        };

    // Complete original value geometry preserves every selected delimiter.
    let words = walk.native_words(source, &cmd)?;
    let value_word = words.get(value_index)?;
    let value_text = source.get(value_word.span().as_range())?;

    // Delete the `set` command, and with it the whole line when the
    // command is alone on one: the leading indentation belongs to the
    // deleted line, so leaving it behind would push the following line
    // out by that much.
    let (mut cmd_start, mut cmd_end) = walk.command_span_offsets(source, &cmd)?;
    let line_start = source[..cmd_start as usize]
        .rfind('\n')
        .map_or(0, |nl| nl + 1);
    if source
        .get(line_start..cmd_start as usize)?
        .trim()
        .is_empty()
    {
        cmd_start = u32::try_from(line_start).ok()?;
    }
    if source.as_bytes().get(cmd_end as usize) == Some(&b'\n') {
        cmd_end += 1;
    }
    let delete = RefactorEdit {
        start: cmd_start,
        end: cmd_end,
        new_text: String::new(),
    };
    let keep_assignment = outlives_frame
        && (program.is_some() || !global_store_unobserved(source, analysis, &walk, &var_name));

    let ctx = reference_context(source, ref_span.start(), &var_name, analysis, &walk)?;
    let ref_start = ctx.reference.start();
    let ref_end = ctx.reference.end();

    // A standalone word keeps the complete value spelling. A fragment must
    // preserve the actual enclosing word's substitution components.
    let new_text = if ctx.word_is_single {
        value_text.to_owned()
    } else {
        interpolated_value_source(value_word, ctx.word(), ctx.reference)?
    };

    let replace = RefactorEdit {
        start: ref_start,
        end: ref_end,
        new_text,
    };

    let edits = if keep_assignment {
        vec![replace]
    } else {
        vec![delete, replace]
    };
    let action = Refactoring {
        title: format!("Inline variable '${var_name}'"),
        edits,
        kind: ActionKind::RefactorInline,
        data_group: None,
        disabled: None,
    };
    let postimage = checked_inline_postimage(source, &action, &ctx, current.config())?;
    if analysis.allows_lexical_declaration_advice() {
        return LogicalVariableInliningRecipe::capture(
            source,
            analysis,
            &cmd,
            &var_name,
            (ref_span, value_word, ctx.word()),
            (action, postimage),
        )?
        .into_source_action(source, analysis);
    }
    Some(action)
}

/// The Logical route's setter, single read and whether the variable
/// outlives a procedure frame.
fn logical_inline_binding(
    source: &str,
    analysis: &AnalysisResult,
    current: &CurrentSourceContext,
    walk: &super::FrameWalk<'_>,
    cmd: &SegmentedCommand,
) -> Option<OriginalInlineBinding> {
    let (var_name, value_index) = logical_set_operands(source, analysis, cmd)?;
    let words = walk.source_words(source, cmd)?;
    // Captured names have no declaration operand at this invocation.
    let tcl_binding::registry_invocation::InvocationWordOrigin::Written(_) =
        words.origins().get(1)?
    else {
        return None;
    };
    let name = words.original_argument_word(0)?.tokens().first()?;
    let image = tcl_lexer::SourceImage::document(source);
    let definition = analysis
        .logical_variable_scope_advice(&image, current.config(), name.span.start())?
        .variable_definition(&var_name)?;
    if definition.definition_span != name.span {
        return None;
    }
    let [reference] = definition.references.as_slice() else {
        return None;
    };
    let read_definition = analysis
        .logical_variable_scope_advice(&image, current.config(), reference.start())?
        .variable_definition(&var_name)?;
    if !std::ptr::eq(definition, read_definition) {
        return None;
    }
    let outlives_frame = analysis
        .logical_variable_scope_advice(&image, current.config(), name.span.start())?
        .eligible_scopes()
        .next_back()
        .is_none_or(|scope| {
            !matches!(
                scope.kind,
                tcl_model::scope::ScopeKind::Proc | tcl_model::scope::ScopeKind::Method
            )
        });
    Some((var_name, *reference, value_index, outlives_frame))
}

/// Conditional source-authoring intent, independently of a completed store or
/// physical value motion. Like `LogicalVariableExtractionRecipe`, this owner
/// offers an explicitly authored source operation, not runtime equivalence.
/// Unresolved observer/runtime/frame obligations are retained by purpose; no
/// Native Normal, source-cell erasure or completed RHS value is manufactured.
struct LogicalVariableInliningRecipe {
    image: tcl_lexer::SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    setter: tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    rhs: tcl_lexer::NativeWord,
    receiver: tcl_lexer::NativeWord,
    name: String,
    declaration: Span,
    reference: Span,
    replacement: Span,
    postimage: tcl_lexer::SourceImage,
    action: Refactoring,
    obligations: InlineSourceObligations,
}

/// These remain unresolved by an authored source proposal. The recipe is not
/// accepted by Native optimisation, physical store/read or Normal APIs.
struct InlineSourceObligations {
    observer_horizon: tcl_lexer::SourceImage,
    moved_rhs: tcl_lexer::NativeWord,
    erased_statement: Option<Span>,
    substituted_read: Span,
}

impl LogicalVariableInliningRecipe {
    fn capture(
        source: &str,
        analysis: &AnalysisResult,
        command: &SegmentedCommand,
        name: &str,
        substitution: (Span, &tcl_lexer::NativeWord, &tcl_lexer::NativeWord),
        checked: (Refactoring, tcl_lexer::SourceImage),
    ) -> Option<Self> {
        let (reference, rhs, receiver) = substitution;
        let (action, postimage) = checked;
        let current = CurrentSourceContext::capture(source, analysis)?;
        let input = analysis.resolved_input.as_ref()?;
        if !input.has_logical_source_name_context() {
            return None;
        }
        let image = tcl_lexer::SourceImage::document(source);
        let walk = super::FrameWalk::new(source, analysis)?;
        let setter = walk.source_words(source, command)?;
        let actual_read = reference_context(source, reference.start(), name, analysis, &walk)?;
        if actual_read.word() != receiver {
            return None;
        }
        let replacement = actual_read.reference;
        let (selected_name, value_index) = logical_set_operands(source, analysis, command)?;
        if selected_name != name
            || setter.origins().iter().enumerate().any(|(index, origin)| {
                !matches!(origin, tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) if *written == index)
            })
            || walk.native_words(source, command)?.get(value_index)? != rhs
            || rhs.image() != &image
            || receiver.image() != &image
            || rhs.config() != current.config()
            || receiver.config() != current.config()
            || replacement.start() < receiver.word_span().start()
            || replacement.end() > receiver.word_span().end()
            || rhs.group().expand
            || receiver.group().expand
        {
            return None;
        }
        let declaration = logical_inline_definition_span(
            source,
            analysis,
            command,
            name,
            &setter,
            &walk,
            (reference, &image, &current),
        )?;
        // The authored recipe does not move RHS evaluation across another
        // source statement or earlier dynamic operand in the receiver call.
        // The actual original region/word owners supply both inventories.
        source_read_follows_setter(source, analysis, &walk, command, &actual_read.command)?;
        require_static_receiver_prefix(&actual_read.words, actual_read.receiver_index)?;
        // A source-history gate, not a proof that no runtime observer exists:
        // require complete selected command inventory and refuse authored
        // reflection, trace, scope-alias and dynamic-evaluation operations.
        require_supported_inline_source_history(source, analysis, &walk)?;
        let (start, end) = walk.command_span_offsets(source, command)?;
        let erased_statement = (action.edits.len() == 2).then(|| Span::new(start, end));
        Some(Self {
            image,
            input: input.clone(),
            setter,
            rhs: rhs.clone(),
            receiver: receiver.clone(),
            name: name.to_owned(),
            declaration,
            reference,
            replacement,
            postimage,
            action,
            obligations: InlineSourceObligations {
                observer_horizon: tcl_lexer::SourceImage::document(source),
                moved_rhs: rhs.clone(),
                erased_statement,
                substituted_read: replacement,
            },
        })
    }

    fn into_source_action(self, source: &str, analysis: &AnalysisResult) -> Option<Refactoring> {
        let current = CurrentSourceContext::capture(source, analysis)?;
        if self.image.bytes() != source.as_bytes()
            || analysis.resolved_input.as_ref() != Some(&self.input)
            || !self.setter.matches_source(&self.image, current.config())
            || self.rhs.image() != &self.image
            || self.receiver.image() != &self.image
            || self.rhs.config() != current.config()
            || self.receiver.config() != current.config()
            || self.postimage.bytes() != self.action.try_apply(source).ok()?.as_bytes()
        {
            return None;
        }
        let definition = analysis
            .logical_variable_scope_advice(&self.image, current.config(), self.declaration.start())?
            .variable_definition(&self.name)?;
        let read = analysis
            .logical_variable_scope_advice(&self.image, current.config(), self.reference.start())?
            .variable_definition(&self.name)?;
        if !std::ptr::eq(definition, read)
            || definition.definition_span != self.declaration
            || definition.references.as_slice() != [self.reference]
        {
            return None;
        }
        let unresolved = &self.obligations;
        if unresolved.observer_horizon != self.image
            || unresolved.moved_rhs != self.rhs
            || unresolved.substituted_read != self.replacement
            || unresolved.erased_statement.is_some_and(|erased| {
                !self.action.edits.iter().any(|edit| {
                    edit.new_text.is_empty()
                        && edit.start <= erased.start()
                        && edit.end >= erased.end()
                })
            })
        {
            return None;
        }
        // Consumption is ONLY by this conditional source-authoring sink.
        Some(self.action)
    }
}

/// Reborrow the actual script and substitution chain, rather than parsing an
/// unfinished prefix ending inside a bracket. This is source ordering only;
/// it does not discharge the recipe's retained runtime motion obligations.
fn source_read_follows_setter(
    source: &str,
    analysis: &AnalysisResult,
    walk: &super::FrameWalk<'_>,
    setter: &SegmentedCommand,
    read: &SegmentedCommand,
) -> Option<()> {
    let coverage = SourceSyntaxCoverage::capture(source, analysis)?;
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config?;
    let setter_words = walk.native_words(source, setter)?;
    let read_words = walk.native_words(source, read)?;
    let setter_start = setter_words.first()?.span().start();
    let read_end = read_words.last()?.span().end();
    let mut regions = coverage.script_regions(source, analysis)?.to_vec();
    regions.sort_by_key(|(region, _)| region.end() - region.start());
    let region = regions.into_iter().find_map(|(region, _)| {
        if region.start() > setter_start || region.end() < read_end {
            return None;
        }
        let plan = tcl_lexer::native_script_words_in_with_purpose(
            image.clone(),
            region,
            config,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        )
        .ok()?;
        plan.commands
            .iter()
            .any(|command| command.words == setter_words)
            .then_some(plan)
    })?;
    let setter_index = region
        .commands
        .iter()
        .position(|command| command.words == setter_words)?;
    let next = region.commands.get(setter_index.checked_add(1)?)?;
    let mut words = next.words.clone();
    let mut plan = region;
    loop {
        if words == read_words {
            return Some(());
        }
        // Every outer invocation must reach this exact child through static
        // earlier operands. An earlier substitution or variable read is not
        // silently crossed by descending to the inner read.
        let read_start = read_words.first()?.span().start();
        let (index, word) = words
            .iter()
            .enumerate()
            .find(|(_, word)| word.span().start() <= read_start && read_end <= word.span().end())?;
        if words[..index].iter().any(|word| {
            word.group().expand
                || tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none()
        }) || word.group().expand
        {
            return None;
        }
        let mut child = None;
        for part in word.executable_parts().all_parts() {
            match part.part {
                tcl_lexer::ExecutablePart::Command { body }
                    if body.start() <= read_start && read_end <= body.end() =>
                {
                    child = Some(body);
                    break;
                }
                tcl_lexer::ExecutablePart::Text(_) => {}
                _ => return None,
            }
        }
        let child = plan.reborrow_command_substitution_plan(word, child?).ok()?;
        // The inner read cannot borrow a later command after an intervening
        // statement in this substitution. Repeated descent retains each owner.
        words.clone_from(&child.commands.first()?.words);
        plan = child;
    }
}

/// Logical source edits use selected Set structure, independently of a
/// Native store or Normal receipt. Captured data has no current word to edit.
fn logical_set_operands(
    source: &str,
    analysis: &AnalysisResult,
    command: &SegmentedCommand,
) -> Option<(String, usize)> {
    let walk = super::FrameWalk::new(source, analysis)?;
    let words = walk.source_words(source, command)?;
    if words.arguments().len() != 2
        || words.with_source_schema(&walk.source_context(), |schema| {
            schema.semantics.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Set)
        }) != Some(true)
        || !words
            .roles()?
            .contains(&(0, tcl_registry::ArgRole::VarWrite))
    {
        return None;
    }
    let name = std::str::from_utf8(words.arguments()[0].literal_bytes()?)
        .ok()?
        .to_owned();
    let tcl_binding::registry_invocation::InvocationWordOrigin::Written(value) =
        words.origins().get(2)?
    else {
        return None;
    };
    command.argv.get(*value)?;
    Some((name, *value))
}

/// Source selection and rendering data, without a runtime name lookup grant.
struct OriginalInlineContext<'a> {
    image: tcl_lexer::SourceImage,
    config: LexerConfig,
    registry: FactView<'a>,
    metadata: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
    original: tcl_binding::command_binding::ir::CommandTokens,
    offset: u32,
}

/// Name, read, value word and whether the cell outlives the frame.
type OriginalInlineBinding = (String, tcl_lexer::Span, usize, bool);

/// Whether `command` can be a setter given a literal value. A command whose
/// schema is unknown can.
fn may_store_a_literal(
    source: &str,
    walk: &super::FrameWalk<'_>,
    command: &SegmentedCommand,
) -> bool {
    let Some(words) = walk.source_words(source, command) else {
        return true;
    };
    let is_setter = words.with_source_schema(&walk.source_context(), |schema| {
        schema.semantics.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Set)
    });
    let is_substitution = words
        .original_argument_word(1)
        .is_some_and(|word| !word.group().expand && is_one_substitution(word.tokens()));
    is_setter != Some(false) && !(is_setter == Some(true) && is_substitution)
}

fn is_one_substitution(tokens: &[tcl_lexer::Token]) -> bool {
    use tcl_lexer::TokenType;
    matches!(tokens, [token] if matches!(token.kind, TokenType::Cmd | TokenType::Var))
}

/// A literal setter and its single physical value read. Name geometry alone
/// cannot establish store preservation, observers or reaching contents.
fn original_inline_binding(
    source: &str,
    analysis: &AnalysisResult,
    command: &SegmentedCommand,
) -> Option<OriginalInlineBinding> {
    use tcl_unit::compilation_unit::{CompilationUnit, UnitBuildOptions};
    let input = analysis.resolved_input.as_ref()?;
    let mut context = OriginalInlineContext {
        image: tcl_lexer::SourceImage::document(source),
        config: analysis.body_lexer_config?,
        registry: analysis.resolved_registry()?,
        metadata: None,
        original: tcl_binding::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            analysis.body_lexer_config?,
            command,
        ),
        offset: command.span.start(),
    };
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: context.registry,
            config: context.config,
            dialect: Some(input.unit_profile()),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    );
    let mut selected = None;
    for function in unit.analysable_body_function_units() {
        context.metadata =
            function.invocation_metadata_context_for_module(context.registry, &unit.ir_module);
        let opaque = function.cfg.has_opaque_native_accesses();
        let barrier = function.dynamic_barrier_blocks_value_motion();
        #[cfg(debug_assertions)]
        if std::env::var_os("TCL_LSP_TRACE_ORIGINAL_VARIABLE_TRANSFER").is_some() {
            eprintln!(
                "ORIGINAL_INLINE_FUNCTION offset={} opaque={opaque} barrier={barrier} blocks={}",
                context.offset,
                function.ssa.blocks.len()
            );
        }
        if opaque || barrier {
            continue;
        }
        for (&block, body) in &function.ssa.blocks {
            for index in 0..body.statements.len() {
                if let Some(candidate) = point_inline_binding(&context, function, block, index) {
                    if selected.is_some() {
                        return None;
                    }
                    selected = Some(candidate);
                }
            }
        }
    }
    selected
}

fn point_inline_binding(
    context: &OriginalInlineContext<'_>,
    function: &tcl_unit::compilation_unit::FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
) -> Option<OriginalInlineBinding> {
    use tcl_lowering::ssa::SsaSourceView;
    use tcl_source::words::WordExpr;
    use tcl_source::words::WordPart;
    let view = SsaSourceView::at_statement(&function.ssa, block, index);
    let tokens = view.source_tokens()?;
    if function
        .abs_span(tokens.words().first()?.source().span)
        .start()
        != context.offset
    {
        return None;
    }
    let normal = tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
        context.registry,
        Some(context.metadata?),
        tokens,
    );
    #[cfg(debug_assertions)]
    if std::env::var_os("TCL_LSP_TRACE_ORIGINAL_VARIABLE_TRANSFER").is_some() {
        eprintln!(
            "ORIGINAL_INLINE_POINT offset={} normal={} binding={} handler={} continuation={}",
            context.offset,
            normal.is_some(),
            tokens.facts.source_binding.is_some(),
            tokens
                .source_binding()
                .is_some_and(|binding| binding.proved_handler_target().is_some()),
            tokens
                .source_binding()
                .is_some_and(|binding| binding.normal_variable_continuation().is_some())
        );
    }
    let normal = normal?;
    let value_index = normal
        .written_argument(normal.stored_value_argument()?)?
        .checked_add(1)?;
    let value = context.original.words().get(value_index)?;
    if !matches!(
        value,
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
    ) && !matches!(value, WordExpr::Template { parts, .. } if parts.iter().all(|part| matches!(part, WordPart::Text { .. })))
    {
        return None;
    }
    normal.stored_value_word(&tokens.source_binding()?.variable_context, context.registry)?;
    let statement = function.ssa.blocks.get(&block)?.statements.get(index)?;
    let mut selected = None;
    for (&symbol, &version) in &statement.defs {
        if let Some((label, read_span)) =
            value_read_binding(context, function, view, block, index, symbol, version)
        {
            if selected.is_some() {
                return None;
            }
            let outlives_frame = function.ssa.cell_key(symbol).is_none_or(|key| {
                !matches!(
                    key.root(),
                    tcl_names::variable::VariableCellKey::Activation { .. }
                )
            });
            selected = Some((label, read_span, value_index, outlives_frame));
        }
    }
    selected
}

fn value_read_binding(
    context: &OriginalInlineContext<'_>,
    function: &tcl_unit::compilation_unit::FunctionUnit,
    view: tcl_lowering::ssa::SsaSourceView<'_>,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    symbol: tcl_lowering::ssa::Symbol,
    version: tcl_lowering::ssa::Version,
) -> Option<(String, tcl_lexer::Span)> {
    use tcl_lowering::def_use::{DefKind, UseKind};
    use tcl_lowering::ssa::SsaSourceView;
    let definition = view.original_definition_name_with_metadata_context(
        symbol,
        context.registry,
        context.metadata,
    )?;
    let input = definition.original_name_input();
    let key = input.original_word_key()?;
    if key.source_image() != &context.image
        || key.lexer_config() != context.config
        || !view.normal_store_contents_preserved(symbol, context.registry)
    {
        return None;
    }
    let chain = function
        .def_use
        .chain_for_cell(&function.ssa, definition.cell(), version)?;
    let [use_site] = chain.uses.as_slice() else {
        return None;
    };
    if chain.definition.kind != DefKind::Statement
        || use_site.kind != UseKind::Operand
        || use_site.block != chain.definition.block
    {
        return None;
    }
    let use_index = usize::try_from(use_site.statement_index)
        .ok()
        .filter(|use_index| *use_index > index)?;
    let use_view = SsaSourceView::at_statement(&function.ssa, block, use_index);
    let use_tokens = use_view.source_tokens()?;
    let mut reads = use_tokens.facts.variable_accesses.iter().filter(|access| {
        use_view
            .replaceable_read_at(&access.source, &access.original_spelling, context.registry)
            .is_some_and(|reference| {
                reference.symbol == symbol && reference.version == Some(version)
            })
    });
    let read = reads.next()?;
    if reads.next().is_some() {
        return None;
    }
    let label = tcl_syntax::native_string::resident_name_label(input.bytes());
    Some((label, function.abs_span(read.source.span)))
}

/// Exact selected variable component and its unchanged containing word.
struct RefContext {
    reference: Span,
    word_is_single: bool,
    command: SegmentedCommand,
    words: Vec<tcl_lexer::NativeWord>,
    receiver_index: usize,
}

impl RefContext {
    fn word(&self) -> &tcl_lexer::NativeWord {
        &self.words[self.receiver_index]
    }
}

/// Reborrow the single original reference and containing whole word. Child
/// commands come from the shared source structure; token ends cannot supply
/// a closer or substitute an enclosing array reference for an index child.
fn reference_context(
    source: &str,
    ref_off: u32,
    name: &str,
    analysis: &AnalysisResult,
    walk: &super::FrameWalk<'_>,
) -> Option<RefContext> {
    let command = super::find_original_command_at(source, ref_off, analysis)?;
    let references = walk.variable_references(source, &command)?;
    let mut matching = references.iter().filter(|reference| {
        reference.name == name
            && reference.span.start() <= ref_off
            && ref_off < reference.span.end()
    });
    let reference = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let words = walk.native_words(source, &command)?;
    let mut containers = words.iter().enumerate().filter(|(_, word)| {
        word.span().start() <= reference.span.start() && reference.span.end() <= word.span().end()
    });
    let (index, word) = containers.next()?;
    if containers.next().is_some() {
        return None;
    }
    // An index child needs its own insertion grammar, beyond a scalar-word
    // splice. Its enclosing array component cannot donate that permission.
    if word.executable_parts().all_parts().any(|part| {
        matches!(
            part.part,
            tcl_lexer::ExecutablePart::Variable { index: Some(_), .. }
        ) && part.span != reference.span
            && part.span.start() <= reference.span.start()
            && reference.span.end() <= part.span.end()
    }) {
        return None;
    }
    let word_is_single =
        command.single_token_word.get(index).copied()? && word.span() == reference.span;
    Some(RefContext {
        reference: reference.span,
        word_is_single,
        command,
        words,
        receiver_index: index,
    })
}

/// Propose a fragment from the actual value word, then check the complete
/// enclosing word under its own configuration. Component equality is lexical;
/// the caller retains the independent binding, read and movement permissions.
fn interpolated_value_source(
    value: &tcl_lexer::NativeWord,
    receiver: &tcl_lexer::NativeWord,
    reference: Span,
) -> Option<String> {
    use tcl_lexer::{WordKind, WordPart};
    if value.group().expand || receiver.group().expand {
        return None;
    }
    let content = value.content_span().ok()?;
    let content = value.image().try_text().ok()?.get(content.as_range())?;
    let fragment = if value.group().kind == WordKind::Braced {
        // Literal content may not become substitutions in its new context.
        // The whole-word comparison below detects that activation.
        content.to_owned()
    } else {
        tcl_syntax::backslash::substituting_quoted_source_fragment(content, value.config())?
    };
    let replacement =
        if let Some(bytes) = tcl_syntax::word_rules::original_static_word_unicode_value(value) {
            vec![WordPart::Text(std::borrow::Cow::Owned(bytes))]
        } else {
            value
                .parts()
                .ok()?
                .into_iter()
                .map(|part| part.part)
                .collect()
        };
    let mut expected = Vec::new();
    let mut found = false;
    for part in receiver.parts().ok()? {
        if part.start == reference.start() as usize && part.end == reference.end() as usize {
            if found
                || !matches!(&part.part, WordPart::Variable(variable) if variable.index.is_none())
            {
                return None;
            }
            found = true;
            expected.extend(replacement.iter().cloned());
        } else {
            expected.push(part.part);
        }
    }
    if !found {
        return None;
    }
    let original = std::str::from_utf8(receiver.written_bytes()).ok()?;
    let from = usize::try_from(reference.start().checked_sub(receiver.span().start())?).ok()?;
    let to = usize::try_from(reference.end().checked_sub(receiver.span().start())?).ok()?;
    let mut proposal = original.to_owned();
    proposal.get(from..to)?;
    proposal.replace_range(from..to, &fragment);
    let parsed = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(&proposal),
        Span::new(0, u32::try_from(proposal.len()).ok()?),
        receiver.config(),
    )
    .ok()?;
    let [command] = parsed.commands.as_slice() else {
        return None;
    };
    let [word] = command.words.as_slice() else {
        return None;
    };
    if parsed.fatal_tail.is_some()
        || word.group().expand
        || word.written_bytes() != proposal.as_bytes()
    {
        return None;
    }
    let actual = word.parts().ok()?.into_iter().map(|part| part.part);
    (coalesced_source_parts(expected)? == coalesced_source_parts(actual)?).then_some(fragment)
}

/// Literal runs may join across a replaced substitution, without changing any
/// variable, index, command or expression component.
fn coalesced_source_parts<'a>(
    parts: impl IntoIterator<Item = tcl_lexer::WordPart<'a>>,
) -> Option<Vec<tcl_lexer::WordPart<'a>>> {
    use tcl_lexer::WordPart;
    let mut result = Vec::new();
    for part in parts {
        match part {
            WordPart::ParseError(_) => return None,
            WordPart::Text(bytes) => {
                if let Some(WordPart::Text(prior)) = result.last_mut() {
                    prior.to_mut().extend_from_slice(&bytes);
                } else if !bytes.is_empty() {
                    result.push(WordPart::Text(bytes));
                }
            }
            other => result.push(other),
        }
    }
    Some(result)
}

fn require_supported_inline_source_history(
    source: &str,
    analysis: &AnalysisResult,
    walk: &super::FrameWalk<'_>,
) -> Option<()> {
    let mut history_supported = true;
    let coverage = executable_regions::visit_checked_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let observers = tcl_registry::Traits::INTROSPECTS_BY_NAME
                | tcl_registry::Traits::CURRENT_FRAME_INTROSPECTION
                | tcl_binding::command_binding::trace_registrations::TRACE_REGISTRATION_TRAITS
                | tcl_registry::Traits::CREATES_SCOPE_ALIAS
                | tcl_registry::Traits::DYNAMIC_EVAL_BODY;
            if walk
                .source_traits(source, command)
                .is_none_or(|traits| traits.intersects(observers))
            {
                history_supported = false;
            }
            false
        },
    );
    if !history_supported
        || !walk.complete()
        || coverage != executable_regions::PotentialSourceVisit::Complete
    {
        return None;
    }
    Some(())
}

/// Whether nothing but the inlined read can observe a global or namespace
/// store: no other word or variable reference in the document names it (no
/// other read, no `global`, `upvar`, `variable`, `::name` or `info exists`),
/// no script text reads it, every command is known and none links, traces,
/// introspects, evaluates or loads code, and every variable-name operand is
/// a literal word.
fn global_store_unobserved(
    source: &str,
    analysis: &AnalysisResult,
    walk: &super::FrameWalk<'_>,
    name: &str,
) -> bool {
    let rooted = tcl_syntax::naming::root_unrooted_key(name);
    if name.is_empty() || substitution_occurrences(source, name, &rooted) != 1 {
        return false;
    }
    let observers = tcl_registry::Traits::INTROSPECTS_BY_NAME
        | tcl_registry::Traits::CURRENT_FRAME_INTROSPECTION
        | tcl_binding::command_binding::trace_registrations::TRACE_REGISTRATION_TRAITS
        | tcl_registry::Traits::CREATES_SCOPE_ALIAS
        | tcl_registry::Traits::ALIASES_CALLER_FRAME
        | tcl_registry::Traits::TARGETS_VARIABLE_BY_NAME
        | tcl_registry::Traits::DYNAMIC_EVAL_BODY
        | tcl_registry::Traits::LOADS_EXTERNAL_UNIT;
    let mut unobserved = true;
    let mut naming = std::collections::BTreeSet::new();
    let coverage = executable_regions::visit_checked_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let names = |text: &[u8]| text == name.as_bytes() || text == rooted.as_bytes();
            let (Some(words), Some(references)) = (
                walk.native_words(source, command),
                walk.variable_references(source, command),
            ) else {
                unobserved = false;
                return false;
            };
            for word in &words {
                if tcl_syntax::word_rules::original_static_word_unicode_value(word)
                    .is_some_and(|value| names(&value))
                {
                    naming.insert((word.span().start(), word.span().end()));
                }
            }
            for reference in references {
                if names(reference.name.as_bytes()) {
                    naming.insert((reference.span.start(), reference.span.end()));
                }
            }
            let static_names = walk.source_words(source, command).is_some_and(|words| {
                words.roles().is_some_and(|roles| {
                    roles.iter().all(|(index, role)| {
                        !matches!(
                            role,
                            tcl_registry::ArgRole::VarRead
                                | tcl_registry::ArgRole::VarWrite
                                | tcl_registry::ArgRole::VarCell
                                | tcl_registry::ArgRole::LoopVarList
                        ) || words
                            .arguments()
                            .get(*index)
                            .is_some_and(|word| word.literal_bytes().is_some())
                    })
                })
            });
            if !static_names
                || walk
                    .source_traits(source, command)
                    .is_none_or(|traits| traits.intersects(observers))
            {
                unobserved = false;
            }
            false
        },
    );
    unobserved
        && naming.len() == 2
        && walk.complete()
        && coverage == executable_regions::PotentialSourceVisit::Complete
}

/// Substitutions of `name` anywhere in the text, `$name`, `${name}` and their
/// `::`-rooted forms, including script text no command walk reaches.
fn substitution_occurrences(source: &str, name: &str, rooted: &str) -> usize {
    let bytes = source.as_bytes();
    let joined = |byte: Option<&u8>| {
        byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 0x80)
    };
    source
        .match_indices(name)
        .filter(|(start, _)| {
            let end = start + name.len();
            let before = source[..end]
                .strip_suffix(rooted)
                .unwrap_or(&source[..*start]);
            let before = before.strip_suffix('{').unwrap_or(before);
            before.ends_with('$') && !joined(bytes.get(end))
        })
        .count()
}

fn require_static_receiver_prefix(
    read_words: &[tcl_lexer::NativeWord],
    receiver_index: usize,
) -> Option<()> {
    if read_words.iter().take(receiver_index).any(|word| {
        word.group().expand
            || tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none()
    }) {
        return None;
    }
    Some(())
}

/// Retain the complete applied source and reparse the substituted command
/// separately so a braced containing script cannot hide malformed syntax.
fn checked_inline_postimage(
    source: &str,
    action: &Refactoring,
    receiver: &RefContext,
    config: LexerConfig,
) -> Option<tcl_lexer::SourceImage> {
    let (delete, replace) = match action.edits.as_slice() {
        [delete, replace] => (Some(delete), replace),
        [replace] => (None, replace),
        _ => return None,
    };
    let read_start = receiver.words.first()?.span().start();
    let read_end = receiver.words.last()?.span().end();
    if delete.is_some_and(|delete| !delete.new_text.is_empty())
        || replace.start != receiver.reference.start()
        || replace.end != receiver.reference.end()
        || replace.start < read_start
        || read_end < replace.end
    {
        return None;
    }
    let proposed = action.try_apply(source).ok()?;
    let erased_before = match delete {
        None => 0,
        Some(delete) if delete.end <= read_start => delete.end - delete.start,
        Some(delete) if read_end <= delete.start => 0,
        Some(_) => return None,
    };
    let start = read_start.checked_sub(erased_before)?;
    let replaced = replace.end - replace.start;
    let end = read_end
        .checked_sub(erased_before)?
        .checked_sub(replaced)?
        .checked_add(u32::try_from(replace.new_text.len()).ok()?)?;
    let postimage = tcl_lexer::SourceImage::document(&proposed);
    let call_plan = tcl_lexer::native_script_words_in_with_purpose(
        postimage.clone(),
        Span::new(start, end),
        config,
        tcl_lexer::SourceSegmentationPurpose::NestedScript,
    )
    .ok()?;
    validate_inline_receiver_postimage(&call_plan, &receiver.words, receiver.receiver_index)?;
    let post = tcl_lexer::native_script_words_in(
        postimage.clone(),
        Span::new(0, u32::try_from(proposed.len()).ok()?),
        config,
    )
    .ok()?;
    post.fatal_tail.is_none().then_some(postimage)
}

fn validate_inline_receiver_postimage(
    call_plan: &tcl_lexer::NativeScriptWordsPlan,
    read_words: &[tcl_lexer::NativeWord],
    receiver_index: usize,
) -> Option<()> {
    let [proposed_command] = call_plan.commands.as_slice() else {
        return None;
    };
    if call_plan.fatal_tail.is_some()
        || proposed_command.words.len() != read_words.len()
        || proposed_command.words[receiver_index].group().expand
    {
        return None;
    }
    for (index, (original, proposed)) in read_words.iter().zip(&proposed_command.words).enumerate()
    {
        if index != receiver_index && original.try_text().ok()? != proposed.try_text().ok()? {
            return None;
        }
    }
    Some(())
}

fn logical_inline_definition_span(
    source: &str,
    analysis: &AnalysisResult,
    command: &SegmentedCommand,
    name: &str,
    setter: &tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    walk: &super::FrameWalk<'_>,
    position: (Span, &tcl_lexer::SourceImage, &CurrentSourceContext<'_>),
) -> Option<Span> {
    let (reference, image, current) = position;
    let declaration = setter.original_argument_word(0)?.tokens().first()?.span;
    let definition = analysis
        .logical_variable_scope_advice(image, current.config(), declaration.start())?
        .variable_definition(name)?;
    let read_definition = analysis
        .logical_variable_scope_advice(image, current.config(), reference.start())?
        .variable_definition(name)?;
    if definition.definition_span != declaration
        || definition.references.as_slice() != [reference]
        || !std::ptr::eq(definition, read_definition)
        || reference.start() < walk.command_span_offsets(source, command)?.1
    {
        return None;
    }
    Some(declaration)
}
