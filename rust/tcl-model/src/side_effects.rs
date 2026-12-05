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

//! Side-effect records: what a command invocation reads and writes, where
//! the data lives, what shape it has and which connection side applies.
//!
//! [`StorageType`] (data shape), [`StorageScope`] (where data lives),
//! [`ConnectionSide`] (F5 proxy context) and [`EffectRegion`] (coarse
//! bitflags for GVN and interprocedural kill checks) are the vocabulary;
//! [`SideEffect`] and [`CommandSideEffects`] compose them into
//! per-invocation facts, and [`CalleeSummary`] is a procedure's summary.
//! The resource a command touches is the registry's
//! [`SideEffectTarget`], the single source of truth for that vocabulary.
//! The classification algorithms stay with the analysis.

use bitflags::bitflags;
use tcl_registry::side_effects::SideEffectTarget;

// StorageType — data shape of a target

/// Data shape of the target being read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageType {
    /// Simple string/integer value (Tcl default representation).
    Scalar,
    /// Tcl list value.
    List,
    /// Tcl dict value (key-value pairs).
    Dict,
    /// Tcl array (associative array of variables, not a value type).
    Array,
    /// Shape cannot be determined statically.
    Unknown,
}

// StorageScope — where data resides

/// Where the data resides at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageScope {
    // Tcl-universal scopes
    /// Local variable inside the current procedure.
    ProcLocal,
    /// Variable in a named Tcl namespace (`namespace eval`).
    Namespace,
    /// Global namespace variable (`::var` or via `global`).
    Global,
    /// Aliased from a caller's frame via `upvar` / `uplevel`.
    Upvar,

    // F5 iRules-specific scopes
    /// iRules event-scoped state (stable within one `when` handler).
    Event,
    /// iRules connection-scoped state (lives for the connection lifetime).
    Connection,
    /// iRules root static namespace cell, persistent within one TMM worker.
    Static,
    /// F5 session table (`table` command). Keyed, with lifetime/timeout.
    SessionTable,
    /// F5 persistence table (`session` / `persist` commands).
    Persistence,
    /// F5 data group / class (read-only at runtime, `class` command).
    DataGroup,

    // External I/O scopes
    /// File on disk (`open` / `puts` / `read` / `close`).
    FileSystem,
    /// Network socket or connection (`socket` / `connect` / `send`).
    NetworkSocket,
    /// Logging destination (`log` / `puts stderr`).
    LogOutput,

    /// Scope cannot be determined statically.
    Unknown,
}

// ConnectionSide — F5 proxy context

/// F5 proxy connection context in which a side effect occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectionSide {
    /// Client-side of the proxy (between client and BIG-IP).
    Client,
    /// Server-side of the proxy (between BIG-IP and pool member).
    Server,
    /// Both sides / the proxy itself (e.g. `table`, connection-wide).
    Both,
    /// No connection context (e.g. `RULE_INIT`, `static::` variables).
    Global,
    /// Not applicable (pure Tcl command, no F5 proxy context).
    None,
}

// EffectRegion — coarse bitflags for GVN / interprocedural kill checks

bitflags! {
    /// Abstract mutable regions used for effect invalidation.
    ///
    /// Coarse view consumed by GVN and interprocedural analysis. The
    /// structured [`SideEffectTarget`] model is authoritative; this
    /// enum exists purely for fast bitwise kill checks.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct EffectRegion: u32 {
        /// No region.
        const NONE               = 0;
        /// Any HTTP state (header, body, status, URI, cookie, method, HTTP/2).
        const HTTP_STATE         = 1 << 0;
        /// Response lifecycle (commit / redirect / respond).
        const RESPONSE_LIFECYCLE = 1 << 1;
        /// Global or namespace-scoped variable state.
        const GLOBAL_STATE       = 1 << 2;
        /// Catch-all for unknown effects.
        const UNKNOWN_STATE      = 1 << 3;
    }
}

/// Map a structured target to a coarse [`EffectRegion`].
#[must_use]
pub fn target_to_region(target: SideEffectTarget, scope: StorageScope) -> EffectRegion {
    match target {
        SideEffectTarget::HttpHeader
        | SideEffectTarget::HttpBody
        | SideEffectTarget::HttpStatus
        | SideEffectTarget::HttpUri
        | SideEffectTarget::HttpCookie
        | SideEffectTarget::HttpMethod
        | SideEffectTarget::Http2State => EffectRegion::HTTP_STATE,
        SideEffectTarget::ResponseCommit => {
            EffectRegion::RESPONSE_LIFECYCLE | EffectRegion::HTTP_STATE
        }
        SideEffectTarget::Variable => match scope {
            StorageScope::Global | StorageScope::Namespace | StorageScope::Static => {
                EffectRegion::GLOBAL_STATE
            }
            StorageScope::ProcLocal | StorageScope::Event | StorageScope::Connection => {
                EffectRegion::NONE
            }
            _ => EffectRegion::UNKNOWN_STATE,
        },
        // External I/O does not mutate compiler-tracked in-memory state.
        SideEffectTarget::FileIo | SideEffectTarget::NetworkIo | SideEffectTarget::LogIo => {
            EffectRegion::NONE
        }
        _ => EffectRegion::UNKNOWN_STATE,
    }
}

// SideEffect, CommandSideEffects

/// One discrete read or write produced by a command invocation.
///
/// A single command may produce multiple [`SideEffect`] instances.
/// For example, `HTTP::header replace Host "example.com"` produces
/// both a read (current header state) and a write (new header
/// value).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SideEffect {
    /// What category of resource is touched.
    pub target: SideEffectTarget,
    /// Whether this effect includes a read from the target.
    pub reads: bool,
    /// Whether this effect includes a write to the target.
    pub writes: bool,
    /// Data shape of the target (scalar, list, dict, array).
    pub storage_type: StorageType,
    /// Where the data resides (proc-local, global, F5 table, …).
    pub scope: StorageScope,
    /// F5 proxy context for this effect.
    pub connection_side: ConnectionSide,
    /// Tcl namespace or F5 protocol namespace (e.g. `"HTTP"`).
    ///
    /// For Tcl variables this is optional presentation of the retained
    /// namespace path (`"::foo::bar"`), never a namespace identity.
    /// For F5 commands this is the protocol prefix (`"HTTP"`,
    /// `"SSL"`). `None` when not applicable or not determinable.
    pub namespace: Option<String>,
    /// Dialect this effect applies to (`"irules"`, `"tcl"`, …).
    ///
    /// `None` means the effect is dialect-independent.
    pub dialect: Option<String>,
    /// Optional key identifying the specific target.
    ///
    /// For variables: a compatibility label, not a cell-equality proof.
    /// For `table` / `session`:
    /// the key expression (if literal). For HTTP headers: the
    /// header name (if literal). `None` when dynamic or not
    /// applicable.
    pub key: Option<String>,
    /// F5 session-table subtable name, if applicable.
    pub subtable: Option<String>,
}

impl SideEffect {
    /// Build a minimal effect with `target`, `reads`, `writes` set
    /// and all other fields at their defaults. Convenient for
    /// classifier impls to chain with struct-update syntax.
    #[must_use]
    pub fn new(target: SideEffectTarget, reads: bool, writes: bool) -> Self {
        Self {
            target,
            reads,
            writes,
            storage_type: StorageType::Unknown,
            scope: StorageScope::Unknown,
            connection_side: ConnectionSide::None,
            namespace: None,
            dialect: None,
            key: None,
            subtable: None,
        }
    }
}

/// Complete side-effect profile for one command invocation.
///
/// Wraps zero or more individual [`SideEffect`] instances plus
/// summary flags for quick consumer queries. Produced by
/// the analysis's classifier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandSideEffects {
    /// Individual side effects produced by this invocation.
    pub effects: Vec<SideEffect>,
    /// No observable side effects (reads from immutable state OK).
    pub pure: bool,
    /// Same inputs always produce the same outputs.
    pub deterministic: bool,
    /// Contains `eval`/`uplevel`/`call` — effects are unknowable.
    pub dynamic_barrier: bool,
    /// Dialect context in which this classification was made.
    pub dialect: Option<String>,
}

impl CommandSideEffects {
    /// The canonical pure/deterministic result.
    #[must_use]
    pub fn pure() -> Self {
        Self {
            effects: Vec::new(),
            pure: true,
            deterministic: true,
            dynamic_barrier: false,
            dialect: None,
        }
    }

    /// A conservative "writes something unknown" result. Used when
    /// the classifier cannot determine a precise target.
    #[must_use]
    pub fn unknown_write() -> Self {
        Self {
            effects: vec![SideEffect::new(SideEffectTarget::Unknown, false, true)],
            pure: false,
            deterministic: false,
            dynamic_barrier: false,
            dialect: None,
        }
    }

    /// A dynamic-dispatch barrier (`eval` / `uplevel` / `call`).
    #[must_use]
    pub fn dynamic_barrier() -> Self {
        Self {
            effects: Vec::new(),
            pure: false,
            deterministic: false,
            dynamic_barrier: true,
            dialect: None,
        }
    }

    /// Whether any effect includes a read.
    #[must_use]
    pub fn reads_any(&self) -> bool {
        self.effects.iter().any(|e| e.reads)
    }

    /// Whether any effect includes a write.
    #[must_use]
    pub fn writes_any(&self) -> bool {
        self.effects.iter().any(|e| e.writes)
    }

    /// Whether this invocation touches `target` (read or write).
    #[must_use]
    pub fn affects_target(&self, target: SideEffectTarget) -> bool {
        self.effects.iter().any(|e| e.target == target)
    }

    /// Whether this invocation writes to `target`.
    #[must_use]
    pub fn writes_target(&self, target: SideEffectTarget) -> bool {
        self.effects.iter().any(|e| e.target == target && e.writes)
    }

    /// Whether this invocation reads from `target`.
    #[must_use]
    pub fn reads_target(&self, target: SideEffectTarget) -> bool {
        self.effects.iter().any(|e| e.target == target && e.reads)
    }

    /// Effects restricted to a specific storage scope.
    #[must_use]
    pub fn effects_in_scope(&self, scope: StorageScope) -> Vec<&SideEffect> {
        self.effects.iter().filter(|e| e.scope == scope).collect()
    }

    /// Effects restricted to a specific connection side.
    #[must_use]
    pub fn effects_on_side(&self, side: ConnectionSide) -> Vec<&SideEffect> {
        self.effects
            .iter()
            .filter(|e| e.connection_side == side)
            .collect()
    }

    /// Map structured effects to coarse `(reads, writes)`
    /// [`EffectRegion`] bitflags. Suitable for GVN /
    /// interprocedural kill checks.
    #[must_use]
    pub fn to_effect_regions(&self) -> (EffectRegion, EffectRegion) {
        let mut reads = EffectRegion::NONE;
        let mut writes = EffectRegion::NONE;
        for e in &self.effects {
            let region = target_to_region(e.target, e.scope);
            if e.reads {
                reads |= region;
            }
            if e.writes {
                writes |= region;
            }
        }
        if self.dynamic_barrier {
            writes |= EffectRegion::UNKNOWN_STATE;
        }
        (reads, writes)
    }
}

// Classification

/// Optional summary of a procedure's side effects, provided by
/// interprocedural analysis. When supplied to
/// the analysis's classifier, it bypasses registry-based classification
/// and the summary's effect regions are translated directly into
/// [`CommandSideEffects`].
#[derive(Debug, Clone, Copy)]
pub struct CalleeSummary {
    /// Coarse regions read by the callee.
    pub effect_reads: EffectRegion,
    /// Coarse regions written by the callee.
    pub effect_writes: EffectRegion,
    /// Whether the callee is pure overall.
    pub pure: bool,
}

impl Default for CalleeSummary {
    fn default() -> Self {
        Self {
            effect_reads: EffectRegion::NONE,
            effect_writes: EffectRegion::NONE,
            pure: false,
        }
    }
}

/// The target a classified effect records. Two registry targets keep the
/// classifier's coarser reading: `Process` reads as `Unknown` (region
/// `UNKNOWN_STATE`, matching the `exec` fallback) and `ChannelIo` as
/// `FileIo` (channel I/O is file-shaped, region `NONE`).
#[must_use]
pub fn lift_registry_target(target: SideEffectTarget) -> SideEffectTarget {
    match target {
        SideEffectTarget::Process => SideEffectTarget::Unknown,
        SideEffectTarget::ChannelIo => SideEffectTarget::FileIo,
        other => other,
    }
}

/// Coarse regions of already selected normal-handler effects. This May
/// projection establishes neither successful entry nor purity and does not
/// replace the invocation's unknown or callback obligations.
#[must_use]
pub fn normal_handler_effect_regions(
    footprint: &tcl_registry::world_effect::EffectFootprint,
) -> (EffectRegion, EffectRegion) {
    let mut reads = EffectRegion::NONE;
    let mut writes = EffectRegion::NONE;
    for effect in &footprint.legacy().side_effects {
        let region = target_to_region(lift_registry_target(effect.target), StorageScope::Unknown);
        if effect.reads {
            reads |= region;
        }
        if effect.writes {
            writes |= region;
        }
    }
    (reads, writes)
}
