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

//! Conditional current-interpreter source paths from actual original schemas.

mod frontier;
pub use frontier::{
    OriginalProjectSourceAssociation, OriginalProjectSourceCurrentCut,
    OriginalProjectSourceFrontier,
};

use super::{OriginalRegistryWords, source_registry_words_at};
use crate::analyser::AnalysisResult;
use crate::registry_invocation::{load_trace_flag, load_trace_option};
use tcl_model::input::ResolvedAnalysisInput;

/// One original source-load path under a retained current-interpreter schema.
/// This is project association advice, without file existence, working-directory
/// knowledge, actual loading, interpreter entry or normal completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalProjectSourceLoad {
    input: ResolvedAnalysisInput,
    words: OriginalRegistryWords,
    path_at: usize,
}

impl OriginalProjectSourceLoad {
    /// Join the actual parent continuation and the same source-only child normal
    /// outcome. This supplies no physical load, Native completion or compiler visit.
    #[must_use]
    pub fn conditional_continuation(
        &self,
        parent: &crate::analyser::AnalysisResult,
        child: &crate::analyser::AnalysisResult,
    ) -> Option<crate::command_binding::OriginalSourceConditionalContinuation> {
        let point = self.source_point_entry(parent)?;
        parent
            .retained_command_realm()?
            .source_bindings_ref()
            .conditional_source_continuation(point, parent, child)
    }

    /// Continue using the same child's completed conditional region chain.
    /// The original prefix analysis is retained; no fresh analysis renews it.
    #[must_use]
    pub fn conditional_continuation_with_outcome(
        &self,
        parent: &AnalysisResult,
        child_prefix: &AnalysisResult,
        outcome: &crate::command_binding::OriginalSourceConditionalOutcome,
    ) -> Option<crate::command_binding::OriginalSourceConditionalContinuation> {
        let point = self.source_point_entry(parent)?;
        parent
            .retained_command_realm()?
            .source_bindings_ref()
            .conditional_source_continuation_with_outcome(
                point,
                parent,
                child_prefix,
                Some(outcome),
            )
    }

    /// Rejoin this actual load with its parent's retained pre-handler point.
    /// The host separately owns physical path selection and publication currency.
    #[must_use]
    pub fn source_point_entry(
        &self,
        parent: &AnalysisResult,
    ) -> Option<crate::command_binding::OriginalSourcePointEntry> {
        // Optional/dynamic decoding requires a separately owned source ingress.
        // A path association alone cannot attest the host's decoded child image.
        if self.path_at != 0 || self.words.arguments().len() != 1 {
            return None;
        }
        let input = parent.resolved_input.as_ref()?;
        let realm = parent.retained_command_realm()?;
        let image = realm.original_source_image()?;
        if !self.matches_source(image, input)
            || !parent.matches_original_source_image(image, input.lexer_config())
            || !realm.matches_resolved_analysis_input(input)
        {
            return None;
        }
        let head = self.words.head_source()?.word()?;
        // The load card cannot donate its old selected hook to a different
        // current source world with identical bytes. Reselect through this
        // parent's authentic Registry/source owner before capturing its state.
        let selected = capture_original_project_source_load_at(
            image.try_text().ok()?,
            parent,
            head.span().start(),
        )?;
        if selected.path_at != self.path_at || selected.words != self.words {
            return None;
        }
        let (actual_input, actual_realm, original) = super::registered_original_words_at(
            image.try_text().ok()?,
            parent,
            head.span().start(),
        )?;
        if original.len() != 2
            || actual_input != input
            || !std::ptr::eq(actual_realm, realm)
            || self.path_word()? != original.get(self.path_at.checked_add(1)?)?
        {
            return None;
        }
        let entry = realm.source_bindings_ref().original_source_point_entry(
            input,
            &original,
            self.path_at,
        )?;
        entry.matches_parent_analysis(parent).then_some(entry)
    }

    /// Actual selected post-head path ordinal, independent of reporting text.
    #[must_use]
    pub const fn path_argument(&self) -> usize {
        self.path_at
    }

    /// Original whole path operand, retaining its source and complete grammar.
    #[must_use]
    pub fn path_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.words.original_argument_word(self.path_at)
    }

    /// Static original Unicode path only. Folded report values cannot supply it.
    #[must_use]
    pub fn literal_path(&self) -> Option<String> {
        String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
            self.path_word()?,
        )?)
        .ok()
    }

    /// Same whole source, complete immutable input and selected source schema.
    #[must_use]
    pub fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.input == input
            && self.words.matches_source(image, input.lexer_config())
            && self
                .words
                .matches_registry(input.borrowed_context_registry().commands().facts())
            && self.words.context() == Some(input.borrowed_context_registry().context())
            && self
                .path_word()
                .is_some_and(|path| path.image() == image && path.config() == input.lexer_config())
    }
}

/// Current retained project path at the exact original source invocation.
/// Missing catalogue ownership never manufactures a current-interpreter scope.
#[must_use]
pub fn original_project_source_load_at(
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
) -> Option<OriginalProjectSourceLoad> {
    let input = analysis.resolved_input.as_ref()?;
    let image = tcl_lexer::SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, input.lexer_config())
        .then_some(())?;
    let mut candidates = analysis.source_targets.iter().filter_map(|target| {
        let load = target.original_project_source_load.as_ref()?;
        (target.original_interpreter_source_load.is_none()
            && load.words.head_source()?.span().start() == offset
            && load.path_word().is_some_and(|path| {
                path.span() == target.range
                    || path
                        .tokens()
                        .first()
                        .is_some_and(|written| written.span == target.range)
            })
            && load.matches_source(&image, input))
        .then_some(load.as_ref())
    });
    let first = candidates.next()?;
    candidates
        .all(|candidate| candidate == first)
        .then(|| first.clone())
}

/// Capture at the analyser's independently selected current-interpreter hook.
/// Child-interpreter visibility has its own independent load owner.
#[must_use]
pub(crate) fn capture_original_project_source_load_at(
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
) -> Option<OriginalProjectSourceLoad> {
    let input = load_trace_option("input", Some(offset), analysis.resolved_input.as_ref())?;
    let image = tcl_lexer::SourceImage::document(source);
    if !load_trace_flag(
        "image",
        Some(offset),
        analysis.matches_original_source_image(&image, input.lexer_config()),
    ) {
        return None;
    }
    let words = load_trace_option(
        "words",
        Some(offset),
        source_registry_words_at(source, analysis, offset),
    )?;
    let context = input.context_registry();
    let path_at = load_trace_option(
        "schema",
        Some(offset),
        words.with_source_schema(&context, |schema| {
            if load_trace_flag(
                "schema.not-current-interpreter",
                Some(offset),
                schema.semantics.body_interpreter != tcl_registry::BodyInterpreter::Current,
            ) {
                return None;
            }
            let transitions = schema.state_transitions();
            let mut paths = transitions
                .facts()
                .iter()
                .filter_map(|fact| match &fact.transition {
                    tcl_registry::StateTransition::Package(
                        tcl_registry::model::binding::PackageTransition::SourceLoad { path },
                    ) => path.argument_index(),
                    _ => None,
                });
            let first = load_trace_option("path.first", Some(offset), paths.next())?;
            load_trace_flag(
                "path.unanimity",
                Some(offset),
                paths.all(|path| path == first),
            )
            .then_some(first)
        }),
    )??;
    let load = OriginalProjectSourceLoad {
        input: input.clone(),
        words,
        path_at,
    };
    load_trace_flag(
        "final-source",
        Some(offset),
        load.matches_source(&image, input),
    )
    .then_some(load)
}
