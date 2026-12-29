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

//! iRules-specific static checks (non-taint).
//!
//! Hosts:
//!
//! * **IRULE3102** — `HTTP::path` / `HTTP::uri` / `HTTP::query` getters
//!   used without the `-normalized` option (URL-evasion exposure).
//! * **IRULE5002** — `drop` / `reject` / `discard` without a subsequent
//!   `event disable all` or `return` (other iRules continue executing).
//! * **IRULE5004** — `DNS::return` without a subsequent `return`
//!   (iRule processing continues after `DNS::return`).
//!
//! The cross-event diagnostics — IRULE1005 / IRULE1006 / IRULE1007 /
//! IRULE1008 (collect/release/payload pairing across `when` events),
//! IRULE1201 / IRULE1202 (HTTP-after-respond and multi-respond), and
//! IRULE4004 (per-request set hoistable to once-per-connection) — build
//! on the richer cross-event analysis in `connection_scope.rs`.

use std::collections::HashSet;
use tcl_core_types::DiagCode;
use tcl_dialect::model::Family;
use tcl_registry::facts::FactView;

use tcl_lexer::Span;
use tcl_model::diagnostic::CodeFix;
use tcl_registry::events::{CollectionReleaseRequirement, PayloadCollectionRequirement};

use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_dialect::model::SurfaceQuery;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

mod collect_flow;
mod conditional_flow;
mod decoded_paths;
mod drop_flow;
mod flow_inventory;
mod flow_walk;
mod generic_static_names;
mod hoistable_sets;
mod http_flow;
mod logged_getters;
mod repeated_decode;
mod source_query;
mod unnormalised_getters;

pub use collect_flow::{
    find_collect_flow_warnings, find_conditional_collection_source_pairing_advice,
};
use conditional_flow::conditional_irule_source_flow_advice;
pub use conditional_flow::find_conditional_irule_source_flow_advice;
pub use decoded_paths::decoded_path_advice;
pub use drop_flow::find_unguarded_drop_warnings;
pub use generic_static_names::{
    DEFAULT_GENERIC_VARIABLE_PATTERNS, find_generic_static_name_warnings,
};
pub use hoistable_sets::find_hoistable_set_warnings;
pub use http_flow::find_http_flow_warnings;
pub use logged_getters::logged_getters;
pub use repeated_decode::find_repeated_decode_warnings;
pub(crate) use unnormalised_getters::NORMALISED_OPTION;
pub use unnormalised_getters::find_unnormalised_getter_warnings;
pub use unnormalised_getters::{format_message, is_unnormalised_getter};

/// Typed subject of one iRules check. The message is rendered from these
/// fields; consumers read them, never the message.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum IrulesCheckPayload {
    /// IRULE3102: a getter whose declared normalising option is not selected.
    UnnormalisedGetter {
        /// Getter command as selected from the registry.
        command: String,
    },
    /// IRULE5002: a drop with no following `event disable all` / `return`.
    UnguardedDrop {
        /// Drop command as written.
        command: String,
    },
    /// IRULE5004: `DNS::return` with no following `return`.
    UnguardedDnsReturn,
    /// IRULE1005: an event whose collection requirement has no candidate.
    EventWithoutCollect {
        /// Event name.
        event: String,
        /// Required collection side.
        side: String,
        /// Registry collect commands that would satisfy the requirement.
        collect_commands: Vec<String>,
    },
    /// IRULE1006: a payload read with no matching collect candidate.
    PayloadWithoutCollect {
        /// Data-collection protocol.
        protocol: String,
        /// Collection side.
        side: String,
    },
    /// IRULE1007: a collect with no matching release candidate.
    CollectWithoutRelease {
        /// Data-collection protocol.
        protocol: String,
        /// Collection side.
        side: String,
    },
    /// IRULE1008: a release with no matching collect candidate.
    ReleaseWithoutCollect {
        /// Data-collection protocol.
        protocol: String,
        /// Collection side.
        side: String,
    },
    /// IRULE1201: an HTTP-context command after a committed response.
    ContextAfterResponse {
        /// Command that needs HTTP context.
        command: String,
        /// Event whose body contains it.
        event: String,
    },
    /// IRULE1202: a second response command on one path.
    RepeatedResponse {
        /// Response command.
        command: String,
        /// Event whose body contains it.
        event: String,
    },
    /// IRULE4002: a `static::` name matching a generic-name pattern.
    GenericStaticName {
        /// Source spelling of the variable reference.
        source_name: String,
        /// Namespace-relative name the pattern matched.
        pattern_name: String,
    },
    /// IRULE4004: a per-request constant assignment that could be hoisted.
    HoistableAssignment {
        /// Assigned connection variable.
        variable: String,
    },
    /// IRULE4006: a value decoded twice in one handler.
    RepeatedDecode {
        /// Decoding command.
        command: String,
    },
}

/// One iRules-check diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IrulesCheckWarning {
    /// Source span of the offending call.
    pub span: Span,
    /// Diagnostic code.
    pub code: DiagCode,
    /// Rendered message; presentation only.
    pub message: String,
    /// Typed subject the message is rendered from.
    pub payload: IrulesCheckPayload,
    /// Optional replacement text (currently always `None`).
    pub replacement: Option<String>,
    /// Suggested fixes whose range is independent of `span` (insertions /
    /// out-of-span replacements).  Empty when the check supplies no fix.
    pub fixes: Vec<CodeFix>,
}

impl IrulesCheckWarning {
    /// Severity shared by diagnostic clients and flow views. An unpaired
    /// collect or release is a hard connection-state error.
    #[must_use]
    pub const fn severity(&self) -> tcl_core_types::Severity {
        use tcl_core_types::Severity;
        match self.code {
            DiagCode::Irule1007 | DiagCode::Irule1008 => Severity::Error,
            DiagCode::Irule4004 | DiagCode::Irule4006 => Severity::Info,
            _ => Severity::Warning,
        }
    }
}

/// Whether this point stands on the iRules surface.
///
/// Every check in this module is iRules-only and asked the question inline;
/// naming it once keeps the five gates reading the same way and keeps the
/// family comparison in one place.
fn is_irules(dialect: Option<SurfaceQuery<'_>>) -> bool {
    dialect.is_some_and(|q| {
        q.core
            .nearest()
            .is_some_and(|(family, _)| family == Family::F5Irules)
    })
}

/// One source-owner query shared by secondary iRules syntax consumers.
/// Supplied input and positively tagged standalone analysis are distinct routes.
struct IrulesSourceQuery<'a> {
    unit: &'a CompilationUnit,
    registry: FactView<'a>,
    standalone: bool,
    metadata: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
}

/// Closed leaf-source census under its original handler and schema premises.
/// Runtime lookup, observers, activation and completion remain obligations.
struct ConditionalSourcePairingAdvice<'query, 'unit> {
    _source: &'query IrulesSourceQuery<'unit>,
    handlers: Vec<(
        tcl_binding::command_binding::ir::ProcedureId,
        tcl_binding::registry_invocation::OriginalSourceScriptBody,
    )>,
    schemas: Vec<tcl_binding::registry_invocation::RegistryInvocationShape>,
    completions: Vec<tcl_registry::registry::InvocationCompletion>,
    flow_commands: Vec<(
        tcl_binding::command_binding::ir::ProcedureId,
        Vec<OriginalIrulesFlowCommand>,
    )>,
    _obligations: &'query HashSet<CollectionSourceObligationKind>,
}

fn conditional_source_pairing_message(
    _advice: &ConditionalSourcePairingAdvice<'_, '_>,
    source_pairing: &str,
) -> String {
    format!("Conditional source pairing (runtime applicability unproved): {source_pairing}")
}

/// Conditional pairing under a closed retained handler-source census.
/// Its immutable owners and unresolved runtime premises remain separate from
/// actual collection, absence, handler completion and edit authority.
pub struct ConditionalCollectionSourcePairingAdvice<'unit> {
    owner: ConditionalIruleSourceOwner<'unit>,
    pairings: Vec<ConditionalCollectionSourcePairing>,
}

#[derive(Clone)]
struct ConditionalIruleSourceOwner<'unit> {
    unit: &'unit CompilationUnit,
    registry: FactView<'unit>,
    _handlers: Vec<(
        tcl_binding::command_binding::ir::ProcedureId,
        tcl_binding::registry_invocation::OriginalSourceScriptBody,
    )>,
    _schemas: Vec<tcl_binding::registry_invocation::RegistryInvocationShape>,
    obligations: HashSet<CollectionSourceObligationKind>,
    _completions: Vec<tcl_registry::registry::InvocationCompletion>,
    flow_commands: Vec<(
        tcl_binding::command_binding::ir::ProcedureId,
        Vec<OriginalIrulesFlowCommand>,
    )>,
}

impl<'unit> ConditionalCollectionSourcePairingAdvice<'unit> {
    /// Source-only pairing candidates; these supply no runtime outcome or fix.
    #[must_use]
    pub fn pairings(&self) -> &[ConditionalCollectionSourcePairing] {
        &self.pairings
    }

    /// The unit and registry that issued `pairing`, when it is one of this advice's.
    #[must_use]
    pub fn diagnostic_source_owner_for(
        &self,
        pairing: &ConditionalCollectionSourcePairing,
    ) -> Option<(&CompilationUnit, FactView<'_>)> {
        self.pairings
            .iter()
            .any(|current| std::ptr::eq(current, pairing))
            .then_some((self.owner.unit, self.owner.registry))
    }

    /// Independent premises that every conditional source pairing retains.
    pub fn obligations(&self) -> impl Iterator<Item = &CollectionSourceObligationKind> {
        self.owner.obligations.iter()
    }

    /// Project source flow from this same complete census and schema receipts.
    /// No second source inventory or command resolution is performed.
    #[must_use]
    pub fn conditional_source_flow(&self) -> Option<ConditionalIruleSourceFlowAdvice<'unit>> {
        conditional_irule_source_flow_advice(&self.owner)
    }
}

/// Conditional flow among complete original leaf-handler source commands.
/// Source order and descriptor shapes establish no executed continuation.
pub struct ConditionalIruleSourceFlowAdvice<'unit> {
    owner: ConditionalIruleSourceOwner<'unit>,
    findings: Vec<ConditionalIruleSourceFlowFinding>,
}

impl ConditionalIruleSourceFlowAdvice<'_> {
    /// Source-order hazards with runtime applicability explicitly unresolved.
    #[must_use]
    pub fn findings(&self) -> &[ConditionalIruleSourceFlowFinding] {
        &self.findings
    }

    /// Independent premises, including normal continuation, remain unproved.
    pub fn obligations(&self) -> impl Iterator<Item = &CollectionSourceObligationKind> {
        self.owner.obligations.iter()
    }

    /// The unit and registry that issued `finding`, when it is one of this advice's.
    #[must_use]
    pub fn diagnostic_source_owner_for(
        &self,
        finding: &ConditionalIruleSourceFlowFinding,
    ) -> Option<(&CompilationUnit, FactView<'_>)> {
        self.findings
            .iter()
            .any(|current| std::ptr::eq(current, finding))
            .then_some((self.owner.unit, self.owner.registry))
    }
}

/// A possible source-order hazard, without a reached runtime path or fix.
pub struct ConditionalIruleSourceFlowFinding {
    warning: IrulesCheckWarning,
}

impl ConditionalIruleSourceFlowFinding {
    /// Original source advice anchor.
    #[must_use]
    pub fn span(&self) -> Span {
        self.warning.span
    }

    /// Diagnostic family; it supplies no action subject.
    #[must_use]
    pub fn code(&self) -> DiagCode {
        self.warning.code
    }

    /// Conditional source scope and unresolved runtime continuation.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.warning.message
    }

    /// Typed subject of the finding.
    #[must_use]
    pub fn payload(&self) -> &IrulesCheckPayload {
        &self.warning.payload
    }
}

/// One possible source-pairing hazard, without an observed runtime outcome.
pub struct ConditionalCollectionSourcePairing {
    warning: IrulesCheckWarning,
}

impl ConditionalCollectionSourcePairing {
    /// Original source advice anchor, not an evaluated operation.
    #[must_use]
    pub fn span(&self) -> Span {
        self.warning.span
    }

    /// Diagnostic family for this conditional source advice.
    #[must_use]
    pub fn code(&self) -> DiagCode {
        self.warning.code
    }

    /// The explicit source scope and unresolved runtime applicability.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.warning.message
    }

    /// Typed subject of the finding.
    #[must_use]
    pub fn payload(&self) -> &IrulesCheckPayload {
        &self.warning.payload
    }
}

/// Original conditional source event, without an executing event or worker.
struct OriginalEvent<'a> {
    body: &'a tcl_binding::command_binding::ir::SourceIrulesEventBody,
    procedure: &'a tcl_binding::command_binding::ir::Procedure,
}

/// Select the actual function's complete config before choosing parser purpose.
/// Standalone assistance requires explicit standalone Module and CFG owners.
fn irules_function_source_config(
    module: &tcl_binding::command_binding::ir::Module,
    function: &FunctionUnit,
    registry: FactView<'_>,
    standalone_module: bool,
) -> Option<tcl_lexer::LexerConfig> {
    if standalone_module {
        if !module.source_entry().metadata_context.is_standalone()
            || module.source_metadata_input.is_some()
            || !function.cfg.facts.metadata_context.is_standalone()
            || function.source_metadata_input().is_some()
        {
            return None;
        }
    } else {
        function.invocation_metadata_context_for_module(registry, module)?;
    }
    Some(function.source_lexer_config())
}

// IRULE5002 + IRULE5004 — unguarded drop / DNS::return
//
// Path-sensitive: each original event body is walked with each branch
// of every `if` / `switch` / `try` tracked separately, emitting at
// branch joins where the drop survived unguarded.

/// One drop / DNS-return flow fact along a path.  Dedup keys on the
/// `(dropped, dns_returned)` pair only, so the first unguarded occurrence
/// on any surviving path wins.
#[derive(Clone, Default)]
struct DropFlowState {
    dropped: bool,
    drop_cmd: String,
    drop_at: Option<Span>,
    dns_returned: bool,
    dns_at: Option<Span>,
}

#[derive(Clone)]
struct OriginalIrulesPacketActions {
    drops_connection: bool,
    returns_dns_packet: bool,
}

#[derive(Clone)]
struct OriginalIrulesFlowCommand {
    command: String,
    span: Span,
    packet_actions: OriginalIrulesPacketActions,
    disables_all_events: bool,
    may_commit_response: bool,
    requires_http_context: bool,
}

// IRULE1005 / IRULE1006 / IRULE1007 / IRULE1008 — collect/release/payload
//
// Cross-event analysis: classifies registry-declared collection operations
// across every original event body, then emits:
//
//   * IRULE1005 — `*_DATA` event handler exists but no matching
//     `*::collect` for the corresponding protocol.
//   * IRULE1006 — a payload that requires collection without a matching
//     collect (not UDP or ASM payloads, which are immediately available).
//   * IRULE1007 — a collection without an explicit or registry-declared
//     implicit release on the same connection side.
//   * IRULE1008 — a release without matching collection on the same
//     connection side.
//
// Side awareness: `EventProps::command_side` declares the event's execution
// side. Nested side-switch bodies apply their registry-declared
// `CommandSpec::side_switch_target`; no command or event spelling is decoded
// here.

#[derive(Default)]
struct CollectFlowState {
    /// Runtime lookup and widening remain independent of positive source calls.
    obligations: HashSet<CollectionSourceObligationKind>,
    source_argv: Vec<(
        tcl_binding::command_binding::ir::ProcedureId,
        Vec<tcl_lexer::NativeWord>,
    )>,
    /// `protocol -> {side, ...}` for each protocol with a collect call.
    collected: std::collections::HashMap<String, std::collections::HashSet<String>>,
    /// Same shape for release calls.
    released: std::collections::HashMap<String, std::collections::HashSet<String>>,
    /// Each collect call, including the release policy declared by its spec.
    collect_calls: Vec<CollectionCall>,
    /// Each release call.
    release_calls: Vec<CollectionCall>,
    /// Each payload call, including whether its spec requires a collect.
    payload_calls: Vec<PayloadCall>,
}

/// Unresolved runtime premises retained independently of source pairings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CollectionSourceObligationKind {
    /// A genuine no-own-argv widening phase retains unknown effects.
    EffectOnly(tcl_binding::command_binding::ir::SyntheticMarker),
    /// Runtime command selection retains an unknown alternative.
    UnknownTarget,
    /// Runtime lookup may select no command.
    MayBeAbsent,
    /// A retained event declaration does not establish activation.
    EventActivation,
    /// Authored source descriptors do not establish their actual handlers.
    SourceSchemaApplicability,
    /// Source ordering does not establish child or parent normal completion.
    NormalContinuation,
}

/// One collect or release operation observed in a `when` body.
struct CollectionCall {
    protocol: String,
    event: String,
    side: String,
    span: Span,
    release_requirement: CollectionReleaseRequirement,
}

/// One payload operation observed in a `when` body.
struct PayloadCall {
    protocol: String,
    side: String,
    span: Span,
    collection_requirement: PayloadCollectionRequirement,
}

// IRULE1201 / IRULE1202 — HTTP-after-respond / multi-respond
//
// Path-sensitive analysis of the *structured* IR body of each
// original HTTP-profile event body, tracking a set of per-path response states
// so that:
//
//   * IRULE1202 — a second `HTTP::respond` / `HTTP::redirect` / `redirect`
//     on a path that already responded; only the first response takes effect.
//   * IRULE1201 — a registry-declared HTTP-context command issued on a path
//     where a response is already committed.
//
// Mutually-exclusive branches keep separate states, so `if {…} { respond }
// else { respond }` is *not* a double-respond (avoids the linear-scan false
// positive), `catch { respond }; HTTP::…` *is* flagged, and a loop body runs
// zero-or-more times.  `return` terminates the current path.

/// A single response-flow fact along one path.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct HttpFlowState {
    responded: bool,
    /// Start offset of the committing response (for dedup / parity), or `None`.
    respond_at: Option<u32>,
}

/// Path-sensitive forward walk of a structured IR script, threading a set of
/// per-path flow states `S`.  Control-flow statements fan the states into each
/// branch and merge (`dedupe`) at join points; `return` terminates the current
/// paths.  Leaf statements are transferred by `leaf` (which may emit warnings
/// into `out`).  Shared by the IRULE1201/1202 and IRULE5002/5004 analyses —
/// they differ only in their state type, `leaf`, and `dedupe`.
///
/// `return_sink` is the nearest enclosing `catch` body's collection point.
/// Tcl `catch` swallows `TCL_RETURN`, so a `return` inside a catch body does
/// not stop the rule — control continues past the catch carrying the state as
/// of the swallowed `return`.  When `return_sink` is `Some`, a `return` hands
/// its at-return states there (so e.g. a committed response, or a pending
/// drop, survives past the catch) instead of discarding them; the [`Catch`]
/// arm folds them back into the continuing paths.  It is threaded through every
/// nested walk so a `return` buried in an `if`/`switch`/loop/`try` inside the
/// catch body still propagates out.  At event/proc scope it is `None` and a
/// `return` terminates the path.
///
/// [`Catch`]: Statement::Catch
/// The fixed dispatch state threaded through the flow walk: the warning sink
/// `out`, the per-leaf transfer `leaf`, and the state-set `dedupe`.  Bundled so
/// the mutually-recursive walk helpers stay under the argument limit.
struct FlowDispatch<'a, L, D> {
    registry: FactView<'a>,
    out: &'a mut Vec<IrulesCheckWarning>,
    leaf: &'a L,
    dedupe: &'a D,
    /// The statements the solver proved never run ([`unreached_statements`]):
    /// a step over one leaves the states as they were.
    unreached: &'a HashSet<Span>,
    /// Whether a statement ends its path, for a walk that has no converged
    /// handler to ask: conditional advice answers from the statement's
    /// possible source schemas. `None` asks the handler's completion route.
    terminates: Option<&'a dyn Fn(&tcl_binding::command_binding::ir::CommandTokens) -> bool>,
}

// Tests

impl IrulesCheckPayload {
    /// Diagnostic code carried by this family.
    #[must_use]
    pub const fn code(&self) -> DiagCode {
        match self {
            Self::UnnormalisedGetter { .. } => DiagCode::Irule3102,
            Self::UnguardedDrop { .. } => DiagCode::Irule5002,
            Self::UnguardedDnsReturn => DiagCode::Irule5004,
            Self::EventWithoutCollect { .. } => DiagCode::Irule1005,
            Self::PayloadWithoutCollect { .. } => DiagCode::Irule1006,
            Self::CollectWithoutRelease { .. } => DiagCode::Irule1007,
            Self::ReleaseWithoutCollect { .. } => DiagCode::Irule1008,
            Self::ContextAfterResponse { .. } => DiagCode::Irule1201,
            Self::RepeatedResponse { .. } => DiagCode::Irule1202,
            Self::GenericStaticName { .. } => DiagCode::Irule4002,
            Self::HoistableAssignment { .. } => DiagCode::Irule4004,
            Self::RepeatedDecode { .. } => DiagCode::Irule4006,
        }
    }

    /// Encode the typed subject for the compiler-check stream.
    #[must_use]
    pub fn library_payload(&self) -> tcl_model::diagnostic::LibraryCheckPayload {
        let data = serde_json::to_value(self);
        debug_assert!(data.is_ok(), "iRules payloads contain strings and lists");
        tcl_model::diagnostic::LibraryCheckPayload {
            library: "f5-irules",
            code: self.code(),
            data: data.unwrap_or_default(),
        }
    }
}

impl TryFrom<&tcl_model::diagnostic::LibraryCheckPayload> for IrulesCheckPayload {
    type Error = &'static str;

    fn try_from(payload: &tcl_model::diagnostic::LibraryCheckPayload) -> Result<Self, Self::Error> {
        if payload.library != "f5-irules" {
            return Err("wrong library");
        }
        let decoded: Self =
            serde_json::from_value(payload.data.clone()).map_err(|_| "invalid iRules payload")?;
        if decoded.code() != payload.code {
            return Err("diagnostic code does not match the iRules payload");
        }
        Ok(decoded)
    }
}
