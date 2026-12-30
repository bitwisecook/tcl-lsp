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

//! Conditional original definer selection for canonical declaration producers.

use super::{Analyser, types::AnalysisResult};
use tcl_binding::command_binding::OriginalSourceClassDeclaration;
use tcl_lexer::{SourceMap, Token};
use tcl_registry::definer::{DefinitionBodyGrammar, DefinitionDispatcher, DefinitionShape};

pub(super) struct OriginalClassDefinerSource {
    declaration: OriginalSourceClassDeclaration,
    grammar: &'static DefinitionBodyGrammar,
    arguments: Vec<String>,
    tokens: Vec<Token>,
}

impl OriginalClassDefinerSource {
    pub(super) fn capture(source: &str, analysis: &AnalysisResult, offset: u32) -> Option<Self> {
        // naming.source.original-class-constructor-call
        // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
        let declaration =
            tcl_binding::registry_invocation::source_structure::source_class_declaration_at(
                source, analysis, offset,
            )?;
        Self::from_declaration(analysis, declaration)
    }

    fn from_declaration(
        analysis: &AnalysisResult,
        declaration: OriginalSourceClassDeclaration,
    ) -> Option<Self> {
        let context = analysis.resolved_input.as_ref()?.context_registry();
        let grammar = declaration.grammar(&context)?;
        if grammar.profile.has_native_definition_workers()
            && !context
                .context()
                .resolve_spec(context.commands().facts(), declaration.factory().command())?
                .traits
                .contains(tcl_registry::Traits::IS_OO_METACLASS)
        {
            return None;
        }
        let mut arguments = Vec::new();
        let mut tokens = Vec::new();
        for argument in declaration.factory().arguments() {
            let word = &argument.original;
            if word.group().expand {
                return None;
            }
            let (value, token) = reported_argument_projection(word, argument.value.as_deref()?)?;
            arguments.push(value);
            tokens.push(token);
        }
        Some(Self {
            declaration,
            grammar,
            arguments,
            tokens,
        })
    }

    pub(super) fn matches_arguments(&self, arguments: &[String], tokens: &[Token]) -> bool {
        self.arguments == arguments && self.tokens == tokens
    }

    /// The retained factory's Registry descriptor supplies source grammar only.
    pub(super) fn registry_descriptor(
        &self,
        context: &tcl_registry::model::ContextRegistry,
    ) -> Option<&'static tcl_registry::CommandSpec> {
        self.declaration
            .factory()
            .matches_context(context)
            .then_some(())?;
        let descriptor = context.context().resolve_spec(
            context.commands().facts(),
            self.declaration.factory().command(),
        )?;
        descriptor
            .definition_body
            .is_some_and(|grammar| std::ptr::eq(grammar, self.grammar))
            .then_some(descriptor)
    }

    pub(super) const fn declaration(&self) -> &OriginalSourceClassDeclaration {
        &self.declaration
    }

    pub(super) const fn grammar(&self) -> &'static DefinitionBodyGrammar {
        self.grammar
    }
    pub(super) fn original_name(
        &self,
    ) -> Option<tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence> {
        tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence::from_original_class_factory(&self.declaration)
    }
}

/// Whole original class-call vector selected by the shared source graph.
/// This retains source declaration grammar and metadata, not Native dispatch.
pub(super) struct OriginalClassCallSource {
    pub(super) call: tcl_binding::command_binding::OriginalSourceConstructorCall,
    pub(super) grammar: &'static DefinitionBodyGrammar,
    pub(super) arguments: Vec<String>,
    pub(super) tokens: Vec<Token>,
}

impl OriginalClassCallSource {
    pub(super) fn capture(source: &str, analysis: &AnalysisResult, offset: u32) -> Option<Self> {
        let call = tcl_binding::registry_invocation::source_structure::trace_jim_source_option(
            "capture.constructor",
            tcl_binding::registry_invocation::source_structure::source_constructor_call_at(
                source, analysis, offset,
            ),
        )?;
        let context = analysis.resolved_input.as_ref()?.context_registry();
        let grammar = tcl_binding::registry_invocation::source_structure::trace_jim_source_option(
            "capture.grammar",
            call.class_declaration().grammar(&context),
        )?;
        tcl_binding::registry_invocation::source_structure::trace_jim_source_option(
            "capture.source_class",
            call.class_declaration().source_class(analysis),
        )?;
        let mut arguments = Vec::new();
        let mut tokens = Vec::new();
        for (ordinal, value) in call.arguments().iter().enumerate() {
            let word = call.argument_word(ordinal)?;
            let (value, token) = original_argument_projection(word, value.literal_bytes()?)?;
            arguments.push(value);
            tokens.push(token);
        }
        Some(Self {
            call,
            grammar,
            arguments,
            tokens,
        })
    }
}

/// Whole selected configuration source, independent of Native definition entry.
pub(super) struct OriginalClassConfigurationSource {
    pub(super) target: tcl_binding::command_binding::OriginalSourceConfiguredClassReference,
    pub(super) arguments: Vec<String>,
    pub(super) tokens: Vec<Token>,
    pub(super) single: Vec<bool>,
}
impl OriginalClassConfigurationSource {
    fn capture(source: &str, analysis: &AnalysisResult, offset: u32) -> Option<Self> {
        // naming.source.original-class-reference
        // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
        let target =
            tcl_binding::registry_invocation::source_structure::source_configured_class_at(
                source, analysis, offset,
            )?;
        let declaration = target.class_declaration();
        if analysis.allows_retained_logical_declaration_advice() {
            declaration.logical_source_class(analysis)?;
        } else {
            declaration.source_class(analysis)?;
        }
        let context = analysis.resolved_input.as_ref()?.context_registry();
        (declaration
            .grammar(&context)?
            .profile
            .has_native_definition_workers())
        .then_some(())?;
        let mut arguments = Vec::new();
        let mut tokens = Vec::new();
        let mut single = Vec::new();
        for argument in target.consumer().arguments() {
            let (value, token) =
                reported_argument_projection(&argument.original, argument.value.as_deref()?)?;
            arguments.push(value);
            tokens.push(token);
            single.push(argument.original.tokens().len() == 1);
        }
        Some(Self {
            target,
            arguments,
            tokens,
            single,
        })
    }
}

/// [`original_argument_projection`], with the written word standing in for a
/// value that is not Unicode text, such as the name `C\uD800`. The original
/// name input still holds the exact value.
fn reported_argument_projection(
    word: &tcl_lexer::NativeWord,
    value: &[u8],
) -> Option<(String, Token)> {
    if std::str::from_utf8(value).is_ok() {
        original_argument_projection(word, value)
    } else {
        original_argument_projection(word, word.try_text().ok()?.as_bytes())
    }
}

fn original_argument_projection(
    word: &tcl_lexer::NativeWord,
    value: &[u8],
) -> Option<(String, Token)> {
    if word.group().expand {
        return None;
    }
    let value = std::str::from_utf8(value).ok()?;
    // Exact unchanged structural geometry never creates a new command entry.
    let mut projection = tcl_source::segment::segment_commands_with_offset_and_config(
        word.try_text().ok()?,
        word.word_span().start(),
        tcl_lexer::SourceSegmentationPurpose::NestedScript.config(word.config()),
    );
    if projection.len() != 1 {
        return None;
    }
    let projected = projection.pop()?;
    if projected.argv.len() != 1 || projected.all_tokens != word.tokens() {
        return None;
    }
    let token = projected.argv[0];
    (tcl_lexer::word_span(&SourceMap::from_image(word.image()), token) == word.word_span())
        .then(|| (value.to_owned(), token))
}

/// Compare advisory arguments with the retained constructor's actual values
/// and original words. Captured-prefix operands keep their own source tokens.
pub(super) fn constructor_arguments_match(
    call: &tcl_binding::command_binding::OriginalSourceConstructorCall,
    arguments: &[String],
    tokens: &[Token],
) -> bool {
    let values = call.arguments();
    if values.len() != arguments.len() || tokens.len() != arguments.len() {
        return false;
    }
    values
        .iter()
        .enumerate()
        .zip(arguments.iter().zip(tokens))
        .all(|((index, value), (argument, token))| {
            let Some(word) = call.argument_word(index) else {
                return false;
            };
            match value.literal_bytes() {
                Some(value) => original_argument_projection(word, value)
                    .is_some_and(|(value, original)| value == *argument && original == *token),
                // A substituted word has no value to compare. It is the same
                // operand when it is the same written word; the recorder
                // keeps a class named by one under its unresolved spelling.
                None => {
                    tcl_lexer::word_span(&SourceMap::from_image(word.image()), *token)
                        == word.word_span()
                }
            }
        })
}

/// Logical external headers retain source values, independently of Native argv.
pub(super) fn logical_arguments_match(
    original: &[tcl_lexer::NativeWord],
    arguments: &[String],
    tokens: &[Token],
) -> bool {
    if original.len().checked_sub(1) != Some(arguments.len()) || tokens.len() != arguments.len() {
        return false;
    }
    original
        .iter()
        .skip(1)
        .zip(arguments.iter().zip(tokens))
        .all(|(word, (argument, token))| {
            tcl_syntax::word_rules::original_static_word_unicode_value(word)
                .and_then(|value| original_argument_projection(word, &value))
                .is_some_and(|(value, original)| value == *argument && original == *token)
        })
}

#[derive(Clone, Copy)]
pub(super) struct ClassDefinerCall<'a> {
    pub(super) cmd_name: &'a str,
    pub(super) args: &'a [String],
    pub(super) arg_tokens: &'a [Token],
    pub(super) scope_path: &'a [usize],
    pub(super) cmd_tok: Option<Token>,
    pub(super) original: Option<&'a OriginalClassDefinerSource>,
}

fn capture_counted_class_declaration(
    analyser: &Analyser,
    offset: u32,
    scope_path: &[usize],
    declaration: &OriginalSourceClassDeclaration,
) -> Option<
    tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        super::types::OriginalCountedClass,
    >,
> {
    let context = analyser.resolved_analysis_input().context_registry();
    let grammar = declaration.grammar(&context)?;
    (grammar.profile.has_native_definition_workers()).then_some(())?;
    let factory = declaration.factory();
    let descriptor = context
        .context()
        .resolve_spec(context.commands().facts(), factory.command())?;
    descriptor
        .traits
        .contains(tcl_registry::Traits::IS_OO_METACLASS)
        .then_some(())?;
    let occurrence = tcl_binding::signature_scan::original_name::SourceOriginalNameOccurrence::from_original_class_factory(declaration)?;
    std::str::from_utf8(occurrence.name_input().bytes())
        .is_err()
        .then_some(())?;
    let publication = tcl_binding::signature_scan::scope::SignatureSourceCommand::object_from_key(
        &analyser.declaration_namespace_scope(scope_path)?,
        occurrence.name_input(),
    )?;
    (publication.slot() == declaration.source_slot()).then_some(())?;
    let arguments = factory.arguments();
    let selector = std::str::from_utf8(arguments.first()?.value.as_deref()?).ok()?;
    let method =
        tcl_registry::facts::FactView::manufacturer_method_for_descriptor(descriptor, selector)?;
    (method.visibility == tcl_registry::definer::MemberVisibility::Exported).then_some(())?;
    let name = arguments.get(usize::from(method.names_instance_at?))?;
    let name_input = name.input.as_ref()?.native_input()?;
    (name_input.original_word_key()? == occurrence.name_input()
        && declaration.name_input().native_input()? == name_input
        && name_input.original_word_key()?.original_word() == &name.original)
        .then_some(())?;
    let body = &arguments
        .get(usize::from(method.definition_body_at?))?
        .original;
    let words = tcl_binding::registry_invocation::source_structure::source_registry_words_at(
        &analyser.source,
        &analyser.result,
        offset,
    )?;
    (words.with_source_schema(&context, |schema| {
        schema
            .authored_source_definition_body_grammar()
            .is_some_and(|g| std::ptr::eq(g, grammar))
    }) == Some(true))
    .then_some(())?;
    let mut bodies = words
        .source_script_bodies(&context)
        .into_iter()
        .filter(|candidate| candidate.original_container() == body);
    let selected = bodies.next()?;
    bodies.next().is_none().then_some(())?;
    let initial_methods = analyser.counted_initial_body_methods(declaration, &selected, scope_path);
    let record = super::types::OriginalCountedClass {
        body: std::sync::Arc::new(selected),
        initial_methods,
    };
    tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::new(
        &occurrence,
        publication,
        record,
    )
}

impl Analyser {
    pub(super) fn dispatch_original_class_configuration(
        &mut self,
        token: Token,
        scope_path: &[usize],
    ) -> Option<bool> {
        let original = OriginalClassConfigurationSource::capture(
            &self.source,
            &self.result,
            token.span.start(),
        )?;
        Some(self.handle_oo_define_source(&original, scope_path))
    }

    pub(super) fn dispatch_original_class_definer(
        &mut self,
        token: Token,
        scope_path: &[usize],
    ) -> Option<bool> {
        let declaration =
            tcl_binding::registry_invocation::source_structure::source_class_declaration_at(
                &self.source,
                &self.result,
                token.span.start(),
            )?;
        if let Some(record) =
            capture_counted_class_declaration(self, token.span.start(), scope_path, &declaration)
            && !self
                .result
                .original_counted_class_metadata
                .contains(&record)
        {
            self.result.original_counted_class_metadata.push(record);
        }
        let original = OriginalClassDefinerSource::from_declaration(&self.result, declaration)?;
        let call = ClassDefinerCall {
            cmd_name: original.declaration.factory().command(),
            args: &original.arguments,
            arg_tokens: &original.tokens,
            scope_path,
            cmd_tok: Some(token),
            original: Some(&original),
        };
        Some(match original.grammar.profile.definition_shape {
            DefinitionShape::MetaclassScript => self.handle_oo_class_source(call),
            DefinitionShape::NamedScript => {
                match original.grammar.command_installation()?.dispatcher {
                    DefinitionDispatcher::SnitType => self.handle_snit_type_source(call),
                    DefinitionDispatcher::ItclClass => self.handle_itcl_class_source(call),
                }
            }
            DefinitionShape::ConditionalScript => self.handle_source_inventory_definer(call),
            DefinitionShape::VariableDictionary => self.handle_jim_class_source(call),
            DefinitionShape::Declaration => return None,
        })
    }
}

#[cfg(test)]
mod original_argument_source_purpose_tests {
    use super::*;

    #[test]
    fn original_definer_argument_keeps_bom_and_complete_parent_word_geometry() {
        // naming.source.original-class-constructor-call
        // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
        // Original word projection only; selection and argument value ownership remain independent.
        let config = tcl_lexer::LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Skip,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            strict_quoting: true,
            ..tcl_lexer::LexerConfig::default()
        };
        let source = "\u{feff}puts \u{feff}Name {*}{value}";
        let image = tcl_lexer::SourceImage::document(source);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[1];
        assert_eq!(word.config(), config);
        assert_eq!(word.image(), &image);
        let (value, token) = original_argument_projection(word, "\u{feff}Name".as_bytes()).unwrap();
        assert_eq!(value, "\u{feff}Name");
        assert_eq!(token, word.tokens()[0]);
        assert_eq!(
            tcl_lexer::word_span(&SourceMap::from_image(&image), token),
            word.word_span()
        );
        assert_eq!(
            &image.bytes()[word.word_span().as_range()],
            "\u{feff}Name".as_bytes()
        );
        assert!(original_argument_projection(word, &[0xff]).is_none());
        assert!(original_argument_projection(&plan.commands[0].words[2], b"value").is_none());
    }
}
