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

//! Bounded reuse of immutable authored-source interpretations.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

use super::{SourceAnalysisEntry, SourceAnalysisOptions, SourceCommandBindings};
use tcl_names::variable::VariableExecutionFrame;

const MAX_ENTRIES: usize = 16;
const MAX_SOURCE_BYTES: usize = 64 * 1024;
const MAX_POINTS: usize = 4096;

// WORK-only isolation experiment. This changes memo retention, never source
// authority; its workload/report results cannot certify production performance.
fn diagnostic_source_point_memo_bypass() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = tcl_dialect::trace_env::var_os("TCL_LSP_DIAGNOSTIC_SOURCE_POINT_MEMO_BYPASS")
            .is_some_and(|value| value == "1");
        if enabled {
            eprintln!(
                "SOURCE_POINT_MEMO_DIAGNOSTIC bypass=source-point-only otherwise_eligible=true fresh_process_required=true acceptance=forbidden"
            );
        }
        enabled
    })
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct SourceAnalysisCacheKey {
    source: tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    purpose: tcl_lexer::SourceSegmentationPurpose,
    frame: VariableExecutionFrame,
    registry: tcl_registry::RegistrySemanticKey,
    entry: SourceAnalysisEntry,
    /// The fingerprint of the proved operands supplied to the
    /// interpretation; `None` when none are.
    proved: Option<u64>,
}

impl SourceAnalysisCacheKey {
    pub(super) fn at_entry(
        source: &tcl_lexer::SourceImage,
        frame: &VariableExecutionFrame,
        config: tcl_lexer::LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
        options: SourceAnalysisOptions<'_>,
        purpose: tcl_lexer::SourceSegmentationPurpose,
    ) -> Option<Self> {
        // Physical provider currency can change independently of an entry's
        // immutable rows. Such entries require a fresh interpretation.
        if options.native_entry.is_some() || options.unentered {
            return None;
        }
        if options.source_point_entry.is_some() && diagnostic_source_point_memo_bypass() {
            return None;
        }
        Some(Self {
            source: source.clone(),
            config,
            purpose,
            frame: frame.clone(),
            registry: registry.snapshot().semantic_key(),
            entry: SourceAnalysisEntry {
                analyser_source_settings: options.analyser_source_settings.cloned(),
                source_point_entry: options.source_point_entry.cloned(),
                metadata_context: options.retained_metadata_context(),
                hosted_execution_context: options.hosted_execution_context,
                execution_name_policy: options.execution_name_policy,
                logical_source_input: options.logical_source_input.cloned(),
                vendor_source_input: options.vendor_source_input.cloned(),
                compilation_scope: options.compilation_scope,
                invocation_realm: options.invocation_realm,
                native_entry: None,
                stock_tclsh_stdout: options.stock_tclsh_stdout.cloned(),
                incoming_formals: options.incoming_formals.to_vec(),
                declared_commands: options.declared_commands.cloned(),
                trusted_package_loaders: options.trusted_package_loaders.into(),
                trusted_source_modules: options.effective_source_modules().to_vec(),
                unknown_entry: options.unknown_entry,
                host_extensible_command_table: options.host_extensible_command_table,
                invocation_dialect: options.invocation_dialect,
                compiled_variable_provider: options.compiled_variable_provider,
                expression_parser: options.expression_parser,
                native_compilation: options.native_compilation,
            },
            proved: super::fixpoint::current_fingerprint(),
        })
    }
}

// Source-point results and results over the root limits use this lease. Its
// snapshot never owns a lease, and the TLS history retains only Weak ownership
// of this object, so a large interpretation lives no longer than its users.
pub(super) struct SourcePointCacheLease {
    key: SourceAnalysisCacheKey,
    snapshot: SourceCommandBindings,
}
impl std::fmt::Debug for SourcePointCacheLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SourcePointCacheLease")
    }
}

// Nonauthoritative history identity: the point token has exactly the existing
// issued-key Eq, but cannot expose state, serve a hit or reissue an old key.
struct SourcePointHistoryKey {
    source: tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    purpose: tcl_lexer::SourceSegmentationPurpose,
    frame: VariableExecutionFrame,
    registry: tcl_registry::RegistrySemanticKey,
    point: Option<tcl_names::origin::OriginalSourcePointOrigin>,
    entry: SourceAnalysisEntry,
    proved: Option<u64>,
}
impl SourcePointHistoryKey {
    fn new(key: &SourceAnalysisCacheKey) -> Self {
        Self {
            source: key.source.clone(),
            config: key.config,
            purpose: key.purpose,
            frame: key.frame.clone(),
            registry: key.registry.clone(),
            point: key
                .entry
                .source_point_entry
                .as_ref()
                .map(super::OriginalSourcePointEntry::source_origin),
            entry: history_entry(&key.entry),
            proved: key.proved,
        }
    }
    fn matches(&self, key: &SourceAnalysisCacheKey) -> bool {
        self.source == key.source
            && self.config == key.config
            && self.purpose == key.purpose
            && self.frame == key.frame
            && self.registry == key.registry
            && self.proved == key.proved
            && self.entry_matches(&key.entry)
    }
    fn entry_matches(&self, entry: &SourceAnalysisEntry) -> bool {
        let SourceAnalysisEntry {
            analyser_source_settings,
            source_point_entry,
            metadata_context,
            hosted_execution_context,
            execution_name_policy,
            logical_source_input,
            vendor_source_input,
            compilation_scope,
            invocation_realm,
            native_entry,
            stock_tclsh_stdout,
            incoming_formals,
            declared_commands,
            trusted_package_loaders,
            trusted_source_modules,
            unknown_entry,
            host_extensible_command_table,
            invocation_dialect,
            compiled_variable_provider,
            expression_parser,
            native_compilation,
        } = entry;
        let same_point = match (&self.point, source_point_entry) {
            (None, None) => true,
            (Some(origin), Some(point)) => point.matches_origin_token(origin),
            _ => false,
        };
        same_point
            && self.entry.source_point_entry.is_none()
            && &self.entry.metadata_context == metadata_context
            && &self.entry.analyser_source_settings == analyser_source_settings
            && &self.entry.hosted_execution_context == hosted_execution_context
            && &self.entry.execution_name_policy == execution_name_policy
            && &self.entry.logical_source_input == logical_source_input
            && &self.entry.vendor_source_input == vendor_source_input
            && &self.entry.compilation_scope == compilation_scope
            && &self.entry.invocation_realm == invocation_realm
            && &self.entry.native_entry == native_entry
            && &self.entry.stock_tclsh_stdout == stock_tclsh_stdout
            && &self.entry.incoming_formals == incoming_formals
            && &self.entry.declared_commands == declared_commands
            && &self.entry.trusted_package_loaders == trusted_package_loaders
            && &self.entry.trusted_source_modules == trusted_source_modules
            && &self.entry.unknown_entry == unknown_entry
            && &self.entry.host_extensible_command_table == host_extensible_command_table
            && &self.entry.invocation_dialect == invocation_dialect
            && &self.entry.compiled_variable_provider == compiled_variable_provider
            && &self.entry.expression_parser == expression_parser
            && &self.entry.native_compilation == native_compilation
    }
}

fn history_entry(entry: &SourceAnalysisEntry) -> SourceAnalysisEntry {
    let SourceAnalysisEntry {
        analyser_source_settings,
        source_point_entry: _,
        metadata_context,
        hosted_execution_context,
        execution_name_policy,
        logical_source_input,
        vendor_source_input,
        compilation_scope,
        invocation_realm,
        native_entry,
        stock_tclsh_stdout,
        incoming_formals,
        declared_commands,
        trusted_package_loaders,
        trusted_source_modules,
        unknown_entry,
        host_extensible_command_table,
        invocation_dialect,
        compiled_variable_provider,
        expression_parser,
        native_compilation,
    } = entry;
    SourceAnalysisEntry {
        analyser_source_settings: analyser_source_settings.clone(),
        source_point_entry: None,
        metadata_context: metadata_context.clone(),
        hosted_execution_context: *hosted_execution_context,
        execution_name_policy: *execution_name_policy,
        logical_source_input: logical_source_input.clone(),
        vendor_source_input: vendor_source_input.clone(),
        compilation_scope: *compilation_scope,
        invocation_realm: *invocation_realm,
        native_entry: native_entry.clone(),
        stock_tclsh_stdout: stock_tclsh_stdout.clone(),
        incoming_formals: incoming_formals.clone(),
        declared_commands: declared_commands.clone(),
        trusted_package_loaders: trusted_package_loaders.clone(),
        trusted_source_modules: trusted_source_modules.clone(),
        unknown_entry: *unknown_entry,
        host_extensible_command_table: *host_extensible_command_table,
        invocation_dialect: *invocation_dialect,
        compiled_variable_provider: *compiled_variable_provider,
        expression_parser: *expression_parser,
        native_compilation: *native_compilation,
    }
}

enum CacheEntry {
    Root {
        key: SourceAnalysisCacheKey,
        bindings: Arc<SourceCommandBindings>,
    },
    Leased {
        history: SourcePointHistoryKey,
        lease: std::sync::Weak<SourcePointCacheLease>,
        // Intentional bounded keepalive of source identity only, never state.
        _activation_origin: Option<Arc<tcl_names::origin::SourceOriginId>>,
    },
}
impl CacheEntry {
    fn matches(&self, key: &SourceAnalysisCacheKey) -> bool {
        match self {
            Self::Root { key: retained, .. } => retained == key,
            Self::Leased { history, .. } => history.matches(key),
        }
    }
    fn lookup(&self, key: &SourceAnalysisCacheKey) -> Option<SourceCommandBindings> {
        match self {
            Self::Root {
                key: retained,
                bindings,
            } => (retained == key).then(|| bindings.as_ref().clone()),
            Self::Leased { lease, .. } => {
                let lease = lease.upgrade()?;
                // History is never sufficient: authenticate the complete original
                // key against the still-live immutable producer before any facts.
                if &lease.key != key {
                    return None;
                }
                let mut bindings = lease.snapshot.clone();
                bindings.source_point_cache_lease = Some(lease);
                Some(bindings)
            }
        }
    }
}

thread_local! {
    // Root reuse is unchanged. Leased history cannot retain state after the
    // last real bindings/report owner retires; global Eq/Hash stay unchanged.
    static CACHE: RefCell<VecDeque<CacheEntry>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn lookup(key: &SourceAnalysisCacheKey) -> Option<SourceCommandBindings> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = cache.iter().position(|entry| entry.matches(key))?;
        let entry = cache.remove(index)?;
        let bindings = entry.lookup(key);
        cache.push_back(entry);
        bindings
    })
}

pub(super) fn retain(key: SourceAnalysisCacheKey, bindings: &mut SourceCommandBindings) {
    // A controlled partial interpretation never enters either root or point history.
    if tcl_model::analysis_control::interrupted() {
        return;
    }
    let mut snapshot = bindings.clone();
    snapshot.source_point_cache_lease = None;
    let over_root_limits =
        key.source.len() > MAX_SOURCE_BYTES || bindings.points.len() > MAX_POINTS;
    let entry = if key.entry.source_point_entry.is_some() || over_root_limits {
        let history = SourcePointHistoryKey::new(&key);
        let origin = snapshot.root_origin.clone();
        let lease = Arc::new(SourcePointCacheLease { key, snapshot });
        let entry = CacheEntry::Leased {
            history,
            lease: Arc::downgrade(&lease),
            _activation_origin: origin,
        };
        bindings.source_point_cache_lease = Some(lease);
        entry
    } else {
        bindings.source_point_cache_lease = None;
        CacheEntry::Root {
            key,
            bindings: Arc::new(snapshot),
        }
    };
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        {
            let key = match &entry {
                CacheEntry::Root { key, .. } => key,
                CacheEntry::Leased { .. } => {
                    &bindings
                        .source_point_cache_lease
                        .as_ref()
                        .expect("caller owns newly issued lease")
                        .key
                }
            };
            cache.retain(|old| !old.matches(key));
        }
        if cache.len() == MAX_ENTRIES {
            cache.pop_front();
        }
        cache.push_back(entry);
    });
}
