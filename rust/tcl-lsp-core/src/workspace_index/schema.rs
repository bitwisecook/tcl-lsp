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

//! Owned database schema for the facts admitted by a disk scan.
use super::{
    DiskIndexSeed, DocumentRecords, WorkspaceClass, WorkspaceCommandDeletion, WorkspaceCommandLink,
    WorkspaceCommandRetirement, WorkspaceDefinedSymbol, WorkspaceEnsemble, WorkspaceGlobImport,
    WorkspaceImportGate, WorkspaceInvocation, WorkspaceMethod, WorkspaceNamespaceExport,
    WorkspaceNamespaceForget, WorkspaceNamespaceRef, WorkspaceObjectCommand,
    WorkspacePackageIfneeded, WorkspacePackagePrefer, WorkspacePackageProvide,
    WorkspacePackageRequire, WorkspaceProc, WorkspaceSource, WorkspaceTestName, WorkspaceVariable,
    WorkspaceVariableAlias, WorkspaceVariableRef,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use tcl_compiler::analyser::types::{
    AutoPathEntry, AutoPathForm, ClassCommandFallback, ClassDef, ClassFactory, DefinitionAbort,
    DefinitionAbortKind, EnsembleSubcommandTarget, EnsembleTable, FactoryMember, FactoryWord,
    ManufacturerSpec, MemberRetractionRecord, MemberSide, MetaclassProvenance, MethodDef,
    MixinSlot, PropertyDef, RenamedMember, TestNameUse,
};
use tcl_compiler::analyser::{Item, ItemId, ItemKind, ItemSig, ItemTree};
use tcl_compiler::auto_path_eval::{PathConstantValue, PathConstantWrite};
use tcl_compiler::compiler_checks::{DiagCode, Diagnostic as CompilerCheck, Severity};
use tcl_compiler::irules_checks::{CodeFix, FixSafety};
use tcl_compiler::optimiser::Optimisation;
use tcl_compiler::signature_scan::types::{EnsembleSubcommandProvenance, ParamDef};
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::{Arity, DefinedSymbolKind};

struct Source<'a> {
    uri: &'a str,
    len: u32,
}

trait Store: Sized {
    type Stored: Serialize + serde::de::DeserializeOwned;
    fn store(self) -> Self::Stored;
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self>;
}

trait Positions {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32);
}

impl<T: Positions> Positions for Vec<T> {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        for item in self {
            item.relocate(offset);
        }
    }
}

impl<T: Positions> Positions for Option<T> {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        if let Some(item) = self {
            item.relocate(offset);
        }
    }
}

impl<T: Positions> Positions for BTreeMap<String, T> {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        for item in self.values_mut() {
            item.relocate(offset);
        }
    }
}

impl Positions for ByteSpan {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        self.0 = offset(self.0);
        self.1 = offset(self.1);
    }
}

impl Positions for ByteOffset {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        self.0 = offset(self.0);
    }
}

macro_rules! no_positions {
    ($($ty:ty),+ $(,)?) => {$(
        impl Positions for $ty {
            fn relocate(&mut self, _: &mut impl FnMut(u32) -> u32) {}
        }
    )+};
}

macro_rules! same {
    ($($ty:ty),+) => {$(
        no_positions!($ty);
        impl Store for $ty {
            type Stored = Self;
            fn store(self) -> Self { self }
            fn restore(value: Self, _: &Source<'_>) -> Option<Self> { Some(value) }
        }
    )+};
}

same!(String, bool, u8, u16, usize);

impl<T: Store> Store for Vec<T> {
    type Stored = Vec<T::Stored>;
    fn store(self) -> Self::Stored {
        self.into_iter().map(Store::store).collect()
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        value
            .into_iter()
            .map(|item| T::restore(item, source))
            .collect()
    }
}

impl<T: Store> Store for Option<T> {
    type Stored = Option<T::Stored>;
    fn store(self) -> Self::Stored {
        self.map(Store::store)
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        match value {
            Some(item) => Some(Some(T::restore(item, source)?)),
            None => Some(None),
        }
    }
}

impl<T: Store + Clone> Store for Arc<T> {
    type Stored = T::Stored;
    fn store(self) -> Self::Stored {
        Arc::unwrap_or_clone(self).store()
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        T::restore(value, source).map(Arc::new)
    }
}

impl<T: Store> Store for HashMap<String, T> {
    type Stored = BTreeMap<String, T::Stored>;
    fn store(self) -> Self::Stored {
        self.into_iter()
            .map(|(key, value)| (key, value.store()))
            .collect()
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        value
            .into_iter()
            .map(|(key, item)| Some((key, T::restore(item, source)?)))
            .collect()
    }
}

impl<T: Store> Store for BTreeMap<String, T> {
    type Stored = BTreeMap<String, T::Stored>;
    fn store(self) -> Self::Stored {
        self.into_iter()
            .map(|(key, value)| (key, value.store()))
            .collect()
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        value
            .into_iter()
            .map(|(key, item)| Some((key, T::restore(item, source)?)))
            .collect()
    }
}

impl Store for HashSet<String> {
    type Stored = BTreeSet<String>;
    fn store(self) -> Self::Stored {
        self.into_iter().collect()
    }
    fn restore(value: Self::Stored, _: &Source<'_>) -> Option<Self> {
        Some(value.into_iter().collect())
    }
}

same!(BTreeSet<String>, (String, Vec<String>));

#[derive(Serialize, Deserialize)]
struct ByteSpan(u32, u32);

impl Store for Span {
    type Stored = ByteSpan;
    fn store(self) -> ByteSpan {
        ByteSpan(self.start(), self.end())
    }
    fn restore(ByteSpan(start, end): ByteSpan, source: &Source<'_>) -> Option<Self> {
        (start <= end && end <= source.len).then(|| Self::new(start, end))
    }
}

#[derive(Serialize, Deserialize)]
struct ByteOffset(u32);

impl Store for u32 {
    type Stored = ByteOffset;
    fn store(self) -> ByteOffset {
        ByteOffset(self)
    }
    fn restore(ByteOffset(offset): ByteOffset, source: &Source<'_>) -> Option<Self> {
        (offset <= source.len).then_some(offset)
    }
}

// List every field explicitly. Exhaustive destructuring makes additions to the
// live records a compile error until the persistence boundary accounts for them.
macro_rules! row {
    ($stored:ident for $live:ident { $($field:ident: $ty:ty,)* } $($skip:ident = $value:expr,)*) => {
        #[derive(Serialize, Deserialize)]
        pub(super) struct $stored { $($field: <$ty as Store>::Stored,)* }

        impl Positions for $stored {
            fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
                $(self.$field.relocate(offset);)*
            }
        }

        impl Store for $live {
            type Stored = $stored;
            fn store(self) -> $stored {
                let Self { $($field,)* $($skip: _,)* } = self;
                $stored { $($field: $field.store(),)* }
            }
            fn restore(stored: $stored, source: &Source<'_>) -> Option<Self> {
                Some(Self {
                    $($field: <$ty>::restore(stored.$field, source)?,)*
                    $($skip: restore_field!($skip, source, $value),)*
                })
            }
        }
    };
}

macro_rules! restore_field {
    (uri, $source:ident, $value:expr) => {
        $source.uri.to_owned()
    };
    ($field:ident, $source:ident, $value:expr) => {
        $value
    };
}

macro_rules! variants {
    ($stored:ident for $live:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Serialize, Deserialize)]
        enum $stored { $($variant),+ }

        no_positions!($stored);
        impl Store for $live {
            type Stored = $stored;
            fn store(self) -> $stored {
                match self { $(Self::$variant => $stored::$variant),+ }
            }
            fn restore(stored: $stored, _: &Source<'_>) -> Option<Self> {
                Some(match stored { $($stored::$variant => Self::$variant),+ })
            }
        }
    };
}

variants!(StoredDefinitionAbortKind for DefinitionAbortKind {
    MissingMember,
    DestinationExists,
    RenameToItself,
});

variants!(StoredMemberSide for MemberSide {
    Instance,
    ClassObject,
});

variants!(StoredClassCommandFallback for ClassCommandFallback {
    None,
    ConstructsNamedInstance,
});

variants!(StoredMetaclassProvenance for MetaclassProvenance {
    StandIn,
    Observed,
});

variants!(StoredMixinSlot for MixinSlot { AsCreated, Prepended, Written });

variants!(StoredAutoPathForm for AutoPathForm {
    Append,
    Assign,
});

variants!(StoredEnsembleSubcommandProvenance for EnsembleSubcommandProvenance {
    Map,
    Subcommands,
    Exports,
});

variants!(StoredTokenType for TokenType {
    Esc,
    Str,
    Cmd,
    Var,
    Sep,
    Eol,
    Eof,
    Comment,
    Expand,
    ExprSugar,
});

variants!(StoredDefinedSymbolKind for DefinedSymbolKind {
    Test,
    Constraint,
    Matcher,
    Event,
});

#[derive(Serialize, Deserialize)]
enum StoredPathConstantValue {
    Raw { text: String, literal: bool },
    Declared,
    Poisoned,
}

no_positions!(StoredPathConstantValue);

impl Store for PathConstantValue {
    type Stored = StoredPathConstantValue;
    fn store(self) -> Self::Stored {
        match self {
            Self::Raw { text, literal } => StoredPathConstantValue::Raw { text, literal },
            Self::Declared => StoredPathConstantValue::Declared,
            Self::Poisoned => StoredPathConstantValue::Poisoned,
        }
    }
    fn restore(value: Self::Stored, _: &Source<'_>) -> Option<Self> {
        Some(match value {
            StoredPathConstantValue::Raw { text, literal } => Self::Raw { text, literal },
            StoredPathConstantValue::Declared => Self::Declared,
            StoredPathConstantValue::Poisoned => Self::Poisoned,
        })
    }
}

#[derive(Serialize, Deserialize)]
enum StoredEnsembleTable {
    Exports(String),
    Explicit(Vec<(String, String, StoredEnsembleSubcommandProvenance, bool)>),
}

no_positions!(StoredEnsembleTable);

impl Store for EnsembleTable {
    type Stored = StoredEnsembleTable;
    fn store(self) -> Self::Stored {
        match self {
            Self::Exports(ns) => StoredEnsembleTable::Exports(ns),
            Self::Explicit(entries) => StoredEnsembleTable::Explicit(
                entries
                    .into_iter()
                    .map(|(sub, entry)| (sub, entry.target, entry.provenance.store(), entry.baked))
                    .collect(),
            ),
        }
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        Some(match value {
            StoredEnsembleTable::Exports(ns) => Self::Exports(ns),
            StoredEnsembleTable::Explicit(entries) => Self::Explicit(
                entries
                    .into_iter()
                    .map(|(sub, target, provenance, baked)| {
                        let provenance = EnsembleSubcommandProvenance::restore(provenance, source)?;
                        let entry = EnsembleSubcommandTarget {
                            target,
                            provenance,
                            baked,
                        };
                        Some((sub, entry))
                    })
                    .collect::<Option<_>>()?,
            ),
        })
    }
}

#[derive(Serialize, Deserialize)]
enum StoredFactoryWord {
    Literal { text: String, token: StoredToken },
    CallerSplice(usize),
}

impl Positions for StoredFactoryWord {
    fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
        if let Self::Literal { token, .. } = self {
            token.relocate(offset);
        }
    }
}

impl Store for FactoryWord {
    type Stored = StoredFactoryWord;
    fn store(self) -> Self::Stored {
        match self {
            Self::Literal { text, token } => StoredFactoryWord::Literal {
                text,
                token: token.store(),
            },
            Self::CallerSplice(index) => StoredFactoryWord::CallerSplice(index),
        }
    }
    fn restore(value: Self::Stored, source: &Source<'_>) -> Option<Self> {
        Some(match value {
            StoredFactoryWord::Literal { text, token } => Self::Literal {
                text,
                token: Token::restore(token, source)?,
            },
            StoredFactoryWord::CallerSplice(index) => Self::CallerSplice(index),
        })
    }
}

row!(StoredToken for Token {
    kind: TokenType,
    span: Span,
    content_offset: u8,
    in_quote: bool,
} );

row!(StoredArity for Arity {
    min: u16,
    max: u16,
    step: u16,
    also_exact: Option<u16>,
} );

row!(StoredParamDef for ParamDef {
    name: String,
    has_default: bool,
    default_value: Option<String>,
} );

variants!(StoredItemKind for ItemKind {
    Proc, Class, Method, Namespace, Alias, Ensemble,
});

row!(StoredItemId for ItemId {
    kind: ItemKind,
    key: String,
});

row!(StoredItemSig for ItemSig {
    id: ItemId,
    namespace: String,
    params: Vec<ParamDef>,
    params_computed: bool,
    name_span: Span,
});

row!(StoredItem for Item {
    sig: ItemSig,
    body_span: Option<Span>,
});

row!(StoredItemTree for ItemTree {
    items: Vec<Item>,
    class_factories: Arc<BTreeMap<String, ClassFactory>>,
});

pub(super) fn encode_item_tree(tree: ItemTree) -> Option<Vec<u8>> {
    postcard::to_allocvec(&tree.store()).ok()
}

pub(super) fn inspect_item_tree(
    encoded: &[u8],
) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
    let stored: StoredItemTree = postcard::from_bytes(encoded)?;
    Ok(serde_json::to_value(stored)?)
}

pub(super) fn decode_item_tree(encoded: &[u8], len: u32) -> Option<ItemTree> {
    ItemTree::restore(
        postcard::from_bytes(encoded).ok()?,
        &Source { uri: "", len },
    )
}

pub(super) fn encode_class_factories(
    factories: Option<&BTreeMap<String, ClassFactory>>,
) -> Option<Vec<u8>> {
    postcard::to_allocvec(&factories.cloned().store()).ok()
}

impl Store for DiagCode {
    type Stored = String;

    fn store(self) -> String {
        self.to_string()
    }

    fn restore(value: String, _: &Source<'_>) -> Option<Self> {
        value.parse().ok()
    }
}

variants!(StoredSeverity for Severity {
    Hint, Suggestion, Info, Warning, Error,
});

variants!(StoredFixSafety for FixSafety {
    SemanticsEquivalent, BehaviourHardening, StyleOnly, RequiresReview,
});

row!(StoredCodeFix for CodeFix {
    span: Span,
    new_text: String,
    description: String,
    safety: FixSafety,
});

row!(StoredCompilerCheck for CompilerCheck {
    span: Span,
    code: DiagCode,
    category: String,
    severity: Severity,
    message: String,
    replacement: Option<String>,
    fixes: Vec<CodeFix>,
});

#[derive(Serialize, Deserialize)]
struct StoredOptimisation {
    code: String,
    message: String,
    span: ByteSpan,
    replacement: String,
    group: Option<u32>,
    hint_only: bool,
}

impl Store for Optimisation {
    type Stored = StoredOptimisation;

    fn store(self) -> StoredOptimisation {
        StoredOptimisation {
            code: self.code.store(),
            message: self.message,
            span: self.span.store(),
            replacement: self.replacement,
            group: self.group,
            hint_only: self.hint_only,
        }
    }

    fn restore(saved: StoredOptimisation, source: &Source<'_>) -> Option<Self> {
        Some(Self {
            code: DiagCode::restore(saved.code, source)?,
            message: saved.message,
            span: Span::restore(saved.span, source)?,
            replacement: saved.replacement,
            group: saved.group,
            hint_only: saved.hint_only,
        })
    }
}

pub(super) fn encode_compiler_diagnostics(
    checks: Vec<CompilerCheck>,
    optimisations: Vec<Optimisation>,
) -> Option<Vec<u8>> {
    postcard::to_allocvec(&(checks.store(), optimisations.store())).ok()
}

pub(super) fn decode_compiler_diagnostics(
    raw: &[u8],
    len: u32,
) -> Option<(Vec<CompilerCheck>, Vec<Optimisation>)> {
    let (checks, optimisations) = postcard::from_bytes(raw).ok()?;
    let source = Source { uri: "", len };
    Some((
        Vec::restore(checks, &source)?,
        Vec::restore(optimisations, &source)?,
    ))
}

row!(StoredClassFactory for ClassFactory {
    root_metaclass: String,
    overrides: BTreeMap<String, ManufacturerSpec>,
    exported_manufacturers: BTreeSet<String>,
    unknown_binds_instance: bool,
} );

row!(StoredManufacturerSpec for ManufacturerSpec {
    name_arg: usize,
    body_arg: usize,
    injected: Option<Vec<FactoryMember>>,
} );

row!(StoredFactoryMember for FactoryMember {
    words: Vec<FactoryWord>,
} );

row!(StoredDefinitionAbort for DefinitionAbort {
    kind: DefinitionAbortKind,
    member: String,
    span: Span,
} );

row!(StoredRenamedMember for RenamedMember {
    source: String,
    destination: String,
    side: MemberSide,
    destination_span: Span,
    blocked: Vec<String>,
} );

row!(StoredMemberRetractionRecord for MemberRetractionRecord {
    member: String,
    side: MemberSide,
    arrival: Option<String>,
    arrival_span: Option<Span>,
} );

row!(StoredMethodDef for MethodDef {
    name: String,
    params: Vec<ParamDef>,
    params_computed: bool,
    name_span: Span,
    body_span: Span,
    kind: String,
    is_self_method: bool,
    visibility: String,
    doc: String,
    forward_target: Option<(String, Vec<String>)>,
} );

row!(StoredPropertyDef for PropertyDef {
    name: String,
    name_span: Span,
    kind: String,
    has_getter: bool,
    has_setter: bool,
} );

// Receiver creation ordering comes from the live document.
row!(StoredClassDef for ClassDef {
    name: String,
    qualified_name: String,
    name_span: Span,
    body_span: Span,
    metaclass: String,
    metaclass_provenance: MetaclassProvenance,
    superclasses: Vec<String>,
    mixins: Vec<String>,
    mixin_slot: MixinSlot,
    methods: HashMap<String, MethodDef>,
    class_methods: HashMap<String, MethodDef>,
    constructors: Vec<MethodDef>,
    destructor: Option<MethodDef>,
    variables: Vec<String>,
    properties: HashMap<String, PropertyDef>,
    filters: Vec<String>,
    class_filters: Vec<String>,
    exports: HashSet<String>,
    unexports: HashSet<String>,
    class_exports: HashSet<String>,
    class_unexports: HashSet<String>,
    retracted_members: Vec<MemberRetractionRecord>,
    definition_aborts: Vec<DefinitionAbort>,
    renamed_members: Vec<RenamedMember>,
    linked_members: HashMap<String, String>,
    doc: String,
    via_define: bool,
    inheritance_unknown: bool,
    class_command_fallback: ClassCommandFallback,
    member_set_incomplete: bool,
    class_object_relations: Vec<String>,
    factory: Option<ClassFactory>,
} creation_offset = None,);

row!(StoredAutoPathEntry for AutoPathEntry {
    raw_path: String,
    range: Span,
    form: AutoPathForm,
} );

row!(StoredPathConstantWrite for PathConstantWrite {
    name: String,
    ns: String,
    at: u32,
    value: PathConstantValue,
} );

row!(StoredProc for WorkspaceProc {
    name: String,
    qualified_name: String,
    param_count: usize,
    arity: tcl_registry::Arity,
    name_span: Span,
    nested: bool,
} uri = (),);

row!(StoredClass for WorkspaceClass {
    name: String,
    qualified_name: String,
    name_span: Span,
    superclasses: Vec<String>,
    mixins: Vec<String>,
    methods: Vec<WorkspaceMethod>,
    exports: Vec<String>,
    unexports: Vec<String>,
    class_exports: Vec<String>,
    class_unexports: Vec<String>,
    retracted_members: Vec<MemberRetractionRecord>,
    via_define: bool,
    metaclass: String,
    bare_word_construction: bool,
    constructor_spans: Vec<Span>,
    record: Arc<ClassDef>,
    object_methods: Vec<String>,
} uri = (),);

row!(StoredMethod for WorkspaceMethod {
    name: String,
    kind: String,
    exported: bool,
    private: bool,
    is_self_method: bool,
    name_span: Span,
} );

row!(StoredInvocation for WorkspaceInvocation {
    name: String,
    resolution_candidates: Vec<String>,
    resolved_user_definition: Option<String>,
    range: Span,
    indirect: bool,
    rename_safe: bool,
    ensemble_dispatch:
        Option<tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance>,
    dispatch_heads: Vec<String>,
    enclosing_body: Option<Span>,
} uri = (),);

row!(StoredDefinedSymbol for WorkspaceDefinedSymbol {
    name: String,
    qualified_name: String,
    kind: tcl_registry::DefinedSymbolKind,
    name_span: Span,
} uri = (),);

row!(StoredVariable for WorkspaceVariable {
    name: String,
    qualified_name: String,
    name_span: Span,
} uri = (),);

row!(StoredVariableRef for WorkspaceVariableRef {
    qualified_name: String,
    span: Span,
} uri = (),);

row!(StoredVariableAlias for WorkspaceVariableAlias {
    qualified_name: String,
} uri = (),);

row!(StoredNamespaceRef for WorkspaceNamespaceRef {
    qualified_name: String,
    span: Span,
    declares: bool,
} uri = (),);

row!(StoredTestNameUse for TestNameUse {
    kind: DefinedSymbolKind,
    name: String,
    span: Span,
    spelled: bool,
    defines: bool,
} );

row!(StoredTestName for WorkspaceTestName {
    name: TestNameUse,
} uri = (),);

row!(StoredSource for WorkspaceSource {
    raw_path: String,
    range: Span,
    is_literal: bool,
    site_namespace: String,
    enclosing_body: Option<Span>,
} uri = (),);

row!(StoredPackagePrefer for WorkspacePackagePrefer {
    at: u32,
    enclosing_body: Option<Span>,
} uri = (),);

row!(StoredPackageRequire for WorkspacePackageRequire {
    name: String,
    version: Option<String>,
    exact: bool,
    at: u32,
    enclosing_body: Option<Span>,
    conditional: bool,
} uri = (),);

row!(StoredPackageProvide for WorkspacePackageProvide {
    name: String,
    at: u32,
    conditional: bool,
} uri = (),);

row!(StoredPackageIfneeded for WorkspacePackageIfneeded {
    name: String,
} uri = (),);

row!(StoredCommandLink for WorkspaceCommandLink {
    linked_qname: String,
    target_qname: String,
    target_span: Option<Span>,
    nested: bool,
    at: u32,
    import_gate: Option<WorkspaceImportGate>,
    lives_with: Option<String>,
} uri = (),);

row!(StoredImportGate for WorkspaceImportGate {
    source_ns: String,
    name: String,
    at: u32,
    enclosing_body: Option<Span>,
    forced: bool,
} );

row!(StoredGlobImport for WorkspaceGlobImport {
    ns: String,
    source_ns: String,
    tail_pattern: String,
    at: u32,
    enclosing_body: Option<Span>,
    forced: bool,
} uri = (),);

row!(StoredNamespaceForget for WorkspaceNamespaceForget {
    ns: String,
    source_ns: Option<String>,
    pattern: String,
    at: u32,
} uri = (),);

row!(StoredCommandDeletion for WorkspaceCommandDeletion {
    qualified_name: String,
    at: u32,
} uri = (),);

row!(StoredCommandRetirement for WorkspaceCommandRetirement {
    qualified_name: String,
    at: u32,
} uri = (),);

row!(StoredNamespaceExport for WorkspaceNamespaceExport {
    ns: String,
    pattern: String,
    at: u32,
    range: Span,
    clears: bool,
    enclosing_body: Option<Span>,
} uri = (),);

row!(StoredEnsemble for WorkspaceEnsemble {
    ensemble: String,
    at: u32,
    enclosing_body: Option<Span>,
    table: EnsembleTable,
    prefixless: bool,
    parameters: Option<u32>,
} uri = (),);

row!(StoredObjectCommand for WorkspaceObjectCommand {
    name: String,
} uri = (),);

row!(DocumentFacts for DocumentRecords {
    dialect: String,
    procs: Vec<WorkspaceProc>,
    classes: Vec<WorkspaceClass>,
    variables: Vec<WorkspaceVariable>,
    variable_refs: Vec<WorkspaceVariableRef>,
    variable_aliases: Vec<WorkspaceVariableAlias>,
    namespace_refs: Vec<WorkspaceNamespaceRef>,
    test_names: Vec<WorkspaceTestName>,
    invocations: Vec<WorkspaceInvocation>,
    sources: Vec<WorkspaceSource>,
    path_constant_assignments: Vec<tcl_compiler::auto_path_eval::PathConstantWrite>,
    package_requires: Vec<WorkspacePackageRequire>,
    package_provides: Vec<WorkspacePackageProvide>,
    package_ifneededs: Vec<WorkspacePackageIfneeded>,
    package_prefers: Vec<WorkspacePackagePrefer>,
    command_links: Vec<WorkspaceCommandLink>,
    glob_imports: Vec<WorkspaceGlobImport>,
    namespace_exports: Vec<WorkspaceNamespaceExport>,
    ensembles: Vec<WorkspaceEnsemble>,
    object_commands: Vec<WorkspaceObjectCommand>,
    namespace_forgets: Vec<WorkspaceNamespaceForget>,
    command_deletions: Vec<WorkspaceCommandDeletion>,
    command_retirements: Vec<WorkspaceCommandRetirement>,
    defined_symbols: Vec<WorkspaceDefinedSymbol>,
    unlisted_definitions: Vec<DefinedSymbolKind>,
} contributes_auto_path = false,);

pub(super) fn encode_diagnostic_inputs(records: &DocumentRecords) -> Option<Vec<u8>> {
    // The full report consults the index for source/package inheritance, the
    // command name set, exports and command settlement. Occurrence tables
    // belong to navigation. In particular, the incremental analyser may
    // record different local occurrences from the standalone open seed.
    let mut classes: Vec<_> = records
        .classes
        .iter()
        .map(|row| (&row.qualified_name, row.name_span.start()))
        .collect();
    classes.sort_unstable();
    let mut namespaces: Vec<_> = records
        .namespace_refs
        .iter()
        .filter(|row| row.declares)
        .map(|row| &row.qualified_name)
        .collect();
    namespaces.sort_unstable();
    namespaces.dedup();
    // Aliases and renames originate in maps. Their effective target after
    // ordered settlement is fingerprinted separately by the snapshot.
    let mut links = records
        .command_links
        .iter()
        .map(|row| postcard::to_allocvec(&row.clone().store()))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    links.sort_unstable();
    let mut retirements = records
        .command_retirements
        .iter()
        .map(|row| (&row.qualified_name, row.at))
        .collect::<Vec<_>>();
    retirements.sort_unstable();
    let mut test_names = (records.defined_symbols.iter())
        .filter(|symbol| {
            matches!(
                symbol.kind,
                DefinedSymbolKind::Constraint | DefinedSymbolKind::Matcher
            )
        })
        .map(|symbol| (symbol.kind.label(), &symbol.name))
        .collect::<Vec<_>>();
    test_names.sort_unstable();
    test_names.dedup();
    postcard::to_allocvec(&(
        &records.dialect,
        records.contributes_auto_path,
        records.procs.clone().store(),
        classes,
        namespaces,
        records.sources.clone().store(),
        records.path_constant_assignments.clone().store(),
        (
            records.package_requires.clone().store(),
            records.package_provides.clone().store(),
            records.package_ifneededs.clone().store(),
            records.package_prefers.clone().store(),
        ),
        (
            links,
            records.glob_imports.clone().store(),
            records.namespace_exports.clone().store(),
            records.namespace_forgets.clone().store(),
            records.command_deletions.clone().store(),
            retirements,
        ),
        test_names,
        records.unlisted_definitions.clone().store(),
    ))
    .ok()
}

pub(super) fn encode_class_facts(
    classes: &tcl_compiler::analyser::WorkspaceClassDefs,
) -> Option<Vec<u8>> {
    postcard::to_allocvec(&classes.clone().store()).ok()
}

/// The standalone records and resolver inputs from one disk-only analysis.
/// The URI and revision come from the publisher; neither is part of the blob.
#[derive(Serialize, Deserialize)]
pub(super) struct SeedFacts {
    records: DocumentFacts,
    auto_path: Vec<StoredAutoPathEntry>,
}

impl SeedFacts {
    pub(super) fn from_seed(seed: DiskIndexSeed) -> Self {
        Self {
            records: std::sync::Arc::unwrap_or_clone(seed.records).store(),
            auto_path: seed.auto_path.store(),
        }
    }

    pub(super) fn into_seed(self, uri: &str, len: u32) -> Option<DiskIndexSeed> {
        let source = Source { uri, len };
        let auto_path: Vec<_> = Vec::restore(self.auto_path, &source)?;
        let mut records = DocumentRecords::restore(self.records, &source)?;
        records.contributes_auto_path = !auto_path.is_empty();
        Some(DiskIndexSeed {
            records: std::sync::Arc::new(records),
            auto_path,
        })
    }
}

// Every fact is owned by the innermost command that contains all its
// positions. The file-level chunk (start zero) holds cross-command facts
// and rows with no source position. The placement sequence retains the
// producer's ordering even when its rows straddle several chunks.
/// Spatial placement of the typed chunks in a saved workspace file.
#[derive(Serialize, Deserialize)]
pub struct SeedLayout {
    pub(super) dialect: String,
    unlisted_definitions: Vec<StoredDefinedSymbolKind>,
    pub(super) chunks: Vec<ChunkLocation>,
    pub(super) placement: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct ChunkLocation {
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) blob: Option<u128>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct ChunkFacts {
    facts: Vec<Fact>,
}

impl ChunkFacts {
    pub(super) fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }
}

macro_rules! fact_tables {
    ($($variant:ident: $field:ident => $ty:ty,)+) => {
        #[derive(Serialize, Deserialize)]
        enum Fact {
            $($variant($ty),)+
            Class(Box<StoredClass>),
            AutoPath(StoredAutoPathEntry),
        }

        impl Fact {
            fn relocate(&mut self, offset: &mut impl FnMut(u32) -> u32) {
                match self {
                    $(Self::$variant(row) => row.relocate(offset),)+
                    Self::Class(row) => row.relocate(offset),
                    Self::AutoPath(row) => row.relocate(offset),
                }
            }
        }

        impl SeedFacts {
            pub(super) fn into_chunks(
                self,
                source: &str,
            ) -> Option<(SeedLayout, Vec<ChunkFacts>)> {
                let len = u32::try_from(source.len()).ok()?;
                let dialect = self.records.dialect;
                let unlisted_definitions = self.records.unlisted_definitions;
                let grammar = tcl_registry::model::ingress::resolve_environment(&dialect).grammar();
                let mut locations = vec![location(Span::new(0, len))];
                let tree = commands(source, 0, grammar, 0, &mut locations);
                let mut chunks: Vec<_> = (0..locations.len()).map(|_| ChunkFacts::default()).collect();
                let mut placement = Vec::new();
                let mut place = |mut fact: Fact| -> Option<()> {
                    let mut lower = u32::MAX;
                    let mut upper = 0;
                    fact.relocate(&mut |offset| {
                        lower = lower.min(offset);
                        upper = upper.max(offset);
                        offset
                    });
                    let index = if lower <= upper {
                        tree.containing(lower, upper, &locations)
                    } else {
                        0
                    };
                    let start = locations[index].start;
                    fact.relocate(&mut |offset| offset - start);
                    chunks[index].facts.push(fact);
                    placement.push(u32::try_from(index).ok()?);
                    Some(())
                };
                $(for row in self.records.$field { place(Fact::$variant(row))?; })+
                for row in self.records.classes { place(Fact::Class(Box::new(row)))?; }
                for row in self.auto_path { place(Fact::AutoPath(row))?; }
                Some((SeedLayout { dialect, unlisted_definitions, chunks: locations, placement }, chunks))
            }

            pub(super) fn from_chunks(
                layout: SeedLayout,
                chunks: Vec<ChunkFacts>,
            ) -> Option<Self> {
                if layout.chunks.len() != chunks.len() {
                    return None;
                }
                let mut chunks = chunks.into_iter().map(|chunk| chunk.facts.into_iter()).collect::<Vec<_>>();
                let mut seed = Self {
                    records: DocumentFacts { dialect: layout.dialect, unlisted_definitions: layout.unlisted_definitions, classes: Vec::new(), $($field: Vec::new(),)+ },
                    auto_path: Vec::new(),
                };
                for index in layout.placement {
                    let index = index as usize;
                    let location = layout.chunks.get(index)?;
                    let mut fact = chunks.get_mut(index)?.next()?;
                    let mut valid = true;
                    fact.relocate(&mut |offset| {
                        if offset > location.end.saturating_sub(location.start) {
                            valid = false;
                        }
                        location.start.saturating_add(offset)
                    });
                    if !valid { return None; }
                    match fact {
                        $(Fact::$variant(row) => seed.records.$field.push(row),)+
                        Fact::Class(row) => seed.records.classes.push(*row),
                        Fact::AutoPath(row) => seed.auto_path.push(row),
                    }
                }
                chunks.iter_mut().all(|chunk| chunk.next().is_none()).then_some(seed)
            }
        }
    };
}

fact_tables! {
    Proc: procs => StoredProc,
    Variable: variables => StoredVariable,
    VariableRef: variable_refs => StoredVariableRef,
    VariableAlias: variable_aliases => StoredVariableAlias,
    NamespaceRef: namespace_refs => StoredNamespaceRef,
    Invocation: invocations => StoredInvocation,
    Source: sources => StoredSource,
    PathConstant: path_constant_assignments => StoredPathConstantWrite,
    PackageRequire: package_requires => StoredPackageRequire,
    PackageProvide: package_provides => StoredPackageProvide,
    PackageIfneeded: package_ifneededs => StoredPackageIfneeded,
    PackagePrefer: package_prefers => StoredPackagePrefer,
    CommandLink: command_links => StoredCommandLink,
    GlobImport: glob_imports => StoredGlobImport,
    NamespaceExport: namespace_exports => StoredNamespaceExport,
    Ensemble: ensembles => StoredEnsemble,
    ObjectCommand: object_commands => StoredObjectCommand,
    NamespaceForget: namespace_forgets => StoredNamespaceForget,
    CommandDeletion: command_deletions => StoredCommandDeletion,
    CommandRetirement: command_retirements => StoredCommandRetirement,
    DefinedSymbol: defined_symbols => StoredDefinedSymbol,
    TestName: test_names => StoredTestName,
}

fn location(span: Span) -> ChunkLocation {
    ChunkLocation {
        start: span.start(),
        end: span.end(),
        blob: None,
    }
}

#[derive(Default)]
struct CommandChunks(Vec<(usize, CommandChunks)>);

impl CommandChunks {
    fn containing(&self, lower: u32, upper: u32, locations: &[ChunkLocation]) -> usize {
        let past = self
            .0
            .partition_point(|(index, _)| locations[*index].start <= lower);
        if let Some((index, children)) = past.checked_sub(1).and_then(|prior| self.0.get(prior))
            && upper <= locations[*index].end
        {
            let inner = children.containing(lower, upper, locations);
            return if inner == 0 { *index } else { inner };
        }
        0
    }
}

fn commands(
    source: &str,
    base: u32,
    grammar: tcl_dialect::LexerGrammar,
    depth: usize,
    locations: &mut Vec<ChunkLocation>,
) -> CommandChunks {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    use tcl_lexer::LexerConfig;

    let config = if depth == 0 {
        LexerConfig::for_file_grammar(grammar)
    } else {
        LexerConfig::from_grammar(grammar)
    };
    let mut chunks = CommandChunks::default();
    let source_map = tcl_lexer::SourceMap::new(source);
    for command in segment_commands_with_offset_and_config(source, 0, config) {
        let span = command.execution_span(source);
        let index = locations.len();
        let mut row = location(span);
        row.start += base;
        row.end += base;
        locations.push(row);
        // Literal wrappers group nested commands into reusable chunks.
        let mut children = CommandChunks::default();
        let words = command.texts.iter().map(String::as_str).collect::<Vec<_>>();
        let name = match words.as_slice() {
            // registry-axis-ok: irreducible — literal wrapper shapes for storage layout only; until never
            ["namespace" | "::namespace", "eval", name, _]
            // registry-axis-ok: irreducible — literal wrapper shapes for storage layout only; until never
            | ["oo::class" | "::oo::class", "create", name, _]
            // registry-axis-ok: irreducible — literal wrapper shapes for storage layout only; until never
            | ["oo::define" | "::oo::define", name, _] => Some(*name),
            _ => None,
        };
        if depth < 32
            && !command.is_partial
            && name.is_some_and(|name| !name.contains(['$', '[']))
            && command.single_token_word.last() == Some(&true)
            && let Some(token) = command.argv.last().filter(|tok| tok.kind == TokenType::Str)
        {
            let start = base + token.span.start() + u32::from(token.content_offset);
            children = commands(
                source_map.token_text(*token),
                start,
                grammar,
                depth + 1,
                locations,
            );
        }
        chunks.0.push((index, children));
    }
    chunks
}

pub(super) fn trace(tracer: &mut serde_reflection::Tracer) -> serde_reflection::Result<()> {
    tracer.trace_simple_type::<StoredDefinitionAbortKind>()?;
    tracer.trace_simple_type::<StoredMemberSide>()?;
    tracer.trace_simple_type::<StoredClassCommandFallback>()?;
    tracer.trace_simple_type::<StoredMetaclassProvenance>()?;
    tracer.trace_simple_type::<StoredMixinSlot>()?;
    tracer.trace_simple_type::<StoredAutoPathForm>()?;
    tracer.trace_simple_type::<StoredEnsembleSubcommandProvenance>()?;
    tracer.trace_simple_type::<StoredEnsembleTable>()?;
    tracer.trace_simple_type::<StoredTokenType>()?;
    tracer.trace_simple_type::<StoredDefinedSymbolKind>()?;
    tracer.trace_simple_type::<StoredFactoryWord>()?;
    tracer.trace_simple_type::<StoredPathConstantValue>()?;
    tracer.trace_simple_type::<Fact>()?;
    tracer.trace_simple_type::<ChunkFacts>()?;
    tracer.trace_simple_type::<SeedLayout>()?;
    Ok(())
}
