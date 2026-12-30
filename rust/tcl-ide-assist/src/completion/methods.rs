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

//! Method candidates for class commands, object instances and registry-modelled classes.

use super::{
    CompletionEdit, CompletionItem, CompletionKind, FilteredCandidates, decorate_fuzzy_items,
    filter_candidates, insertable_source_word,
};
use rustc_hash::FxHashSet;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::document_floor::DocumentFloor;
use tcl_ide_names::method_receivers::MethodBucket;
use tcl_ide_names::original_oo;
use tcl_registry::definer::MethodReach;
use tcl_registry::facts::FactView;

/// Class-command declaration candidates. This does not select an executed
/// method provider or model a maker/default delegate's native attachment.
pub(super) fn original_class_method_items(
    analysis: &AnalysisResult,
    root: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    partial: &str,
) -> Vec<CompletionItem> {
    original_method_candidate_items(
        analysis,
        root,
        partial,
        tcl_model::class_members::MemberSide::ClassObject,
    )
}

pub(super) fn original_method_candidate_items(
    analysis: &AnalysisResult,
    root: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    partial: &str,
    side: tcl_model::class_members::MemberSide,
) -> Vec<CompletionItem> {
    original_method_candidate_items_at(analysis, root, partial, side, None)
}

pub(super) fn original_instance_method_candidate_items_at(
    analysis: &AnalysisResult,
    root: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    source: &str,
    cursor: u32,
    partial: &str,
    edit_context: Option<(&str, u32, u32)>,
) -> Vec<CompletionItem> {
    let own = match original_oo::own_object_completion_methods(analysis, source, cursor) {
        std::ops::ControlFlow::Break(Some(own)) => own,
        std::ops::ControlFlow::Break(None) => return Vec::new(),
        std::ops::ControlFlow::Continue(()) => Vec::new(),
    };
    let receiver = edit_context
        .and_then(|_| original_oo::instance_completion_source(analysis, source, cursor));
    if receiver
        .as_ref()
        .is_some_and(|receiver| receiver.class().declaration_site() != root.declaration_site())
    {
        return Vec::new();
    }
    rank_original_method_candidates(
        partial,
        original_method_candidate_items_with_own_at(
            analysis,
            root,
            "",
            tcl_model::class_members::MemberSide::Instance,
            MethodReach::ObjectCommand,
            OriginalMethodEditContext {
                position: edit_context,
                receiver: receiver.as_ref(),
            },
            &own,
        ),
    )
}

pub(super) fn original_method_candidate_items_at(
    analysis: &AnalysisResult,
    root: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    partial: &str,
    side: tcl_model::class_members::MemberSide,
    edit_context: Option<(&str, u32, u32)>,
) -> Vec<CompletionItem> {
    rank_original_method_candidates(
        partial,
        original_method_candidate_items_with_own_at(
            analysis,
            root,
            "",
            side,
            MethodReach::ObjectCommand,
            OriginalMethodEditContext {
                position: edit_context,
                receiver: None,
            },
            &[],
        ),
    )
}

/// Self-dispatch (`my`) candidates: every method of the class whose member
/// body holds the cursor, unexported ones included. Outside a member body
/// there is no receiver, so nothing is offered.
pub(super) fn self_dispatch_method_items(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
    line: u32,
    partial: &str,
    reach: MethodReach,
) -> Vec<CompletionItem> {
    use tcl_diagnostics::analyser::class_hierarchy::SourceMemberKind;
    use tcl_model::class_members::MemberSide;
    let Some(input) = analysis.resolved_input.as_ref() else {
        return Vec::new();
    };
    let Some((class, member, _)) =
        tcl_diagnostics::analyser::class_hierarchy::original_source_member_at(
            analysis,
            &tcl_lexer::SourceImage::document(source),
            input.lexer_config(),
            cursor,
        )
    else {
        return Vec::new();
    };
    let side = match member {
        SourceMemberKind::Method { side, .. } | SourceMemberKind::NativeMethod { side, .. } => side,
        SourceMemberKind::Special(_) => MemberSide::Instance,
    };
    let Some(root) = single_class_declaration(analysis, &class) else {
        return Vec::new();
    };
    rank_original_method_candidates(
        partial,
        original_method_candidate_items_with_own_at(
            analysis,
            root,
            "",
            side,
            reach,
            OriginalMethodEditContext {
                position: Some((source, cursor, line)),
                receiver: None,
            },
            &[],
        ),
    )
}

/// The methods a call by name reaches on `class` or its instances.
pub(super) fn dispatched_method_items(
    analysis: &AnalysisResult,
    class: &str,
    side: tcl_model::class_members::MemberSide,
    reach: MethodReach,
) -> Vec<CompletionItem> {
    single_class_declaration(analysis, class).map_or_default(|root| {
        original_method_candidate_items_with_own_at(
            analysis,
            root,
            "",
            side,
            reach,
            OriginalMethodEditContext {
                position: None,
                receiver: None,
            },
            &[],
        )
    })
}

/// The class methods that `metaclass` gives each class it makes.
pub(super) fn class_command_makers(metaclass: &str) -> Vec<&'static str> {
    let makers = tcl_registry::definer::tcloo_instance_creators(metaclass);
    makers
        .unwrap_or(&["create", "new"])
        .iter()
        .copied()
        .chain(["destroy"])
        .collect()
}

/// The one creating declaration of `qualified_name`; `oo::define` extension
/// stubs stand aside when the creation site is in this document.
fn single_class_declaration<'a>(
    analysis: &'a AnalysisResult,
    qualified_name: &str,
) -> Option<
    &'a tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
> {
    let named = analysis
        .original_class_declarations()
        .filter(|record| record.metadata().qualified_name == qualified_name)
        .collect::<Vec<_>>();
    let created = named
        .iter()
        .copied()
        .filter(|record| !record.metadata().via_define)
        .collect::<Vec<_>>();
    match (named.as_slice(), created.as_slice()) {
        ([only], _) | (_, [only]) => Some(only),
        _ => None,
    }
}

/// Rank only the authenticated source method universe. Matching insertion
/// spellings retains escaped-name prefixes; shared fuzzy ranking is UI advice.
fn rank_original_method_candidates(
    partial: &str,
    items: Vec<CompletionItem>,
) -> Vec<CompletionItem> {
    let FilteredCandidates {
        mut candidates,
        fuzzy,
    } = filter_candidates(partial, items, |item| {
        if item.insert_text.starts_with(partial) {
            item.insert_text.as_str()
        } else {
            item.label.as_str()
        }
    });
    if fuzzy {
        decorate_fuzzy_items(&mut candidates, partial);
    }
    candidates
}

#[derive(Clone, Copy)]
struct OriginalMethodEditContext<'a, 'b> {
    position: Option<(&'a str, u32, u32)>,
    receiver: Option<&'a original_oo::instance_completion::InstanceCompletionSource<'b>>,
}

fn original_method_candidate_items_with_own_at(
    analysis: &AnalysisResult,
    root: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    partial: &str,
    side: tcl_model::class_members::MemberSide,
    reach: MethodReach,
    edit_context: OriginalMethodEditContext<'_, '_>,
    own: &[original_oo::OwnObjectMethodCandidate<'_>],
) -> Vec<CompletionItem> {
    use tcl_binding::command_binding::class_metadata::original_instance_metadata_order;
    use tcl_model::class_members::MemberSide;
    let providers = original_instance_metadata_order(analysis, root).unwrap_or_else(|| vec![root]);
    if side == MemberSide::Instance
        && providers.iter().any(|provider| {
            !provider
                .metadata()
                .original_properties
                .side_matches_producer_input(side, analysis)
        })
    {
        return Vec::new();
    }
    let mut names = Vec::<(
        tcl_core_types::NameBytes,
        tcl_syntax::naming::NamePolicyProtocol,
    )>::new();
    let mut items = Vec::new();
    extend_original_own_method_items(analysis, partial, edit_context, own, &mut names, &mut items);
    for provider in providers.iter().copied() {
        let detail = if provider.declaration_site() == root.declaration_site() {
            "method — source declaration candidate".to_owned()
        } else {
            format!(
                "method — source declaration candidate, inherited from {}",
                provider.metadata().qualified_name
            )
        };
        for method in provider
            .metadata()
            .original_members
            .methods(side)
            .into_iter()
            .flatten()
        {
            if (reach == MethodReach::ObjectCommand && !method.exported())
                || (side == MemberSide::ClassObject
                    && provider.declaration_site() != root.declaration_site()
                    && match method.name_purpose() {
                        tcl_registry::definer::DefinitionMemberNamePurpose::TclOoMethod => {
                            !method.native_class_delegate()
                        }
                        tcl_registry::definer::DefinitionMemberNamePurpose::SourceValue => {
                            method.metadata().is_self_method
                        }
                    })
            {
                continue;
            }
            let input = method.original_name_input();
            let key = (
                tcl_core_types::NameBytes::from(input.bytes()),
                input.policy(),
            );
            if names.contains(&key) {
                continue;
            }
            let Some(spelling) = original_oo::method_word(&method) else {
                continue;
            };
            let label = original_oo::method_label(&method);
            if !label.starts_with(partial) && !spelling.starts_with(partial) {
                continue;
            }
            let Some(item) = original_method_candidate_item(
                analysis,
                input.bytes(),
                input.policy(),
                label,
                spelling,
                edit_context,
                &detail,
            ) else {
                continue;
            };
            names.push(key);
            items.push(item);
        }
        extend_original_property_method_items(
            analysis,
            provider,
            side,
            partial,
            edit_context,
            &mut names,
            &mut items,
        );
    }
    if side == MemberSide::Instance {
        extend_builtin_instance_method_items(analysis, &providers, partial, reach, &mut items);
    } else if original_oo_class_command(analysis, root.metadata()) {
        extend_class_command_items(root.metadata(), partial, &mut items);
    }
    items.sort_by(|left, right| left.label.cmp(&right.label));
    items
}

/// `new` and `create`, as far as the class still exports them.
fn extend_class_command_items(
    class: &tcl_binding::declarations::ClassDef,
    partial: &str,
    items: &mut Vec<CompletionItem>,
) {
    for name in class_command_makers(&class.metaclass) {
        if name.starts_with(partial)
            && !class.class_unexports.contains(name)
            && items.iter().all(|item| item.label != name)
        {
            items.push(CompletionItem {
                label: name.to_owned(),
                insert_text: name.to_owned(),
                kind: CompletionKind::Function,
                detail: Some("method — of every class".to_owned()),
                ..CompletionItem::default()
            });
        }
    }
}

/// Whether `class` is a `TclOO` class, whose command makes its objects.
fn original_oo_class_command(
    analysis: &AnalysisResult,
    class: &tcl_binding::declarations::ClassDef,
) -> bool {
    tcl_ide_names::workspace_classes::class_definition_grammar(analysis, class)
        .is_some_and(|grammar| grammar.profile.has_native_definition_workers())
}

/// The family's exported built-in object methods (`destroy` for `TclOO`),
/// which every instance answers through its own command, from the registry.
/// The nearest provider in resolution order that exports or unexports the
/// name decides its visibility, as `info object methods $o -all` reports.
fn extend_builtin_instance_method_items(
    analysis: &AnalysisResult,
    providers: &[&tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >],
    partial: &str,
    reach: MethodReach,
    items: &mut Vec<CompletionItem>,
) {
    use tcl_registry::definer::BuiltinMethodReceiver;
    let Some(root) = providers.first() else {
        return;
    };
    let Some(grammar) =
        tcl_ide_names::workspace_classes::class_definition_grammar(analysis, root.metadata())
    else {
        return;
    };
    for builtin in grammar.builtin_object_methods {
        let exported = providers
            .iter()
            .find_map(|provider| {
                let class = provider.metadata();
                if class.unexports.contains(builtin.name) {
                    Some(false)
                } else if class.exports.contains(builtin.name) {
                    Some(true)
                } else {
                    None
                }
            })
            .unwrap_or(true);
        if (reach == MethodReach::ObjectCommand && !exported)
            || !builtin.name.starts_with(partial)
            || items.iter().any(|item| item.label == builtin.name)
            || grammar
                .builtin_object_method(builtin.name, reach)
                .is_none_or(|method| method.receiver != BuiltinMethodReceiver::AnyObject)
        {
            continue;
        }
        items.push(CompletionItem {
            label: builtin.name.to_owned(),
            insert_text: builtin.name.to_owned(),
            kind: CompletionKind::Function,
            detail: Some(format!("method — {}", builtin.detail)),
            ..CompletionItem::default()
        });
    }
}

fn original_method_candidate_item(
    analysis: &AnalysisResult,
    bytes: &[u8],
    policy: tcl_syntax::naming::NamePolicyProtocol,
    label: String,
    spelling: String,
    edit_context: OriginalMethodEditContext<'_, '_>,
    detail: &str,
) -> Option<CompletionItem> {
    let text_edit = if let Some((source, cursor, line)) = edit_context.position {
        let (span, new_text) = if let Some(receiver) = edit_context.receiver {
            receiver.selector_replacement(source, cursor, bytes, policy)?
        } else {
            original_oo::method_selector_replacement(analysis, source, cursor, bytes, policy)?
        };
        let index = tcl_lexer::LineIndex::new(source);
        let start = index.position_at_utf16(span.start(), source);
        let end = index.position_at_utf16(span.end(), source);
        if start.line != line || end.line != line {
            return None;
        }
        Some(CompletionEdit {
            start_char: start.character.get(),
            end_char: end.character.get(),
            new_text,
        })
    } else {
        None
    };
    Some(CompletionItem {
        label,
        insert_text: spelling,
        text_edit,
        kind: CompletionKind::Function,
        detail: Some(detail.to_owned()),
        ..CompletionItem::default()
    })
}

pub(super) fn method_completions(
    analysis: &AnalysisResult,
    registry: FactView<'_>,
    class_q: &str,
    bucket: MethodBucket,
    partial: &str,
    object_state: Option<&tcl_diagnostics::analyser::ObjectMemberState>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let all = method_items(
        analysis,
        Some(registry),
        class_q,
        bucket,
        object_state,
        profile,
    )?;
    let FilteredCandidates {
        candidates: items,
        fuzzy,
    } = filter_candidates(partial, all, |item| item.label.as_str());
    (!fuzzy && !items.is_empty()).then_some(items)
}

/// Readonly method suggestions preserve source side, provider order and visibility.
/// Named source members require their current selected original name operand;
/// registry, generated and per-object suggestions retain separate producers.
pub(super) fn method_items(
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
    class_q: &str,
    bucket: MethodBucket,
    object_state: Option<&tcl_diagnostics::analyser::ObjectMemberState>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let object_members = if bucket == MethodBucket::Instance {
        match object_state {
            Some(state) => Some(analysis.logical_source_object_member_state(state)?),
            None => None,
        }
    } else {
        None
    };
    if !analysis.all_classes.contains_key(class_q) {
        // An external catalogue cannot supply the source object's own masks.
        if object_members.is_some() {
            return None;
        }
        return registry_method_items(analysis, registry?, class_q, profile);
    }
    let exports = object_members
        .as_ref()
        .into_iter()
        .flat_map(tcl_diagnostics::analyser::LogicalSourceObjectMembers::export_names)
        .collect::<FxHashSet<_>>();
    let unexports = object_members
        .as_ref()
        .into_iter()
        .flat_map(tcl_diagnostics::analyser::LogicalSourceObjectMembers::unexport_names)
        .collect::<FxHashSet<_>>();
    let hierarchy = analysis.class_hierarchy();
    let mro = hierarchy
        .mro_map
        .get(class_q)
        .cloned()
        .unwrap_or_else(|| vec![class_q.to_string()]);
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let mut items: Vec<CompletionItem> = Vec::new();
    // Per-object members first — `TclOO` layers an `oo::objdefine`d method
    // ahead of the class chain, so the receiver's own members claim their
    // names before any class provider.
    if bucket == MethodBucket::Instance
        && let (Some(state), Some(members)) = (object_state, object_members.as_ref())
    {
        layer_per_object_members(state, members, &mut seen, &mut items)?;
    }
    for cls in &mro {
        let Some(cd) = analysis.all_classes.get(cls) else {
            continue;
        };
        let bucketed: Vec<(&String, &tcl_binding::declarations::MethodDef)> = match bucket {
            MethodBucket::Instance => cd.methods.iter().collect(),
            MethodBucket::Class => cd
                .class_methods
                .iter()
                .filter(|(_, m)| cls.as_str() == class_q || !m.is_self_method)
                .collect(),
        };
        // Per-object visibility flips override the declared state for this
        // receiver: an `oo::objdefine … export` revives an unexported class
        // member, an `… unexport` masks an exported one.
        let flipped = |name: &str, declared_public: bool| {
            if exports.contains(name) {
                true
            } else if unexports.contains(name) {
                false
            } else {
                declared_public
            }
        };
        let side = match bucket {
            MethodBucket::Instance => tcl_model::class_members::MemberSide::Instance,
            MethodBucket::Class => tcl_model::class_members::MemberSide::ClassObject,
        };
        let mut methods = bucketed
            .into_iter()
            .filter(|(name, method)| flipped(name, method.visibility == "public"))
            .filter_map(|(_, method)| analysis.logical_source_member_insertion(cd, side, method))
            .collect::<Vec<_>>();
        methods.sort_by(|left, right| left.name().cmp(right.name()));
        for method in methods {
            let name = method.name();
            let provider = cls.as_str();
            if !seen.insert(name.to_owned()) {
                continue;
            }
            let detail = if provider == class_q {
                format!("method — {class_q}")
            } else {
                format!("method — inherited from {provider}")
            };
            items.push(CompletionItem {
                label: name.to_owned(),
                insert_text: method.source_word().to_owned(),
                kind: CompletionKind::Function,
                detail: Some(detail),
                ..CompletionItem::default()
            });
        }
    }
    extend_generated_method_items(analysis, registry, class_q, bucket, &mut seen, &mut items);
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

/// Own names and visibility masks require the same current original source state.
fn layer_per_object_members(
    state: &tcl_diagnostics::analyser::ObjectMemberState,
    members: &tcl_diagnostics::analyser::LogicalSourceObjectMembers<'_>,
    seen: &mut FxHashSet<String>,
    items: &mut Vec<CompletionItem>,
) -> Option<()> {
    let mut methods = state.methods.values().collect::<Vec<_>>();
    methods.sort_by(|left, right| left.name.cmp(&right.name));
    for method in methods {
        let spelling = members.source_word(method)?;
        if method.name.contains('\0') {
            return None;
        }
        if !seen.insert(method.name.clone()) || method.visibility != "public" {
            continue;
        }
        items.push(CompletionItem {
            label: method.name.clone(),
            insert_text: spelling,
            kind: CompletionKind::Function,
            detail: Some("method — per-object (oo::objdefine)".to_owned()),
            ..CompletionItem::default()
        });
    }
    Some(())
}

/// Catalogue name data uses the actual retained source grammar, not a runtime name recipe.
pub(super) fn source_method_name_word(analysis: &AnalysisResult, name: &str) -> Option<String> {
    let input = analysis.resolved_input.as_ref()?;
    if analysis.body_lexer_config != Some(input.lexer_config()) || name.contains('\0') {
        return None;
    }
    tcl_syntax::word_rules::lexical_unicode_source_word(name, input.lexer_config())
}

pub(super) fn generated_property_method_items(
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
    class_q: &str,
) -> Vec<CompletionItem> {
    let Some(registry) = registry else {
        return Vec::new();
    };
    if analysis
        .resolved_registry()
        .is_none_or(|actual| actual.snapshot().semantic_key() != registry.snapshot().semantic_key())
    {
        return Vec::new();
    }
    let Some(class) = analysis.all_classes.get(class_q) else {
        return Vec::new();
    };
    if analysis.logical_source_class_declaration(class).is_none() {
        return Vec::new();
    }
    let hierarchy = analysis.class_hierarchy();
    let providers = hierarchy
        .mro_map
        .get(class_q)
        .cloned()
        .unwrap_or_else(|| vec![class_q.to_owned()]);
    if providers
        .iter()
        .filter_map(|name| analysis.all_classes.get(name))
        .any(|provider| {
            analysis
                .logical_source_class_declaration(provider)
                .is_none()
        })
    {
        return Vec::new();
    }
    hierarchy
        .property_accessor_methods(Some(registry), class_q)
        .into_iter()
        .filter_map(|name| {
            let insert_text = source_method_name_word(analysis, name)?;
            Some(CompletionItem {
                label: name.to_owned(),
                insert_text,
                kind: CompletionKind::Function,
                detail: Some("method — generated property accessor".to_owned()),
                ..CompletionItem::default()
            })
        })
        .collect()
}

/// Every instance method/subcommand item for a *registry*-modelled class:
/// a tcllib-style factory (`report::report`, `struct::graph` — a distinct
/// `ObjectClassSpec`) or a Tk/ttk widget (self-referential — `class_q`
/// names its own `CommandSpec`, whose `subcommands` *is* its instance
/// dispatch table).  Tries the dedicated object class first since that is
/// the precise, intended shape; the self-referential widget case falls
/// back to the class's own `CommandSpec` when it has no separate
/// `ObjectClassSpec` (matching [`CommandRegistry::instance_methods`]). The
/// registry also applies the owning package's lifecycle floor before returning
/// a row, so Tk 9.1-only methods cannot leak into an older resolved profile.
/// Fragment matching happens in [`method_completions`].
pub(super) fn registry_method_items(
    analysis: &AnalysisResult,
    registry: FactView<'_>,
    class_q: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    // naming.consumer.original-receiver-completion-domain
    // docs/design/analysis/name-resolution-proofs/original-receiver-completion-domain.md
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    let floor = DocumentFloor::new(analysis, profile);
    let context = floor.context()?;
    let spec = context.resolve_spec(registry, class_q)?;
    let methods = registry.instance_method_providers_for_descriptor_at(
        spec,
        Some(context.authoring_query()),
        |owner| {
            context
                .resolve_spec(registry, owner.name)
                .filter(|selected| std::ptr::eq(*selected, owner))
                .map(|selected| floor.for_spec(selected))
        },
    );
    let mut items: Vec<CompletionItem> = methods
        .into_iter()
        .filter_map(|(_owner, method)| {
            let insert_text = source_method_name_word(analysis, method.name)?;
            Some(CompletionItem {
                label: method.name.to_owned(),
                insert_text,
                kind: CompletionKind::Function,
                detail: Some(format!("method — {class_q}")),
                documentation: (!method.detail.is_empty()).then(|| method.detail.to_owned()),
                ..CompletionItem::default()
            })
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

fn extend_original_own_method_items(
    analysis: &AnalysisResult,
    partial: &str,
    edit_context: OriginalMethodEditContext<'_, '_>,
    own: &[original_oo::OwnObjectMethodCandidate<'_>],
    names: &mut Vec<(
        tcl_core_types::NameBytes,
        tcl_syntax::naming::NamePolicyProtocol,
    )>,
    items: &mut Vec<CompletionItem>,
) {
    for candidate in own {
        let input = candidate.input();
        // A private own name blocks the identical class candidate, even when
        // its source reporting label or insertion spelling collides.
        names.push((
            tcl_core_types::NameBytes::from(input.bytes()),
            input.policy(),
        ));
        if !candidate.exported()
            || !candidate
                .metadata()
                .name_purpose()
                .admits(input.policy().recipe(), input.bytes())
        {
            continue;
        }
        let declaration = candidate.metadata().declaration().original_word();
        let Some(spelling) = tcl_syntax::backslash::native_literal_source_word(
            input.bytes(),
            declaration.image().channel(),
            declaration.config(),
            input.policy().string_protocol(),
        ) else {
            continue;
        };
        let spelling = insertable_source_word(spelling, input.bytes(), declaration.config());
        let label =
            std::str::from_utf8(input.bytes()).map_or_else(|_| spelling.clone(), str::to_owned);
        if !label.starts_with(partial) && !spelling.starts_with(partial) {
            continue;
        }
        if let Some(item) = original_method_candidate_item(
            analysis,
            input.bytes(),
            input.policy(),
            label,
            spelling,
            edit_context,
            "method — per-object declaration candidate",
        ) {
            items.push(item);
        }
    }
}

fn extend_generated_method_items(
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
    class_q: &str,
    bucket: MethodBucket,
    seen: &mut FxHashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    if bucket == MethodBucket::Instance {
        for item in generated_property_method_items(analysis, registry, class_q) {
            if seen.insert(item.label.clone()) {
                items.push(item);
            }
        }
    }
    // The universal object method (present on every instance, never on a
    // class command).
    if bucket == MethodBucket::Instance && seen.insert("destroy".to_string()) {
        items.push(CompletionItem {
            label: "destroy".to_string(),
            insert_text: "destroy".to_string(),
            kind: CompletionKind::Function,
            detail: Some("method — oo::object builtin".to_string()),
            ..CompletionItem::default()
        });
    }
}

fn extend_original_property_method_items(
    analysis: &AnalysisResult,
    provider: &tcl_binding::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_binding::declarations::ClassDef,
    >,
    side: tcl_model::class_members::MemberSide,
    partial: &str,
    edit_context: OriginalMethodEditContext<'_, '_>,
    names: &mut Vec<(
        tcl_core_types::NameBytes,
        tcl_syntax::naming::NamePolicyProtocol,
    )>,
    items: &mut Vec<CompletionItem>,
) {
    use tcl_model::class_members::MemberSide;
    if side == MemberSide::Instance
        && let Some(properties) = provider
            .metadata()
            .original_properties
            .properties_for_analysis(side, analysis)
    {
        for property in properties {
            let key = property.declaration().name_input();
            for name in property.accessor_methods() {
                // This is selected Registry-authored metadata, separate
                // from the property's counted name and native table state.
                let identity = (
                    tcl_core_types::NameBytes::from(name.as_bytes()),
                    key.policy(),
                );
                if names.contains(&identity) || !name.starts_with(partial) {
                    continue;
                }
                let Some(spelling) = tcl_syntax::backslash::native_literal_source_word(
                    name.as_bytes(),
                    key.source_image().channel(),
                    key.lexer_config(),
                    key.policy().string_protocol(),
                ) else {
                    continue;
                };
                let spelling =
                    insertable_source_word(spelling, name.as_bytes(), key.lexer_config());
                let Some(item) = original_method_candidate_item(
                    analysis,
                    name.as_bytes(),
                    key.policy(),
                    (*name).to_owned(),
                    spelling,
                    edit_context,
                    "method — property declaration candidate",
                ) else {
                    continue;
                };
                names.push(identity);
                items.push(item);
            }
        }
    }
}
