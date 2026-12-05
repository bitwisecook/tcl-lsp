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

//! Package file advice retains actual source syntax separately from loader facts.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use tcl_binding::registry_invocation::InvocationWordOrigin;
use tcl_binding::registry_invocation::source_structure::{
    OriginalRegistryWords, source_registry_words,
};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{ExecutablePart, ExecutableText, LexerConfig, NativeWord, SourceImage};
use tcl_registry::model::ContextRegistry;

/// Why a package index suggests a file. Every variant is advisory; none proves
/// future command lookup, loader execution, filesystem success or installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalPackageFileCandidateKind {
    /// Exact static filename at the shared authored Source operand ordinal.
    /// The retained source schema keeps conditional applicability explicit.
    SourceOperand,
    /// Conventional `$dir/path` source spelling at that genuine ordinal.
    /// The text does not prove what this variable will contain when loaded.
    DeferredTextHint,
    /// A caller-supplied directory entry, without a source operand receipt.
    DirectoryHint,
}

/// A sealed source-only file suggestion from one original package loader word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalPackageFileCandidate {
    path: PathBuf,
    kind: OriginalPackageFileCandidateKind,
    loader: NativeWord,
    operand: Option<NativeWord>,
    schema: Option<OriginalRegistryWords>,
}

impl OriginalPackageFileCandidate {
    /// Candidate path only; no source or load operation is claimed.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Separate original source, deferred spelling and directory provenance.
    #[must_use]
    pub const fn kind(&self) -> OriginalPackageFileCandidateKind {
        self.kind
    }

    /// Whole genuine word registered as the deferred package loader.
    #[must_use]
    pub const fn loader_word(&self) -> &NativeWord {
        &self.loader
    }

    /// Whole actual filename operand, absent for directory-only advice.
    #[must_use]
    pub fn original_operand(&self) -> Option<&NativeWord> {
        self.operand.as_ref()
    }

    /// Same shared original source schema and all conditional obligations.
    /// A directory candidate has no schema and cannot acquire source geometry.
    #[must_use]
    pub fn source_schema(&self) -> Option<&OriginalRegistryWords> {
        self.schema.as_ref()
    }

    /// Complete original image/channel and semantic lexer configuration.
    /// This checks source currency only, without any load or execution claim.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.loader.image() == image
            && self.loader.config() == config
            && self
                .operand
                .as_ref()
                .is_none_or(|word| word.image() == image && word.config() == config)
            && self
                .schema
                .as_ref()
                .is_none_or(|schema| schema.matches_source(image, config))
    }
}

pub(super) struct FileCandidateScanner<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    context: Arc<ContextRegistry>,
    structure: tcl_ide_model::source_structure::SourceStructure,
}

impl<'a> FileCandidateScanner<'a> {
    pub(super) fn new(source: &'a str, analysis: &'a AnalysisResult) -> Option<Self> {
        let config = analysis.body_lexer_config?;
        let image = SourceImage::document(source);
        if !analysis.matches_original_source_image(&image, config) {
            return None;
        }
        let context = analysis.resolved_input.as_ref()?.context_registry();
        if context.commands().snapshot().semantic_key()
            != analysis.resolved_registry()?.snapshot().semantic_key()
        {
            return None;
        }
        Some(Self {
            source,
            analysis,
            context,
            structure: tcl_ide_model::source_structure::SourceStructure::capture(
                source,
                Some(analysis),
                config,
            )?,
        })
    }

    fn inputs_mismatch(
        original: &[NativeWord],
        loader: &NativeWord,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
    ) -> bool {
        loader.image() != image
            || loader.config() != config
            || original
                .iter()
                .any(|word| word.image() != image || word.config() != config)
            || !original.contains(loader)
    }

    fn loader_regions(
        &self,
        head: &NativeWord,
        loader: &NativeWord,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
    ) -> Vec<tcl_lexer::Span> {
        self
            .structure
            .commands()
            .iter()
            .find(|command| command.span.start() == head.span().start())
            .and_then(|command| source_registry_words(self.source, self.analysis, command))
            .map_or_default(|words| {
                words
                    .source_script_bodies_for(
                        &self.context,
                        tcl_binding::registry_invocation::OriginalSourceScriptPurpose::PotentialEvaluation,
                    )
                    .into_iter()
                    .filter(|body| {
                        body.original_container() == loader
                            && body.matches_source(image, config)
                            && body.matches_context(&self.context)
                    })
                    .map(|body| body.content_span())
                    .collect::<Vec<_>>()
            })
    }

    fn source_path_argument(&self, schema: &OriginalRegistryWords) -> Option<usize> {
        let source = schema
            .with_source_schema(&self.context, |selected| {
                selected.semantics.analyser_hook
                    == Some(tcl_registry::hooks::AnalyserHookId::Source)
                    && selected
                        .words
                        .arguments()
                        .exact_argv_len()
                        .is_some_and(|count| {
                            u16::try_from(count.saturating_sub(selected.semantics.argument_offset))
                                .is_ok_and(|count| selected.semantics.arity.accepts(count))
                        })
            })
            .unwrap_or(false);
        if !source {
            return None;
        }
        let grammar = schema
            .dialect()
            .and_then(tcl_native_model::InvocationDialect::source_file_grammar)?;
        let tcl_native_model::source_file::SourceFileSelection::Selected(layout) = grammar
            .select_original(
                schema.arguments().len(),
                schema
                    .arguments()
                    .first()
                    .and_then(|word| word.literal_bytes()),
            )
        else {
            return None;
        };
        Some(layout.path_at)
    }

    pub(super) fn collect(
        &self,
        original: &[NativeWord],
        loader: &NativeWord,
        directory: &Path,
        exists: &dyn Fn(&Path) -> bool,
        list_files: &dyn Fn(&Path) -> Vec<PathBuf>,
    ) -> Vec<OriginalPackageFileCandidate> {
        // Implementation contract: naming.package.original-file-candidate-provenance
        // docs/design/analysis/name-resolution-proofs/original-package-file-candidate-provenance.md
        let image = SourceImage::document(self.source);
        let Some(config) = self.analysis.body_lexer_config else {
            return Vec::new();
        };
        if Self::inputs_mismatch(original, loader, &image, config) {
            return Vec::new();
        }
        let Some(head) = original.first() else {
            return Vec::new();
        };
        let regions = self.loader_regions(head, loader, &image, config);
        let mut files = Vec::new();
        for command in self.structure.commands() {
            if !regions.iter().any(|region| {
                region.start() <= command.span.start() && command.span.end() <= region.end()
            }) {
                continue;
            }
            let Some(schema) = source_registry_words(self.source, self.analysis, command) else {
                continue;
            };
            let Some(argument) = self.source_path_argument(&schema) else {
                continue;
            };
            // No captured alias prefix or expansion child can become a filename word.
            if !matches!(
                schema.origins().get(argument + 1),
                Some(InvocationWordOrigin::Written(_))
            ) {
                continue;
            }
            let Some(operand) = schema.operands().get(argument).and_then(Option::as_ref) else {
                continue;
            };
            let Some(word) = operand.word().filter(|word| {
                word.image() == &image && word.config() == config && !word.group().expand
            }) else {
                continue;
            };
            let filename = schema
                .arguments()
                .get(argument)
                .and_then(|argument| argument.literal_bytes())
                .filter(|bytes| !bytes.contains(&0))
                .and_then(|bytes| {
                    let input = operand.input()?;
                    (input.bytes() == bytes && input.original_word_key()?.original_word() == word)
                        .then_some(bytes)
                })
                .and_then(|bytes| std::str::from_utf8(bytes).ok());
            let (path, kind) = if let Some(filename) = filename {
                (
                    directory.join(filename),
                    OriginalPackageFileCandidateKind::SourceOperand,
                )
            } else if let Some(tail) = directory_text_hint(word) {
                (
                    directory.join(tail),
                    OriginalPackageFileCandidateKind::DeferredTextHint,
                )
            } else {
                continue;
            };
            if exists(&path)
                && !files
                    .iter()
                    .any(|file: &OriginalPackageFileCandidate| file.path == path)
            {
                files.push(OriginalPackageFileCandidate {
                    path,
                    kind,
                    loader: loader.clone(),
                    operand: Some(word.clone()),
                    schema: Some(schema),
                });
            }
        }
        if files.is_empty() {
            append_directory_file_hints(&mut files, loader, directory, list_files);
        }
        files
    }
}

fn append_directory_file_hints(
    files: &mut Vec<OriginalPackageFileCandidate>,
    loader: &NativeWord,
    directory: &Path,
    list_files: &dyn Fn(&Path) -> Vec<PathBuf>,
) {
    for path in list_files(directory) {
        if path.file_name().is_some_and(|name| name != "pkgIndex.tcl")
            && !files.iter().any(|file| file.path == path)
        {
            files.push(OriginalPackageFileCandidate {
                path,
                kind: OriginalPackageFileCandidateKind::DirectoryHint,
                loader: loader.clone(),
                operand: None,
                schema: None,
            });
        }
    }
}

/// Preserve a conventional directory-relative spelling as text advice only.
/// The shared word scanner, rather than a parser over stripped String text,
/// owns the complete scalar reference and literal suffix. No `$dir` value or
/// command lookup is supplied by this convention.
fn directory_text_hint(word: &NativeWord) -> Option<&str> {
    let parts = word.executable_parts().all_parts().collect::<Vec<_>>();
    let [variable, suffix] = parts.as_slice() else {
        return None;
    };
    let ExecutablePart::Variable { name, index: None } = variable.part else {
        return None;
    };
    if word.image().bytes().get(name.as_range()) != Some(b"dir")
        || !matches!(suffix.part, ExecutablePart::Text(ExecutableText::Original))
    {
        return None;
    }
    let bytes = word
        .image()
        .bytes()
        .get(suffix.span.as_range())?
        .strip_prefix(b"/")?;
    if bytes.is_empty() || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}
