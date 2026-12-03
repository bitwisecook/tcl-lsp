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

//! Dictionary scope entry and completion-sensitive physical-cell writeback.

use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::var_resolve::{
    ContentsPresence, ResolveContext, VariableProofRelocation, resolve_literal_access,
};
use tcl_names::place::{Place, PlaceKind};
use tcl_registry::InvocationArguments;
use tcl_registry::dictionary_scope::{
    DictionaryMissingKey, DictionaryScopeBindings, DictionaryScopePlan,
};
use tcl_registry::facts::FactView;

/// One wrapper source instruction in its actual variable activation.
/// Equal byte offsets in derived sources or sibling frames are not equal scopes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DictionaryScopeId {
    /// Typed source instance and wrapper offset.
    pub site: tcl_names::command::CommandAllocationSite,
    /// Actual selected activation; global frames are distinguished by source site.
    pub activation: Option<String>,
}

impl DictionaryScopeId {
    /// Relocate exact store sites and activation allocations without erasing source identity.
    #[must_use]
    pub fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        let mut id = self.clone();
        id.site.offset = relocation.source_offset(id.site.offset);
        if let Some(activation) = &mut id.activation
            && let Some(replacement) = relocation.activations.get(activation)
        {
            activation.clone_from(replacement);
        }
        id
    }
}

/// Recover a scope identity from the original wrapper's actual source provenance.
#[must_use]
pub fn scope_id(
    tokens: &crate::command_binding::ir::CommandTokens,
    state: &ResolveContext,
) -> Option<DictionaryScopeId> {
    let region = tokens.evaluated_body()?;
    let original = &region.scope.as_ref()?.invocation;
    Some(DictionaryScopeId {
        site: tcl_names::command::CommandAllocationSite {
            source: std::sync::Arc::clone(original.source_binding()?.source_origin()?),
            offset: region.source.span.start(),
        },
        activation: state.activation.clone(),
    })
}

/// Inputs retained across body execution; addresses are selected afresh at each phase.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DictionaryScopeActivation {
    /// Authored mapping, dialect and completion contract.
    pub plan: DictionaryScopePlan,
    /// Frozen dictionary variable NAME, independently of its current binding.
    pub dictionary_name: String,
    /// Frozen subdictionary path.
    pub path: Vec<String>,
    /// Original key/name mappings; unknown dict-with keysets remain absent.
    pub bindings: Option<Vec<(String, String)>>,
    /// Physical cell read on entering the wrapper.
    pub entry_read: Place,
    /// Physical entry stores, removals and reads, in selected scope state.
    pub entry_effects: DictionaryScopeEffects,
}

/// Physical effects of one reached dictionary phase; uncertain stores are clobbers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct DictionaryScopeEffects {
    /// Cells read at this phase, independently of original argv evaluation.
    pub reads: Vec<Place>,
    /// Proven successful contents stores.
    pub writes: Vec<Place>,
    /// Cells destroyed without producing a contents value.
    pub destructions: Vec<Place>,
    /// May stores or callback effects, never a strong contents definition.
    pub clobbers: Vec<Place>,
}

impl DictionaryScopeActivation {
    /// Relocate physical input proof while retaining frozen value names.
    #[must_use]
    pub fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        let mut relocated = self.clone();
        relocated.entry_read = relocation.place(&self.entry_read);
        for places in [
            &mut relocated.entry_effects.reads,
            &mut relocated.entry_effects.writes,
            &mut relocated.entry_effects.destructions,
            &mut relocated.entry_effects.clobbers,
        ] {
            for place in places {
                *place = relocation.place(place);
            }
        }
        relocated
    }
}

/// Selection includes actual dictionary shape and reached entry stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictionaryScopeEntry {
    /// Mapping is active; value uncertainty stays in the physical state.
    Entered(Box<DictionaryScopeActivation>),
    /// Known missing or malformed input prevents body entry.
    Invalid,
    /// Frozen operands or observer effects are not representable.
    Unknown,
}

/// Writeback outcome, independently of the body's completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictionaryScopeFinish {
    /// This completion does not reach writeback, or the dictionary was removed.
    Skipped,
    /// Successful completion wrote these selected physical cells.
    Written(Vec<Place>),
    /// Known malformed current dictionary/path prevents successful writeback.
    Invalid,
    /// Observer or address uncertainty requires the actual provider.
    Unknown,
}

type Pairs = Vec<(String, String)>;

fn parse_dictionary(value: &str, dialect: tcl_native_model::InvocationDialect) -> Option<Pairs> {
    let items: Vec<String> =
        tcl_syntax::word_rules::WordValueRules::from_grammar(&dialect.lexer_grammar)
            .split_list(value)
            .ok()?
            .into_iter()
            .map(std::borrow::Cow::into_owned)
            .collect();
    if !items.len().is_multiple_of(2) {
        return None;
    }
    let keys: Vec<_> = items.iter().step_by(2).collect();
    Some(
        tcl_syntax::value::canonical_dict_slots(keys)
            .into_iter()
            .map(|(first, last)| (items[first * 2].clone(), items[last * 2 + 1].clone()))
            .collect(),
    )
}

fn selected_dictionary(
    value: &str,
    path: &[String],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<Pairs> {
    let mut dictionary = parse_dictionary(value, dialect)?;
    for key in path {
        let value = dictionary
            .iter()
            .find(|(candidate, _)| candidate == key)?
            .1
            .clone();
        dictionary = parse_dictionary(&value, dialect)?;
    }
    Some(dictionary)
}

/// Possible source-phase contents changes, without body entry or successful stores.
pub(crate) struct OriginalDictionaryScopeMayFootprint {
    pub(crate) clobbers: Vec<Place>,
}

/// Project selected original mapping names without treating source evidence as entry.
/// Missing or malformed contents retain possible-name uncertainty; reached entry
/// still independently returns `Invalid` for those physical inputs.
pub(crate) fn original_dictionary_scope_may_footprint(
    state: &ResolveContext,
    phase: &tcl_registry::dictionary_scope::AuthoredDictionaryScopeSourcePhase,
    arguments: InvocationArguments<'_>,
    registry: FactView<'_>,
) -> Option<OriginalDictionaryScopeMayFootprint> {
    let plan = phase.plan();
    if state.dynamic_bindings
        || state.dynamic_traces
        || !state.traced.is_empty()
        || arguments.dialect() != Some(plan.dialect)
    {
        return None;
    }
    let name = arguments.literal_at(plan.dictionary_argument)?;
    let read = resolve_literal_access(
        name,
        state,
        false,
        registry,
        tcl_registry::TraceOperation::Read,
    );
    if read.dynamic || read.observed || read.kind == PlaceKind::Unknown {
        return None;
    }
    let names = match &plan.bindings {
        DictionaryScopeBindings::Pairs(indices) => Some(
            indices
                .iter()
                .map(|&(_, name)| arguments.literal_at(name).map(str::to_owned))
                .collect::<Option<Vec<_>>>()?,
        ),
        DictionaryScopeBindings::AllKeys(indices) => {
            let path = indices
                .iter()
                .map(|&index| arguments.literal_at(index).map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            state
                .literal_contents_at(&read, registry)
                .and_then(|value| selected_dictionary(value, &path, plan.dialect))
                .map(|pairs| pairs.into_iter().map(|(key, _)| key).collect())
        }
    };
    let clobbers = match names {
        None => vec![tcl_names::place::unknown_top()],
        Some(names) => names
            .into_iter()
            .map(|name| {
                let target = resolve_literal_access(
                    &name,
                    state,
                    false,
                    registry,
                    tcl_registry::TraceOperation::Write,
                );
                if target.dynamic || target.observed || target.kind == PlaceKind::Unknown {
                    tcl_names::place::unknown_top()
                } else {
                    target
                }
            })
            .collect(),
    };
    Some(OriginalDictionaryScopeMayFootprint { clobbers })
}

/// Enter an already selected dictionary wrapper on its body-entry continuation.
/// Literal dictionary bytes establish the original keys; unknown values never
/// manufacture a dict-with keyset. Stores/unsets resolve in native order and
/// unknown observers withdraw later binding evidence.
pub fn enter_dictionary_scope(
    state: &mut ResolveContext,
    plan: &DictionaryScopePlan,
    arguments: InvocationArguments<'_>,
    registry: FactView<'_>,
    source: u32,
) -> DictionaryScopeEntry {
    // The Jim interpreter bypasses the whole epilogue when the body has no
    // bytes. Without that fact a single physical activation cannot promise
    // a definite write on a normally completed route.
    if plan.skips_empty_body() && plan.empty_script.is_none() {
        return DictionaryScopeEntry::Unknown;
    }
    let Some(name) = arguments.literal_at(plan.dictionary_argument) else {
        return DictionaryScopeEntry::Unknown;
    };
    let path = match &plan.bindings {
        DictionaryScopeBindings::Pairs(_) => Vec::new(),
        DictionaryScopeBindings::AllKeys(indices) => {
            let Some(path) = indices
                .iter()
                .map(|&index| arguments.literal_at(index).map(str::to_owned))
                .collect::<Option<Vec<_>>>()
            else {
                return DictionaryScopeEntry::Unknown;
            };
            path
        }
    };
    let entry_read = resolve_literal_access(
        name,
        state,
        false,
        registry,
        tcl_registry::TraceOperation::Read,
    );
    if entry_read.observed || entry_read.kind == PlaceKind::Unknown {
        state.widen();
        return DictionaryScopeEntry::Unknown;
    }
    if state.read_completion(&entry_read) == crate::var_resolve::VariableReadCompletion::Error {
        return DictionaryScopeEntry::Invalid;
    }
    let dictionary = match state.literal_contents_at(&entry_read, registry) {
        Some(value) => match selected_dictionary(value, &path, plan.dialect) {
            Some(dictionary) => Some(dictionary),
            None => return DictionaryScopeEntry::Invalid,
        },
        None => None,
    };
    let bindings = match &plan.bindings {
        DictionaryScopeBindings::Pairs(indices) => {
            let Some(bindings) = indices
                .iter()
                .map(|&(key, name)| {
                    Some((
                        arguments.literal_at(key)?.to_owned(),
                        arguments.literal_at(name)?.to_owned(),
                    ))
                })
                .collect::<Option<Vec<_>>>()
            else {
                return DictionaryScopeEntry::Unknown;
            };
            Some(bindings)
        }
        DictionaryScopeBindings::AllKeys(_) => dictionary.as_ref().map(|pairs| {
            pairs
                .iter()
                .map(|(key, _)| (key.clone(), key.clone()))
                .collect()
        }),
    };
    let mut activation = DictionaryScopeActivation {
        plan: plan.clone(),
        dictionary_name: name.to_owned(),
        path,
        bindings,
        entry_effects: DictionaryScopeEffects {
            reads: vec![entry_read.clone()],
            ..DictionaryScopeEffects::default()
        },
        entry_read,
    };
    let Some(effects) =
        apply_entry_bindings(state, &activation, dictionary.as_ref(), registry, source)
    else {
        return DictionaryScopeEntry::Invalid;
    };
    activation.entry_effects = effects;
    DictionaryScopeEntry::Entered(Box::new(activation))
}

fn apply_entry_bindings(
    state: &mut ResolveContext,
    activation: &DictionaryScopeActivation,
    dictionary: Option<&Pairs>,
    registry: FactView<'_>,
    source: u32,
) -> Option<DictionaryScopeEffects> {
    let mut effects = activation.entry_effects.clone();
    let Some(bindings) = &activation.bindings else {
        state.record_contents_write(&tcl_names::place::unknown_top(), source, true);
        if state.dynamic_traces || !state.traced.is_empty() {
            state.widen();
        }
        effects.clobbers.push(tcl_names::place::unknown_top());
        return Some(effects);
    };
    for (key, name) in bindings {
        let value = dictionary.and_then(|pairs| {
            pairs
                .iter()
                .find(|(candidate, _)| candidate == key)
                .map(|(_, value)| value)
        });
        let missing_unset = dictionary.is_some()
            && value.is_none()
            && activation.plan.missing_key == DictionaryMissingKey::Unset;
        let target = resolve_literal_access(
            name,
            state,
            false,
            registry,
            if missing_unset {
                tcl_registry::TraceOperation::Unset
            } else {
                tcl_registry::TraceOperation::Write
            },
        );
        if target.observed || target.kind == PlaceKind::Unknown {
            effects.clobbers.push(tcl_names::place::unknown_top());
            state.widen();
            continue;
        }
        if value.is_some() && state.store_would_error(&target) {
            return None;
        }
        if let Some(dictionary) = dictionary {
            if let Some((_, value)) = dictionary.iter().find(|(candidate, _)| candidate == key) {
                effects.writes.push(target.clone());
                state.record_contents_write(&target, source, false);
                state.define_literal(name, value, registry);
            } else if activation.plan.missing_key == DictionaryMissingKey::Unset {
                effects.destructions.push(resolve_literal_access(
                    name,
                    state,
                    false,
                    registry,
                    tcl_registry::TraceOperation::Unset,
                ));
                crate::variable_bindings::destroy_literal_binding(state, name, source, registry);
            }
        } else if state.store_would_error(&target) {
            if activation.plan.missing_key == DictionaryMissingKey::Unset {
                effects.destructions.push(target);
                crate::variable_bindings::destroy_literal_binding(state, name, source, registry);
            }
        } else {
            effects.clobbers.push(target.clone());
            let mut defined = state.clone();
            defined.define_unknown_contents(name, registry);
            defined.record_contents_write(&target, source, false);
            if activation.plan.missing_key == DictionaryMissingKey::Unset {
                crate::variable_bindings::destroy_literal_binding(state, name, source, registry);
            }
            state.join(&defined);
        }
    }
    Some(effects)
}

fn update_pair(
    dictionary: &mut Pairs,
    key: &str,
    value: Option<String>,
    layout: tcl_syntax::value::NativeDictionaryLayout,
) {
    if let Some(index) = dictionary
        .iter()
        .position(|(candidate, _)| candidate == key)
    {
        if let Some(value) = value {
            dictionary[index].1 = value;
        } else {
            layout.remove_member(dictionary, index);
        }
    } else if let Some(value) = value {
        dictionary.push((key.to_owned(), value));
    }
}

fn write_path(
    value: &str,
    path: &[String],
    updates: &[(String, Option<String>)],
    dialect: tcl_native_model::InvocationDialect,
) -> Option<String> {
    let layout = dialect.native_dictionary_layout()?;
    let mut dictionary = parse_dictionary(value, dialect)?;
    if let Some((key, rest)) = path.split_first() {
        let index = dictionary
            .iter()
            .position(|(candidate, _)| candidate == key)?;
        dictionary[index].1 = write_path(&dictionary[index].1, rest, updates, dialect)?;
    } else {
        for (key, value) in updates {
            update_pair(&mut dictionary, key, value.clone(), layout);
        }
    }
    String::from_utf8(layout.render(&dictionary)).ok()
}

/// Run a reached epilogue against live bindings and live dictionary contents.
/// The original keyset is retained, but the dictionary address, mapped cell
/// addresses and path contents are selected after the body. A removed root
/// skips writeback; unknown stored values retain an exact root write footprint.
pub fn finish_dictionary_scope(
    state: &mut ResolveContext,
    activation: &DictionaryScopeActivation,
    route: tcl_registry::completion_route::InvocationCompletionRoute,
    registry: FactView<'_>,
    source: u32,
) -> DictionaryScopeFinish {
    if !activation.plan.writeback_routes(route).captured {
        return DictionaryScopeFinish::Skipped;
    }
    let read = resolve_literal_access(
        &activation.dictionary_name,
        state,
        false,
        registry,
        tcl_registry::TraceOperation::Read,
    );
    if read.observed || read.kind == PlaceKind::Unknown {
        state.widen();
        return DictionaryScopeFinish::Unknown;
    }
    if state.contents_presence(&read) == ContentsPresence::Undefined {
        return DictionaryScopeFinish::Skipped;
    }
    let current = state
        .literal_contents_at(&read, registry)
        .map(str::to_owned);
    let updates = read_mapped_contents(state, activation, registry);
    if state.dynamic_bindings {
        return DictionaryScopeFinish::Unknown;
    }
    if activation.plan.skips_empty_body() && updates.as_ref().is_some_and(Vec::is_empty) {
        return DictionaryScopeFinish::Skipped;
    }
    let value = match (current.as_deref(), updates) {
        (Some(current), Some(updates))
            if activation.plan.dialect.native_dictionary_layout().is_some() =>
        {
            match write_path(current, &activation.path, &updates, activation.plan.dialect) {
                Some(value) => Some(value),
                None => return DictionaryScopeFinish::Invalid,
            }
        }
        _ => None,
    };
    let target = resolve_literal_access(
        &activation.dictionary_name,
        state,
        false,
        registry,
        tcl_registry::TraceOperation::Write,
    );
    if target.observed || target.kind == PlaceKind::Unknown {
        state.widen();
        return DictionaryScopeFinish::Unknown;
    }
    if let Some(value) = value {
        state.record_contents_write(&target, source, false);
        state.define_literal(&activation.dictionary_name, &value, registry);
    } else {
        state.define_unknown_contents(&activation.dictionary_name, registry);
        state.record_contents_write(&target, source, false);
    }
    DictionaryScopeFinish::Written(vec![target])
}

fn read_mapped_contents(
    state: &mut ResolveContext,
    activation: &DictionaryScopeActivation,
    registry: FactView<'_>,
) -> Option<Vec<(String, Option<String>)>> {
    let mut updates = Vec::new();
    for (key, name) in activation.bindings.as_ref()? {
        if !activation
            .plan
            .writes_mapped_key(activation.dictionary_name == *key)
        {
            continue;
        }
        let read = resolve_literal_access(
            name,
            state,
            false,
            registry,
            tcl_registry::TraceOperation::Read,
        );
        if read.observed || read.kind == PlaceKind::Unknown {
            state.widen();
            return None;
        }
        let value = match state.contents_presence(&read) {
            ContentsPresence::Defined => {
                Some(state.literal_contents_at(&read, registry)?.to_owned())
            }
            ContentsPresence::Undefined => None,
            ContentsPresence::Unknown | ContentsPresence::DefinedOrUndefined => return None,
        };
        updates.push((key.clone(), value));
    }
    Some(updates)
}

/// Apply a typed dictionary phase without reevaluating wrapper argv or body.
/// The activation site is the original wrapper source, so its keyset survives
/// body mutations and is intersected on physical-context joins.
pub fn transfer_scope_marker(
    state: &mut ResolveContext,
    statement: &crate::command_binding::ir::Statement,
    registry: FactView<'_>,
) -> bool {
    let Some(tokens) = statement.tokens() else {
        return false;
    };
    let Some(marker) = tokens.synthetic else {
        return false;
    };
    if !matches!(
        marker,
        crate::command_binding::ir::SyntheticMarker::DictionaryScopeEntry
            | crate::command_binding::ir::SyntheticMarker::DictionaryScopeWriteback(_)
    ) {
        return false;
    }
    let Some(region) = tokens
        .evaluated_body()
        .and_then(|region| region.scope.as_deref())
    else {
        state.widen();
        return true;
    };
    let source = tokens.evaluated_body().unwrap().source.span.start();
    let Some(id) = scope_id(tokens, state) else {
        state.record_contents_write(&tcl_names::place::unknown_top(), source, true);
        return true;
    };
    match marker {
        crate::command_binding::ir::SyntheticMarker::DictionaryScopeEntry => {
            let words: Vec<_> = region
                .arguments
                .iter()
                .map(|value| {
                    value.as_deref().map_or(
                        tcl_registry::InvocationWord::Dynamic,
                        tcl_registry::InvocationWord::Literal,
                    )
                })
                .collect();
            let arguments =
                InvocationArguments::structured(&words).with_dialect(region.plan.dialect);
            match enter_dictionary_scope(state, &region.plan, arguments, registry, source) {
                DictionaryScopeEntry::Entered(activation) => {
                    state
                        .dictionary_scopes
                        .insert(id.clone(), std::sync::Arc::new(*activation));
                }
                DictionaryScopeEntry::Invalid | DictionaryScopeEntry::Unknown => {
                    state.dictionary_scopes.remove(&id);
                    state.record_contents_write(&tcl_names::place::unknown_top(), source, true);
                }
            }
        }
        crate::command_binding::ir::SyntheticMarker::DictionaryScopeWriteback(route) => {
            if let Some(activation) = state.dictionary_scopes.remove(&id) {
                finish_dictionary_scope(state, &activation, route, registry, source);
            } else {
                state.record_contents_write(&tcl_names::place::unknown_top(), source, true);
            }
        }
        _ => {}
    }
    true
}

/// Project a typed dictionary phase through the same state transition owner.
/// Non-scope statements return no projection; unresolved scope input preserves
/// a may clobber rather than claiming native dispatch or a contents definition.
#[must_use]
pub fn scope_marker_effects(
    statement: &crate::command_binding::ir::Statement,
    state: &ResolveContext,
    registry: FactView<'_>,
) -> Option<DictionaryScopeEffects> {
    let tokens = statement.tokens()?;
    let marker = tokens.synthetic?;
    if !matches!(
        marker,
        crate::command_binding::ir::SyntheticMarker::DictionaryScopeEntry
            | crate::command_binding::ir::SyntheticMarker::DictionaryScopeWriteback(_)
    ) {
        return None;
    }
    let region = tokens.evaluated_body()?;
    let scope = region.scope.as_deref()?;
    let source = region.source.span.start();
    let mut state = state.clone();
    if marker == crate::command_binding::ir::SyntheticMarker::DictionaryScopeEntry {
        let words: Vec<_> = scope
            .arguments
            .iter()
            .map(|value| {
                value.as_deref().map_or(
                    tcl_registry::InvocationWord::Dynamic,
                    tcl_registry::InvocationWord::Literal,
                )
            })
            .collect();
        return Some(
            match enter_dictionary_scope(
                &mut state,
                &scope.plan,
                InvocationArguments::structured(&words).with_dialect(scope.plan.dialect),
                registry,
                source,
            ) {
                DictionaryScopeEntry::Entered(activation) => activation.entry_effects,
                DictionaryScopeEntry::Invalid => DictionaryScopeEffects::default(),
                DictionaryScopeEntry::Unknown => DictionaryScopeEffects {
                    clobbers: vec![tcl_names::place::unknown_top()],
                    ..DictionaryScopeEffects::default()
                },
            },
        );
    }
    let Some(activation) = scope_id(tokens, &state)
        .and_then(|id| state.dictionary_scopes.get(&id))
        .cloned()
    else {
        return Some(DictionaryScopeEffects {
            clobbers: vec![tcl_names::place::unknown_top()],
            ..DictionaryScopeEffects::default()
        });
    };
    let crate::command_binding::ir::SyntheticMarker::DictionaryScopeWriteback(route) = marker
    else {
        return None;
    };
    if !activation.plan.writeback_routes(route).captured {
        return Some(DictionaryScopeEffects::default());
    }
    Some(writeback_effects(
        &mut state,
        &activation,
        route,
        registry,
        source,
    ))
}

fn writeback_effects(
    state: &mut ResolveContext,
    activation: &DictionaryScopeActivation,
    route: tcl_registry::completion_route::InvocationCompletionRoute,
    registry: FactView<'_>,
    source: u32,
) -> DictionaryScopeEffects {
    let mut effects = DictionaryScopeEffects::default();
    effects.reads.push(resolve_literal_access(
        &activation.dictionary_name,
        state,
        false,
        registry,
        tcl_registry::TraceOperation::Read,
    ));
    if state.contents_presence(effects.reads.first().unwrap()) != ContentsPresence::Undefined
        && let Some(bindings) = &activation.bindings
    {
        for (key, name) in bindings {
            if !activation
                .plan
                .writes_mapped_key(activation.dictionary_name == *key)
            {
                continue;
            }
            effects.reads.push(resolve_literal_access(
                name,
                state,
                false,
                registry,
                tcl_registry::TraceOperation::Read,
            ));
        }
    }
    match finish_dictionary_scope(state, activation, route, registry, source) {
        DictionaryScopeFinish::Written(writes) => effects.writes = writes,
        DictionaryScopeFinish::Skipped | DictionaryScopeFinish::Invalid => {}
        DictionaryScopeFinish::Unknown => effects.clobbers.push(tcl_names::place::unknown_top()),
    }
    effects
}
