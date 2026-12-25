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

//! Conditional source taint metadata, independent of handler/effect receipts.

use crate::command_binding::ir_facts::CommandTokensBinding;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

/// Original operands selected at one SSA operation, without a read or value proof.
pub struct OriginalSourceTaintReadOperands {
    point_tokens: Arc<crate::command_binding::ir::CommandTokens>,
    actual_tokens: Arc<crate::command_binding::ir::CommandTokens>,
    original: Vec<tcl_lexer::NativeWord>,
    config: LexerConfig,
    reads: Option<Vec<(String, tcl_source::words::SourceSite)>>,
    script_layout: Option<OriginalTaintScriptLayout>,
}

/// Conditional script roles selected at an actual original compiler lookup.
/// These roles constrain this source sink candidate only; no handler, Normal
/// completion, value mitigation or closure of other targets is issued.
struct OriginalTaintScriptLayout {
    command: String,
    effective: super::EffectiveCommandWords,
    arguments: Vec<usize>,
}

/// Read projection refuses foreign words separately from unknown syntax.
pub enum OriginalSourceReadSites<'a> {
    Unowned,
    Unknown,
    Known(Vec<(&'a str, &'a tcl_source::words::SourceSite)>),
}

impl OriginalSourceTaintReadOperands {
    /// Whether `point`, a point's source tokens, are the tokens this read
    /// projection was joined at.
    #[must_use]
    pub fn matches_source_point(
        &self,
        point: Option<&crate::command_binding::ir::CommandTokens>,
    ) -> bool {
        point == Some(self.point_tokens.as_ref())
    }

    /// Lexical occurrences from the exact original argv and its actual
    /// substitution grammar. This grants no reached read, cell or contents.
    #[must_use]
    pub fn read_sites<'a>(
        &'a self,
        word: &tcl_source::words::WordExpr,
        name: &str,
    ) -> OriginalSourceReadSites<'a> {
        if !self.owns_word(word) {
            return OriginalSourceReadSites::Unowned;
        }
        let Some(reads) = &self.reads else {
            return OriginalSourceReadSites::Unknown;
        };
        let span = word.written_span();
        OriginalSourceReadSites::Known(
            reads
                .iter()
                .filter_map(|(spelling, source)| {
                    let root = tcl_syntax::naming::variable_reference_root_bytes(
                        spelling.as_bytes(),
                        self.config,
                    )
                    .ok()??;
                    (source.span.start() >= span.start()
                        && source.span.end() <= span.end()
                        && root == name.as_bytes())
                    .then_some((spelling.as_str(), source))
                })
                .collect(),
        )
    }

    #[must_use]
    pub fn script_arguments(
        &self,
        command: &str,
        effective: &super::EffectiveCommandWords,
    ) -> Option<&[usize]> {
        let layout = self.script_layout.as_ref()?;
        (layout.command == command && &layout.effective == effective)
            .then_some(layout.arguments.as_slice())
    }

    pub(crate) fn owns_word(&self, word: &tcl_source::words::WordExpr) -> bool {
        self.actual_tokens
            .words()
            .iter()
            .zip(&self.original)
            .skip(1)
            .any(|(actual, original)| actual == word && original.span() == word.written_span())
    }
}

/// Keep variable reference sites from the original argv's lexical owner,
/// including references inside real command substitutions. The complete
/// checked child inventory never opens a braced body or a compatibility string.
fn original_source_read_sites(
    tokens: &crate::command_binding::ir::CommandTokens,
    original: &[tcl_lexer::NativeWord],
    config: LexerConfig,
) -> Option<Vec<(String, tcl_source::words::SourceSite)>> {
    let children = crate::word_subst::checked_argument_lifted_calls(tokens, config)?;
    let image = original.first()?.image();
    let mut reads = Vec::new();
    for word in original {
        append_original_word_read_sites(word, &mut reads)?;
    }
    for child in children {
        let child = child.tokens?;
        let words = super::original_native_compiler_words(
            image,
            child.words(),
            child.words().first()?.source().span.start(),
            config.nested(),
        )?;
        for word in &words {
            append_original_word_read_sites(word, &mut reads)?;
        }
    }
    Some(reads)
}

fn append_original_word_read_sites(
    word: &tcl_lexer::NativeWord,
    reads: &mut Vec<(String, tcl_source::words::SourceSite)>,
) -> Option<()> {
    use tcl_lexer::ExecutablePart;
    let arena = word.executable_parts();
    for part in arena.all_parts() {
        match part.part {
            ExecutablePart::Variable { .. } => {
                let spelling = std::str::from_utf8(arena.bytes(part.span)?)
                    .ok()?
                    .to_owned();
                let site = tcl_source::words::SourceSite::source(arena.source_span(part)?);
                reads.push((spelling, site));
            }
            ExecutablePart::Expression { .. } | ExecutablePart::ParseError(_) => return None,
            ExecutablePart::Command { .. } | ExecutablePart::Text(_) => {}
        }
    }
    Some(())
}

fn original_taint_script_layout(
    registry: FactView<'_>,
    metadata: super::InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<OriginalTaintScriptLayout> {
    let input = metadata.source_analysis_input()?;
    if input.has_logical_source_name_context() || input.has_hosted_source_name_context() {
        return None;
    }
    let binding = tokens.source_binding()?;
    let (invocation, realm) = if let Some(lookup) =
        binding.original_compilation_lookup_advice(tokens)
    {
        if lookup.has_unclosed_source_coverage() {
            return None;
        }
        (
            super::resolve_original_source_layout(registry, Some(metadata), tokens, &lookup)?,
            lookup.realm(),
        )
    } else {
        let conditional = super::source_taint_arguments::original_direct_source_taint_arguments(
            registry, metadata, tokens,
        )?;
        (conditional.parent, conditional.realm)
    };
    let arguments = selected_taint_script_arguments(&invocation, registry, metadata, realm)?;
    Some(OriginalTaintScriptLayout {
        command: invocation.facts.canonical_command,
        effective: invocation.effective,
        arguments,
    })
}

fn selected_taint_script_arguments(
    invocation: &super::ResolvedStatementInvocation,
    registry: FactView<'_>,
    metadata: super::InvocationMetadataContext<'_>,
    realm: tcl_dialect::model::InvocationRealm,
) -> Option<Vec<usize>> {
    invocation.with_metadata_schema(registry, metadata, realm, |schema| {
        let scripts = schema.authored_source_plain_script_arguments()?;
        if scripts.is_empty() {
            return None;
        }
        if schema
            .semantics
            .traits
            .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
        {
            let first = *scripts.iter().min()?;
            Some((first..schema.words.arguments().exact_argv_len()?).collect())
        } else {
            Some(scripts)
        }
    })
}

/// Script-role coordinates for the exact independently proved invocation.
/// Missing/foreign metadata, effective vectors or selected dispatch refuse.
#[must_use]
pub fn actual_taint_script_arguments(
    registry: FactView<'_>,
    metadata: super::InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
    command: &str,
    effective: &super::EffectiveCommandWords,
) -> Option<Vec<usize>> {
    let invocation =
        super::resolved_tokens_invocation_with_metadata_context(registry, Some(metadata), tokens)?;
    if invocation.facts.canonical_command != command || &invocation.effective != effective {
        return None;
    }
    let realm = tokens.source_binding()?.invocation_realm()?;
    selected_taint_script_arguments(&invocation, registry, metadata, realm)
}

/// A literal command word retained by an actual native List instruction.
/// Runtime handler and value completion remain independent. A possible source
/// schema cannot supply this negative code-injection proof.
#[must_use]
pub fn original_compiled_list_head(
    registry: FactView<'_>,
    metadata: super::InvocationMetadataContext<'_>,
    parent: &crate::command_binding::ir::CommandTokens,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<String> {
    use tcl_registry::native_instruction_plan::NativeInstructionPlan;
    let input = metadata.source_analysis_input()?;
    if input.has_logical_source_name_context()
        || input.has_hosted_source_name_context()
        || !metadata.matches_registry(registry)
    {
        return None;
    }
    let parent_syntax = parent
        .source_binding()?
        .original_compiler_argument_syntax(parent, input, registry)?;
    let binding = tokens.source_binding()?;
    let syntax = binding.original_compiler_argument_syntax(tokens, input, registry)?;
    let preparation = binding.original_structured_compilation(tokens)?;
    if !Arc::ptr_eq(
        &parent_syntax.site().source,
        &preparation.compilation_site().source,
    ) || !syntax.same_analysis(&parent_syntax)
        || syntax.site() != preparation.compilation_site()
        || syntax.realm() != parent_syntax.realm()
    {
        return None;
    }
    let inline = binding.admitted_inline_invocation()?;
    // This is unanimous compiler admission, not runtime Must reachability.
    // Conflicting joins withdraw the original admission/word/recipe owner.
    let tcl_registry::native_compilation::NativeCompilationSelection::Inline { operation, .. } =
        binding.native_compilation_admission_selection()
    else {
        return None;
    };
    if binding.native_inline_rejection != crate::command_binding::NativeInlineRejection::None
        || inline.operation != operation
        || inline.compilation_site != *preparation.compilation_site()
        || inline.target != preparation.dependency().target
        || inline.guard != preparation.dependency().guard
        || inline.compiler_prerequisite != preparation.dependency().compiler_prerequisite
        || !inline.lookup_dependencies.is_empty()
        || !matches!(preparation.recipe(), NativeInstructionPlan::List(_))
        || !preparation.dependency().target.prepended.is_empty()
        || tokens
            .words()
            .iter()
            .any(|word| matches!(word, tcl_source::words::WordExpr::Expand { .. }))
    {
        return None;
    }
    let original = super::original_native_compiler_words(
        syntax.image(),
        syntax.words(),
        syntax.site().offset,
        syntax.config(),
    )?;
    let head = tcl_syntax::word_rules::original_static_word_unicode_value(original.get(1)?)?;
    let head = String::from_utf8(head).ok()?;
    (!head.contains('\0') && registry.get(&head).is_some()).then_some(head)
}

/// Join the current operation's own argv or an authentic lexical child to its
/// original input. Same-offset words from another analysis cannot donate reads.
#[must_use]
pub fn original_source_taint_read_operands(
    registry: FactView<'_>,
    context: super::InvocationMetadataContext<'_>,
    point: Option<&crate::command_binding::ir::CommandTokens>,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<OriginalSourceTaintReadOperands> {
    let parent = point?;
    // A proved wrapper's argument boundary reads as its own invocation; the
    // retained marker keeps the argument-evaluation word owner.
    let wrapper_arguments = parent
        .evaluated_arguments_invocation()
        .is_some_and(|wrapper| wrapper == *tokens);
    let actual = if parent == tokens || wrapper_arguments {
        parent.clone()
    } else {
        let parent_binding = parent.source_binding()?;
        let input = context.source_analysis_input()?;
        let mut children = if parent_binding
            .original_argument_metadata_for_input(parent, input, registry)
            .is_some()
        {
            crate::word_subst::checked_original_argument_lifted_calls(parent, registry, context)?
        } else {
            let syntax = parent_binding.original_source_argument_syntax(parent, input, registry)?;
            crate::word_subst::checked_argument_lifted_calls(parent, syntax.config())?
        };
        let index = children
            .iter()
            .position(|child| child.tokens.as_ref() == Some(tokens))?;
        children.swap_remove(index).tokens?
    };
    let input = context.source_analysis_input()?;
    context.matches_registry(registry).then_some(())?;
    let binding = actual.source_binding()?;
    let (config, original) = if binding
        .original_argument_metadata_for_input(&actual, input, registry)
        .is_some()
    {
        let config = binding.original_argument_lexer_config(&actual)?;
        let image = binding.original_argument_source_image(&actual)?;
        let original = super::original_native_compiler_words(
            image,
            actual.words(),
            actual.argv.first()?.start(),
            config,
        )?;
        (config, original)
    } else if let Some(syntax) = binding.original_source_argument_syntax(&actual, input, registry) {
        let original = super::original_native_compiler_words(
            syntax.image(),
            syntax.words(),
            syntax.offset(),
            syntax.config(),
        )?;
        (syntax.config(), original)
    } else {
        let syntax = binding.original_compiler_argument_syntax(&actual, input, registry)?;
        syntax.metadata().matches_registry(registry).then_some(())?;
        let original = super::original_native_compiler_words(
            syntax.image(),
            syntax.words(),
            syntax.site().offset,
            syntax.config(),
        )?;
        (syntax.config(), original)
    };
    let reads = original_source_read_sites(&actual, &original, config);
    let script_layout = original_taint_script_layout(registry, context, &actual);
    let actual_tokens = Arc::new(actual);
    let point_tokens = if actual_tokens.as_ref() == parent {
        Arc::clone(&actual_tokens)
    } else {
        Arc::new(parent.clone())
    };
    Some(OriginalSourceTaintReadOperands {
        point_tokens,
        actual_tokens,
        original,
        config,
        reads,
        script_layout,
    })
}

/// Read operands for one command nested in a retained conditional expression.
/// This is a distinct source phase from argv-child lifting: it requires the
/// original expression evaluation owner and exact command node in that tree.
#[must_use]
pub fn original_expression_taint_read_operands(
    registry: FactView<'_>,
    context: super::InvocationMetadataContext<'_>,
    parent_tokens: &crate::command_binding::ir::CommandTokens,
    nested: &crate::command_binding::ir::CommandTokens,
    evaluation: &crate::command_binding::SourceConditionalExpressionEvaluation,
    spelling: &str,
    span: tcl_lexer::Span,
) -> Option<OriginalSourceTaintReadOperands> {
    if !evaluation.semantic_lookup_closed()
        || !context.matches_registry(registry)
        || span.end().checked_sub(span.start())? as usize != spelling.len()
    {
        return None;
    }
    let input = context.source_analysis_input()?;
    let source = evaluation.source();
    let relative_start = span.start().checked_sub(source.base())?;
    let relative_end = span.end().checked_sub(source.base())?;
    if !expression_contains_command(evaluation.tree(), relative_start, relative_end, spelling) {
        return None;
    }
    let image = source.origin.source_image();
    if image
        .bytes()
        .get(span.start() as usize..span.end() as usize)
        != Some(spelling.as_bytes())
    {
        return None;
    }
    let parent = parent_tokens.source_binding()?;
    let parent_site = parent.invocation_site()?;
    parent.original_argument_metadata_for_input(parent_tokens, input, registry)?;
    if !std::sync::Arc::ptr_eq(&parent_site.source, &source.origin)
        || parent.conditional_expression_evaluation(registry, parent_tokens)? != *evaluation
    {
        return None;
    }
    let binding = nested.source_binding()?;
    let site = binding.invocation_site()?;
    if !std::sync::Arc::ptr_eq(&site.source, &source.origin)
        || site.offset < span.start()
        || site.offset >= span.end()
        || binding.invocation_realm()
            != Some(tcl_dialect::model::InvocationRealm::InterpreterRuntime)
    {
        return None;
    }
    let config = parent.original_argument_lexer_config(parent_tokens)?;
    let nested_config = config.nested();
    let original = super::original_native_compiler_words(
        image,
        nested.words(),
        nested.argv.first()?.start(),
        nested_config,
    )?;
    Some(OriginalSourceTaintReadOperands {
        reads: original_source_read_sites(nested, &original, nested_config),
        script_layout: original_taint_script_layout(registry, context, nested),
        point_tokens: Arc::new(parent_tokens.clone()),
        actual_tokens: Arc::new(nested.clone()),
        original,
        config: nested_config,
    })
}

fn expression_contains_command(
    node: &tcl_expr::ast::ExprNode,
    start: u32,
    end: u32,
    spelling: &str,
) -> bool {
    use tcl_expr::ast::ExprNode;
    match node {
        ExprNode::Command {
            text,
            start: node_start,
            end: node_end,
        } => text == spelling && *node_start == start && *node_end == end,
        ExprNode::Binary { left, right, .. } => {
            expression_contains_command(left, start, end, spelling)
                || expression_contains_command(right, start, end, spelling)
        }
        ExprNode::Unary { operand, .. } => {
            expression_contains_command(operand, start, end, spelling)
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            expression_contains_command(condition, start, end, spelling)
                || expression_contains_command(true_branch, start, end, spelling)
                || expression_contains_command(false_branch, start, end, spelling)
        }
        ExprNode::Call { args, .. } => args
            .iter()
            .any(|arg| expression_contains_command(arg, start, end, spelling)),
        ExprNode::Literal { .. }
        | ExprNode::String { .. }
        | ExprNode::CompiledWord { .. }
        | ExprNode::Var { .. }
        | ExprNode::Raw { .. } => false,
    }
}

/// Actual lowering source/context for conditional hosted advice.
/// No constructor accepts a profile label or reconstructed native name.
#[derive(Debug, Clone)]
pub struct HostedSourceTaintContext {
    image: SourceImage,
    config: LexerConfig,
    context: Arc<ContextRegistry>,
    source_structure_input: Option<tcl_model::input::ResolvedAnalysisInput>,
}
impl PartialEq for HostedSourceTaintContext {
    fn eq(&self, other: &Self) -> bool {
        self.source_structure_input == other.source_structure_input
            && self.image == other.image
            && self.config == other.config
            && self.context.context() == other.context.context()
            && self.context.commands().facts().snapshot().semantic_key()
                == other.context.commands().facts().snapshot().semantic_key()
    }
}
impl Eq for HostedSourceTaintContext {}
impl Hash for HostedSourceTaintContext {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.source_structure_input.hash(state);
        self.image.hash(state);
        self.config.hash(state);
        // Structural equality remains authoritative; equivalent version
        // spellings can deliberately share these stable coordinate hashes.
        self.context.context().environment.id.hash(state);
        for floor in self.context.context().floors.entries() {
            floor.axis.hash(state);
        }
        self.context
            .commands()
            .facts()
            .snapshot()
            .semantic_key()
            .hash(state);
    }
}
#[cfg(debug_assertions)]
fn trace_hosted_source(tokens: &crate::command_binding::ir::CommandTokens, stage: &str) {
    if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_HOSTED_TAINT").is_some() {
        let site = tokens
            .words()
            .first()
            .map(|word| word.source().span.start());
        eprintln!(
            "HOSTED_TAINT_SOURCE site={site:?} stage={stage} words={} binding={} context={}",
            tokens.words().len(),
            tokens.facts.source_binding.is_some(),
            tokens.facts.hosted_taint_context.is_some()
        );
    }
}

#[cfg(not(debug_assertions))]
fn trace_hosted_source(_: &crate::command_binding::ir::CommandTokens, _: &str) {}

impl HostedSourceTaintContext {
    #[must_use]
    pub fn from_lowering(
        image: SourceImage,
        config: LexerConfig,
        context: Arc<ContextRegistry>,
    ) -> Option<Self> {
        let hosted =
            tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
                &context.context().environment.id,
            )?;
        tcl_syntax::naming::VendorSourceNamePolicy::authored(hosted)?;
        Some(Self {
            image,
            config,
            context,
            source_structure_input: None,
        })
    }
    /// Source grammar additionally retains the complete input that issued it.
    #[must_use]
    pub fn retain_source_structure_input(
        mut self,
        input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    ) -> Self {
        self.source_structure_input = input
            .filter(|input| {
                input.has_hosted_source_name_context()
                    && input.lexer_config() == self.config
                    && Arc::ptr_eq(&input.context_registry(), &self.context)
                    && input.vendor_source_policy().is_none_or(|policy| {
                        tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
                            &self.context.context().environment.id,
                        ).and_then(tcl_syntax::naming::VendorSourceNamePolicy::authored) == Some(policy)
                    })
            })
            .cloned();
        self
    }

    fn original_catalogue_metadata(
        &self,
        registry: FactView<'_>,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> Option<super::OriginalConditionalVendorRegistryMetadata> {
        trace_hosted_source(tokens, "issuer-enter");
        if tokens.synthetic.is_some()
            || self.context.commands().facts().snapshot().semantic_key()
                != registry.snapshot().semantic_key()
        {
            trace_hosted_source(tokens, "synthetic-or-registry-mismatch");
            return None;
        }
        if let Some(binding) = tokens.source_binding()
            && binding.original_lexer_config_for_tokens(tokens) != Some(self.config)
        {
            trace_hosted_source(tokens, "binding-vector-config-mismatch");
            return None;
        }
        let offset = tokens.words().first()?.source().span.start();
        let original =
            super::original_native_compiler_words(&self.image, tokens.words(), offset, self.config)
                .or_else(|| {
                    trace_hosted_source(tokens, "original-vector-unavailable");
                    None
                })?;
        let hosted =
            tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
                &self.context.context().environment.id,
            )?;
        let policy = tcl_syntax::naming::VendorSourceNamePolicy::authored(hosted)?;
        let head = crate::signature_scan::vendor_name::VendorSourceNameInput::from_original_word(
            original.first()?,
            policy,
        );
        let metadata = super::original_conditional_vendor_registry_metadata(
            &self.context,
            tokens,
            &head,
            &original,
        )
        .or_else(|| {
            trace_hosted_source(tokens, "guarded-catalogue-unavailable");
            None
        })?;
        if !metadata.matches_source(&self.image, self.config)
            || !metadata.matches_registry(registry)
        {
            trace_hosted_source(tokens, "metadata-owner-mismatch");
            return None;
        }
        Some(metadata)
    }

    fn invocation(
        &self,
        registry: FactView<'_>,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> Option<HostedSourceTaintInvocation> {
        let metadata = self.original_catalogue_metadata(registry, tokens)?;
        let original = metadata.shape().original_words();
        let shape = metadata.shape().clone();
        if original.iter().any(|word| word.group().expand) {
            return None;
        }
        let effective =
            super::compose_effective_words(tokens, shape.command(), &[]).or_else(|| {
                trace_hosted_source(tokens, "effective-vector-unavailable");
                None
            })?;
        trace_hosted_source(tokens, "issuer-selected");
        Some(HostedSourceTaintInvocation {
            metadata,
            effective,
        })
    }
}

/// Possible authored source/sink at unchanged words in the actual host context.
/// Unknown runtime targets, effects, mutations, barriers and Normal stay intact.
pub struct HostedSourceTaintInvocation {
    pub metadata: super::OriginalConditionalVendorRegistryMetadata,
    pub effective: super::EffectiveCommandWords,
}
#[must_use]
pub fn original_hosted_source_registry_metadata(
    registry: FactView<'_>,
    context: super::InvocationMetadataContext<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<super::OriginalConditionalVendorRegistryMetadata> {
    let input = context.source_analysis_input()?;
    input.has_hosted_source_name_context().then_some(())?;
    let owner = tokens.facts.hosted_taint_context.as_ref()?;
    if owner.source_structure_input.as_ref() != Some(input)
        || owner.context.context() != input.borrowed_context_registry().context()
        || owner.config != input.lexer_config()
        || !context.matches_registry(registry)
    {
        return None;
    }
    owner.original_catalogue_metadata(registry, tokens)
}

#[must_use]
pub fn hosted_source_taint_invocation(
    registry: FactView<'_>,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<HostedSourceTaintInvocation> {
    let context = tokens.facts.hosted_taint_context.as_ref().or_else(|| {
        trace_hosted_source(tokens, "lowering-context-unavailable");
        None
    })?;
    context.invocation(registry, tokens)
}

/// Conditional Native source warning metadata under a current issued body.
/// Lookup uncertainty and unsupported alternatives remain independent.
pub struct NativeSourceTaintInvocation {
    pub words: super::source_structure::OriginalRegistryWords,
    pub effective: super::EffectiveCommandWords,
}

#[must_use]
pub fn native_source_taint_invocation(
    registry: FactView<'_>,
    context: super::InvocationMetadataContext<'_>,
    module: &crate::command_binding::ir::Module,
    body: crate::command_binding::ir::ProcedureId,
    tokens: &crate::command_binding::ir::CommandTokens,
) -> Option<NativeSourceTaintInvocation> {
    let input = module.source_metadata_input.as_ref()?;
    let supplied = context.source_analysis_input()?;
    if input.has_logical_source_name_context()
        || input.has_hosted_source_name_context()
        || (supplied != input && supplied != &input.for_nested_source())
        || !context.matches_registry(registry)
        || !module
            .facts
            .retained_source_bindings
            .as_ref()?
            .matches_module(module, registry)
    {
        return None;
    }
    let binding = tokens.source_binding()?;
    if !binding.original_native_source_owner_for_body(tokens, module, body, registry) {
        return None;
    }
    let words = binding.original_native_source_words(tokens, input, registry)?;
    if words.origins().len() != tokens.words().len()
        || words
            .origins()
            .iter()
            .enumerate()
            .any(|(ordinal, origin)| *origin != super::InvocationWordOrigin::Written(ordinal))
        || tokens
            .words()
            .iter()
            .any(|word| matches!(word, tcl_source::words::WordExpr::Expand { .. }))
    {
        return None;
    }
    words.with_source_schema(input.borrowed_context_registry(), |schema| {
        (schema.facts().arity_accepts_frozen_arguments() == Some(true)
            && schema.facts().canonical_command == words.command())
        .then_some(())
    })??;
    let effective = super::compose_original_effective_words(tokens, words.command(), &[])?;
    Some(NativeSourceTaintInvocation { words, effective })
}

/// Literal first list element under a closed original Direct pre-argv world.
/// This is a source result-shape property, never a Native instruction or OK.
#[must_use]
pub fn original_conditional_list_result_head(
    registry: FactView<'_>,
    metadata: super::InvocationMetadataContext<'_>,
    parent: &crate::command_binding::ir::CommandTokens,
    child: &crate::command_binding::ir::CommandTokens,
) -> Option<String> {
    let selected = super::source_taint_arguments::original_direct_source_taint_arguments(
        registry, metadata, parent,
    )?;
    (selected.child == *child).then_some(())?;
    selected.literal_list_head
}
