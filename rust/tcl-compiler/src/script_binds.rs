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

//! Bounded lexical name ownership for diagnostic suppression.
//!
//! A conditional or opaque body can mention names that it binds internally.
//! This owner follows registry-described variable operands and same-frame
//! script arguments; it excludes declaration bodies, foreign frames and opaque
//! scripts. It supplies no executed store, current value or command identity.
//! Variable lists use the retained lexical policy's Tcl list grammar.
//! A depth limit returns no ownership advice; it never invents a binding.

use tcl_registry::{ArgRole, CommandRegistry};

fn rbs_read_option<T>(stage: &str, value: Option<T>) -> Option<T> {
    #[cfg(test)]
    if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_RBS_SOURCE_OWNER").is_some() {
        eprintln!("RBS_READ_OWNER stage={stage} present={}", value.is_some());
    }
    #[cfg(not(test))]
    let _ = stage;
    value
}

/// How deep to follow nested script words.
///
/// Every level is a `{…}` the answer has to look inside, and real bodies nest
/// a handful deep — a `foreach` around an `if` around a `catch` is three. The
/// bound exists so a pathological body cannot make this walk quadratic in a
/// hot analyser path; refusing to descend further can only return `false`,
/// which is the conservative answer (the read stands).
const MAX_DEPTH: u8 = 6;

/// Which mentions of `name` count as the script owning it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// Only a binding: an `ArgRole::VarWrite` operand or an
    /// `ArgRole::LoopVarList` entry.  A *read* of the name still belongs to
    /// whichever frame the script runs in, which for an undescribed
    /// command's word may be this one.
    Bindings,
    /// Binding operands evaluated as decoded names. A literal leading `$`
    /// remains part of the name; dynamic name values supply no ownership.
    #[cfg(test)]
    DecodedBindings,
    /// A binding, or a bare-name read (`set y`, `info exists y`).  The
    /// barrier twin wants this: its body runs in a context this frame cannot
    /// see (`interp eval PATH {…}`), so a name the body names at all is that
    /// context's, and reporting it here would blame the wrong interpreter.
    BindingsOrNameReads,
    /// Names mentioned by registry-described scope-alias declarations.
    /// This supplies lexical exclusion advice, not an installed alias.
    ScopeAliases,
    /// Source lexical veto for alias locals and trace registration subjects.
    /// Complete negatives require the retained metadata footprint owner; the
    /// legacy positive-only syntax helper cannot supply trace absence.
    ScopeAliasesAndTraceRegistrations,
}

/// Conditional name ownership of one authentic original literal body.
/// Full supplied availability, grammar and installer lookup remain independent
/// of entered scripts, variable frames, successful stores or read exclusion.
pub(crate) fn original_literal_body_ownership(
    registry: &CommandRegistry,
    metadata: Option<crate::registry_invocation::InvocationMetadataContext<'_>>,
    parent_tokens: &crate::ir::CommandTokens,
    written_argument: usize,
    purpose: Ownership,
) -> Option<crate::ir_helpers::VariableWriteEffects> {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let metadata = metadata.filter(|metadata| metadata.matches_registry(registry))?;
    let binding = parent_tokens.source_binding.as_ref()?;
    let site = binding.invocation_site()?;
    let source = site.source.source_image().try_text().ok()?;
    let footprint =
        binding.original_materialized_footprint(parent_tokens, source, registry, Some(metadata))?;
    footprint.literal_body_name_ownership(parent_tokens, written_argument, purpose)
}

/// True when `word`, read as a script, owns `name` under `ownership` — by any
/// command the registry says takes a variable operand, at any nesting depth
/// up to [`MAX_DEPTH`].
///
/// `name` is a literal variable root, with reference sigils kept separate.
pub(crate) fn script_binds_name(
    word: &str,
    name: &str,
    ownership: Ownership,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> bool {
    script_image_binds_name(
        &tcl_lexer::SourceImage::document(word),
        name,
        ownership,
        registry,
        config,
    )
}

/// Lexical ownership in an unchanged original image. Opaque bytes, incomplete
/// scripts and unavailable segmentation supply no ownership advice. Nested
/// literal body values use native-value channel semantics after their original
/// enclosing word has been evaluated by the shared word owner.
pub(crate) fn script_image_binds_name(
    image: &tcl_lexer::SourceImage,
    name: &str,
    ownership: Ownership,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> bool {
    let Ok(text) = image.try_text() else {
        return false;
    };
    if !text.contains(name) {
        return false;
    }
    binds(image, name, ownership, registry, config, MAX_DEPTH)
}

fn binds(
    script: &tcl_lexer::SourceImage,
    name: &str,
    ownership: Ownership,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
    depth: u8,
) -> bool {
    if depth == 0 {
        return false;
    }
    let list_rules = tcl_syntax::word_rules::WordValueRules::from_config(&config);
    let Some(segments) =
        tcl_source::segment::segment_commands_image_with_offset_and_config(script, 0, config)
    else {
        return false;
    };
    for segment in segments {
        if segment.is_partial {
            return false;
        }
        let Some((command, args)) = segment.texts.split_first() else {
            continue;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let resolution = registry.resolve_structured_invocation(
            tcl_registry::InvocationWords::literals(command, &args),
            registry.profile().and_then(|profile| {
                tcl_native_model::InvocationDialect::of_profile(profile).authoring_query()
            }),
        );
        let Some(resolved) = resolution.resolved() else {
            continue;
        };
        let facts = resolved.facts();
        let at = |role: ArgRole| {
            facts
                .arg_roles
                .iter()
                .filter_map(|(index, found)| {
                    (*found == role).then_some(facts.argument_offset + usize::from(*index))
                })
                .collect::<Vec<_>>()
        };

        // An output operand: `catch … err`, `scan … out`, `binary scan … v`,
        // `lassign`'s tail, `incr`, `append`, `lappend`, `upvar`'s locals.
        // `VarRead` joins it for a barrier body — a bare-name read such as
        // the one-argument `set y` names that context's variable too.
        let scope_alias = facts.traits.intersects(
            tcl_registry::Traits::CREATES_SCOPE_ALIAS | tcl_registry::Traits::ALIASES_GLOBAL,
        );
        let name_roles: &[ArgRole] = match ownership {
            Ownership::Bindings => &[ArgRole::VarWrite],
            #[cfg(test)]
            Ownership::DecodedBindings => &[ArgRole::VarWrite],
            Ownership::BindingsOrNameReads => &[ArgRole::VarWrite, ArgRole::VarRead],
            Ownership::ScopeAliases | Ownership::ScopeAliasesAndTraceRegistrations
                if scope_alias =>
            {
                &[ArgRole::VarWrite]
            }
            Ownership::ScopeAliases | Ownership::ScopeAliasesAndTraceRegistrations => &[],
        };
        if name_roles.iter().copied().flat_map(&at).any(|index| {
            decoded_binding_root(script, &segment, index + 1, config)
                .is_some_and(|root| root == name)
        }) {
            return true;
        }
        // A loop's own variables: `foreach {k v} $pairs …` binds `k` and `v`.
        //
        // Split with the dialect's own list grammar, as the SSA
        // loop-variable harvester does, not on whitespace:
        // `foreach {{first last}} …` binds one variable whose name contains a
        // space, and a whitespace split reads it as the two fragments
        // `{first` and `last}` and finds neither.
        if !matches!(
            ownership,
            Ownership::ScopeAliases | Ownership::ScopeAliasesAndTraceRegistrations
        ) && at(ArgRole::LoopVarList)
            .into_iter()
            .filter_map(|index| args.get(index))
            .filter_map(|list| list_rules.split_list(list).ok())
            .flatten()
            .any(|word| {
                let word = word.as_ref();
                tcl_syntax::naming::split_element_ref(word).map_or(word, |(root, _)| root) == name
            })
        {
            return true;
        }
        // Recurse only into a body that runs in *this* script's own frame.
        //
        // `plain_body_arg_indices` is the registry's generic answer to "is a
        // dispatch nested in this body argument still the same context as the
        // caller": it keeps `if` / `while` / `foreach` / `catch` / `eval` and
        // drops every `BodyKind::Structural` body. That distinction is the
        // whole question here. `proc p {} {set x 1}; puts $x` binds `x` in
        // *p's* frame, so the `$x` beside it is still a read of the enclosing
        // one and must keep its W210 — descending into `proc`'s body would
        // silence a real finding. `uplevel`, `namespace eval` and the `oo::`
        // definers are excluded for the same reason.
        //
        // `ArgRole::OpaqueScript` goes with it: the registry's contract is
        // that such a word is not executed here at all.
        if registry
            .plain_body_arg_indices(command, &args)
            .into_iter()
            .filter_map(|index| literal_body_image(script, &segment, index + 1, config))
            .any(|body| binds(&body, name, ownership, registry, config, depth - 1))
        {
            return true;
        }
    }
    false
}

fn decoded_binding_root(
    image: &tcl_lexer::SourceImage,
    segment: &tcl_source::segment::SegmentedCommand,
    word: usize,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    let tokens = crate::ir::CommandTokens::from_segmented(&image.source_map(), config, segment);
    match crate::registry_invocation::effective_invocation_word(
        tokens.words().get(word)?,
        config.escapes,
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
    ) {
        crate::registry_invocation::EffectiveInvocationWord::Literal(value) => Some(
            tcl_syntax::naming::normalise_var_name_braced_for_style(
                &value,
                true,
                config.braced_var,
            )
            .to_owned(),
        ),
        crate::registry_invocation::EffectiveInvocationWord::ArrayElementName { root } => {
            Some(root)
        }
        _ => None,
    }
}

fn literal_body_image(
    image: &tcl_lexer::SourceImage,
    segment: &tcl_source::segment::SegmentedCommand,
    word: usize,
    config: tcl_lexer::LexerConfig,
) -> Option<tcl_lexer::SourceImage> {
    let tokens = crate::ir::CommandTokens::from_segmented(&image.source_map(), config, segment);
    let value = crate::registry_invocation::effective_invocation_word(
        tokens.words().get(word)?,
        config.escapes,
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
    );
    let crate::registry_invocation::EffectiveInvocationWord::Literal(value) = value else {
        return None;
    };
    Some(tcl_lexer::SourceImage::native(value.into_bytes()))
}

/// An unchanged authored procedure's potential local-read domain. This is
/// existential diagnostic advice, including a declaration whose runtime
/// publication fails; it supplies no activation, physical absence or dispatch.
pub(crate) struct AuthoredProcedureReadAdvice {
    declaration: crate::command_binding::OriginalProcedureReadDeclaration,
}

impl AuthoredProcedureReadAdvice {
    /// Original diagnostic read span, without a physical contents verdict.
    pub(crate) fn owns(&self, span: tcl_lexer::Span) -> bool {
        self.declaration.owns_original_read(span)
    }
}

/// Validate the original declaration and selected body/formal correspondence.
/// Only mapped original occurrences contribute diagnostic advice.
pub(crate) fn authored_procedure_read_advice(
    image: &tcl_lexer::SourceImage,
    procedure: &crate::ir::Procedure,
    analysis: &crate::analyser::AnalysisResult,
    context: &tcl_registry::model::ContextRegistry,
) -> Option<AuthoredProcedureReadAdvice> {
    let config = rbs_read_option("recipe.config", analysis.body_lexer_config)?;
    let input = rbs_read_option("recipe.input", analysis.resolved_input.as_ref())?;
    let realm = rbs_read_option("recipe.realm", analysis.retained_command_realm())?;
    if !realm.matches_resolved_analysis_input(input)
        || !realm.matches_original_source_image(image, config)
        || input.lexer_config() != config
    {
        return None;
    }
    let binding = realm.invocation_at_source("", procedure.span.start());
    let (_, mut tokens) = rbs_read_option(
        "recipe.recorded_command",
        binding.original_recorded_command(),
    )?;
    tokens.source_binding = Some(binding);
    let recipe = rbs_read_option(
        "recipe.declaration",
        realm
            .source_bindings_ref()
            .original_procedure_read_declaration(&tokens, context.commands(), input),
    )?;
    let body_span = rbs_read_option("recipe.body_span", recipe.original_body_span())?;
    let body = rbs_read_option("recipe.body_source", procedure.body_source.as_ref())?;
    if recipe.original_image() != image
        || body_span.start() != procedure.body_offset
        || recipe.original_body_text()? != body
        || recipe.parameters_text()? != procedure.params_raw
        || recipe.parameter_names() != procedure.params
    {
        return None;
    }
    if image.bytes().get(body_span.as_range()) != Some(body.as_bytes()) {
        return None;
    }
    Some(AuthoredProcedureReadAdvice {
        declaration: recipe,
    })
}
