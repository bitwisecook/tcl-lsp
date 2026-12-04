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

//! Original source variable symbol geometry, independently of live cells.

use super::scope::SignatureSourceNameInput;
use tcl_core_types::{ByteNamespacePath, NameBytes};
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_syntax::naming::{NamePolicyProtocol, NativeNameProtocol, NativeVariableRootGeometry};

/// The root geometry a variable input form selects in `namespace`.
#[must_use]
pub fn variable_input_root_geometry(
    protocol: NativeNameProtocol,
    form: tcl_syntax::naming::NativeVariableInputForm<'_>,
    namespace: &SignatureNamespaceScope,
) -> Option<NativeVariableRootGeometry> {
    let selected = match form {
        tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
            protocol.combined_variable_input(bytes)
        }
        tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
            protocol.separate_variable_input(root, element)
        }
    };
    Some(protocol.variable_root_geometry(namespace.context()?, selected.root().selected()))
}

/// What a replacement spelling must prove before it is offered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RenameSelection {
    /// The spelling alone selects the renamed cell.
    Proved,
    /// A TIP 278 fallback cell's spelling, accepted only after re-analysis.
    GlobalFallbackCandidate,
}

/// Namespace variable identity for source navigation. This is naming geometry;
/// it supplies no namespace incarnation, alias/lifetime, current read, object
/// representation, source completion or native compilation capability.
#[derive(Debug, Clone)]
pub struct SignatureSourceVariableSymbol {
    slot: SignatureSourceVariableSlot,
    policy: NamePolicyProtocol,
    rename_prefix: Option<NameBytes>,
}

impl PartialEq for SignatureSourceVariableSymbol {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.policy == other.policy
    }
}
impl Eq for SignatureSourceVariableSymbol {}
impl std::hash::Hash for SignatureSourceVariableSymbol {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.slot, state);
        std::hash::Hash::hash(&self.policy, state);
    }
}

/// Purpose-selected native table geometry. Jim keys are root-flat variables,
/// independently of command qualification and rendered rooted names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SignatureSourceVariableSlot {
    /// C variable namespace components and the selected simple root key.
    C {
        /// Constructed native namespace components, never split from display.
        namespace: ByteNamespacePath,
        /// Exact selected variable root key, independently of an array index.
        simple: NameBytes,
    },
    /// Jim's exact global variable table key, without a fabricated root marker.
    Jim(NameBytes),
    /// Original procedure/method declaration frame and its exact local key.
    Local {
        /// Sealed original body identity, never a rendered procedure name.
        frame: crate::command_binding::SourceOriginalVariableFrame,
        /// Selected original local root key, independently of element indices.
        simple: NameBytes,
    },
}

/// The source scope owns whether an unqualified operand names namespace
/// storage. Qualified references in procedure frames cannot donate that fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalVariableSymbolPurpose {
    NamespaceStorage,
    QualifiedOnly,
}

/// Independently selected original variable receiver purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalVariableSymbolReceiver {
    /// Authentic lexical root; its separate-index flag remains independent.
    LexicalRoot,
    /// Actual Registry-selected argv receiver form.
    Operand(tcl_registry::resolved_invocation::VariableReceiverOperandForm),
    /// Namespace/global alias target in its independently selected namespace.
    NamespaceAlias,
    /// Namespace variable setter without a local link at the true global frame.
    NamespaceVariableWithoutLink,
    /// Name child of an independently retained original formal topology.
    FormalDeclaration,
}

impl OriginalVariableSymbolReceiver {
    /// Original root geometry selected by this source receiver. A lexical
    /// root, argv trace subject and namespace setter keep distinct purposes.
    #[must_use]
    pub fn input_form(
        self,
        input: &SignatureSourceNameInput,
    ) -> Option<tcl_syntax::naming::NativeVariableInputForm<'_>> {
        use tcl_syntax::naming::NativeVariableInputForm;
        let protocol = input.policy().recipe();
        match self {
            Self::LexicalRoot => {
                let SignatureSourceNameInput::OriginalVariableRoot(root) = input else {
                    return None;
                };
                Some(if root.is_separate_array_root() {
                    NativeVariableInputForm::Separate {
                        root: input.bytes(),
                        element: None,
                    }
                } else {
                    NativeVariableInputForm::Combined(input.bytes())
                })
            }
            Self::Operand(form) => {
                match input {
                    SignatureSourceNameInput::OriginalWord(_)
                    | SignatureSourceNameInput::OriginalValue(_) => {}
                    SignatureSourceNameInput::OriginalVariableRoot(_)
                    | SignatureSourceNameInput::OriginalLogicalListField(_) => return None,
                }
                form.input_form(protocol, input.bytes())
            }
            Self::NamespaceAlias | Self::NamespaceVariableWithoutLink => {
                match input {
                    SignatureSourceNameInput::OriginalWord(_)
                    | SignatureSourceNameInput::OriginalValue(_) => {}
                    SignatureSourceNameInput::OriginalVariableRoot(_)
                    | SignatureSourceNameInput::OriginalLogicalListField(_) => return None,
                }
                let bytes = if self == Self::NamespaceVariableWithoutLink && protocol.is_jim084() {
                    protocol.namespace_tail_bytes(input.bytes())
                } else {
                    input.bytes()
                };
                Some(NativeVariableInputForm::Combined(bytes))
            }
            Self::FormalDeclaration => None,
        }
    }
    fn written_input_form(
        self,
        input: &SignatureSourceNameInput,
    ) -> Option<tcl_syntax::naming::NativeVariableInputForm<'_>> {
        if self == Self::NamespaceVariableWithoutLink {
            let (SignatureSourceNameInput::OriginalWord(_)
            | SignatureSourceNameInput::OriginalValue(_)) = input
            else {
                return None;
            };
            // The namespace setter selects a tail for its target, while the
            // independent written operand retains its qualifier for an edit.
            Some(tcl_syntax::naming::NativeVariableInputForm::Combined(
                input.bytes(),
            ))
        } else {
            self.input_form(input)
        }
    }
}

/// Conditional Registry-selected source write-name card. The retained input
/// and receiver form describe a possible original handler; they do not prove
/// a store, a selected cell, alias relationship or editable reference set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalVariableWriteAdvice {
    span: tcl_lexer::Span,
    input: SignatureSourceNameInput,
    form: tcl_registry::resolved_invocation::VariableReceiverOperandForm,
    frame: Option<crate::command_binding::SourceOriginalVariableFrame>,
    namespace: Option<SignatureNamespaceScope>,
    conditional_metadata: Option<crate::registry_invocation::OriginalConditionalRegistryMetadata>,
    registry: tcl_registry::RegistrySemanticKey,
    context: tcl_registry::model::ResolvedContext,
}

impl OriginalVariableWriteAdvice {
    #[must_use]
    pub fn new(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        form: tcl_registry::resolved_invocation::VariableReceiverOperandForm,
        frame: Option<crate::command_binding::SourceOriginalVariableFrame>,
        namespace: Option<SignatureNamespaceScope>,
        conditional_metadata: Option<
            crate::registry_invocation::OriginalConditionalRegistryMetadata,
        >,
        context: &tcl_registry::model::ContextRegistry,
    ) -> Self {
        Self {
            span,
            input,
            form,
            frame,
            namespace,
            conditional_metadata,
            registry: context.commands().facts().snapshot().semantic_key(),
            context: context.context().clone(),
        }
    }

    /// Same immutable source availability and command-store semantics.
    /// This establishes card currency, never a selected cell or successful write.
    #[must_use]
    pub fn matches_context(&self, context: &tcl_registry::model::ContextRegistry) -> bool {
        self.registry == context.commands().facts().snapshot().semantic_key()
            && self.context == *context.context()
    }

    /// Original written receiver extent in the consumer source.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.span
    }
    /// Exact independently retained name producer; no display-name bridge.
    #[must_use]
    pub const fn original_name_input(&self) -> &SignatureSourceNameInput {
        &self.input
    }
    /// Naming form of the conditional Registry handler, without guest Normal.
    #[must_use]
    pub const fn receiver_form(
        &self,
    ) -> tcl_registry::resolved_invocation::VariableReceiverOperandForm {
        self.form
    }
    /// Authentic lexical frame when its body recipe is available.
    #[must_use]
    pub fn original_frame(&self) -> Option<&crate::command_binding::SourceOriginalVariableFrame> {
        self.frame.as_ref()
    }
    /// Full conditional Registry source schema and unresolved applicability.
    /// This retains the actual analysis context without selecting a handler,
    /// cell, successful store or editable reference set.
    #[must_use]
    pub const fn conditional_metadata(
        &self,
    ) -> Option<&crate::registry_invocation::OriginalConditionalRegistryMetadata> {
        self.conditional_metadata.as_ref()
    }
    /// Independently retained lexical namespace; not the selected variable cell.
    #[must_use]
    pub fn original_namespace(&self) -> Option<&SignatureNamespaceScope> {
        self.namespace.as_ref()
    }
}

impl SignatureSourceVariableSymbol {
    pub(crate) fn from_original_input(
        input: &SignatureSourceNameInput,
        namespace: &SignatureNamespaceScope,
        purpose: OriginalVariableSymbolPurpose,
        receiver: OriginalVariableSymbolReceiver,
    ) -> Option<Self> {
        let policy = input.policy();
        if !matches!(
            (namespace, policy.recipe()),
            (SignatureNamespaceScope::C(_), NativeNameProtocol::C(_))
                | (SignatureNamespaceScope::Jim(_), NativeNameProtocol::Jim084)
        ) {
            return None;
        }
        let protocol = policy.recipe();
        let selected = match receiver.input_form(input)? {
            tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
                protocol.combined_variable_input(bytes)
            }
            tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
                protocol.separate_variable_input(root, element)
            }
        };
        let slot = match protocol
            .variable_root_geometry(namespace.context()?, selected.root().selected())
        {
            NativeVariableRootGeometry::CNamespace { namespace, simple } => {
                SignatureSourceVariableSlot::C { namespace, simple }
            }
            NativeVariableRootGeometry::JimAbsolute(key) => SignatureSourceVariableSlot::Jim(key),
            NativeVariableRootGeometry::Local(simple) => {
                if purpose != OriginalVariableSymbolPurpose::NamespaceStorage {
                    return None;
                }
                match namespace {
                    SignatureNamespaceScope::C(namespace) => SignatureSourceVariableSlot::C {
                        namespace: namespace.clone(),
                        simple,
                    },
                    SignatureNamespaceScope::Jim(namespace) => SignatureSourceVariableSlot::Jim(
                        tcl_syntax::naming::jim_global_variable_key_bytes(
                            namespace.as_bytes(),
                            simple.as_bytes(),
                        )
                        .into(),
                    ),
                    SignatureNamespaceScope::Symbolic(_) => return None,
                }
            }
        };
        let rename_prefix = match (
            &slot,
            protocol.variable_root_geometry(namespace.context()?, selected.root().selected()),
        ) {
            (SignatureSourceVariableSlot::Jim(key), NativeVariableRootGeometry::JimAbsolute(_)) => {
                // This is a partition of the original written root, not a
                // namespace projection of Jim's intrinsic flat table key.
                let tail = tcl_syntax::naming::written_command_tail(selected.root().selected());
                Some(
                    key.as_bytes()
                        .get(..key.len().checked_sub(tail.len())?)?
                        .into(),
                )
            }
            (SignatureSourceVariableSlot::Jim(_), NativeVariableRootGeometry::Local(_)) => {
                let SignatureNamespaceScope::Jim(home) = namespace else {
                    return None;
                };
                Some(tcl_syntax::naming::jim_global_variable_key_bytes(home.as_bytes(), b"").into())
            }
            _ => None,
        };
        Some(Self {
            slot,
            policy,
            rename_prefix,
        })
    }

    pub(crate) fn from_original_local_input(
        input: &SignatureSourceNameInput,
        frame: crate::command_binding::SourceOriginalVariableFrame,
        simple: NameBytes,
    ) -> Self {
        Self {
            slot: SignatureSourceVariableSlot::Local { frame, simple },
            policy: input.policy(),
            rename_prefix: None,
        }
    }

    /// Whether this symbol denotes namespace storage rather than a local frame.
    #[must_use]
    pub const fn is_namespace(&self) -> bool {
        !matches!(self.slot, SignatureSourceVariableSlot::Local { .. })
    }

    /// Selected rename tail, independently of a display or a Jim namespace
    /// interpretation. Jim requires the retained original root partition.
    #[must_use]
    pub fn rename_tail(&self) -> Option<&[u8]> {
        match &self.slot {
            SignatureSourceVariableSlot::C { simple, .. }
            | SignatureSourceVariableSlot::Local { simple, .. } => Some(simple.as_bytes()),
            SignatureSourceVariableSlot::Jim(key) => key
                .as_bytes()
                .strip_prefix(self.rename_prefix.as_ref()?.as_bytes()),
        }
    }

    /// Change only the independently selected root key. A proposed tail must
    /// remain one scalar, unqualified native key under the retained policy.
    /// No current table, lifetime, alias or completion authority is supplied.
    #[must_use]
    pub fn renamed(&self, new_native_tail: &[u8]) -> Option<Self> {
        let protocol = self.policy.recipe();
        let selected = protocol.combined_variable_input(new_native_tail);
        if selected.element().is_some()
            || selected.root().selected() != new_native_tail
            || !matches!(protocol.variable_root_geometry(tcl_syntax::naming::NativeNameContext::root(), new_native_tail), NativeVariableRootGeometry::Local(ref simple) if simple.as_bytes() == new_native_tail)
            || tcl_syntax::naming::is_qualified(new_native_tail)
        {
            return None;
        }
        let slot = match &self.slot {
            SignatureSourceVariableSlot::C { namespace, .. } => SignatureSourceVariableSlot::C {
                namespace: namespace.clone(),
                simple: new_native_tail.into(),
            },
            SignatureSourceVariableSlot::Local { frame, .. } => {
                SignatureSourceVariableSlot::Local {
                    frame: frame.clone(),
                    simple: new_native_tail.into(),
                }
            }
            SignatureSourceVariableSlot::Jim(_) => {
                let mut key = self.rename_prefix.as_ref()?.as_bytes().to_vec();
                key.extend_from_slice(new_native_tail);
                SignatureSourceVariableSlot::Jim(key.into())
            }
        };
        Some(Self {
            slot,
            policy: self.policy,
            rename_prefix: self.rename_prefix.clone(),
        })
    }

    /// Checked outward C namespace coordinate for legacy coordinate interfaces.
    /// The held protocol must reproduce these exact namespace/simple bytes
    /// without an element boundary. This string is not a source symbol issuer,
    /// lookup, current frame/cell, binding continuity or edit certificate.
    #[must_use]
    pub fn checked_c_namespace_key(&self) -> Option<String> {
        let SignatureSourceVariableSlot::C { namespace, simple } = &self.slot else {
            return None;
        };
        let holder = tcl_syntax::naming::checked_namespace_path_key(namespace)?;
        let simple_text = std::str::from_utf8(simple.as_bytes()).ok()?;
        let key = tcl_syntax::naming::qualify(&holder, simple_text);
        let protocol = self.policy.recipe();
        let selected = protocol.combined_variable_input(key.as_bytes());
        if selected.element().is_some() || selected.root().selected() != key.as_bytes() {
            return None;
        }
        match protocol.variable_root_geometry(
            tcl_syntax::naming::NativeNameContext::root(),
            selected.root().selected(),
        ) {
            NativeVariableRootGeometry::CNamespace {
                namespace: actual,
                simple: tail,
            } if actual == *namespace && tail == *simple => Some(key),
            _ => None,
        }
    }

    /// Exact selected byte geometry, without a display reconstruction.
    #[must_use]
    pub const fn slot(&self) -> &SignatureSourceVariableSlot {
        &self.slot
    }

    /// Retained naming recipe and its independent authority.
    #[must_use]
    pub const fn policy(&self) -> NamePolicyProtocol {
        self.policy
    }
}

/// Source-only local alias candidate from its authentic declaration receipt.
/// A complete read is unnecessary; this supplies no entered link, selected
/// access, current cell, value or editable reference set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalVariableAliasAdvice<'a> {
    receipt: &'a OriginalVariableAliasReceipt,
}

impl<'a> OriginalVariableAliasAdvice<'a> {
    #[must_use]
    pub const fn from_receipt(receipt: &'a OriginalVariableAliasReceipt) -> Self {
        Self { receipt }
    }

    /// Original declaration frame owning this local spelling.
    #[must_use]
    pub fn original_frame(&self) -> &'a crate::command_binding::SourceOriginalVariableFrame {
        self.receipt.frame()
    }

    /// Purpose-selected local name, independently of the target cell spelling.
    #[must_use]
    pub fn local_name(&self) -> &'a NameBytes {
        self.receipt.local()
    }

    /// Genuine complete operand which introduced the local alias spelling.
    #[must_use]
    pub const fn original_name_input(&self) -> &'a SignatureSourceNameInput {
        &self.receipt.local_input
    }

    /// Actual local-name declaration extent in its original source owner.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.receipt.local_span
    }
}

/// Unresolved premises of an original alias-name template. These cannot be
/// consumed as an entered link, selected element or refactoring certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalVariableAliasTemplateObligation {
    /// The written alias operation may fail or never execute.
    WrittenAliasApplicability,
    /// Source target-root geometry does not establish an actual target cell.
    UnavailableTargetCell,
    /// Callbacks and unknown earlier effects may change the binding.
    UnprovedBindingContinuity,
}

/// Conditional source alias relationship for readonly navigation. It retains
/// the real declaration, name operands and frame without selecting a target
/// element, successful link, entered activation or editable reference set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalVariableAliasTemplate {
    span: tcl_lexer::Span,
    input: SignatureSourceNameInput,
    alias: OriginalVariableAliasReceipt,
    source: Option<crate::registry_invocation::OriginalLogicalAliasTemplateSource>,
}

impl OriginalVariableAliasTemplate {
    #[must_use]
    pub fn new(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        alias: OriginalVariableAliasReceipt,
    ) -> Self {
        Self {
            span,
            input,
            alias,
            source: None,
        }
    }
    #[must_use]
    pub fn from_logical_source(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        source: crate::registry_invocation::OriginalLogicalAliasTemplateSource,
    ) -> Self {
        Self {
            span,
            input,
            alias: source.relation().clone(),
            source: Some(source),
        }
    }
    /// Explicit unresolved source applicability, independent of target naming.
    #[must_use]
    pub const fn obligations(&self) -> &'static [OriginalVariableAliasTemplateObligation] {
        &[
            OriginalVariableAliasTemplateObligation::WrittenAliasApplicability,
            OriginalVariableAliasTemplateObligation::UnavailableTargetCell,
            OriginalVariableAliasTemplateObligation::UnprovedBindingContinuity,
        ]
    }
    /// Actual original local-name occurrence, never reconstructed from a label.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.span
    }
    /// Original local source input, independently of the target name operand.
    #[must_use]
    pub const fn original_name_input(&self) -> &SignatureSourceNameInput {
        &self.input
    }
    /// Original body declaration frame; this is not an entered frame.
    #[must_use]
    pub fn original_frame(&self) -> &crate::command_binding::SourceOriginalVariableFrame {
        self.alias.frame()
    }
    /// Target's original variable-root naming geometry, without a cell identity.
    #[must_use]
    pub fn target_symbol(&self) -> &SignatureSourceVariableSymbol {
        self.alias.target()
    }
    /// Genuine target producer. A compound array root retains its unknown
    /// evaluated index independently and cannot become a whole argv value.
    #[must_use]
    pub const fn target_name_input(&self) -> &SignatureSourceNameInput {
        &self.alias.target_input
    }
    /// Purpose-selected local key supplied by the real alias declaration.
    #[must_use]
    pub fn local_name(&self) -> &NameBytes {
        self.alias.local()
    }
    /// The actual written local declaration operand. This is source navigation
    /// advice, independently of a successful link or editable reference set.
    #[must_use]
    pub const fn declaration_span(&self) -> tcl_lexer::Span {
        self.alias.local_span
    }
    /// Whether this occurrence is the local alias declaration itself.
    #[must_use]
    pub fn is_declaration(&self) -> bool {
        self.span == self.alias.local_span
    }
}

/// The alias declaration owner supplies local-name projection to both source
/// receipts and source-order blockers. It creates no executed alias or cell.
#[must_use]
pub fn original_variable_alias_local_name(
    input: &SignatureSourceNameInput,
    purpose: crate::registry_invocation::DeclarationVariableAliasPurpose,
) -> Option<NameBytes> {
    use crate::registry_invocation::DeclarationVariableAliasPurpose as Purpose;
    use tcl_syntax::naming::NativeNameContext;
    let (SignatureSourceNameInput::OriginalWord(_) | SignatureSourceNameInput::OriginalValue(_)) =
        input
    else {
        return None;
    };
    let protocol = input.policy().recipe();
    let bytes = match purpose {
        Purpose::Global => tcl_syntax::naming::global_local_name_bytes(protocol, input.bytes())?,
        Purpose::NamespaceVariable => {
            tcl_syntax::naming::variable_local_name_bytes(protocol, input.bytes())
        }
        Purpose::Upvar => input.bytes().to_vec(),
        Purpose::NamespaceUpvar => protocol
            .namespace_upvar_local_input(input.bytes())
            .ok()?
            .selected()
            .to_vec(),
    };
    let selected = protocol.variable_alias_local_input(&bytes);
    let NativeVariableRootGeometry::Local(local) =
        protocol.variable_root_geometry(NativeNameContext::root(), selected.selected())
    else {
        return None;
    };
    let parsed = protocol.combined_variable_input(local.as_bytes());
    (parsed.element().is_none() && parsed.root().selected() == local.as_bytes()).then_some(local)
}

/// Immutable original alias declaration relationship. It does not prove an
/// executed link; reads must independently match their exact retained point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalVariableAliasReceipt {
    frame: crate::command_binding::SourceOriginalVariableFrame,
    local: NameBytes,
    target: SignatureSourceVariableSymbol,
    target_input: SignatureSourceNameInput,
    local_input: SignatureSourceNameInput,
    derived: bool,
    invocation_offset: u32,
    local_span: tcl_lexer::Span,
}
impl OriginalVariableAliasReceipt {
    #[must_use]
    pub fn new(
        frame: crate::command_binding::SourceOriginalVariableFrame,
        local: NameBytes,
        target: SignatureSourceVariableSymbol,
        target_input: SignatureSourceNameInput,
        local_input: SignatureSourceNameInput,
        derived: bool,
        source_site: (u32, tcl_lexer::Span),
    ) -> Self {
        Self {
            frame,
            local,
            target,
            target_input,
            local_input,
            derived,
            invocation_offset: source_site.0,
            local_span: source_site.1,
        }
    }
    #[must_use]
    pub fn frame(&self) -> &crate::command_binding::SourceOriginalVariableFrame {
        &self.frame
    }
    #[must_use]
    pub fn local(&self) -> &NameBytes {
        &self.local
    }
    #[must_use]
    pub fn target(&self) -> &SignatureSourceVariableSymbol {
        &self.target
    }
    #[must_use]
    pub const fn invocation_offset(&self) -> u32 {
        self.invocation_offset
    }
}

/// One original source naming occurrence and its independent geometry. A
/// lexical variable root never becomes a complete word or an editable value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureSourceVariableOccurrence {
    span: tcl_lexer::Span,
    input: SignatureSourceNameInput,
    namespace: Option<SignatureNamespaceScope>,
    receiver: OriginalVariableSymbolReceiver,
    symbol: SignatureSourceVariableSymbol,
    declaration: bool,
    alias: Option<OriginalVariableAliasReceipt>,
    formal: Option<crate::command_binding::formal_topology::OriginalFormalNameRecipe>,
    logical_scope: Option<crate::command_binding::OriginalLogicalVariableScope>,
}

impl SignatureSourceVariableOccurrence {
    /// Exact retained Logical source recipe, independent of Native selection.
    /// This grants naming geometry only, never a current cell or edit.
    #[must_use]
    pub fn matches_logical_source_view(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> bool {
        self.logical_scope.as_ref().is_some_and(|scope| {
            scope.matches_source(image, input) && scope.matches_name(self.span, &self.input)
        })
    }

    /// Membership of this actual immutable source recipe allocation. Equal
    /// source reanalysis cannot replace the issuer of an indexed occurrence.
    #[must_use]
    pub fn shares_logical_source_allocation(&self, other: &Self) -> bool {
        self == other
            && self
                .logical_scope
                .as_ref()
                .zip(other.logical_scope.as_ref())
                .is_some_and(|(left, right)| left.shares_original_allocation(right))
    }

    pub(crate) fn from_logical_lambda_formal(
        field: crate::signature_scan::scope::OriginalLogicalListField,
        scope: crate::command_binding::OriginalLogicalVariableScope,
    ) -> Option<Self> {
        let span = field.source_span();
        let simple = NameBytes::from(field.source_units());
        let input = SignatureSourceNameInput::OriginalLogicalListField(field);
        if !scope.matches_name(span, &input) || !scope.local_name_is_byte_unique(simple.as_bytes())
        {
            return None;
        }
        let symbol = SignatureSourceVariableSymbol::from_original_local_input(
            &input,
            scope.local_frame()?,
            simple,
        );
        Some(Self {
            span,
            input,
            namespace: None,
            receiver: OriginalVariableSymbolReceiver::FormalDeclaration,
            symbol,
            declaration: true,
            alias: None,
            formal: None,
            logical_scope: Some(scope),
        })
    }

    #[must_use]
    pub fn from_logical_source(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        receiver: OriginalVariableSymbolReceiver,
        declaration: bool,
        scope: crate::command_binding::OriginalLogicalVariableScope,
        aliases: &[OriginalVariableAliasReceipt],
    ) -> Option<Self> {
        if !scope.matches_name(span, &input) {
            return None;
        }
        let namespace = scope.namespace();
        let protocol = input.policy().recipe();
        let selected = match receiver.input_form(&input)? {
            tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
                protocol.combined_variable_input(bytes)
            }
            tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
                protocol.separate_variable_input(root, element)
            }
        };
        let geometry =
            protocol.variable_root_geometry(namespace.context()?, selected.root().selected());
        if let NativeVariableRootGeometry::Local(simple) = &geometry
            && let Some(frame) = scope.alias_frame()
            && aliases
                .iter()
                .any(|alias| alias.frame() == &frame && alias.local() == simple)
        {
            return None;
        }
        let symbol = match geometry {
            NativeVariableRootGeometry::Local(simple) if !scope.namespace_storage() => {
                if !scope.local_name_is_byte_unique(simple.as_bytes()) {
                    return None;
                }
                let frame = scope.local_frame()?;
                SignatureSourceVariableSymbol::from_original_local_input(&input, frame, simple)
            }
            NativeVariableRootGeometry::Local(_) => {
                let (SignatureNamespaceScope::C(home), NativeNameProtocol::C(version)) =
                    (&namespace, protocol)
                else {
                    return None;
                };
                if version.namespace_var_global_fallback() && home != &ByteNamespacePath::root() {
                    return None;
                }
                SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &namespace,
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    receiver,
                )?
            }
            NativeVariableRootGeometry::CNamespace { .. } => {
                if let (SignatureNamespaceScope::C(home), NativeNameProtocol::C(version)) =
                    (&namespace, protocol)
                    && version.namespace_var_global_fallback()
                    && home != &ByteNamespacePath::root()
                    && selected.root().qualification()
                        != tcl_syntax::naming::NativeNameQualification::Absolute
                {
                    return None;
                }
                SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &namespace,
                    OriginalVariableSymbolPurpose::QualifiedOnly,
                    receiver,
                )?
            }
            NativeVariableRootGeometry::JimAbsolute(_) => return None,
        };
        Some(Self {
            span,
            input,
            namespace: Some(namespace),
            receiver,
            symbol,
            declaration,
            alias: None,
            formal: None,
            logical_scope: Some(scope),
        })
    }

    /// [`Self::from_logical_source`] for a release unit's procedure body,
    /// whose frame and namespace come from the authored simulation rather
    /// than the Logical survey: a plain local of the procedure's own frame,
    /// or a qualified name in its namespace.
    #[must_use]
    pub fn from_authored_procedure_source(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        receiver: OriginalVariableSymbolReceiver,
        declaration: bool,
        frame: crate::command_binding::SourceOriginalVariableFrame,
        namespace: SignatureNamespaceScope,
    ) -> Option<Self> {
        let protocol = input.policy().recipe();
        let selected = match receiver.input_form(&input)? {
            tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
                protocol.combined_variable_input(bytes)
            }
            tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
                protocol.separate_variable_input(root, element)
            }
        };
        let symbol = match protocol
            .variable_root_geometry(namespace.context()?, selected.root().selected())
        {
            NativeVariableRootGeometry::Local(simple) => {
                if simple.as_bytes().contains(&0) {
                    return None;
                }
                SignatureSourceVariableSymbol::from_original_local_input(&input, frame, simple)
            }
            NativeVariableRootGeometry::CNamespace { .. } => {
                if let (SignatureNamespaceScope::C(home), NativeNameProtocol::C(version)) =
                    (&namespace, protocol)
                    && version.namespace_var_global_fallback()
                    && home != &ByteNamespacePath::root()
                    && selected.root().qualification()
                        != tcl_syntax::naming::NativeNameQualification::Absolute
                {
                    return None;
                }
                SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &namespace,
                    OriginalVariableSymbolPurpose::QualifiedOnly,
                    receiver,
                )?
            }
            NativeVariableRootGeometry::JimAbsolute(_) => return None,
        };
        Some(Self {
            span,
            input,
            namespace: Some(namespace),
            receiver,
            symbol,
            declaration,
            alias: None,
            formal: None,
            logical_scope: None,
        })
    }

    #[must_use]
    pub fn matches_logical_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> bool {
        self.logical_scope.as_ref().is_none_or(|scope| {
            scope.matches_source(image, input) && scope.matches_name(self.span, &self.input)
        })
    }

    #[must_use]
    pub fn has_source_applicability_obligation(&self) -> bool {
        // Original source geometry supplies no variable transformation proof.
        self.logical_scope.is_some()
    }

    #[must_use]
    pub fn from_original_namespace_cell(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        namespace: SignatureNamespaceScope,
        selected_namespace: &SignatureNamespaceScope,
        simple: NameBytes,
        receiver: OriginalVariableSymbolReceiver,
        declaration: bool,
    ) -> Option<Self> {
        let policy = input.policy();
        let slot = match (selected_namespace, policy.recipe()) {
            (SignatureNamespaceScope::C(namespace), NativeNameProtocol::C(_)) => {
                SignatureSourceVariableSlot::C {
                    namespace: namespace.clone(),
                    simple,
                }
            }
            (SignatureNamespaceScope::Jim(_), NativeNameProtocol::Jim084) => {
                SignatureSourceVariableSlot::Jim(simple)
            }
            _ => return None,
        };
        let mut symbol = SignatureSourceVariableSymbol::from_original_input(
            &input,
            &namespace,
            OriginalVariableSymbolPurpose::NamespaceStorage,
            receiver,
        )?;
        // The exact observed owner supplies storage selection, including C8's
        // global fallback. Written qualification remains an independent edit.
        symbol.slot = slot;
        Some(Self {
            span,
            input,
            namespace: Some(namespace),
            receiver,
            symbol,
            declaration,
            alias: None,
            formal: None,
            logical_scope: None,
        })
    }

    #[must_use]
    pub fn from_logical_alias_target(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        namespace: SignatureNamespaceScope,
        receiver: OriginalVariableSymbolReceiver,
        scope: crate::command_binding::OriginalLogicalVariableScope,
    ) -> Option<Self> {
        scope.matches_name(span, &input).then_some(())?;
        let mut result = Self::from_original_input(
            span,
            input,
            namespace,
            OriginalVariableSymbolPurpose::NamespaceStorage,
            receiver,
            true,
        )?;
        result.logical_scope = Some(scope);
        Some(result)
    }

    #[must_use]
    pub fn from_original_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        namespace: SignatureNamespaceScope,
        purpose: OriginalVariableSymbolPurpose,
        receiver: OriginalVariableSymbolReceiver,
        declaration: bool,
    ) -> Option<Self> {
        let symbol = SignatureSourceVariableSymbol::from_original_input(
            &input, &namespace, purpose, receiver,
        )?;
        Some(Self {
            span,
            input,
            namespace: Some(namespace),
            receiver,
            symbol,
            declaration,
            alias: None,
            formal: None,
            logical_scope: None,
        })
    }

    #[must_use]
    pub fn from_original_local_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        namespace: Option<SignatureNamespaceScope>,
        frame: crate::command_binding::SourceOriginalVariableFrame,
        simple: NameBytes,
        receiver: OriginalVariableSymbolReceiver,
        declaration: bool,
    ) -> Self {
        let symbol =
            SignatureSourceVariableSymbol::from_original_local_input(&input, frame, simple);
        Self {
            span,
            input,
            namespace,
            receiver,
            symbol,
            declaration,
            alias: None,
            formal: None,
            logical_scope: None,
        }
    }

    #[must_use]
    pub fn from_logical_alias_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        receiver: OriginalVariableSymbolReceiver,
        alias: OriginalVariableAliasReceipt,
        scope: crate::command_binding::OriginalLogicalVariableScope,
    ) -> Option<Self> {
        scope
            .matches_alias_template(span, &input, receiver, &alias)
            .then_some(())?;
        let namespace = Some(scope.namespace());
        let mut occurrence =
            Self::from_original_alias_input(span, input, namespace, receiver, alias);
        occurrence.logical_scope = Some(scope);
        Some(occurrence)
    }

    #[must_use]
    pub fn from_original_alias_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        namespace: Option<SignatureNamespaceScope>,
        receiver: OriginalVariableSymbolReceiver,
        alias: OriginalVariableAliasReceipt,
    ) -> Self {
        Self {
            span,
            input,
            namespace,
            receiver,
            symbol: alias.target.clone(),
            declaration: false,
            alias: Some(alias),
            formal: None,
            logical_scope: None,
        }
    }
    pub(crate) fn from_original_formal_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        frame: crate::command_binding::SourceOriginalVariableFrame,
        simple: NameBytes,
        recipe: crate::command_binding::formal_topology::OriginalFormalNameRecipe,
    ) -> Self {
        let symbol =
            SignatureSourceVariableSymbol::from_original_local_input(&input, frame, simple);
        Self {
            span,
            input,
            namespace: None,
            receiver: OriginalVariableSymbolReceiver::FormalDeclaration,
            symbol,
            declaration: true,
            alias: None,
            formal: Some(recipe),
            logical_scope: None,
        }
    }

    pub(crate) fn from_logical_formal_input(
        span: tcl_lexer::Span,
        input: SignatureSourceNameInput,
        simple: NameBytes,
        recipe: crate::command_binding::formal_topology::OriginalFormalNameRecipe,
        scope: crate::command_binding::OriginalLogicalVariableScope,
    ) -> Option<Self> {
        if !scope.matches_name(span, &input) || !scope.local_name_is_byte_unique(simple.as_bytes())
        {
            return None;
        }
        let mut result =
            Self::from_original_formal_input(span, input, scope.local_frame()?, simple, recipe);
        result.logical_scope = Some(scope);
        Some(result)
    }

    /// Whether this source spelling follows the target's renamed root. An
    /// independently named upvar local remains unchanged in a target rename.
    #[must_use]
    pub fn rename_changes_spelling(&self) -> bool {
        self.alias.as_ref().is_none_or(|alias| alias.derived)
    }

    /// Exact original rename-tail extent for editor preparation. Independently
    /// named alias locals and readonly computed values cannot supply a tail
    /// span. Formal fields retain their authentic list-child extent.
    #[must_use]
    pub fn rename_span(&self) -> Option<tcl_lexer::Span> {
        if matches!(
            self.input,
            SignatureSourceNameInput::OriginalLogicalListField(_)
        ) {
            return None;
        }
        self.rename_changes_spelling().then_some(())?;
        (self.renamed_input(self.symbol.rename_tail()?)?.as_slice() == self.input.bytes())
            .then_some(())?;
        if self.formal.is_some() {
            return Some(self.span);
        }
        let form = self.receiver.written_input_form(&self.input)?;
        let extent = self
            .input
            .policy()
            .recipe()
            .variable_root_tail_extent(form)?;
        match &self.input {
            SignatureSourceNameInput::OriginalVariableRoot(root) => {
                let name = root.name_span()?;
                let raw = root.source_image().bytes().get(name.as_range())?;
                let selected = root.source_literal_extent(raw, extent)?;
                Some(tcl_lexer::Span::new(
                    name.start()
                        .checked_add(u32::try_from(selected.start).ok()?)?,
                    name.start()
                        .checked_add(u32::try_from(selected.end).ok()?)?,
                ))
            }
            SignatureSourceNameInput::OriginalWord(key) => {
                if key.is_logical_source() {
                    return key.logical_source_literal_extent(extent);
                }
                tcl_registry::native_compiler_words::NativeCompilerWords::capture(
                    std::slice::from_ref(key.original_word()),
                    key.policy().string_protocol(),
                )
                .ok()?
                .original_literal_extent(0, extent)
            }
            SignatureSourceNameInput::OriginalValue(_)
            | SignatureSourceNameInput::OriginalLogicalListField(_) => None,
        }
    }

    pub fn merge_declaration(&mut self, other: &Self) -> bool {
        if self.span != other.span
            || self.input != other.input
            || self.namespace != other.namespace
            || self.alias != other.alias
            || self.formal != other.formal
            || self.logical_scope != other.logical_scope
            || self.receiver != other.receiver
            || self.symbol != other.symbol
        {
            return false;
        }
        self.declaration |= other.declaration;
        true
    }

    pub fn retain_declaration(&mut self) {
        if self.receiver
            != OriginalVariableSymbolReceiver::Operand(
                tcl_registry::resolved_invocation::VariableReceiverOperandForm::TraceSubject,
            )
        {
            self.declaration = true;
        }
    }

    /// Exact native replacement input for this selected occurrence. Source
    /// quoting and lexical-root editing stay with their independent edit owner.
    /// A differently named alias cannot be manufactured as this occurrence.
    #[must_use]
    pub fn renamed_input(&self, new_native_tail: &[u8]) -> Option<Vec<u8>> {
        self.renamed_input_selecting(new_native_tail, RenameSelection::Proved)
    }

    /// Whether this occurrence's name could take C8's TIP 278 global
    /// fallback: an unqualified name written in a non-global namespace frame
    /// (not a procedure local) under a release that keeps the fallback. A
    /// rename of such an occurrence, or to its name, can move a write between
    /// `ns::name` and `::name` depending on which cells exist at that point,
    /// so no spelling alone proves the rename.
    #[must_use]
    pub fn may_take_global_fallback(&self) -> bool {
        let (
            SignatureSourceVariableSlot::C { .. },
            Some(SignatureNamespaceScope::C(home)),
            NativeNameProtocol::C(version),
        ) = (
            self.symbol.slot(),
            self.namespace.as_ref(),
            self.input.policy().recipe(),
        )
        else {
            return false;
        };
        version.namespace_var_global_fallback()
            && home != &ByteNamespacePath::root()
            && self.formal.is_none()
            && matches!(
                self.receiver
                    .written_input_form(&self.input)
                    .and_then(|form| variable_input_root_geometry(
                        self.input.policy().recipe(),
                        form,
                        self.namespace.as_ref()?,
                    )),
                Some(NativeVariableRootGeometry::Local(_))
            )
    }

    /// Whether the observed owner selected this cell through the TIP 278
    /// global fallback ([`Self::may_take_global_fallback`]): its retained
    /// cell lives outside the namespace frame the name was written in.
    #[must_use]
    pub fn selected_by_global_fallback(&self) -> bool {
        matches!(
            (self.symbol.slot(), self.namespace.as_ref()),
            (
                SignatureSourceVariableSlot::C { namespace, .. },
                Some(SignatureNamespaceScope::C(home)),
            ) if home != namespace
        ) && self.may_take_global_fallback()
    }

    /// Candidate replacement input for a cell selected by the TIP 278 global
    /// fallback ([`Self::selected_by_global_fallback`]). The new spelling
    /// keeps the written unqualified form; whether it still reaches the
    /// renamed cell is not proved here. A caller must accept it only after
    /// analysing the renamed source and finding every occurrence bound to
    /// the same variable identity, and must refuse otherwise.
    #[must_use]
    pub fn global_fallback_rename_candidate(&self, new_native_tail: &[u8]) -> Option<Vec<u8>> {
        self.selected_by_global_fallback()
            .then(|| {
                self.renamed_input_selecting(
                    new_native_tail,
                    RenameSelection::GlobalFallbackCandidate,
                )
            })
            .flatten()
    }

    fn renamed_input_selecting(
        &self,
        new_native_tail: &[u8],
        selection: RenameSelection,
    ) -> Option<Vec<u8>> {
        use tcl_syntax::naming::NativeVariableInputForm;
        if matches!(
            self.input,
            SignatureSourceNameInput::OriginalLogicalListField(_)
        ) {
            return None;
        }
        let target = self.symbol.renamed(new_native_tail)?;
        if let Some(formal) = &self.formal {
            return formal.renamed_input(new_native_tail);
        }
        if self.alias.as_ref().is_some_and(|alias| !alias.derived) {
            return Some(self.input.bytes().to_vec());
        }
        let form = self.receiver.written_input_form(&self.input)?;
        let protocol = self.input.policy().recipe();
        let mut proposed = protocol.replace_variable_root_tail(form, new_native_tail)?;
        if self.receiver
            == OriginalVariableSymbolReceiver::Operand(
                tcl_registry::resolved_invocation::VariableReceiverOperandForm::TraceSubject,
            )
        {
            let NativeVariableInputForm::Combined(selected) = form else {
                return None;
            };
            proposed.extend_from_slice(self.input.bytes().get(selected.len()..)?);
        }
        // Keep qualification and the independently retained local frame. A
        // proposed root cannot silently redirect the selected namespace.
        let selected = match self.receiver {
            OriginalVariableSymbolReceiver::LexicalRoot
                if matches!(form, NativeVariableInputForm::Separate { .. }) =>
            {
                self.input
                    .policy()
                    .recipe()
                    .separate_variable_input(&proposed, None)
            }
            OriginalVariableSymbolReceiver::Operand(form) => {
                let NativeVariableInputForm::Combined(selected) =
                    form.input_form(protocol, &proposed)?
                else {
                    return None;
                };
                protocol.combined_variable_input(selected)
            }
            _ => protocol.combined_variable_input(&proposed),
        };
        if self.alias.is_some() {
            return (selected.root().selected() == new_native_tail).then_some(proposed);
        }
        match target.slot() {
            SignatureSourceVariableSlot::Local { simple, .. } => {
                (selected.root().selected() == simple.as_bytes()).then_some(proposed)
            }
            SignatureSourceVariableSlot::C { namespace, simple } => {
                let context = self.namespace.as_ref()?.context()?;
                match self
                    .input
                    .policy()
                    .recipe()
                    .variable_root_geometry(context, selected.root().selected())
                {
                    NativeVariableRootGeometry::CNamespace {
                        namespace: new_namespace,
                        simple: new_simple,
                    } if &new_namespace == namespace && &new_simple == simple => Some(proposed),
                    NativeVariableRootGeometry::Local(new_simple)
                        if (selection == RenameSelection::GlobalFallbackCandidate
                            || self.namespace
                                == Some(SignatureNamespaceScope::C(namespace.clone())))
                            && &new_simple == simple =>
                    {
                        Some(proposed)
                    }
                    _ => None,
                }
            }
            SignatureSourceVariableSlot::Jim(key) => {
                let SignatureNamespaceScope::Jim(home) = self.namespace.as_ref()? else {
                    return None;
                };
                let root = if self.receiver
                    == OriginalVariableSymbolReceiver::NamespaceVariableWithoutLink
                {
                    self.input
                        .policy()
                        .recipe()
                        .namespace_tail_bytes(selected.root().selected())
                } else {
                    selected.root().selected()
                };
                (tcl_syntax::naming::jim_global_variable_key_bytes(home.as_bytes(), root)
                    == key.as_bytes())
                .then_some(proposed)
            }
        }
    }

    /// The actual original occurrence extent, in its retained source image.
    #[must_use]
    pub const fn span(&self) -> tcl_lexer::Span {
        self.span
    }
    /// Immutable original producer, preserving lexical versus operand kind.
    #[must_use]
    pub const fn original_name_input(&self) -> &SignatureSourceNameInput {
        &self.input
    }
    /// Independently retained original caller namespace geometry.
    #[must_use]
    pub fn original_namespace(&self) -> Option<&SignatureNamespaceScope> {
        self.namespace.as_ref()
    }
    /// Actual selected naming form; a nominal array role does not supply it.
    #[must_use]
    pub const fn receiver(&self) -> OriginalVariableSymbolReceiver {
        self.receiver
    }

    /// Purpose-selected readonly variable symbol, without live cell authority.
    #[must_use]
    pub const fn symbol(&self) -> &SignatureSourceVariableSymbol {
        &self.symbol
    }

    /// Original local alias spelling and declaration frame for lexical
    /// completion. This retains no entered link, live cell or value authority.
    #[must_use]
    pub fn original_local_alias(
        &self,
    ) -> Option<(
        &crate::command_binding::SourceOriginalVariableFrame,
        &NameBytes,
    )> {
        self.alias
            .as_ref()
            .map(|alias| (alias.frame(), alias.local()))
    }

    /// Original local-name operand introducing this selected alias. Its
    /// spelling can differ from the target cell; navigation to this scoping
    /// declaration does not rename or merge that independent local name.
    #[must_use]
    pub fn original_alias_declaration_span(&self) -> Option<tcl_lexer::Span> {
        self.alias.as_ref().map(|alias| alias.local_span)
    }
    /// An authentic source name-role definition occurs at this same span.
    #[must_use]
    pub const fn is_declaration(&self) -> bool {
        self.declaration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{LexerConfig, SourceImage, Span};
    use tcl_syntax::word_rules::WordValueRules;

    fn original_word(profile: &str, source: &[u8]) -> SignatureSourceNameInput {
        let dialect = tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::of_dialect_name(Some(profile)).unwrap(),
        );
        let config = LexerConfig::from_grammar(dialect.lexer_grammar);
        let image = SourceImage::native(source);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            Span::new(0, u32::try_from(image.len()).unwrap()),
            config,
        )
        .unwrap();
        SignatureSourceNameInput::OriginalWord(
            tcl_names::word::SignatureSourceNameKey::from_original_native_word(
                &plan.commands[0].words[0],
                WordValueRules::from_config(&config),
                dialect.authored_name_policy().unwrap(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn checked_c_namespace_coordinates_preserve_exact_geometry_and_refuse_other_slots() {
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let context =
                SignatureNamespaceScope::C(ByteNamespacePath::from_segments([b"N".as_slice()]));
            for (written, expected) in [
                (b"value".as_slice(), Some("::N::value")),
                (b"{}".as_slice(), Some("::N::")),
                (b"{literal(}".as_slice(), Some("::N::literal(")),
                (b"{:value}".as_slice(), None),
            ] {
                let input = original_word(profile, written);
                let symbol = SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &context,
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    OriginalVariableSymbolReceiver::NamespaceAlias,
                )
                .unwrap();
                assert_eq!(
                    symbol.checked_c_namespace_key().as_deref(),
                    expected,
                    "{profile}"
                );
            }
            let input = original_word(profile, b"value");
            for path in [
                ByteNamespacePath::from_segments([b"N:".as_slice()]),
                ByteNamespacePath::from_segments([b"\xff".as_slice()]),
            ] {
                let symbol = SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &SignatureNamespaceScope::C(path),
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    OriginalVariableSymbolReceiver::NamespaceAlias,
                )
                .unwrap();
                assert!(symbol.checked_c_namespace_key().is_none());
            }
        }
        let input = original_word("jim", b"value");
        let symbol = SignatureSourceVariableSymbol::from_original_input(
            &input,
            &SignatureNamespaceScope::Jim(b"N".as_slice().into()),
            OriginalVariableSymbolPurpose::NamespaceStorage,
            OriginalVariableSymbolReceiver::NamespaceAlias,
        )
        .unwrap();
        assert!(symbol.checked_c_namespace_key().is_none());
    }

    #[test]
    fn original_variable_symbols_keep_native_namespace_and_flat_jim_keys() {
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let raw = original_word(profile, b"{::N::v\0tail}");
            let encoded = original_word(profile, b"::N::v\\u0000tail");
            let context = match raw.policy().recipe() {
                NativeNameProtocol::C(_) => SignatureNamespaceScope::C(ByteNamespacePath::root()),
                NativeNameProtocol::Jim084 => SignatureNamespaceScope::Jim(b"".as_slice().into()),
            };
            let symbol = SignatureSourceVariableSymbol::from_original_input(
                &raw,
                &context,
                OriginalVariableSymbolPurpose::QualifiedOnly,
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
            )
            .unwrap();
            let numeric = SignatureSourceVariableSymbol::from_original_input(
                &encoded,
                &context,
                OriginalVariableSymbolPurpose::QualifiedOnly,
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
            )
            .unwrap();
            match symbol.slot() {
                SignatureSourceVariableSlot::C { namespace, simple } => {
                    assert_eq!(
                        *namespace,
                        ByteNamespacePath::from_segments([b"N".as_slice()])
                    );
                    assert_eq!(simple.as_bytes(), b"v");
                    let SignatureSourceVariableSlot::C { simple, .. } = numeric.slot() else {
                        panic!("C recipe");
                    };
                    assert_eq!(simple.as_bytes(), b"v\xc0\x80tail");
                    assert_ne!(symbol, numeric);
                }
                SignatureSourceVariableSlot::Local { .. } => {
                    panic!("qualified namespace input selected a local frame")
                }
                SignatureSourceVariableSlot::Jim(key) => {
                    assert_eq!(key.as_bytes(), b"N::v\0tail");
                    assert_eq!(symbol, numeric);
                }
            }
            assert_eq!(symbol.policy(), raw.policy());
            let local = original_word(profile, b"{relative::v}");
            let local_symbol = SignatureSourceVariableSymbol::from_original_input(
                &local,
                &context,
                OriginalVariableSymbolPurpose::QualifiedOnly,
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
            );
            assert_eq!(local_symbol.is_none(), profile == "jim");
            assert!(
                SignatureSourceVariableSymbol::from_original_input(
                    &raw,
                    &SignatureNamespaceScope::Symbolic("::N".into()),
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    OriginalVariableSymbolReceiver::Operand(
                        tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined
                    )
                )
                .is_none()
            );
        }
    }

    #[test]
    fn unqualified_variable_symbols_require_independent_namespace_storage_purpose() {
        for profile in ["tcl8.6", "jim"] {
            let input = original_word(profile, b"v\0tail");
            let context = if profile == "jim" {
                SignatureNamespaceScope::Jim(b"N".as_slice().into())
            } else {
                SignatureNamespaceScope::C(ByteNamespacePath::from_segments([b"N".as_slice()]))
            };
            assert!(
                SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &context,
                    OriginalVariableSymbolPurpose::QualifiedOnly,
                    OriginalVariableSymbolReceiver::Operand(
                        tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined
                    )
                )
                .is_none()
            );
            let symbol = SignatureSourceVariableSymbol::from_original_input(
                &input,
                &context,
                OriginalVariableSymbolPurpose::NamespaceStorage,
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
            )
            .unwrap();
            match symbol.slot() {
                SignatureSourceVariableSlot::C { namespace, simple } => {
                    assert_eq!(
                        *namespace,
                        ByteNamespacePath::from_segments([b"N".as_slice()])
                    );
                    assert_eq!(simple.as_bytes(), b"v\0tail");
                }
                SignatureSourceVariableSlot::Jim(key) => assert_eq!(key.as_bytes(), b"N::v\0tail"),
                SignatureSourceVariableSlot::Local { .. } => {
                    panic!("namespace purpose selected a local")
                }
            }
            let conflict = if profile == "jim" {
                SignatureNamespaceScope::C(ByteNamespacePath::root())
            } else {
                SignatureNamespaceScope::Jim(b"".as_slice().into())
            };
            assert!(
                SignatureSourceVariableSymbol::from_original_input(
                    &input,
                    &conflict,
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    OriginalVariableSymbolReceiver::Operand(
                        tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined
                    )
                )
                .is_none()
            );
        }
    }

    #[test]
    fn original_rename_spans_select_only_the_native_root_tail() {
        for source in [
            b"::N::v\\uD800(k)".as_slice(),
            b"\"::N::v\\uD800(k)\"",
            b"{::N::v\xed\xa0\x80(k)}",
        ] {
            let input = original_word("tcl9.0", source);
            let SignatureSourceNameInput::OriginalWord(key) = &input else {
                unreachable!()
            };
            let span = key.original_word().span();
            let site = SignatureSourceVariableOccurrence::from_original_input(
                span,
                input,
                SignatureNamespaceScope::C(ByteNamespacePath::root()),
                OriginalVariableSymbolPurpose::QualifiedOnly,
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
                true,
            )
            .unwrap();
            assert_eq!(
                site.symbol().rename_tail(),
                Some(b"v\xed\xa0\x80".as_slice())
            );
            let extent = site.rename_span().unwrap();
            assert_eq!(
                source.get(extent.as_range()),
                Some(if source.contains(&b'\\') {
                    b"v\\uD800".as_slice()
                } else {
                    b"v\xed\xa0\x80".as_slice()
                })
            );
            assert_eq!(site.renamed_input(b"next"), Some(b"::N::next(k)".to_vec()));
        }
    }

    // Item 191: a cell reached through the TIP 278 global fallback offers its
    // tail edit only as a candidate. Its spelling cannot prove the hop, so
    // `renamed_input` and `rename_span` stay closed; the rename owner accepts
    // the candidate only after re-analysing the renamed source.
    #[test]
    fn global_fallback_cell_offers_only_a_reanalysis_candidate() {
        let fallback_cell = |profile: &str, selected: ByteNamespacePath| {
            SignatureSourceVariableOccurrence::from_original_namespace_cell(
                Span::new(0, 5),
                original_word(profile, b"local"),
                SignatureNamespaceScope::C(ByteNamespacePath::from_segments([b"N".as_slice()])),
                &SignatureNamespaceScope::C(selected),
                b"local".as_slice().into(),
                OriginalVariableSymbolReceiver::Operand(
                    tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined,
                ),
                true,
            )
            .unwrap()
        };
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6"] {
            let site = fallback_cell(profile, ByteNamespacePath::root());
            assert!(site.selected_by_global_fallback(), "{profile}");
            assert!(site.may_take_global_fallback(), "{profile}");
            assert_eq!(site.renamed_input(b"next"), None, "{profile}");
            assert!(site.rename_span().is_none(), "{profile}");
            assert_eq!(
                site.global_fallback_rename_candidate(b"next"),
                Some(b"next".to_vec()),
                "{profile}"
            );
            // A cell in the frame's own namespace took no hop.
            let own = fallback_cell(profile, ByteNamespacePath::from_segments([b"N".as_slice()]));
            assert!(!own.selected_by_global_fallback(), "{profile}");
            // It could still hop once renamed to a name `::` holds.
            assert!(own.may_take_global_fallback(), "{profile}");
            assert_eq!(own.global_fallback_rename_candidate(b"next"), None);
        }
        for profile in ["tcl9.0", "tcl9.1"] {
            let site = fallback_cell(profile, ByteNamespacePath::root());
            assert!(!site.selected_by_global_fallback(), "{profile}");
            assert!(!site.may_take_global_fallback(), "{profile}");
            assert_eq!(site.global_fallback_rename_candidate(b"next"), None);
        }
    }

    #[test]
    // Implementation contract: naming.variable.trace-source-receiver-purpose
    // docs/design/analysis/name-resolution-proofs/trace-source-receiver-purpose.md
    fn original_trace_source_geometry_and_rename_preserve_ignored_original_suffix() {
        use tcl_registry::resolved_invocation::VariableReceiverOperandForm::TraceSubject;
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let input = original_word(profile, b"{::N::v\0tail(k)}");
            let SignatureSourceNameInput::OriginalWord(key) = &input else {
                panic!("authentic word");
            };
            let occurrence = SignatureSourceVariableOccurrence::from_original_input(
                key.original_word().span(),
                input,
                SignatureNamespaceScope::C(ByteNamespacePath::root()),
                OriginalVariableSymbolPurpose::QualifiedOnly,
                OriginalVariableSymbolReceiver::Operand(TraceSubject),
                false,
            )
            .unwrap();
            let SignatureSourceVariableSlot::C { namespace, simple } = occurrence.symbol().slot()
            else {
                panic!("selected C namespace");
            };
            assert_eq!(
                namespace,
                &ByteNamespacePath::from_segments([b"N".as_slice()])
            );
            assert_eq!(simple.as_bytes(), b"v");
            assert!(!occurrence.is_declaration());
            assert_eq!(
                occurrence.renamed_input(b"new"),
                Some(b"::N::new\0tail(k)".to_vec())
            );
            let span = occurrence.rename_span().unwrap();
            assert_eq!(
                occurrence
                    .original_name_input()
                    .original_word_key()
                    .unwrap()
                    .source_image()
                    .bytes()
                    .get(span.as_range()),
                Some(b"v".as_slice())
            );
            let mut same = occurrence.clone();
            same.retain_declaration();
            assert!(
                !same.is_declaration(),
                "trace installation cannot donate a declaration"
            );
        }
        let input = original_word("jim", b"::v");
        assert!(
            OriginalVariableSymbolReceiver::Operand(TraceSubject)
                .input_form(&input)
                .is_none()
        );
    }
}
