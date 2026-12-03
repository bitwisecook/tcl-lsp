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

//! Original excluded command syntax retains its independently selected domain.

use crate::analyser::AnalysisResult;
use crate::command_binding::ir;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::{OriginalCatalogueSourceObligation, OriginalCommandLookup};
use crate::signature_scan::vendor_name::{VendorSourceNameInput, VendorSourceNameOccurrence};
use std::sync::Arc;
use tcl_lexer::{NativeWord, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::CommandSourceUnavailability;

/// Independently selected naming domain of excluded original source syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSourceAvailabilityDomain {
    /// The original Native source word and retained counted lookup geometry.
    Native,
    /// Positively selected Logical source input, without a Native key.
    Logical,
    /// Hosted source input, without borrowing a C or Jim naming recipe.
    Hosted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AvailabilityOrigin {
    Native {
        lookup: Box<OriginalCommandLookup>,
        obligations: Vec<OriginalCatalogueSourceObligation>,
    },
    Logical {
        paths: Vec<Vec<tcl_core_types::NameBytes>>,
    },
    Hosted {
        occurrence: Box<VendorSourceNameOccurrence>,
        paths: Vec<Vec<tcl_core_types::NameBytes>>,
        barriers: Box<super::VendorSourceCatalogueBarriers>,
    },
}

/// Sealed original source advice about an excluded Registry command.
/// No admitted schema, selected handler, runtime absence or completion follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceCommandAvailability {
    descriptor: CommandSourceUnavailability,
    original: Arc<[NativeWord]>,
    input: ResolvedAnalysisInput,
    origin: AvailabilityOrigin,
    invocation: Arc<ir::CommandTokens>,
    realm: tcl_dialect::model::InvocationRealm,
}
impl OriginalSourceCommandAvailability {
    /// Distinct report purpose: authenticate each complete retained subject in
    /// its actual output before joining only that output's nominal owner pair.
    /// Ordinary subject/binding Eq and every runtime/cache permission stay strict.
    pub(crate) fn authenticated_report_eq(
        &self,
        other: &Self,
        output: &crate::analyser::authenticated_report::ReportOutputCorrespondence<'_>,
    ) -> Option<bool> {
        let Self {
            descriptor: _,
            original: _,
            input: _,
            origin: _,
            invocation: _,
            realm: _,
        } = self;
        let (left, right) = output.analyses();
        if self.original.is_empty()
            || other.original.is_empty()
            || !self.matches_analysis(left)
            || !other.matches_analysis(right)
            || self.descriptor != other.descriptor
            || self.original != other.original
            || self.input != other.input
            || self.origin != other.origin
            || self.realm != other.realm
        {
            return None;
        }
        retained_report_tokens_eq(&self.invocation, &other.invocation, output)?;
        Some(true)
    }

    /// Negative metadata from the same complete availability generation.
    #[must_use]
    pub const fn descriptor(&self) -> &CommandSourceUnavailability {
        &self.descriptor
    }
    /// Whole original unchanged vector, retaining grouping and source channel.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }
    /// Actual original command head, never derived from diagnostic text.
    #[must_use]
    pub fn original_head(&self) -> &NativeWord {
        &self.original[0]
    }
    /// Complete source input, including exact availability generation and policy.
    #[must_use]
    pub const fn input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Positively selected source purpose, separate from native handler identity.
    #[must_use]
    pub const fn domain(&self) -> CommandSourceAvailabilityDomain {
        match &self.origin {
            AvailabilityOrigin::Native { .. } => CommandSourceAvailabilityDomain::Native,
            AvailabilityOrigin::Logical { .. } => CommandSourceAvailabilityDomain::Logical,
            AvailabilityOrigin::Hosted { .. } => CommandSourceAvailabilityDomain::Hosted,
        }
    }
    /// Genuine counted Native lookup geometry, if that independent owner exists.
    #[must_use]
    pub fn native_lookup(&self) -> Option<&OriginalCommandLookup> {
        match &self.origin {
            AvailabilityOrigin::Native { lookup, .. } => Some(lookup.as_ref()),
            _ => None,
        }
    }
    /// Genuine hosted original name policy, if independently retained.
    #[must_use]
    pub fn hosted_input(&self) -> Option<&VendorSourceNameInput> {
        match &self.origin {
            AvailabilityOrigin::Hosted { occurrence, .. } => Some(occurrence.name_input()),
            _ => None,
        }
    }
    /// Same original source and complete retained input; display changes confer
    /// no currency. The exact immutable Registry generation remains retained.
    #[must_use]
    pub fn matches_source_input(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        // naming.diagnostic.original-command-source-unavailability
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
        self.input == *input
            && self
                .original
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
            && self
                .input
                .context_registry()
                .command_source_unavailability(self.descriptor.command(), self.realm)
                .as_ref()
                == Some(&self.descriptor)
    }
    /// Original same-document publication geometry can withdraw nominal
    /// Registry advice. This does not establish that a declaration executes.
    pub(crate) fn has_source_declaration_shadow(
        &self,
        analysis: &AnalysisResult,
        enforce_order: bool,
    ) -> bool {
        let Some(lookup) = self.native_lookup() else {
            return false;
        };
        let before = |site: &tcl_names::command::CommandAllocationSite| {
            !enforce_order || site.offset < self.original_head().span().start()
        };
        let procedures = analysis
            .original_procedure_declarations()
            .filter(|row| before(row.declaration_site()))
            .map(|row| (row.name(), row.declaration_site().clone()));
        let classes = analysis
            .original_class_declarations()
            .filter(|row| before(row.declaration_site()))
            .map(|row| (row.name(), row.declaration_site().clone()));
        lookup
            .matching_publications(procedures.chain(classes))
            .is_some_and(|rows| !rows.is_empty())
    }

    /// Current analysis and original Realm retain the same immutable issuer.
    #[must_use]
    pub fn matches_analysis(&self, analysis: &AnalysisResult) -> bool {
        // naming.diagnostic.original-command-source-unavailability
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
        analysis.resolved_input.as_ref().is_some_and(|input| {
            self.matches_source_input(self.original_head().image(), input)
                && analysis.matches_original_source_image(
                    self.original_head().image(),
                    input.lexer_config(),
                )
                && analysis.retained_command_realm().is_some_and(|realm| {
                    realm
                        .retained_original_tokens_for_command(
                            self.original_head().image(),
                            self.input.lexer_config(),
                            self.original_head().span().start(),
                            &self.invocation,
                        )
                        .is_some_and(|tokens| {
                            tokens.facts.source_binding == self.invocation.facts.source_binding
                        })
                })
        })
    }
}

struct SourceAvailabilityTrace<'a>(&'a ir::CommandTokens);

impl SourceAvailabilityTrace<'_> {
    fn refused(&self, stage: &'static str) {
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_COMMAND_AVAILABILITY").is_some() {
            eprintln!(
                "COMMAND_AVAILABILITY offset={} stage={stage} passed=false",
                self.0.argv.first().map_or(0, |word| word.start())
            );
        }
    }

    fn matches_stamped_binding(
        &self,
        realm: &crate::realm::CommandBindingRealm,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        offset: u32,
        binding: &crate::command_binding::SourceInvocationBinding,
    ) -> Option<bool> {
        let expected = self.required(
            realm.retained_original_tokens_for_command(image, config, offset, self.0),
            "source.retained-tokens",
        )?;
        Some(expected.source_binding() == Some(binding))
    }

    fn required<T>(&self, value: Option<T>, stage: &'static str) -> Option<T> {
        if value.is_none() {
            self.refused(stage);
        }
        value
    }
}

/// Authenticate excluded metadata from a genuine original whole invocation.
/// A refused Native or hosted issuer cannot enter Logical compatibility.
#[must_use]
pub fn original_source_command_availability(
    source: &str,
    analysis: &AnalysisResult,
    tokens: &ir::CommandTokens,
) -> Option<OriginalSourceCommandAvailability> {
    let trace = SourceAvailabilityTrace(tokens);

    // naming.diagnostic.original-command-source-unavailability
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
    let input = trace.required(analysis.resolved_input.as_ref(), "source.resolved-input")?;
    let image = SourceImage::document(source);
    let config = input.lexer_config();
    trace.required(
        analysis
            .matches_original_source_image(&image, config)
            .then_some(()),
        "source.original-image",
    )?;
    let realm = trace.required(analysis.retained_command_realm(), "source.retained-realm")?;
    trace.required(
        realm.matches_resolved_analysis_input(input).then_some(()),
        "source.realm-input",
    )?;
    if tokens.synthetic.is_some() {
        trace.refused("source.synthetic-vector");
        return None;
    }
    let binding = trace.required(tokens.source_binding(), "source.original-binding")?;
    let offset = trace
        .required(tokens.argv.first(), "source.head-word")?
        .start();
    if !trace.matches_stamped_binding(realm, &image, config, offset, binding)? {
        trace.refused("source.realm-binding");
        return None;
    }
    let original = trace.required(
        super::original_native_compiler_words(&image, tokens.words(), offset, config),
        "source.original-words",
    )?;
    if original.iter().any(|word| word.group().expand) {
        trace.refused("source.expanded-vector");
        return None;
    }
    let first = trace.required(original.first(), "source.original-head")?;
    let context = input.context_registry();
    let invocation_realm = source_availability_realm(input, binding);
    let (descriptor, origin) = if input.has_hosted_source_name_context() {
        trace.required(
            hosted_unavailability(
                analysis,
                binding,
                tokens,
                &original,
                input,
                invocation_realm,
            ),
            "hosted.unavailability",
        )?
    } else if realm
        .source_bindings_ref()
        .original_logical_source_name_advice_input()
        == Some(input)
    {
        trace.required(
            (binding.logical_source_name_advice_input() == Some(input)).then_some(()),
            "logical.binding-input",
        )?;
        let bytes = trace.required(
            tcl_syntax::word_rules::original_static_word_ascii_presentation(first),
            "logical.static-head",
        )?;
        if bytes.contains(&0) {
            trace.refused("logical.head-nul");
            return None;
        }
        let written = trace.required(std::str::from_utf8(&bytes).ok(), "logical.head-encoding")?;
        let (descriptor, paths) = trace.required(
            binding.original_authored_unavailable_command(
                tokens,
                first,
                &context,
                invocation_realm,
                written,
            ),
            "logical.unavailability",
        )?;
        (descriptor, AvailabilityOrigin::Logical { paths })
    } else {
        let selected = trace.required(
            binding.original_native_unavailable_command(tokens, &context, invocation_realm),
            "native.unavailability",
        )?;
        (
            selected.descriptor,
            AvailabilityOrigin::Native {
                lookup: Box::new(selected.lookup),
                obligations: selected.obligations,
            },
        )
    };
    Some(OriginalSourceCommandAvailability {
        descriptor,
        original: Arc::from(original),
        input: input.clone(),
        origin,
        invocation: Arc::new(tokens.clone()),
        realm: invocation_realm,
    })
}

fn source_availability_realm(
    input: &ResolvedAnalysisInput,
    binding: &crate::command_binding::SourceInvocationBinding,
) -> tcl_dialect::model::InvocationRealm {
    // The appliance scans original rule source at load, including literal
    // handler bodies. Their retained execution bindings still describe TMM.
    if input.has_hosted_source_name_context()
        && input
            .context_registry()
            .context()
            .environment
            .core
            .is_some_and(|core| core.family == tcl_dialect::model::Family::F5Irules)
    {
        tcl_dialect::model::InvocationRealm::RuleLoader
    } else {
        binding.invocation_realm().unwrap_or_default()
    }
}

fn hosted_unavailability(
    analysis: &AnalysisResult,
    binding: &crate::command_binding::SourceInvocationBinding,
    tokens: &ir::CommandTokens,
    original: &[NativeWord],
    input: &ResolvedAnalysisInput,
    invocation_realm: tcl_dialect::model::InvocationRealm,
) -> Option<(CommandSourceUnavailability, AvailabilityOrigin)> {
    let first = original.first()?;
    let image = first.image();
    let config = input.lexer_config();
    let context = input.context_registry();
    let occurrence = analysis.original_vendor_source_name_in_source(image, config, first.span())?;
    if occurrence.original_words() != original
        || occurrence.name_input().policy() != input.vendor_source_policy()?
    {
        return None;
    }
    let head = occurrence.name_input();
    let written = std::str::from_utf8(
        head.literal_units(tcl_syntax::naming::VendorSourceNamePurpose::CommandHead)?,
    )
    .ok()?;
    let bound = binding.original_authored_unavailable_command(
        tokens,
        first,
        &context,
        invocation_realm,
        written,
    );
    let (descriptor, paths) = if let Some(bound) = bound {
        bound
    } else {
        let coordinate = head.root_command_coordinate()?;
        let rooted = std::str::from_utf8(coordinate.as_bytes()).ok()?;
        let command = tcl_syntax::naming::unroot_rooted_key(rooted)?;
        let descriptor = context.command_source_unavailability(command, invocation_realm)?;
        // A disabled literal can have a retained runtime point with no
        // callable slot. The loader policy applies through the independently
        // sealed rule source and its declaration barriers.
        if binding.has_original_lookup_snapshot()
            && (!matches!(
                descriptor.kind(),
                tcl_registry::model::CommandSourceUnavailabilityKind::RuleLoaderDisabled
                    | tcl_registry::model::CommandSourceUnavailabilityKind::RuleLoaderRefused
            ) || binding.proved_target().is_some_and(|target| {
                target.registry_identity().is_none_or(|identity| {
                    tcl_syntax::naming::unroot_rooted_key(identity).unwrap_or(identity) != command
                })
            }))
        {
            return None;
        }
        if let Some(body) = occurrence.body_origin() {
            body.matches_child(&context, original).then_some(())?;
        } else {
            let root = tcl_lexer::native_script_words_in(
                (*image).clone(),
                tcl_lexer::Span::new(0, u32::try_from(image.bytes().len()).ok()?),
                config,
            )
            .ok()?;
            if root.fatal_tail.is_some()
                || !root
                    .commands
                    .iter()
                    .any(|command| command.words == original)
            {
                return None;
            }
        }
        (descriptor, vec![vec![coordinate]])
    };
    let barriers = if let Some(body) = occurrence.body_origin() {
        super::vendor_source_barriers::capture_in_script_body(&context, head, &paths, body)?
    } else {
        super::vendor_source_barriers::capture(&context, head, &paths)?
    };
    Some((
        descriptor,
        AvailabilityOrigin::Hosted {
            occurrence: Box::new(occurrence.clone()),
            paths,
            barriers: Box::new(barriers),
        },
    ))
}

fn retained_report_tokens_eq(
    left: &ir::CommandTokens,
    right: &ir::CommandTokens,
    output: &crate::analyser::authenticated_report::ReportOutputCorrespondence<'_>,
) -> Option<()> {
    macro_rules! same_fields {
        ($($field:ident),+ $(,)?) => {
            let ir::CommandTokens { facts: _, $($field: _),+ } = left;
            $(if left.$field != right.$field { return None; })+
        };
    }
    macro_rules! same_facts {
        ($($field:ident),+ $(,)?) => {
            let crate::command_binding::ir_facts::InvocationBinding {
                source_binding: _,
                nested_bindings: _,
                $($field: _),+
            } = &left.facts;
            $(if left.facts.$field != right.facts.$field { return None; })+
        };
    }
    same_fields!(
        argv,
        argv_texts,
        word_exprs,
        argv_kinds,
        single_token_word,
        all_tokens,
        expand_word,
        synthetic,
        source_bpf_command,
    );
    same_facts!(evaluated_body, variable_accesses, hosted_taint_context);
    left.source_binding()?
        .authenticated_availability_report_eq(right.source_binding()?, output)?;
    if left.nested_bindings().len() != right.nested_bindings().len() {
        return None;
    }
    for ((left_offset, left), (right_offset, right)) in left
        .nested_bindings()
        .iter()
        .zip(right.nested_bindings().iter())
    {
        if left_offset != right_offset {
            return None;
        }
        left.authenticated_availability_report_eq(right, output)?;
    }
    Some(())
}
