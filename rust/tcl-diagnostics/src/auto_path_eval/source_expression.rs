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

//! Flat conditional path expressions from authentic retained source words.

use crate::analyser::AnalysisResult;
use tcl_binding::realm::RealmIdentity;
use tcl_binding::registry_invocation::source_structure::{
    OriginalRegistryWords, source_registry_words, source_registry_words_at,
};
use tcl_lexer::{ExecutablePart, ExecutableText, NativeWord, SourceChannel, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::SourcePathOperation;

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathPart {
    Literal(String),
    Variable(String),
    Command {
        operation: SourcePathOperation,
        arguments: Vec<usize>,
    },
}

/// Sealed conditional source expression retaining its complete original owner.
/// Capture chooses typed authored operations and exact effective arguments;
/// evaluation never reinterprets a reported or written command head. This
/// receipt supplies no native object, entered body, cell or execution grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourcePathExpression {
    input: Box<ResolvedAnalysisInput>,
    image: SourceImage,
    // Named without keeping it alive: the workspace index retains these per
    // file. `None` once released for comparison across analyses.
    realm: Option<RealmIdentity>,
    span: tcl_lexer::Span,
    words: Vec<Vec<PathPart>>,
    file_reference: Option<Box<OriginalSourceFileReference>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalSourceFileReference {
    head: u32,
    argument: usize,
    invocation: OriginalRegistryWords,
    word: NativeWord,
    value: String,
}

/// Source-word geometry derived from a retained FILE operand. The host keeps
/// the original expression and independently checks rename intent, project
/// association and document currency before publishing the proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceFileRewrite {
    span: tcl_lexer::Span,
    replacement: String,
}

impl OriginalSourceFileRewrite {
    /// Original source range to replace, including delimiters when necessary.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.span
    }

    /// Source text prepared for that range under the retained lexer configuration.
    #[must_use]
    pub fn replacement(&self) -> &str {
        &self.replacement
    }
}

impl OriginalSourcePathExpression {
    /// An actual whole written FILE operand with stable original lookup.
    /// Generic path captures and conditional-only source schemas have no
    /// automatic source-action role.
    #[must_use]
    pub fn file_reference_value(&self) -> Option<&str> {
        Some(&self.file_reference.as_ref()?.value)
    }

    /// Construct a literal replacement under the retained source grammar.
    /// The host must separately authenticate the rename intent, project path
    /// association and current document/index before publishing this proposal.
    #[must_use]
    pub fn file_rename_proposal(&self, replacement: &str) -> Option<OriginalSourceFileRewrite> {
        let reference = self.file_reference.as_ref()?;
        let word = &reference.word;
        let config = self.input.lexer_config();
        let whole = word.word_span();
        let content = word.content_span().ok()?;
        let original = self.image.try_text().ok()?;
        let whole_text = original.get(whole.as_range())?;
        let relative = usize::try_from(content.start().checked_sub(whole.start())?).ok()?
            ..usize::try_from(content.end().checked_sub(whole.start())?).ok()?;
        let mut preserved = whole_text.to_owned();
        preserved.replace_range(relative, replacement);
        if tcl_syntax::word_rules::lexical_unicode_source_word_matches(
            &preserved,
            replacement,
            config,
        ) {
            return Some(OriginalSourceFileRewrite {
                span: content,
                replacement: replacement.to_owned(),
            });
        }
        Some(OriginalSourceFileRewrite {
            span: whole,
            replacement: tcl_syntax::word_rules::lexical_unicode_source_word(replacement, config)?,
        })
    }

    /// Apply the explicit path algebra using caller-supplied document and
    /// variable advice. The result is a candidate path, not an observed value
    /// or a filesystem/current-filename fact.
    #[must_use]
    pub fn evaluate(
        &self,
        info_script: Option<&str>,
        resolve_var: &dyn Fn(&str) -> Option<String>,
    ) -> Option<String> {
        super::fold_path_value(&self.evaluate_word_value(info_script, resolve_var)?)
    }

    /// Exact original word span retained by this conditional source plan.
    #[must_use]
    pub const fn source_span(&self) -> tcl_lexer::Span {
        self.span
    }

    /// Same immutable analysis, complete input and source generation. This
    /// correspondence supplies no runtime value or file evaluation.
    #[must_use]
    pub fn matches_analysis(&self, analysis: &AnalysisResult) -> bool {
        analysis.resolved_input.as_ref() == Some(self.input.as_ref())
            && analysis.body_lexer_config == Some(self.input.lexer_config())
            && analysis.matches_original_source_image(&self.image, self.input.lexer_config())
            && self.realm.as_ref().is_some_and(|issued| {
                analysis
                    .retained_command_realm()
                    .is_some_and(|realm| issued.is(realm))
            })
            && self.file_reference.as_ref().is_none_or(|reference| {
                self.image.try_text().is_ok_and(|source| {
                    source_registry_words_at(source, analysis, reference.head).is_some_and(
                        |current| {
                            current == reference.invocation
                                && current
                                    .operands()
                                    .get(reference.argument)
                                    .and_then(Option::as_ref)
                                    .and_then(|operand| operand.word())
                                    == Some(&reference.word)
                        },
                    )
                })
            })
    }

    /// Same retained source inventory before a host folds indexed edges.
    #[must_use]
    pub fn matches_assignments(&self, assignments: &super::PathConstantAssignments) -> bool {
        self.realm.as_ref().is_some_and(|realm| {
            assignments.matches_source_identity(&self.input, &self.image, realm)
        })
    }

    /// Forget the issuing realm, so two analyses of one image under one input
    /// compare equal once either realm has been released.
    pub(super) fn release_issuing_realm(&mut self) {
        self.realm = None;
    }

    fn evaluate_word_value(
        &self,
        info_script: Option<&str>,
        resolve_var: &dyn Fn(&str) -> Option<String>,
    ) -> Option<String> {
        let info_script = info_script
            .map(super::to_tcl_slash_form)
            .filter(|path| !super::is_drive_relative(path));
        let mut values: Vec<Option<String>> = vec![None; self.words.len()];
        for (id, parts) in self.words.iter().enumerate().rev() {
            let mut value = String::new();
            for part in parts {
                match part {
                    PathPart::Literal(text) => value.push_str(text),
                    PathPart::Variable(name) => value.push_str(&resolve_var(name)?),
                    PathPart::Command {
                        operation,
                        arguments,
                    } => {
                        let arguments = arguments
                            .iter()
                            .map(|&argument| values.get(argument)?.clone())
                            .collect::<Option<Vec<String>>>()?;
                        let result = evaluate_path_operation(
                            *operation,
                            &arguments,
                            info_script.as_deref(),
                        )?;
                        value.push_str(&result);
                    }
                }
            }
            values[id] = Some(value);
        }
        values.into_iter().next()?
    }
}

pub(super) fn evaluate_path_operation(
    operation: SourcePathOperation,
    arguments: &[String],
    info_script: Option<&str>,
) -> Option<String> {
    Some(match operation {
        SourcePathOperation::Join => {
            portable_path_value(&tcl_registry::value_transfer::path::FILE_JOIN, arguments)
                .unwrap_or_else(|| super::path_join(arguments))
        }
        SourcePathOperation::Dirname => {
            let [name] = arguments else { return None };
            portable_path_value(&tcl_registry::value_transfer::path::FILE_DIRNAME, arguments)
                .unwrap_or_else(|| super::path_dirname(name))
        }
        SourcePathOperation::Normalize => super::eval_file_normalize(arguments.first()?)?,
        SourcePathOperation::ScriptPath => info_script?.to_owned(),
        SourcePathOperation::SingletonList => {
            let [value] = arguments else { return None };
            (tcl_syntax::list::list_element(value) == *value).then(|| value.clone())?
        }
    })
}

// The selected SourcePathOperation owns this algebra. No command spelling is resolved here.
fn portable_path_value(
    semantics: &dyn tcl_registry::value_transfer::CommandSemantics,
    args: &[String],
) -> Option<String> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    tcl_registry::value_transfer::evaluate_literal(semantics, "", None, &args, None)
}

struct Builder<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    words: Vec<Vec<PathPart>>,
    pending: Vec<(usize, NativeWord)>,
}

impl Builder<'_> {
    fn add_word(&mut self, word: NativeWord) -> usize {
        let id = self.words.len();
        self.words.push(Vec::new());
        self.pending.push((id, word));
        id
    }

    fn add_literal(&mut self, bytes: &[u8]) -> Option<usize> {
        let value = std::str::from_utf8(bytes).ok()?.to_owned();
        let id = self.words.len();
        self.words.push(vec![PathPart::Literal(value)]);
        Some(id)
    }

    fn command(&mut self, body: tcl_lexer::Span) -> Option<PathPart> {
        let config = self.analysis.resolved_input.as_ref()?.lexer_config();
        let source = self.source.get(body.as_range())?;
        let commands = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            body.start(),
            config.nested(),
        );
        let [command] = commands.as_slice() else {
            return None;
        };
        let words = source_registry_words(self.source, self.analysis, command)?;
        let context = self
            .analysis
            .resolved_input
            .as_ref()?
            .borrowed_context_registry();
        let selected = words.with_source_schema(context, |invocation| {
            invocation.authored_source_path_operation()
        })??;
        let arguments = selected
            .arguments
            .map(|argument| self.argument(&words, argument))
            .collect::<Option<Vec<_>>>()?;
        Some(PathPart::Command {
            operation: selected.operation,
            arguments,
        })
    }

    fn argument(&mut self, words: &OriginalRegistryWords, argument: usize) -> Option<usize> {
        if let Some(bytes) = words.arguments().get(argument)?.literal_bytes() {
            return self.add_literal(bytes);
        }
        let word = words.operands().get(argument)?.as_ref()?.word()?.clone();
        Some(self.add_word(word))
    }

    fn collect(mut self) -> Option<Vec<Vec<PathPart>>> {
        while let Some((id, word)) = self.pending.pop() {
            if word.group().expand {
                return None;
            }
            if let Some(value) = tcl_syntax::word_rules::original_static_word_source_bytes(&word) {
                self.words[id] = vec![PathPart::Literal(String::from_utf8(value).ok()?)];
                continue;
            }
            let arena = word.executable_parts();
            let mut parts = Vec::new();
            for component in arena.list(arena.root()) {
                parts.push(match &component.part {
                    ExecutablePart::Text(ExecutableText::Original) => {
                        let value = tcl_syntax::backslash::source_literal_bytes(
                            arena.bytes(component.span)?,
                            SourceChannel::Document,
                        );
                        PathPart::Literal(std::str::from_utf8(&value).ok()?.to_owned())
                    }
                    ExecutablePart::Text(ExecutableText::Decoded(value)) => {
                        PathPart::Literal(std::str::from_utf8(value).ok()?.to_owned())
                    }
                    ExecutablePart::Variable { name, index: None } => {
                        let bytes = arena.bytes(*name)?;
                        if tcl_syntax::naming::split_element_ref_bytes(bytes).is_some() {
                            return None;
                        }
                        PathPart::Variable(std::str::from_utf8(bytes).ok()?.to_owned())
                    }
                    ExecutablePart::Command { body } => self.command(*body)?,
                    _ => return None,
                });
            }
            self.words[id] = parts;
        }
        Some(self.words)
    }
}

/// Capture only genuine whole source words under the same complete analysis,
/// selected grammar and retained realm. Missing/stale context, unsupported
/// operations, expansion or non-source dynamic operands decline the plan.
/// Bound literal arguments retain their exact one-argument values.
#[must_use]
pub fn capture_source_path_expression(
    source: &str,
    analysis: &AnalysisResult,
    word: &NativeWord,
) -> Option<OriginalSourcePathExpression> {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let input = analysis.resolved_input.as_ref()?;
    super::path_constants::authored_policy(input.analyser_profile())?;
    let image = SourceImage::document(source);
    let realm = analysis.retained_command_realm_arc()?;
    if analysis.body_lexer_config != Some(input.lexer_config())
        || word.image() != &image
        || word.config() != input.lexer_config()
        || !analysis.matches_original_source_image(&image, input.lexer_config())
    {
        return None;
    }
    let mut builder = Builder {
        source,
        analysis,
        words: Vec::new(),
        pending: Vec::new(),
    };
    builder.add_word(word.clone());
    Some(OriginalSourcePathExpression {
        input: Box::new(input.clone()),
        image,
        realm: Some(RealmIdentity::new(realm)),
        span: word.word_span(),
        words: builder.collect()?,
        file_reference: None,
    })
}

/// Capture a whole original word at an observed source span. Its original
/// parent head remains independently selected by callers requiring a schema.
#[must_use]
pub fn capture_source_path_expression_at_analysis(
    analysis: &AnalysisResult,
    span: tcl_lexer::Span,
) -> Option<OriginalSourcePathExpression> {
    let (source, word, _) = original_path_word(analysis, span)?;
    capture_source_path_expression(source, analysis, &word)
}

fn original_path_word(
    analysis: &AnalysisResult,
    span: tcl_lexer::Span,
) -> Option<(&str, NativeWord, u32)> {
    let input = analysis.resolved_input.as_ref()?;
    let realm = analysis.retained_command_realm()?;
    let image = realm.original_source_image()?;
    if analysis.body_lexer_config != Some(input.lexer_config())
        || !analysis.matches_original_source_image(image, input.lexer_config())
    {
        return None;
    }
    let (word, head) =
        realm.original_written_word_at_span_in_source(image, span, input.lexer_config())?;
    Some((image.try_text().ok()?, word, head))
}

/// Capture the file word of a `load` as the same path expression.
#[must_use]
pub fn capture_load_target_path_expression(
    analysis: &AnalysisResult,
    target: &crate::analyser::types::LoadTarget,
) -> Option<OriginalSourcePathExpression> {
    let (source, word, _head) = original_path_word(analysis, target.range)?;
    capture_source_path_expression(source, analysis, &word)
}

/// Capture one selected possible source-file edge without reparsing its
/// reporting path or manufacturing an analysis from an indexed dialect label.
/// A child declaration keeps its separate original source-load lineage.
#[must_use]
pub fn capture_source_target_path_expression(
    analysis: &AnalysisResult,
    target: &tcl_binding::signature_scan::types::SignatureSource,
) -> Option<OriginalSourcePathExpression> {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    if let Some(original) =
        crate::analyser::SourceTargetInterpreterLoad::interpreter_source_load(target)
    {
        original.matches_analysis(analysis).then_some(())?;
        return capture_source_path_expression(
            original.path_word().image().try_text().ok()?,
            analysis,
            original.path_word(),
        );
    }
    let (source, word, head) = original_path_word(analysis, target.range)?;
    let words = source_registry_words_at(source, analysis, head)?;
    let context = analysis
        .resolved_input
        .as_ref()?
        .borrowed_context_registry();
    let tcl_registry::source_navigation::SourceNavigationOperand::File { argument } = words
        .with_source_schema(context, |schema| {
            schema.authored_source_navigation_operand()
        })??
    else {
        return None;
    };
    (words.operands().get(argument)?.as_ref()?.word()? == &word).then_some(())?;
    let mut expression = capture_source_path_expression(source, analysis, &word)?;
    if matches!(
        words.source(),
        tcl_binding::registry_invocation::source_structure::OriginalRegistrySource::Selected
    ) && words.operands_preserve_source_lookup()
        && matches!(
            words.origins().get(argument.checked_add(1)?),
            Some(tcl_binding::registry_invocation::InvocationWordOrigin::Written(_))
        )
        && !word.group().expand
        && let Some(value) = tcl_syntax::word_rules::original_static_word_unicode_value(&word)
        && let Ok(value) = String::from_utf8(value)
    {
        expression.file_reference = Some(Box::new(OriginalSourceFileReference {
            head,
            argument,
            invocation: words,
            word,
            value,
        }));
    }
    Some(expression)
}

/// Selected conditional package-search-path source expression. The selected
/// mutation determines whether its completed word is one element or a list.
/// It supplies no observed global cell, mutation or package installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceAutoPathExpression {
    expression: OriginalSourcePathExpression,
    form: tcl_binding::declarations::AutoPathForm,
}

impl OriginalSourceAutoPathExpression {
    /// Apply the selected source list grammar after the whole argument value
    /// is complete. No element is reparsed as a Tcl substitution or command.
    #[must_use]
    pub fn evaluate(
        &self,
        info_script: Option<&str>,
        resolve_var: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Vec<String>> {
        let value = self
            .expression
            .evaluate_word_value(info_script, resolve_var)?;
        let values = match self.form {
            tcl_binding::declarations::AutoPathForm::Append => vec![value],
            tcl_binding::declarations::AutoPathForm::Assign => {
                tcl_syntax::word_rules::WordValueRules::from_config(
                    &self.expression.input.lexer_config(),
                )
                .split_list(&value)
                .ok()?
                .into_iter()
                .map(std::borrow::Cow::into_owned)
                .collect()
            }
        };
        values
            .iter()
            .map(|value| super::fold_path_value(value))
            .collect()
    }

    /// Same authentic analysis and inventory as the retained argument plan.
    #[must_use]
    pub fn matches_analysis(&self, analysis: &AnalysisResult) -> bool {
        self.expression.matches_analysis(analysis)
    }
}

/// Join an auto-path reporting row to its actual selected mutation, original
/// receiver operand and complete source word. Unproved local/global aliases,
/// shadows, cooked words, expansion and stale analysis decline this advice.
#[must_use]
pub fn capture_source_auto_path_expression(
    analysis: &AnalysisResult,
    entry: &tcl_binding::declarations::AutoPathEntry,
) -> Option<OriginalSourceAutoPathExpression> {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    use tcl_binding::declarations::AutoPathForm;
    let (source, word, head) = original_path_word(analysis, entry.range)?;
    let words = source_registry_words_at(source, analysis, head)?;
    let context = analysis
        .resolved_input
        .as_ref()?
        .borrowed_context_registry();
    let variable = words.with_source_schema(context, |schema| match entry.form {
        AutoPathForm::Assign => {
            let pairs = schema.authored_source_assignment_arguments()?;
            let [(variable, Some(value))] = pairs.as_slice() else {
                return None;
            };
            (words.operands().get(*value)?.as_ref()?.word()? == &word).then_some(*variable)
        }
        AutoPathForm::Append => {
            let mut layout = schema.authored_source_list_append_arguments()?;
            layout.values.find(|&value| {
                words
                    .operands()
                    .get(value)
                    .and_then(Option::as_ref)
                    .and_then(|operand| operand.word())
                    == Some(&word)
            })?;
            Some(layout.variable)
        }
    })??;
    let receiver = words.arguments().get(variable)?.literal_bytes()?;
    if receiver != b"::auto_path"
        && (receiver != b"auto_path"
            || analysis.offset_is_inside_any_definition_body(head)
            || !analysis.original_namespace_scope_at(head)?.is_root())
    {
        return None;
    }
    Some(OriginalSourceAutoPathExpression {
        expression: capture_source_path_expression(source, analysis, &word)?,
        form: entry.form,
    })
}
