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

//! Structure-tier plans a binding module asks of the registry over source
//! words: a word's source classification, the resolver's view over literal
//! texts, the inputs of a structure-only question, and the template and
//! keyed-update plans read from them. None of these reads a solved lattice;
//! the value transfer re-exports them for its own questions.

use std::cell::RefCell;
use tcl_lexer::{LexerConfig, Span};
use tcl_registry::facts::FactView as RegistryFactView;
use tcl_registry::value_transfer::{
    AnalysisContext, AnalysisInputs, AnalysisTier, BindingIdentity, BodyRegion, Budget,
    CompletionOutcome, DeclineReason, EvalAnswer, EvaluationState, ExactValue, FactDomain,
    FactView, InvocationLayout, OperandId, OperandView, PlaceKind, PlaceRef, PlanAnswer,
    RepresentationEvidence, ResolvedInvocationView, StoreOutcome, TargetId, WordPart,
    WordStructure,
};
use tcl_registry::{
    ArgRole, InvocationWord, InvocationWordKind, InvocationWords, ResolvedInvocation, TclType,
};
use tcl_values::references::variable_name;

/// The source-word classification of one operand text: a literal unless
/// it substitutes.
pub(crate) fn word_of(text: &str) -> InvocationWord<'_> {
    if text.contains('$') || text.contains('[') {
        InvocationWord::Dynamic
    } else {
        InvocationWord::Literal(text)
    }
}

/// The resolver's projection of `resolved` over `texts`: the canonical
/// names, the layout, and the operands with their kinds and roles. Roles
/// come from the effective descriptor — the resolver over literal words,
/// else the static roles — as the resolver's owned facts compute them.
pub(crate) fn view_of<'a>(
    resolved: &ResolvedInvocation<'_, '_>,
    texts: &[&'a str],
    words: &[InvocationWord<'a>],
    layout: InvocationLayout<'a>,
) -> ResolvedInvocationView<'a> {
    let semantics = &resolved.semantics;
    let offset = semantics.argument_offset;
    let literals: Option<Vec<&str>> = words.iter().map(|w| w.literal()).collect();
    let roles: Vec<(u8, ArgRole)> = if semantics.arg_role_layout_resolver.is_some()
        || semantics.arg_role_count_resolver.is_some()
    {
        // A layout resolver reads the structured operands themselves
        // (`unset ?-nocomplain? ?--? name…`), and a count resolver only how
        // many there are (`scan string format ?varName …?`), so the roles
        // are the registry's own projection of this invocation.
        resolved.argument_roles().0
    } else {
        match (semantics.arg_role_resolver, literals) {
            (Some(role_resolver), Some(literals)) => literals
                .get(offset..)
                .map_or_else(|| semantics.arg_roles.to_vec(), role_resolver),
            _ => semantics.arg_roles.to_vec(),
        }
    };
    let role_at = |index: usize| {
        index
            .checked_sub(offset)
            .and_then(|i| u8::try_from(i).ok())
            .and_then(|i| roles.iter().find(|(at, _)| *at == i).map(|(_, role)| *role))
    };
    let operands = texts
        .iter()
        .zip(words)
        .enumerate()
        .map(|(index, (text, word))| OperandView {
            text,
            kind: word.kind(),
            role: role_at(index),
        })
        .collect();
    ResolvedInvocationView {
        canonical_command: resolved.canonical_command,
        subcommand: match resolved.subcommand {
            tcl_registry::SubcommandResolution::Exact(sub)
            | tcl_registry::SubcommandResolution::UniquePrefix(sub) => Some(sub.canonical_name),
            _ => None,
        },
        form: resolved.form.as_ref().map(|form| form.name),
        layout,
        operands,
        argument_offset: offset,
        arity: Some(semantics.arity),
    }
}

/// A substituted word's structure: its literal runs (decoded), variable
/// reads and script regions, each with its span in the word.
pub(crate) fn word_parts(text: &str, config: LexerConfig) -> Result<Vec<WordPart>, DeclineReason> {
    use tcl_lexer::word_parts::{SubstFlags, WordPart as Part, decompose_spanned};
    let span = |start: usize, end: usize| {
        Span::new(
            u32::try_from(start).unwrap_or(u32::MAX),
            u32::try_from(end).unwrap_or(u32::MAX),
        )
    };
    decompose_spanned(text.as_bytes(), SubstFlags::default(), config)
        .into_iter()
        .map(|spanned| {
            let at = span(spanned.start, spanned.end);
            match spanned.part {
                Part::Text(run) => Ok(WordPart::Literal {
                    span: at,
                    text: String::from_utf8(run.into_owned())
                        .map_err(|_| DeclineReason::NotText)?,
                }),
                Part::Variable(reference) => {
                    let base = std::str::from_utf8(reference.name)
                        .map_err(|_| DeclineReason::NotText)?
                        .to_owned();
                    let element = match variable_name(&reference)? {
                        name if name == base => None,
                        name => Some(name[base.len() + 1..name.len() - 1].to_owned()),
                    };
                    Ok(WordPart::VariableRead {
                        span: at,
                        name: base,
                        element,
                    })
                }
                Part::Command(script) => Ok(WordPart::Script {
                    span: at,
                    script: std::str::from_utf8(script)
                        .map_err(|_| DeclineReason::NotText)?
                        .to_owned(),
                }),
                Part::Expression(_) => Err(DeclineReason::Unsupported),
                Part::ParseError(_) => Err(DeclineReason::WrongRepresentation),
            }
        })
        .collect()
}

/// A place for a normalised name.
pub(crate) fn place_named(name: &str) -> PlaceRef {
    let kind =
        tcl_syntax::naming::split_element_ref(name).map_or(PlaceKind::Scalar, |(base, key)| {
            PlaceKind::Element {
                base: base.to_owned(),
                key: key.to_owned(),
            }
        });
    PlaceRef {
        name: name.to_owned(),
        kind,
    }
}

/// Inputs for a structure-only question over source words: literal words
/// are exact, dynamic words are not, and a literal name is a place.
pub(crate) struct StructureInputs<'a> {
    pub(crate) view: ResolvedInvocationView<'a>,
    pub(crate) context: &'a AnalysisContext,
    /// What a prior store reads.
    prior: Prior<'a>,
    /// The operands the plan has read as exact values, in the order it read
    /// them.
    exact_reads: RefCell<Vec<OperandId>>,
}

/// What a structure question reads as the prior value of a place.
#[derive(Clone, Copy)]
pub(crate) enum Prior<'a> {
    /// Nothing: the question has no store to read.
    Unavailable,
    /// The value the caller knows, for the one place a plan reads (a body
    /// plan's dictionary).
    Known(&'a str),
    /// The least dictionary holding, each inside the one before, the exact
    /// words the plan read before it: any key path the plan descends
    /// exists and holds no key, so the plan answers its shape and binds
    /// nothing.
    KeyPath,
}

impl<'a> StructureInputs<'a> {
    pub(crate) fn new(view: ResolvedInvocationView<'a>, context: &'a AnalysisContext) -> Self {
        Self {
            view,
            context,
            prior: Prior::Unavailable,
            exact_reads: RefCell::default(),
        }
    }

    /// Read `prior` as the prior value of the place a plan stores.
    #[must_use]
    pub(crate) fn with_prior(mut self, prior: Prior<'a>) -> Self {
        self.prior = prior;
        self
    }

    /// The texts of the operands the plan has read as exact values, in the
    /// order it read them.
    pub(crate) fn exact_read_texts(&self) -> Vec<&'a str> {
        self.exact_reads
            .borrow()
            .iter()
            .filter_map(|&id| self.view.operand(id).map(|operand| operand.text))
            .collect()
    }
}

impl AnalysisInputs for StructureInputs<'_> {
    fn invocation(&self) -> &ResolvedInvocationView<'_> {
        &self.view
    }

    fn operand(&self, id: OperandId, domain: FactDomain) -> FactView {
        match self.view.operand(id) {
            Some(operand)
                if domain == FactDomain::ExactValue
                    && operand.kind == InvocationWordKind::Literal =>
            {
                self.exact_reads.borrow_mut().push(id);
                FactView::Exact(ExactValue::from_literal(operand.text), None)
            }
            _ => FactView::Top(DeclineReason::NotExact),
        }
    }

    fn place(&self, id: OperandId) -> Result<PlaceRef, DeclineReason> {
        match self.view.operand(id) {
            Some(operand) if operand.kind == InvocationWordKind::Literal => {
                Ok(place_named(operand.text))
            }
            Some(_) => Err(DeclineReason::DynamicName),
            None => Err(DeclineReason::NotExact),
        }
    }

    fn variable(&self, _name: &str, _domain: FactDomain) -> FactView {
        FactView::Top(DeclineReason::Unavailable(AnalysisTier::Structure))
    }

    fn prior_store(&self, _place: &PlaceRef, domain: FactDomain) -> FactView {
        match self.prior {
            Prior::Known(prior) if domain == FactDomain::ExactValue => {
                FactView::Exact(ExactValue::from_literal(prior), None)
            }
            Prior::KeyPath if domain == FactDomain::ExactValue => {
                let dictionary = self
                    .exact_read_texts()
                    .into_iter()
                    .rev()
                    .fold(String::new(), |inner, key| {
                        tcl_syntax::list::join_list([key, inner.as_str()])
                    });
                FactView::Exact(ExactValue::from_literal(&dictionary), None)
            }
            _ => FactView::Top(DeclineReason::Unavailable(AnalysisTier::Structure)),
        }
    }

    fn word_structure(&self, _id: OperandId) -> Result<WordStructure, DeclineReason> {
        Err(DeclineReason::Unsupported)
    }

    fn body(&self, _id: OperandId) -> Result<BodyRegion, DeclineReason> {
        Err(DeclineReason::Unsupported)
    }

    fn nested(&self, _script: &str, _state: &mut EvaluationState) -> EvalAnswer {
        EvalAnswer::Declined(DeclineReason::Unsupported)
    }

    fn math_function(&self, _name: &str) -> Result<BindingIdentity, DeclineReason> {
        Err(DeclineReason::Unsupported)
    }

    fn context(&self) -> &AnalysisContext {
        self.context
    }
}

/// The dictionary a keyed update of one variable stores (`dict set`,
/// `unset`, `incr`, `append`, `lappend`), when every word of `head args…` is
/// literal and `prior` proves the variable's value before the call: the
/// registry's declared semantics evaluate the update over the prior value.
/// `None` where the call reads no prior of its one written variable, the
/// prior is unknown, the evaluation declines or does not complete normally,
/// or the route does not construct a dictionary; a string or list update's
/// value has its own representation-aware owner.
pub(crate) fn literal_keyed_update(
    registry: RegistryFactView<'_>,
    head: &str,
    args: &[&str],
    prior: impl FnOnce(&str) -> Option<String>,
) -> Option<String> {
    let words: Vec<InvocationWord<'_>> =
        args.iter().copied().map(InvocationWord::Literal).collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(head), &words),
            registry.own_surface_query(),
        )
        .resolved()?;
    let semantics = resolved.semantics.value.semantics()?;
    let view = view_of(&resolved, args, &words, InvocationLayout::Source);
    let mut written = view.operands_with_role(ArgRole::VarWrite);
    let target = written.next()?;
    if written.next().is_some() {
        return None;
    }
    let (subcommand, operands) = match (view.subcommand, view.argument_offset) {
        (None, 0) => (None, args),
        (Some(subcommand), 1) => (Some(subcommand), args.get(1..)?),
        _ => return None,
    };
    let mut inputs = tcl_registry::value_transfer::LiteralInputs::new(
        resolved.canonical_command,
        subcommand,
        operands,
        registry.profile(),
    );
    for (index, operand) in view.operands.iter().enumerate() {
        if let Some(role) = operand.role {
            inputs = inputs.with_role(OperandId(index), role);
        }
    }
    if semantics.incoming_targets(&inputs) != [TargetId(target)] {
        return None;
    }
    let name = args.get(target.0)?;
    let inputs = inputs.with_prior(name, ExactValue::text(prior(name)?));
    let EvalAnswer::Evaluated(outcome) = semantics.evaluate(&inputs, &mut Budget::evaluation())
    else {
        return None;
    };
    if outcome.completion != CompletionOutcome::Normal || !outcome.nested_writes.is_empty() {
        return None;
    }
    let mut value = None;
    for store in outcome.ordered_stores {
        match store {
            StoreOutcome::Write {
                target: at,
                value: stored,
            } if at == TargetId(target)
                && stored.representation == RepresentationEvidence::Constructed(TclType::Dict) =>
            {
                value = Some(String::from_utf8(stored.bytes).ok()?);
            }
            StoreOutcome::Preserve { .. } => {}
            _ => return None,
        }
    }
    value
}

/// The already selected descriptor's template structure under complete source
/// metadata and its original lexer policy. Literal captured operands keep their
/// effective ordinals; unknown operands supply no invented text or child span.
/// The Structure tier grants neither a current value nor successful evaluation.
pub(crate) fn source_template_plan(
    schema: &ResolvedInvocation<'_, '_>,
    registry: RegistryFactView<'_>,
    metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
    config: LexerConfig,
) -> Option<tcl_registry::value_transfer::TemplateWordPlan> {
    use tcl_registry::value_transfer::LiteralInputs;
    if !metadata.matches_registry(registry) {
        return None;
    }
    let input = metadata.source_analysis_input()?;
    let arguments = schema.words.arguments();
    let texts = (0..arguments.len())
        .map(|ordinal| arguments.literal_at(ordinal).unwrap_or_default())
        .collect::<Vec<_>>();
    let mut selected = AnalysisContext::detached(Some(input.unit_profile()));
    selected.grammar = config.grammar_over(input.unit_profile().grammar);
    selected.script_encoding = input.script_encoding();
    selected.registry_generation = registry.generation();
    selected.overlay_generation = registry.overlay_generation();
    selected.tier = AnalysisTier::Structure;
    let mut literals = LiteralInputs::new(
        schema.canonical_command,
        None,
        &texts,
        Some(input.unit_profile()),
    )
    .with_context(selected);
    for ordinal in 0..arguments.len() {
        literals = if arguments.literal_at(ordinal).is_some() {
            literals.with_bare(OperandId(ordinal))
        } else {
            literals.with_unproven(OperandId(ordinal))
        };
    }
    match schema.semantics.value.semantics()?.structure(&literals) {
        PlanAnswer::TemplateWord(plan) => Some(plan),
        _ => None,
    }
}

/// How one word of a call reads in its source, for a template plan asked
/// before the lattice ([`literal_template_plan`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceWord {
    /// A brace-quoted word: its content is its value and its text.
    Braced,
    /// A bare or quoted word the parser leaves as literal text.
    Literal,
    /// A word the parser substitutes: its value is computed.
    Substituted,
}

impl SourceWord {
    /// The word `text` reads as: brace-quoted when `braced`, else computed
    /// when it spells a `$` or `[`, else literal text (as when no text is
    /// given).
    #[must_use]
    pub fn of(text: Option<&str>, braced: bool) -> Self {
        if braced {
            Self::Braced
        } else if text.is_some_and(|text| text.contains('$') || text.contains('[')) {
            Self::Substituted
        } else {
            Self::Literal
        }
    }
}

/// The template-word plan the call `head args…` declares over its source
/// words, each read as `source` says — the plan a folder that runs before
/// the lattice, or the analyser's walk, reads
/// (`docs/design/compiler/value-transfers.md` § *The template-word plan*).
/// A literal word reads as its own spelling and a substituted one is
/// unproven, so a computed switch runs every kind. `None` when the call
/// declares no template plan or the plan declines.
#[must_use]
pub fn literal_template_plan(
    registry: RegistryFactView<'_>,
    head: &str,
    args: &[&str],
    source: impl Fn(usize) -> SourceWord,
) -> Option<tcl_registry::value_transfer::TemplateWordPlan> {
    let words: Vec<InvocationWord<'_>> = args.iter().copied().map(word_of).collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(head), &words),
            registry.own_surface_query(),
        )
        .resolved()?;
    let semantics = resolved.semantics.value.semantics()?;
    let config = LexerConfig::for_profile(registry.profile());
    let mut inputs = tcl_registry::value_transfer::LiteralInputs::new(
        resolved.canonical_command,
        None,
        args,
        registry.profile(),
    );
    for (index, text) in args.iter().enumerate() {
        let id = OperandId(index);
        inputs = match source(index) {
            SourceWord::Braced => inputs.with_braced(id),
            SourceWord::Literal => inputs.with_structure(
                id,
                WordStructure {
                    braced: false,
                    quoted: false,
                    parts: vec![WordPart::Literal {
                        span: Span::new(0, u32::try_from(text.len()).unwrap_or(u32::MAX)),
                        text: (*text).to_owned(),
                    }],
                },
            ),
            SourceWord::Substituted => {
                let inputs = inputs.with_unproven(id);
                match word_parts(text, config) {
                    Ok(parts) => inputs.with_structure(
                        id,
                        WordStructure {
                            braced: false,
                            quoted: false,
                            parts,
                        },
                    ),
                    Err(_) => inputs,
                }
            }
        };
    }
    match semantics.structure(&inputs) {
        PlanAnswer::TemplateWord(plan) => Some(plan),
        _ => None,
    }
}
