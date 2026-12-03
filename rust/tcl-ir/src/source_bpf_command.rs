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

//! Closed BPF DSL metadata retained through source and typed IR transforms.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tcl_registry::facts::FactView;

use tcl_lexer::{
    LexerConfig, NativeWord, SourceImage, SourceMap, SourceSegmentationPurpose, Span, TokenType,
};
use tcl_registry::bpf_op::BpfOpKind;
use tcl_registry::{CommandSpec, RegistrySemanticKey};

use crate::{CommandTokens, Facts};
use tcl_source::words::{WordExpr, WordPart};

/// A selected closed-DSL source command or explicitly generated operation.
/// An owning phase must separately authenticate its current source/configuration
/// and complete script. This retains source metadata only; it grants no Tcl
/// dispatch, Native entry, effects, or script coverage.
#[derive(Debug, Clone)]
pub struct SourceBpfCommand(Arc<SourceBpfCommandData>);

#[derive(Debug)]
struct SourceBpfCommandData {
    registry: RegistrySemanticKey,
    selected: Option<&'static CommandSpec>,
    head: String,
    origin: BpfCommandOrigin,
    current: BpfWordSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum BpfCommandOrigin {
    Original {
        words: Vec<NativeWord>,
        region: Span,
        purpose: SourceSegmentationPurpose,
    },
    // The actual selected row retains the requested typed operation; these
    // words are DSL data, independently of Tcl substitution or source spans.
    Generated,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BpfWordSnapshot {
    argv: Vec<Span>,
    argv_texts: Vec<String>,
    word_exprs: Vec<WordExpr>,
    argv_kinds: Vec<TokenType>,
    single_token_word: Vec<bool>,
    all_tokens: Vec<Span>,
    expand_word: Option<Vec<bool>>,
}

impl BpfWordSnapshot {
    fn new<F: Facts>(tokens: &CommandTokens<F>) -> Self {
        Self {
            argv: tokens.argv.clone(),
            argv_texts: tokens.argv_texts.clone(),
            word_exprs: tokens.word_exprs.clone(),
            argv_kinds: tokens.argv_kinds.clone(),
            single_token_word: tokens.single_token_word.clone(),
            all_tokens: tokens.all_tokens.clone(),
            expand_word: tokens.expand_word.clone(),
        }
    }

    fn matches<F: Facts>(&self, tokens: &CommandTokens<F>) -> bool {
        self.argv == tokens.argv
            && self.argv_texts == tokens.argv_texts
            && self.word_exprs == tokens.word_exprs
            && self.argv_kinds == tokens.argv_kinds
            && self.single_token_word == tokens.single_token_word
            && self.all_tokens == tokens.all_tokens
            && self.expand_word == tokens.expand_word
    }

    fn rebased(&self, delta: i64) -> Option<Self> {
        if !self
            .argv
            .iter()
            .chain(&self.all_tokens)
            .copied()
            .all(|span| span_can_shift(span, delta))
            || !self
                .word_exprs
                .iter()
                .all(|word| word_can_shift(word, delta))
        {
            return None;
        }
        let mut after = self.clone();
        after.shift(delta);
        let mut back = after.clone();
        back.shift(delta.checked_neg()?);
        // The compatibility rebaser clamps. A source receipt cannot survive
        // any clamped geometry, even if its readable words are unchanged.
        (back == *self).then_some(after)
    }

    fn shift(&mut self, delta: i64) {
        for span in self.argv.iter_mut().chain(&mut self.all_tokens) {
            crate::rebase::rebase_span(span, delta);
        }
        for word in &mut self.word_exprs {
            crate::rebase::rebase_source_word(word, delta);
        }
    }
}

fn span_can_shift(span: Span, delta: i64) -> bool {
    [span.start(), span.end()].into_iter().all(|offset| {
        i64::from(offset)
            .checked_add(delta)
            .and_then(|shifted| u32::try_from(shifted).ok())
            .is_some()
    })
}

fn word_can_shift(word: &WordExpr, delta: i64) -> bool {
    if !span_can_shift(word.source().span, delta) {
        return false;
    }
    match word {
        WordExpr::Template { parts, .. } => parts.iter().all(|part| {
            let source = match part {
                WordPart::Text { source, .. }
                | WordPart::Variable { source, .. }
                | WordPart::CommandSubstitution { source, .. }
                | WordPart::Opaque { source, .. } => source,
            };
            span_can_shift(source.span, delta)
        }),
        WordExpr::Expand { word, .. } => word_can_shift(word, delta),
        _ => true,
    }
}

impl PartialEq for SourceBpfCommand {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.registry == other.0.registry
                && selected_identity(self.0.selected) == selected_identity(other.0.selected)
                && self.0.head == other.0.head
                && self.0.origin == other.0.origin
                && self.0.current == other.0.current)
    }
}
impl Eq for SourceBpfCommand {}
impl Hash for SourceBpfCommand {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.registry.hash(state);
        selected_identity(self.0.selected).hash(state);
        self.0.head.hash(state);
        self.0.origin.hash(state);
        self.0.current.hash(state);
    }
}

// These are actual rows selected from the retained immutable registry, rather
// than pointers to independently promoted catalogue constants.
fn selected_identity(selected: Option<&CommandSpec>) -> Option<usize> {
    selected.map(|spec| std::ptr::from_ref(spec) as usize)
}

impl SourceBpfCommand {
    /// Reborrow the originally selected row under the same complete registry
    /// and unchanged current argv. `Some(None)` means the retained static head
    /// has no selected catalogue descriptor under that registry. This grants
    /// no runtime absence. `None` means representation/context is unavailable.
    #[must_use]
    pub fn descriptor<F: Facts>(
        &self,
        tokens: &CommandTokens<F>,
        args: &[String],
        registry: FactView<'_>,
    ) -> Option<Option<&'static CommandSpec>> {
        self.is_current(tokens, args, registry)
            .then_some(self.0.selected)
    }

    /// Actual static source value or generated descriptor label for display
    /// and closed-DSL field selection, without reconstructing command identity.
    #[must_use]
    pub fn head<'a, F: Facts>(
        &'a self,
        tokens: &CommandTokens<F>,
        args: &[String],
        registry: FactView<'_>,
    ) -> Option<&'a str> {
        self.is_current(tokens, args, registry)
            .then_some(self.0.head.as_str())
    }

    /// Original lexical words retain their original image, channel and full
    /// configuration even when an actual affine IR rebase has moved the sites.
    #[must_use]
    pub fn original_words<'a, F: Facts>(
        &'a self,
        tokens: &CommandTokens<F>,
        args: &[String],
        registry: FactView<'_>,
    ) -> Option<&'a [NativeWord]> {
        self.is_current(tokens, args, registry).then_some(())?;
        match &self.0.origin {
            BpfCommandOrigin::Original { words, .. } => Some(words),
            BpfCommandOrigin::Generated => None,
        }
    }

    /// Certify one selected command as a closed BPF operation: a selected
    /// operation row whose original words are static and lie in their region
    /// of `source` under `config`. The facts the caller attached to the
    /// tokens are the caller's to check.
    pub fn closed_operation<F: Facts>(
        &self,
        tokens: &CommandTokens<F>,
        args: &[String],
        source: &SourceImage,
        config: LexerConfig,
        registry: FactView<'_>,
    ) -> Option<()> {
        let selected = self.descriptor(tokens, args, registry)??;
        match selected.bpf_op?.kind {
            BpfOpKind::ScalarSet(_)
            | BpfOpKind::BindPacket
            | BpfOpKind::PacketLoad { .. }
            | BpfOpKind::PacketLen
            | BpfOpKind::MapDeclare
            | BpfOpKind::MapGet
            | BpfOpKind::MapSet
            | BpfOpKind::MapHas
            | BpfOpKind::Verdict(_) => {}
            BpfOpKind::Conditional | BpfOpKind::LoopMacro | BpfOpKind::Framework(_) => return None,
        }
        match &self.0.origin {
            BpfCommandOrigin::Original {
                words,
                purpose,
                region,
            } => words
                .iter()
                .all(|word| {
                    word.image() == source
                        && word.config() == purpose.config(config)
                        && region.start() <= word.span().start()
                        && word.span().end() <= region.end()
                        && tcl_syntax::word_rules::original_static_word_unicode_value(word)
                            .is_some()
                })
                .then_some(()),
            BpfCommandOrigin::Generated => Some(()),
        }
    }

    fn is_current<F: Facts>(
        &self,
        tokens: &CommandTokens<F>,
        args: &[String],
        registry: FactView<'_>,
    ) -> bool {
        self.0.registry == registry.snapshot().semantic_key()
            && self.matches_tokens(tokens)
            && self.0.current.argv_texts.get(1..) == Some(args)
    }

    pub fn matches_tokens<F: Facts>(&self, tokens: &CommandTokens<F>) -> bool {
        tokens.synthetic.is_none() && self.0.current.matches(tokens)
    }

    #[must_use]
    pub fn rebased(&self, delta: i64) -> Option<Self> {
        Some(Self(Arc::new(SourceBpfCommandData {
            registry: self.0.registry.clone(),
            selected: self.0.selected,
            head: self.0.head.clone(),
            origin: self.0.origin.clone(),
            current: self.0.current.rebased(delta)?,
        })))
    }
}

impl<F: Facts> CommandTokens<F> {
    /// Project a complete actual command from the selected original region and
    /// grammar. This carries source syntax only, never execution or storage.
    #[must_use]
    pub fn original_configured_command_words(
        &self,
        image: SourceImage,
        region: Span,
        config: LexerConfig,
        purpose: SourceSegmentationPurpose,
        args: &[String],
    ) -> Option<Vec<NativeWord>> {
        if self.synthetic.is_some()
            || !self.original_words_match_argv_text()
            || self.words().len() != args.len().checked_add(1)?
            || self.argv_texts.get(1..) != Some(args)
            || self
                .expand_word
                .as_ref()
                .is_some_and(|flags| flags.iter().any(|flag| *flag))
        {
            return None;
        }
        let source_bytes = image.shared_bytes();
        let text = std::str::from_utf8(source_bytes.get(region.as_range())?).ok()?;
        let first = self
            .words()
            .first()?
            .original_written_span(text.as_bytes())?;
        let expected_head = Span::new(
            region.start().checked_add(first.start())?,
            region.start().checked_add(first.end())?,
        );
        let plan =
            tcl_lexer::native_script_words_in_with_purpose(image, region, config, purpose).ok()?;
        let command = plan.commands.into_iter().find(|command| {
            command
                .words
                .first()
                .is_some_and(|word| word.span() == expected_head)
        })?;
        if command.words.len() != self.words().len() {
            return None;
        }
        let map = SourceMap::new(std::str::from_utf8(&source_bytes).ok()?);
        for (actual, supplied) in command.words.iter().zip(self.words()) {
            let local = supplied.original_written_span(text.as_bytes())?;
            let expected = Span::new(
                region.start().checked_add(local.start())?,
                region.start().checked_add(local.end())?,
            );
            if actual.span() != expected {
                return None;
            }
            let mut parsed = WordExpr::from_word(
                &map,
                config,
                actual.tokens(),
                &supplied.legacy_text(),
                false,
                None,
            );
            crate::rebase::rebase_source_word(&mut parsed, -i64::from(region.start()));
            if parsed != *supplied {
                return None;
            }
        }
        Some(command.words)
    }

    /// Capture actual original source and the catalogue row selected by its
    /// static head under this registry. Unknown static heads retain lexical
    /// provenance; dynamic heads and missing ownership refuse publication.
    pub fn install_source_bpf_command(
        &mut self,
        image: SourceImage,
        region: Span,
        config: LexerConfig,
        purpose: SourceSegmentationPurpose,
        args: &[String],
        registry: FactView<'_>,
    ) -> bool {
        self.source_bpf_command = None;
        let Some(words) =
            self.original_configured_command_words(image, region, config, purpose, args)
        else {
            return false;
        };
        let Some(head) = words
            .first()
            .and_then(tcl_syntax::word_rules::original_static_word_unicode_value)
            .and_then(|bytes| String::from_utf8(bytes).ok())
        else {
            return false;
        };
        self.source_bpf_command = Some(SourceBpfCommand(Arc::new(SourceBpfCommandData {
            registry: registry.snapshot().semantic_key(),
            selected: registry.get_for_surface(&head, registry.own_surface_query()),
            head,
            origin: BpfCommandOrigin::Original {
                words,
                region,
                purpose,
            },
            current: BpfWordSnapshot::new(self),
        })));
        true
    }

    /// Build an explicitly generated BPF operation from its typed operation
    /// and immutable data arguments. This grants no original source geometry
    /// and does not apply Tcl substitution to the generated data.
    #[must_use]
    pub fn generated_bpf_operation(
        operation: BpfOpKind,
        args: &[String],
        span: Span,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let head = registry.bpf_command_for(operation)?;
        let selected = registry.get_for_surface(head, registry.own_surface_query())?;
        (selected.bpf_op?.kind == operation).then_some(())?;
        let words = std::iter::once(head.to_owned())
            .chain(args.iter().cloned())
            .collect::<Vec<_>>();
        let count = words.len();
        let mut tokens = Self::from_lossy_parts(
            vec![span; count],
            words,
            vec![TokenType::Esc; count],
            vec![false; count],
            vec![span; count],
            None,
        );
        tokens.source_bpf_command = Some(SourceBpfCommand(Arc::new(SourceBpfCommandData {
            registry: registry.snapshot().semantic_key(),
            selected: Some(selected),
            head: head.to_owned(),
            origin: BpfCommandOrigin::Generated,
            current: BpfWordSnapshot::new(&tokens),
        })));
        Some(tokens)
    }
}
