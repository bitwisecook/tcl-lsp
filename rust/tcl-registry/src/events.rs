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

//! iRules event metadata.
//!
//! Static data tables describing the 247 iRules events: protocol
//! layer, connection side, required profiles, flow properties,
//! and canonical firing order.

use std::borrow::Cow;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{LexerConfig, Token, TokenType};

use crate::lifecycle::{Lifecycle, LifecycleState};
use crate::side_effects::ConnectionSide;

/// How a command participates in an iRules data-collection lifecycle.
///
/// This is attached to the relevant [`crate::spec::CommandSpec`] rather than
/// inferred from a `::collect`, `::release`, or `::payload` spelling.  That
/// keeps the compiler correct for protocol families such as UDP and ASM,
/// which expose a payload but do not require an explicit collect command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataCollectionAction {
    /// Starts collection for a protocol.
    Collect,
    /// Releases previously collected data.
    Release,
    /// Reads or changes a protocol payload.
    Payload,
}

/// Whether a protocol payload is available only after an explicit collect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadCollectionRequirement {
    /// A preceding matching `collect` operation is required.
    ExplicitCollect,
    /// The payload is supplied by the protocol or profile without a collect.
    NotRequired,
}

/// How an explicit collection is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionReleaseRequirement {
    /// A matching explicit `release` operation is required.
    ExplicitRelease,
    /// A matching `*_DATA` event releases the data when no new collect starts.
    ImplicitInDataEvent,
    /// This protocol does not have an explicit collection lifecycle.
    NotApplicable,
}

/// Registry data shared by all collection operations in one protocol family.
///
/// The protocol's setup event belongs here because it describes the event
/// surface, not a compiler or editor special case.  `bootstrap_event_for`
/// selects the appropriate setup event for a diagnostic's enclosing event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataCollectionProtocol {
    /// Upper-case protocol-family name shown in diagnostics.
    pub name: &'static str,
    /// Whether payload access needs a preceding collect.
    pub payload_requirement: PayloadCollectionRequirement,
    /// How a collection is released.
    pub release_requirement: CollectionReleaseRequirement,
    /// Event-prefix-to-setup-event mapping used by the generic quick fix.
    pub bootstrap_events: &'static [DataCollectionBootstrap],
}

impl DataCollectionProtocol {
    /// Return the setup event for a command used in `event`.
    #[must_use]
    pub fn bootstrap_event_for(&self, event: &str) -> Option<&'static str> {
        let event = event.to_ascii_uppercase();
        self.bootstrap_events
            .iter()
            .find(|entry| event.starts_with(entry.event_prefix))
            .or_else(|| self.bootstrap_events.last())
            .map(|entry| entry.setup_event)
    }
}

/// One event-prefix-to-setup-event mapping for a data collection protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataCollectionBootstrap {
    /// Upper-case event prefix used to select this mapping.
    pub event_prefix: &'static str,
    /// Event where the collect should be placed.
    pub setup_event: &'static str,
}

/// A data-collection fact attached to an individual command spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataCollectionOperation {
    /// Protocol family whose lifecycle this command participates in.
    pub protocol: DataCollectionProtocol,
    /// The command's operation in that lifecycle.
    pub action: DataCollectionAction,
    /// Argument-prefix overrides for payload availability.
    ///
    /// Most payload commands have one rule for every call form. MQTT is the
    /// important exception: its no-argument and `append` forms read collected
    /// bytes, while `length`, `replace`, and `prepend` can operate on the
    /// current PUBLISH message before collection. Keeping those forms here
    /// prevents the analyser from inferring semantics from subcommand names.
    pub payload_requirement_forms: &'static [PayloadCollectionRequirementForm],
}

/// Payload availability override for one literal command-argument prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadCollectionRequirementForm {
    /// Literal leading words after the command name that select this form.
    pub argument_prefix: &'static [&'static str],
    /// Whether this selected form needs a preceding collect.
    pub requirement: PayloadCollectionRequirement,
}

impl PayloadCollectionRequirementForm {
    /// Whether `args` begins with this form's literal selector.
    #[must_use]
    pub fn matches(&self, args: &[&str]) -> bool {
        args.starts_with(self.argument_prefix)
    }
}

impl DataCollectionOperation {
    /// Resolve payload availability for one invocation.
    ///
    /// `None` means the call has a dynamic or unknown form and the consumer
    /// must abstain. Non-payload operations do not have a payload requirement.
    #[must_use]
    pub fn payload_requirement_for_args(
        &self,
        args: &[&str],
    ) -> Option<PayloadCollectionRequirement> {
        if self.action != DataCollectionAction::Payload {
            return None;
        }
        if self.payload_requirement_forms.is_empty() || args.is_empty() {
            return Some(self.protocol.payload_requirement);
        }
        self.payload_requirement_forms
            .iter()
            .filter(|form| form.matches(args))
            .max_by_key(|form| form.argument_prefix.len())
            .map(|form| form.requirement)
    }
}

/// How an iRules event-handler command treats an omitted priority clause.
///
/// BIG-IP gives `when` handlers a documented default priority of 500, so an
/// omitted clause is valid and does not itself justify a diagnostic. A
/// dialect can opt into an explicit-priority policy without teaching the
/// analyser a handler command name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventHandlerPriority {
    /// Keyword that introduces an explicit priority value.
    pub keyword: &'static str,
    /// Priority used by the runtime when the keyword is omitted.
    pub default_priority: u16,
    /// The smallest valid priority value (inclusive).
    pub min_priority: u16,
    /// The largest valid priority value (inclusive).
    pub max_priority: u16,
    /// Whether a lower number runs first (ascending execution order).
    pub lower_runs_first: bool,
    /// Whether an omitted priority is reportable in this dialect.
    pub warn_when_implicit: bool,
}

impl EventHandlerPriority {
    /// Whether `value` is a valid priority under this policy.
    #[must_use]
    pub fn accepts(&self, value: u16) -> bool {
        (self.min_priority..=self.max_priority).contains(&value)
    }
}

/// BIG-IP's `when` priority policy, live-measured
/// (`docs/design/f5/bigip-irule-parser-measurements.md` §6/§8): priority is
/// **0–1000 inclusive** (`1001` and `-1` are rejected at rule load, albeit
/// with the misleading `unexpected extra argument` wording), the default
/// is **500** — the midpoint — and **lower numbers run first** (attached
/// as `{low default high}`, execution order was priority 100, then the
/// implicit 500, then 900; an `HTTP::respond` in an earlier rule did not
/// stop later ones).
pub const BIGIP_EVENT_HANDLER_PRIORITY: EventHandlerPriority = EventHandlerPriority {
    keyword: "priority",
    default_priority: 500,
    min_priority: 0,
    max_priority: 1000,
    lower_runs_first: true,
    warn_when_implicit: false,
};

/// Lexical execution context of an iRules command invocation.
///
/// The analyser owns the structural classification; the registry owns which
/// command traits are legal in each context. Nested control-flow bodies inherit
/// their enclosing event or procedure context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrulesExecutionContext {
    /// File-level declaration surface.
    TopLevel,
    /// A `when EVENT` body, including its nested control flow.
    EventBody,
    /// A top-level `proc` body, including its nested control flow.
    ProcedureBody,
    /// A body reached from an already-invalid top-level executable command.
    InvalidNestedBody,
}

/// A fully valid declaration on iRules' declaration-only file surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrulesTopLevelDeclaration {
    /// A known event handler and its registry-owned body argument.
    Event {
        /// Canonical uppercase event name.
        event: String,
        /// Zero-based argument index of the handler body.
        body_index: usize,
        /// Explicit handler priority, when the declaration supplied one.
        priority: Option<u16>,
    },
    /// A procedure definition and its registry-owned name/body arguments.
    Procedure {
        /// Zero-based argument index of the procedure name.
        name_index: usize,
        /// Zero-based argument index of the procedure body.
        body_index: usize,
    },
    /// Change the inherited priority for subsequent event declarations.
    Priority {
        /// Valid BIG-IP priority (`0..=1000`).
        value: u16,
    },
    /// Toggle timing statistics for subsequent event declarations.
    Timing {
        /// Whether timing is enabled.
        enabled: bool,
    },
}

/// Source-structure facts for the arguments of an iRules declaration.
///
/// Declaration syntax is not determined by Tcl argument values alone: both
/// `when EVENT {body}` and `proc name {args} {body}` require their body to be
/// one braced source word.  The registry owns that requirement, while callers
/// supply the lexer facts that distinguish a braced word from a bare, quoted,
/// or compound one.
#[derive(Debug, Clone, Copy)]
pub struct IrulesDeclarationArguments<'a> {
    values: &'a [&'a str],
    tokens: &'a [Token],
    single_tokens: &'a [bool],
    closed_braced_tokens: &'a [bool],
}

impl<'a> IrulesDeclarationArguments<'a> {
    /// Construct a source-aware declaration argument view.
    ///
    /// Returns `None` unless every value has exactly one representative token
    /// and one single-token fact.
    #[must_use]
    pub fn new(
        values: &'a [&'a str],
        tokens: &'a [Token],
        single_tokens: &'a [bool],
        closed_braced_tokens: &'a [bool],
    ) -> Option<Self> {
        (values.len() == tokens.len()
            && values.len() == single_tokens.len()
            && values.len() == closed_braced_tokens.len())
        .then_some(Self {
            values,
            tokens,
            single_tokens,
            closed_braced_tokens,
        })
    }

    /// Decoded Tcl argument values, in source order.
    #[must_use]
    pub const fn values(self) -> &'a [&'a str] {
        self.values
    }

    /// Whether `index` is exactly one *closed* braced literal source word.
    #[must_use]
    pub fn is_braced_literal(self, index: usize) -> bool {
        self.single_tokens.get(index).copied().unwrap_or(false)
            && self
                .tokens
                .get(index)
                .is_some_and(|token| token.kind == TokenType::Str)
            && self
                .closed_braced_tokens
                .get(index)
                .copied()
                .unwrap_or(false)
    }
}

/// Determine which declaration argument words are closed braced literals.
///
/// A lexer [`TokenType::Str`] represents both `{body}` and recovery's
/// unterminated `{body`, so this source fact is deliberately separate from
/// token kind.  Callers retain the resulting parallel vector and hand it to
/// [`IrulesDeclarationArguments::new`], keeping declaration admission
/// identical across lowering, analysis, identity, and inventories.
#[must_use]
pub fn closed_braced_argument_words(
    source: &str,
    tokens: &[Token],
    single_tokens: &[bool],
) -> Option<Vec<bool>> {
    (tokens.len() == single_tokens.len()).then(|| {
        tokens
            .iter()
            .zip(single_tokens)
            .map(|(token, single)| {
                *single
                    && token.kind == TokenType::Str
                    && tcl_lexer::word_span_at(source, token.span)
                        .end()
                        .checked_sub(1)
                        .and_then(|close| source.as_bytes().get(close as usize))
                        == Some(&b'}')
            })
            .collect()
    })
}

/// Stateful effect of an iRules-only top-level declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrulesTopLevelEffect {
    /// `priority N` changes the inherited priority of following handlers.
    Priority,
    /// `timing on|off|enable|disable` changes timing collection.
    Timing,
}

/// A command's role in selecting or reselecting an iRules pool member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrulesPoolSelection {
    /// Select a pool, optionally with a specific address and port.
    SelectPool {
        /// The keyword introducing a member selection after the pool name.
        member_selector: &'static str,
    },
    /// Request another pool member selection.
    Reselect {
        /// The keyword introducing an explicit pool.
        pool_selector: &'static str,
        /// The keyword introducing an explicit member after the pool name.
        member_selector: &'static str,
    },
    /// Read the currently selected member as a tuple or one named field.
    ReadSelected {
        /// The selector returning the pool name.
        pool_field: &'static str,
        /// The selector returning the member address.
        address_field: &'static str,
        /// The selector returning the member port.
        port_field: &'static str,
    },
}

/// Result of applying the registry-owned iRules placement contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrulesCommandPlacement {
    /// The invocation is permitted in this context.
    Allowed,
    /// The command is a declaration form and must be at file top level.
    RequiresTopLevel,
    /// The command is executable and must be inside an event or procedure.
    RequiresEventOrProcedure,
}

const HTTP_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "HTTP_RESPONSE",
        setup_event: "HTTP_RESPONSE",
    },
    DataCollectionBootstrap {
        event_prefix: "HTTP",
        setup_event: "HTTP_REQUEST",
    },
];

const SSL_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "SERVERSSL",
        setup_event: "SERVERSSL_HANDSHAKE",
    },
    DataCollectionBootstrap {
        event_prefix: "SSL",
        setup_event: "CLIENTSSL_HANDSHAKE",
    },
];

const TCP_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "SERVER",
        setup_event: "SERVER_CONNECTED",
    },
    DataCollectionBootstrap {
        event_prefix: "",
        setup_event: "CLIENT_ACCEPTED",
    },
];

const MQTT_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "MQTT_SERVER",
        setup_event: "MQTT_SERVER_INGRESS",
    },
    DataCollectionBootstrap {
        event_prefix: "MQTT",
        setup_event: "MQTT_CLIENT_INGRESS",
    },
];

const MR_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[DataCollectionBootstrap {
    event_prefix: "",
    setup_event: "MR_INGRESS",
}];

const RTSP_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "RTSP_RESPONSE",
        setup_event: "RTSP_RESPONSE",
    },
    DataCollectionBootstrap {
        event_prefix: "RTSP",
        setup_event: "RTSP_REQUEST",
    },
];

const SCTP_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[DataCollectionBootstrap {
    event_prefix: "",
    setup_event: "CLIENT_ACCEPTED",
}];

const WS_BOOTSTRAP_EVENTS: &[DataCollectionBootstrap] = &[
    DataCollectionBootstrap {
        event_prefix: "WS_SERVER",
        setup_event: "WS_SERVER_FRAME",
    },
    DataCollectionBootstrap {
        event_prefix: "WS",
        setup_event: "WS_CLIENT_FRAME",
    },
];

const HTTP_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "HTTP",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ImplicitInDataEvent,
    bootstrap_events: HTTP_BOOTSTRAP_EVENTS,
};

const TCP_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "TCP",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ExplicitRelease,
    bootstrap_events: TCP_BOOTSTRAP_EVENTS,
};

const SSL_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "SSL",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ExplicitRelease,
    bootstrap_events: SSL_BOOTSTRAP_EVENTS,
};

const UDP_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "UDP",
    payload_requirement: PayloadCollectionRequirement::NotRequired,
    release_requirement: CollectionReleaseRequirement::NotApplicable,
    bootstrap_events: &[],
};

const ASM_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "ASM",
    payload_requirement: PayloadCollectionRequirement::NotRequired,
    release_requirement: CollectionReleaseRequirement::NotApplicable,
    bootstrap_events: &[],
};

const MQTT_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "MQTT",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ExplicitRelease,
    bootstrap_events: MQTT_BOOTSTRAP_EVENTS,
};

const MR_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "MR",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ExplicitRelease,
    bootstrap_events: MR_BOOTSTRAP_EVENTS,
};

const RTSP_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "RTSP",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ImplicitInDataEvent,
    bootstrap_events: RTSP_BOOTSTRAP_EVENTS,
};

const SCTP_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "SCTP",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ExplicitRelease,
    bootstrap_events: SCTP_BOOTSTRAP_EVENTS,
};

const WS_COLLECTION: DataCollectionProtocol = DataCollectionProtocol {
    name: "WS",
    payload_requirement: PayloadCollectionRequirement::ExplicitCollect,
    release_requirement: CollectionReleaseRequirement::ImplicitInDataEvent,
    bootstrap_events: WS_BOOTSTRAP_EVENTS,
};

const CACHE_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("CACHE");
const DIAMETER_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("DIAMETER");
const GTP_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("GTP");
const REWRITE_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("REWRITE");
const SIP_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("SIP");
const XML_PAYLOAD_AVAILABLE: DataCollectionProtocol = immediate_payload("XML");

const fn immediate_payload(name: &'static str) -> DataCollectionProtocol {
    DataCollectionProtocol {
        name,
        payload_requirement: PayloadCollectionRequirement::NotRequired,
        release_requirement: CollectionReleaseRequirement::NotApplicable,
        bootstrap_events: &[],
    }
}

const fn operation(
    protocol: DataCollectionProtocol,
    action: DataCollectionAction,
) -> DataCollectionOperation {
    DataCollectionOperation {
        protocol,
        action,
        payload_requirement_forms: &[],
    }
}

/// `HTTP::collect` data-collection metadata.
pub const HTTP_COLLECT: DataCollectionOperation =
    operation(HTTP_COLLECTION, DataCollectionAction::Collect);
/// `HTTP::release` data-collection metadata.
pub const HTTP_RELEASE: DataCollectionOperation =
    operation(HTTP_COLLECTION, DataCollectionAction::Release);
/// `HTTP::payload` data-collection metadata.
pub const HTTP_PAYLOAD: DataCollectionOperation =
    operation(HTTP_COLLECTION, DataCollectionAction::Payload);
/// `TCP::collect` data-collection metadata.
pub const TCP_COLLECT: DataCollectionOperation =
    operation(TCP_COLLECTION, DataCollectionAction::Collect);
/// `TCP::release` data-collection metadata.
pub const TCP_RELEASE: DataCollectionOperation =
    operation(TCP_COLLECTION, DataCollectionAction::Release);
/// `TCP::payload` data-collection metadata.
pub const TCP_PAYLOAD: DataCollectionOperation =
    operation(TCP_COLLECTION, DataCollectionAction::Payload);
/// `SSL::collect` data-collection metadata.
pub const SSL_COLLECT: DataCollectionOperation =
    operation(SSL_COLLECTION, DataCollectionAction::Collect);
/// `SSL::release` data-collection metadata.
pub const SSL_RELEASE: DataCollectionOperation =
    operation(SSL_COLLECTION, DataCollectionAction::Release);
/// `SSL::payload` data-collection metadata.
pub const SSL_PAYLOAD: DataCollectionOperation =
    operation(SSL_COLLECTION, DataCollectionAction::Payload);
/// `UDP::payload` data-collection metadata.
pub const UDP_PAYLOAD: DataCollectionOperation =
    operation(UDP_COLLECTION, DataCollectionAction::Payload);
/// `ASM::payload` data-collection metadata.
pub const ASM_PAYLOAD: DataCollectionOperation =
    operation(ASM_COLLECTION, DataCollectionAction::Payload);

/// `MQTT::collect` data-collection metadata.
pub const MQTT_COLLECT: DataCollectionOperation =
    operation(MQTT_COLLECTION, DataCollectionAction::Collect);
/// `MQTT::release` data-collection metadata.
pub const MQTT_RELEASE: DataCollectionOperation =
    operation(MQTT_COLLECTION, DataCollectionAction::Release);
const MQTT_PAYLOAD_REQUIREMENT_FORMS: &[PayloadCollectionRequirementForm] = &[
    PayloadCollectionRequirementForm {
        argument_prefix: &["length"],
        requirement: PayloadCollectionRequirement::NotRequired,
    },
    PayloadCollectionRequirementForm {
        argument_prefix: &["replace"],
        requirement: PayloadCollectionRequirement::NotRequired,
    },
    PayloadCollectionRequirementForm {
        argument_prefix: &["prepend"],
        requirement: PayloadCollectionRequirement::NotRequired,
    },
    PayloadCollectionRequirementForm {
        argument_prefix: &["append"],
        requirement: PayloadCollectionRequirement::ExplicitCollect,
    },
];
/// `MQTT::payload` data-collection metadata, including call-form differences.
pub const MQTT_PAYLOAD: DataCollectionOperation = DataCollectionOperation {
    protocol: MQTT_COLLECTION,
    action: DataCollectionAction::Payload,
    payload_requirement_forms: MQTT_PAYLOAD_REQUIREMENT_FORMS,
};

/// `MR::collect` data-collection metadata.
pub const MR_COLLECT: DataCollectionOperation =
    operation(MR_COLLECTION, DataCollectionAction::Collect);
/// `MR::release` data-collection metadata.
pub const MR_RELEASE: DataCollectionOperation =
    operation(MR_COLLECTION, DataCollectionAction::Release);
/// `MR::payload` data-collection metadata.
pub const MR_PAYLOAD: DataCollectionOperation =
    operation(MR_COLLECTION, DataCollectionAction::Payload);

/// `RTSP::collect` data-collection metadata.
pub const RTSP_COLLECT: DataCollectionOperation =
    operation(RTSP_COLLECTION, DataCollectionAction::Collect);
/// `RTSP::release` data-collection metadata.
pub const RTSP_RELEASE: DataCollectionOperation =
    operation(RTSP_COLLECTION, DataCollectionAction::Release);
/// `RTSP::payload` data-collection metadata.
pub const RTSP_PAYLOAD: DataCollectionOperation =
    operation(RTSP_COLLECTION, DataCollectionAction::Payload);

/// `SCTP::collect` data-collection metadata.
pub const SCTP_COLLECT: DataCollectionOperation =
    operation(SCTP_COLLECTION, DataCollectionAction::Collect);
/// `SCTP::release` data-collection metadata.
pub const SCTP_RELEASE: DataCollectionOperation =
    operation(SCTP_COLLECTION, DataCollectionAction::Release);
/// `SCTP::payload` data-collection metadata.
pub const SCTP_PAYLOAD: DataCollectionOperation =
    operation(SCTP_COLLECTION, DataCollectionAction::Payload);

/// `WS::collect` data-collection metadata.
pub const WS_COLLECT: DataCollectionOperation =
    operation(WS_COLLECTION, DataCollectionAction::Collect);
/// `WS::release` data-collection metadata.
pub const WS_RELEASE: DataCollectionOperation =
    operation(WS_COLLECTION, DataCollectionAction::Release);
/// `WS::payload` data-collection metadata.
pub const WS_PAYLOAD: DataCollectionOperation =
    operation(WS_COLLECTION, DataCollectionAction::Payload);

/// `CACHE::payload` event-owned payload metadata.
pub const CACHE_PAYLOAD: DataCollectionOperation =
    operation(CACHE_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);
/// `DIAMETER::payload` event-owned payload metadata.
pub const DIAMETER_PAYLOAD: DataCollectionOperation =
    operation(DIAMETER_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);
/// `GTP::payload` event-owned payload metadata.
pub const GTP_PAYLOAD: DataCollectionOperation =
    operation(GTP_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);
/// `REWRITE::payload` event-owned payload metadata.
pub const REWRITE_PAYLOAD: DataCollectionOperation =
    operation(REWRITE_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);
/// `SIP::payload` event-owned payload metadata.
pub const SIP_PAYLOAD: DataCollectionOperation =
    operation(SIP_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);
/// `XML::payload` event-owned payload metadata.
pub const XML_PAYLOAD: DataCollectionOperation =
    operation(XML_PAYLOAD_AVAILABLE, DataCollectionAction::Payload);

/// Per-event protocol stack properties.
///
/// Describes which connection side an event fires on, what transport
/// it requires, which profiles must be active, its lifecycle on the
/// `BIG-IP` release axis, and classification flags (hot, common).
#[derive(Debug, Clone, PartialEq, Eq)]
// `client_side` / `server_side` are mutually exclusive in
// principle but the static tables include both-sides events; the
// remaining three (`flow`, `hot`, `common`) are
// orthogonal classification facts. A bitflags consolidation is
// possible but the type is part of the registry's public surface
// and the static-data tables encode 247 events as `EventProps {
// client_side: true, ... }` literals.
#[allow(clippy::struct_excessive_bools)]
pub struct EventProps {
    /// Fires on client side.
    pub client_side: bool,
    /// Fires on server side.
    pub server_side: bool,
    /// Direction used by side-sensitive commands in this event when the
    /// public firing flags alone are ambiguous.
    pub command_side: ConnectionSide,
    /// Required transport: `"tcp"`, `"udp"`, or both.
    pub transport: &'static [&'static str],
    /// Profile types that must be active for this event.
    pub implied_profiles: &'static [&'static str],
    /// Whether there is active traffic flow during this event.
    pub flow: bool,
    /// Commonly used event (hot path).
    pub hot: bool,
    /// Commonly used event (general).
    pub common: bool,
    /// Parent event for data events (e.g. `HTTP_REQUEST` for `HTTP_REQUEST_DATA`).
    pub setup_event: Option<&'static str>,
    /// For a data `*_DATA` event: protocol families that can make it fire.
    ///
    /// A family whose registry descriptor requires an explicit collect needs
    /// that operation on [`Self::data_collect_side`]. A
    /// family such as UDP can supply payload without a collect, so its
    /// presence is a valid non-collect alternative. Empty means this is not a
    /// data-collection event. (`HTTP_REQUEST_DATA` ⇒ `["HTTP"]`: it has no
    /// non-collect alternative.)
    pub data_collect_protocols: &'static [&'static str],
    /// The connection side that must issue the collect for a collect-gated
    /// `*_DATA` event; `None` when not collect-gated. (Held explicitly
    /// because it is not the event's firing side — `SERVER_DATA` fires on
    /// both sides yet requires a *server*-side collect.)
    pub data_collect_side: Option<crate::side_effects::ConnectionSide>,
    /// Introduction / deprecation / retirement releases of this event on
    /// the `BIG-IP` release axis. An absent introducing release inherits the
    /// axis baseline (declared present since BIG-IP 15.0 —
    /// `VersionKey::BigipVersion.baseline_version()`).
    pub lifecycle: Lifecycle,
}

impl EventProps {
    /// Human-readable connection-side label — one of `"client-side"`,
    /// `"server-side"`, `"client-side and server-side"`, or `"global"`.
    #[must_use]
    pub fn side_label(&self) -> &'static str {
        match (self.client_side, self.server_side) {
            (true, true) => "client-side and server-side",
            (true, false) => "client-side",
            (false, true) => "server-side",
            (false, false) => "global",
        }
    }

    /// Effective direction for side-sensitive commands in this event.
    #[must_use]
    pub fn command_side(&self) -> Option<ConnectionSide> {
        match self.command_side {
            ConnectionSide::Client | ConnectionSide::Server => Some(self.command_side),
            _ => match (self.client_side, self.server_side) {
                (true, false) => Some(ConnectionSide::Client),
                (false, true) => Some(ConnectionSide::Server),
                _ => None,
            },
        }
    }

    /// Default: not side-specific, no transport, flow = true.
    const DEFAULT: Self = Self {
        client_side: false,
        server_side: false,
        command_side: ConnectionSide::None,
        transport: &[],
        implied_profiles: &[],
        flow: true,
        hot: false,
        common: false,
        setup_event: None,
        data_collect_protocols: &[],
        data_collect_side: None,
        lifecycle: Lifecycle::UNSPECIFIED,
    };

    /// The event's lifecycle with the `BIG-IP` axis baseline filled in for an
    /// absent introducing release.
    #[must_use]
    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
            .with_baseline(tcl_dialect::VersionKey::BigipVersion.baseline_version())
    }

    /// Whether the event is deprecated at `bigip_version`, or — with no
    /// resolved release — whether it is ever deprecated. Version-agnostic
    /// surfaces (a plain hover, the catalogue dump) pass `None`.
    #[must_use]
    pub fn is_deprecated(&self, bigip_version: Option<&str>) -> bool {
        match bigip_version {
            Some(_) => self.lifecycle.deprecated_at(bigip_version),
            None => self.lifecycle.is_deprecated_anywhere(),
        }
    }
}

/// What a command requires from the protocol stack.
///
/// Embedded on command specs via `excluded_events` and `EventRequires`.
#[derive(Debug, Clone, PartialEq, Eq)]
// `client_side` / `server_side` / `flow` are orthogonal
// protocol-stack requirements. Same deferral as
// [`EventProps`]: registry public surface, static-data literals.
#[allow(clippy::struct_excessive_bools)]
pub struct EventRequires {
    /// Requires client side.
    pub client_side: bool,
    /// Requires server side.
    pub server_side: bool,
    /// Required transport (`"tcp"` or `"udp"`).
    pub transport: Option<&'static str>,
    /// Required profile types.
    pub profiles: &'static [&'static str],
    /// Events where the command is unconditionally valid.
    pub also_in: &'static [&'static str],
    /// Requires active traffic flow.
    pub flow: bool,
}

/// Event-validity override for one literal command-argument prefix.
///
/// A command's top-level [`EventRequires`] describes its ordinary form, but a
/// few Tcl dialect commands deliberately have subforms with different event
/// contracts. `FIX::tag get`, for example, reads a live FIX message while
/// `FIX::tag map set` configures a mapping and is valid outside that event.
/// Keeping the distinction in registry data lets every consumer select the
/// right contract from the call words without knowing the command name.
///
/// The longest matching prefix wins. `requires: None` means that the matching
/// form has no layer/profile requirement; `only_in` can still constrain it to
/// named events when the dialect documentation gives a closed event set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRequirementForm {
    /// Literal leading words after the command name that select this form.
    pub argument_prefix: &'static [&'static str],
    /// Layer/profile requirements for the selected form.
    pub requires: Option<EventRequires>,
    /// Non-empty means the selected form is legal only in these events.
    pub only_in: &'static [&'static str],
}

impl EventRequirementForm {
    /// Whether `args` begins with this form's literal selector.
    /// An empty selector is the exact no-argument form, not a wildcard.
    #[must_use]
    pub fn matches(&self, args: &[&str]) -> bool {
        if self.argument_prefix.is_empty() {
            args.is_empty()
        } else {
            args.starts_with(self.argument_prefix)
        }
    }
}

/// How sure a command's declared event emission is.
///
/// Kept explicit rather than collapsed to a boolean because the three cases
/// need different treatment by a reachability model: only [`Self::Definite`]
/// licenses "this event will run", and [`Self::Asynchronous`] must never be
/// read as same-frame fall-through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventEmissionCertainty {
    /// The form always raises the event.
    Definite,
    /// The form may raise the event; something outside the call decides.
    ///
    /// `TCP::notify request` raises `USER_REQUEST` *unless* an mblb
    /// message-boundary context consumes it instead, and nothing at the call
    /// site distinguishes the two.
    Possible,
    /// The form raises the event later, on another stack.
    ///
    /// `NAME::lookup` returns immediately and `NAME_RESOLVED` fires when the
    /// DNS answer arrives, so the handler is reachable but is not a
    /// continuation of the caller.
    Asynchronous,
}

/// The iRules events one command form can raise.
///
/// Separate from [`EventRequires`], which answers the opposite question:
/// whether a command is legal *inside* the event it is written in.
///
/// An empty [`Self::events`] is a positive fact — "this form raises nothing" —
/// not an absence. `TCP::notify eom` declares it so that the form cannot
/// inherit a broader form's emission, which is exactly the mistake a
/// consumer-side command-name table would make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventEmission {
    /// Target event names. Every name must exist in the event registry; a
    /// drift test enforces that, so a typo cannot silently emit nothing.
    pub events: &'static [&'static str],
    /// How sure the emission is.
    pub certainty: EventEmissionCertainty,
}

/// Event emission for one literal command-argument prefix.
///
/// The same selection rule as [`EventRequirementForm`]: longest matching
/// literal prefix wins, and a command whose forms differ (`TCP::notify
/// request` / `response` / `eom`) describes each in registry data rather than
/// leaving consumers to match the subcommand by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventEmissionForm {
    /// Literal leading words after the command name that select this form.
    pub argument_prefix: &'static [&'static str],
    /// What the selected form raises.
    pub emission: EventEmission,
}

impl EventEmissionForm {
    /// Whether `args` begins with this form's literal selector.
    /// An empty selector is the exact no-argument form, not a wildcard —
    /// the whole-command fact is [`crate::spec::CommandSpec::event_emits`].
    #[must_use]
    pub fn matches(&self, args: &[&str]) -> bool {
        if self.argument_prefix.is_empty() {
            args.is_empty()
        } else {
            args.starts_with(self.argument_prefix)
        }
    }
}

/// The effective event contract for one resolved command call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedEventRequirements<'a> {
    /// Layer/profile requirements, if any.
    pub requires: Option<&'a EventRequires>,
    /// A closed event set, when the form has one.
    pub only_in: &'a [&'a str],
    /// Whether an argument-prefix form selected this contract. A matching
    /// unrestricted form is intentional and suppresses the command-name
    /// namespace fallback used by callers for legacy whole-command specs.
    pub matched_form: bool,
}

/// A step in an event flow chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowStep {
    /// Event name.
    pub event: &'static str,
    /// Logical phase (`init`, `l4_client`, `tls_client`, `http_request`, etc.).
    pub phase: &'static str,
    /// Whether this event only fires conditionally.
    pub conditional: bool,
    /// Human-readable condition note.
    pub condition_note: &'static str,
}

/// Complete event flow for a profile combination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowChain {
    /// Unique identifier (e.g. `"plain_tcp"`, `"tcp_clientssl_http"`).
    pub chain_id: &'static str,
    /// Human-readable description.
    pub description: &'static str,
    /// Profile types on the virtual server.
    pub profiles: &'static [&'static str],
    /// Ordered steps.
    pub steps: Vec<FlowStep>,
    /// Any caveats or implementation notes.
    pub notes: &'static str,
}

/// An entry in the master event firing order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderEntry {
    /// Event name.
    pub event: &'static str,
    /// Profile gates (must be active for event to fire). Empty = always fires.
    pub profile_gates: &'static [&'static str],
}

/// Event registry providing lookup over the static event tables.
pub struct EventRegistry {
    props: FxHashMap<&'static str, EventProps>,
    order: Vec<OrderEntry>,
    flow_chains: Vec<FlowChain>,
    once_per_connection: FxHashSet<&'static str>,
    per_request: FxHashSet<&'static str>,
    descriptions: FxHashMap<&'static str, &'static str>,
}

impl EventRegistry {
    /// The lifecycle of `event` on the BIG-IP release axis, with an absent
    /// introducing release inheriting the axis baseline (declared present
    /// since BIG-IP 15.0). `None` for an unknown event.
    #[must_use]
    pub fn event_lifecycle(&self, event: &str) -> Option<Lifecycle> {
        Some(self.get_props(event)?.lifecycle())
    }

    /// The lifecycle state of `event` at BIG-IP `version`. `None` for an
    /// unknown event.
    #[must_use]
    pub fn event_lifecycle_state(&self, event: &str, version: &str) -> Option<LifecycleState> {
        Some(self.event_lifecycle(event)?.state_at(Some(version)))
    }

    /// Whether `event` exists at BIG-IP `version` per the declared data
    /// (baseline semantics — see [`Self::event_lifecycle`]). Unknown
    /// events are `false`.
    #[must_use]
    pub fn event_available_at(&self, event: &str, version: &str) -> bool {
        self.event_lifecycle(event)
            .is_some_and(|life| life.available_at(Some(version)))
    }

    /// Build the event registry from static data.
    ///
    /// Called once at startup — the data is compiled into the binary.
    #[must_use]
    pub fn build() -> Self {
        let mut props = FxHashMap::default();
        for (name, ep) in event_props_table() {
            props.insert(name, ep);
        }
        Self {
            props,
            order: master_order(),
            flow_chains: flow_chains(),
            once_per_connection: once_per_connection(),
            per_request: per_request(),
            descriptions: crate::event_descriptions::EVENT_DESCRIPTIONS
                .iter()
                .copied()
                .collect(),
        }
    }

    /// Description prose for `event`, or `None` when none is recorded.
    #[must_use]
    pub fn description(&self, event: &str) -> Option<&'static str> {
        self.descriptions.get(event).copied()
    }

    /// Multiplicity category for `event` — one of `"init"`,
    /// `"once_per_connection"`, `"per_request"`, or `"unknown"`.
    #[must_use]
    pub fn multiplicity(&self, event: &str) -> &'static str {
        if event == "RULE_INIT" {
            "init"
        } else if self.is_once_per_connection(event) {
            "once_per_connection"
        } else if self.is_per_request(event) {
            "per_request"
        } else {
            "unknown"
        }
    }

    /// Look up event properties by name.
    #[must_use]
    pub fn get_props(&self, name: &str) -> Option<&EventProps> {
        self.props.get(name)
    }

    /// The data-collection alternatives of a `*_DATA` event: protocol
    /// families and the side (`"client"` / `"server"`) where an explicit
    /// collection would run. `None` when `event` is unknown or does not have
    /// a data-collection lifecycle.
    ///
    /// Drives IRULE1005 from the registry rather than a hardcoded compiler
    /// table. Consumers must also consult the protocol descriptor: UDP, for
    /// example, is an implicit alternative rather than a nonexistent
    /// `UDP::collect` command.
    #[must_use]
    pub fn data_collect_requirement(
        &self,
        event: &str,
    ) -> Option<(&'static [&'static str], &'static str)> {
        let props = self.get_props(event)?;
        let side = match props.data_collect_side? {
            ConnectionSide::Client => "client",
            ConnectionSide::Server => "server",
            _ => return None,
        };
        Some((props.data_collect_protocols, side))
    }

    /// Whether `data_event` is the matching implicit-release event for a
    /// collection started in `setup_event` on `side`.
    #[must_use]
    pub fn data_event_releases_collection(
        &self,
        data_event: &str,
        setup_event: &str,
        protocol: &str,
        side: ConnectionSide,
    ) -> bool {
        let Some(props) = self.get_props(data_event) else {
            return false;
        };
        props.setup_event == Some(setup_event)
            && props.data_collect_protocols.contains(&protocol)
            && props.data_collect_side == Some(side)
    }

    /// Whether an event name is known.
    #[must_use]
    pub fn is_known(&self, name: &str) -> bool {
        self.props.contains_key(name)
    }

    /// All known event names.
    #[must_use]
    pub fn all_event_names(&self) -> Vec<&str> {
        self.props.keys().copied().collect()
    }

    /// Number of registered events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.props.len()
    }

    /// Whether the registry has no events.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.props.is_empty()
    }

    /// Canonical event firing order.
    #[must_use]
    pub fn master_order(&self) -> &[OrderEntry] {
        &self.order
    }

    /// Available flow chains.
    #[must_use]
    pub fn flow_chains(&self) -> &[FlowChain] {
        &self.flow_chains
    }

    /// Whether an event fires at most once per connection.
    #[must_use]
    pub fn is_once_per_connection(&self, event: &str) -> bool {
        self.once_per_connection.contains(event)
    }

    /// Whether an event fires per request/transaction.
    #[must_use]
    pub fn is_per_request(&self, event: &str) -> bool {
        self.per_request.contains(event)
    }

    /// The multiplicity category for an event: `"init"`,
    /// `"once_per_connection"`, `"per_request"`, or `"unknown"`.
    #[must_use]
    pub fn event_multiplicity(&self, event: &str) -> &'static str {
        if event == "RULE_INIT" {
            "init"
        } else if self.once_per_connection.contains(event) {
            "once_per_connection"
        } else if self.per_request.contains(event) {
            "per_request"
        } else {
            "unknown"
        }
    }

    /// Sort `events` into canonical firing order. Events absent from the
    /// master-order table are appended in sorted order, so none are dropped.
    ///
    /// Callers pass a unique
    /// set of names (duplicates would each be kept).
    #[must_use]
    pub fn order_events(&self, events: &[String]) -> Vec<String> {
        let mut known: Vec<(usize, String)> = Vec::new();
        let mut unknown: Vec<String> = Vec::new();
        for evt in events {
            match self.master_order_index(evt) {
                Some(idx) => known.push((idx, evt.clone())),
                None => unknown.push(evt.clone()),
            }
        }
        known.sort();
        unknown.sort();
        known.into_iter().map(|(_, e)| e).chain(unknown).collect()
    }

    /// Scan the `when EVENT` handler names from `source` and return them in
    /// canonical firing order (order the scanned events).
    #[must_use]
    pub fn order_events_for_file(&self, source: &str) -> Vec<String> {
        self.order_events(&scan_when_events(source))
    }

    /// Return a note when a variable set in `set_event` has
    /// scoping concerns when read in `read_event`.
    ///
    /// Returns `None` when there's no concern — the caller's
    /// cross-event analysis (`ConnectionScope::build`) treats
    /// a `None` result as "valid cross-event flow" and records
    /// the variable in the `cross_event_defs` /
    /// `cross_event_imports` sets.
    #[must_use]
    pub fn variable_scope_note(&self, set_event: &str, read_event: &str) -> Option<String> {
        if set_event == "RULE_INIT" {
            return None;
        }
        let set_idx = self.master_order_index(set_event)?;
        let read_idx = self.master_order_index(read_event)?;
        if read_idx < set_idx {
            return Some(format!(
                "variable set in {set_event} is not yet available in {read_event} (fires earlier)"
            ));
        }
        if self.per_request.contains(set_event) && self.once_per_connection.contains(read_event) {
            return Some(format!(
                "variable set in {set_event} (per-request) may not \
                 be set yet in {read_event} (per-connection)"
            ));
        }
        None
    }

    /// Whether `event` first fires before `other` does. An event outside the
    /// firing-order table is not known to.
    #[must_use]
    pub fn fires_before(&self, event: &str, other: &str) -> bool {
        match (
            self.master_order_index(event),
            self.master_order_index(other),
        ) {
            (Some(event), Some(other)) => event < other,
            _ => false,
        }
    }

    /// Whether `event` may run after later events of its connection have run:
    /// it repeats, as `HTTP_REQUEST` does on a keep-alive connection, or it
    /// follows what a request asks for, as `CLIENTSSL_HANDSHAKE` follows
    /// `SSL::renegotiate`. An unknown event is assumed to.
    #[must_use]
    pub fn may_run_again(&self, event: &str) -> bool {
        !self.once_per_connection.contains(event) || REQUESTED_AGAIN.contains(&event)
    }

    /// Position of `event` in [`Self::master_order`], or `None`
    /// when the event isn't in the firing-order table.
    fn master_order_index(&self, event: &str) -> Option<usize> {
        self.order.iter().position(|e| e.event == event)
    }

    /// Position of `event` in the master firing order, or `None` when the
    /// event isn't in it.
    #[must_use]
    pub fn event_index(&self, event: &str) -> Option<usize> {
        self.master_order_index(event)
    }
}

/// Parse top-level iRules event handlers through the shared syntax owner.
#[must_use]
pub fn top_level_when_handlers(source: &str) -> Vec<tcl_syntax::event_handler::EventHandler> {
    let resolver = WrittenHeadResolver;
    top_level_when_handlers_with_registry_and_head_resolver(
        source,
        crate::model::ingress::static_context_for("f5-irules").commands(),
        &resolver,
    )
}

/// Resolve a written command head at its absolute document offset.
///
/// The registry owns the top-level script boundary because command specs
/// declare which words are executable scripts. It cannot itself infer Tcl
/// command-table mutations, so a compiler or editor that has such facts
/// supplies them here.
/// An empty answer deliberately means a proven rebound: it cannot resolve a
/// registry spec or open a script surface.
pub trait CommandHeadResolver {
    /// Return the effective registry spelling for `written` at `offset`.
    fn resolve<'a>(&'a self, written: &str, offset: u32) -> Cow<'a, str>;
}

/// The lexical fallback for consumers without document identity facts.
struct WrittenHeadResolver;

impl CommandHeadResolver for WrittenHeadResolver {
    fn resolve<'a>(&'a self, written: &str, _offset: u32) -> Cow<'a, str> {
        Cow::Owned(written.to_owned())
    }
}

/// Whether an effective head opens the shared event-handler boundary grammar.
///
/// This is exclusively a registry trait on the effective, offset-resolved
/// command binding. In particular, a Tcl user proc spelled `when` is not an
/// iRules event handler merely because its written head happens to match.
fn is_event_handler_head(registry: &crate::CommandRegistry, resolved: &str) -> bool {
    registry
        .get(resolved)
        .is_some_and(|spec| spec.traits.contains(crate::Traits::IS_EVENT_HANDLER))
}

/// Parse top-level event handlers after resolving each command head.
///
/// Handler layout remains syntax-owned, while the registry decides whether the
/// effective command carries [`crate::Traits::IS_EVENT_HANDLER`].
#[must_use]
pub fn top_level_when_handlers_with_registry_and_head_resolver(
    source: &str,
    registry: &crate::CommandRegistry,
    resolver: &dyn CommandHeadResolver,
) -> Vec<tcl_syntax::event_handler::EventHandler> {
    let config = registry.profile().map_or_else(
        || LexerConfig::for_file_dialect("f5-irules"),
        |profile| LexerConfig::from_grammar(profile.grammar),
    );
    let events = EventRegistry::build();
    let mut handlers = tcl_syntax::event_handler::event_handlers_with_head_predicate(
        source,
        config,
        |written, offset| {
            let effective_head = resolver.resolve(written, offset);
            is_event_handler_head(registry, effective_head.as_ref())
        },
    );
    handlers.retain(|handler| {
        let args: Vec<&str> = handler.arguments.iter().map(String::as_str).collect();
        crate::events::IrulesDeclarationArguments::new(
            &args,
            &handler.argument_tokens,
            &handler.argument_single_tokens,
            &handler.argument_closed_braced_tokens,
        )
        .and_then(|arguments| registry.irules_event_declaration(arguments, &events))
        .is_some()
    });
    apply_inherited_priorities(source, config, registry, resolver, &mut handlers);
    handlers
}

fn apply_inherited_priorities(
    source: &str,
    config: LexerConfig,
    registry: &crate::CommandRegistry,
    resolver: &dyn CommandHeadResolver,
    handlers: &mut [tcl_syntax::event_handler::EventHandler],
) {
    use tcl_lexer::{SourceMap, word_span_at};

    let sm = SourceMap::new(source);
    let mut inherited = BIGIP_EVENT_HANDLER_PRIORITY.default_priority;
    let mut next_handler = 0usize;
    for command in tcl_syntax::event_handler::script_commands(source, config) {
        let Some([head]) = command.words.first().map(Vec::as_slice) else {
            continue;
        };
        let offset = word_span_at(source, head.span).start();
        while handlers
            .get(next_handler)
            .is_some_and(|handler| handler.span.start() < offset)
        {
            next_handler += 1;
        }
        if let Some(handler) = handlers
            .get_mut(next_handler)
            .filter(|handler| handler.span.start() == offset)
        {
            handler.effective_priority = handler
                .priority
                .and_then(|value| u16::try_from(value).ok())
                .unwrap_or(inherited);
            next_handler += 1;
            continue;
        }
        let effective = resolver.resolve(sm.token_text(*head), offset);
        let name = effective.as_ref();
        let Some(args) = command
            .words
            .iter()
            .skip(1)
            .map(|word| match word.as_slice() {
                [token] => Some(sm.token_text(*token)),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if let Some(IrulesTopLevelDeclaration::Priority { value }) =
            registry.irules_top_level_effect(name, &args)
        {
            inherited = value;
        }
    }
}

/// Parse syntactically valid top-level event declarations without filtering
/// unknown event names. This is exclusively for unknown-event diagnostics;
/// executable inventories must use [`top_level_when_handlers_with_registry_and_head_resolver`].
#[must_use]
pub fn top_level_when_handler_candidates_with_registry_and_head_resolver(
    source: &str,
    registry: &crate::CommandRegistry,
    resolver: &dyn CommandHeadResolver,
) -> Vec<tcl_syntax::event_handler::EventHandler> {
    let config = registry.profile().map_or_else(
        || LexerConfig::for_file_dialect("f5-irules"),
        |profile| LexerConfig::from_grammar(profile.grammar),
    );
    tcl_syntax::event_handler::event_handlers_with_head_predicate(
        source,
        config,
        |written, offset| {
            let effective_head = resolver.resolve(written, offset);
            is_event_handler_head(registry, effective_head.as_ref())
        },
    )
    .into_iter()
    .filter(|handler| {
        let args: Vec<&str> = handler.arguments.iter().map(String::as_str).collect();
        crate::events::IrulesDeclarationArguments::new(
            &args,
            &handler.argument_tokens,
            &handler.argument_single_tokens,
            &handler.argument_closed_braced_tokens,
        )
        .and_then(|arguments| registry.irules_event_declaration_shape(arguments))
        .is_some()
    })
    .collect()
}

/// Scan distinct top-level event handlers through the shared Tcl syntax
/// owner. Names are normalised to upper case and returned in first-seen order;
/// the caller orders them canonically via [`EventRegistry::order_events`].
#[must_use]
pub fn scan_when_events(source: &str) -> Vec<String> {
    let mut seen = FxHashSet::default();
    let mut out = Vec::new();
    for handler in top_level_when_handlers(source) {
        if seen.insert(handler.event.clone()) {
            out.push(handler.event);
        }
    }
    out
}

/// True when an event's [`EventProps`] satisfy a command's [`EventRequires`].
///
/// The single canonical implementation of the event-validity test.  Used both
/// by the per-command "valid events" hover list and by
/// [`crate::CommandRegistry::valid_irules_commands_for_event`].
#[must_use]
pub fn event_satisfies(
    props: &EventProps,
    requires: &EventRequires,
    event_name: &str,
    profiles: &crate::profiles::ProfileRegistry,
) -> bool {
    if requires.also_in.contains(&event_name) {
        return true;
    }
    if requires.flow && !props.flow {
        return false;
    }
    if requires.client_side && !props.client_side {
        return false;
    }
    if requires.server_side && !props.server_side {
        return false;
    }
    if let Some(t) = requires.transport
        && !props.transport.contains(&t)
    {
        return false;
    }
    !(!requires.profiles.is_empty()
        && !profiles.stack_satisfies(requires.profiles, props.implied_profiles))
}

// Full static data — auto-generated.

// AUTO-GENERATED — do not edit manually

include!("traffic_map/events.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_event_registry() {
        let reg = EventRegistry::build();
        assert!(reg.len() > 10);
        assert!(reg.is_known("HTTP_REQUEST"));
        assert!(!reg.is_known("NONEXISTENT_EVENT"));
    }

    #[test]
    fn event_props_lookup() {
        let reg = EventRegistry::build();
        let props = reg.get_props("HTTP_REQUEST").unwrap();
        assert!(props.client_side);
        assert!(props.hot);
        assert!(props.implied_profiles.contains(&"HTTP"));
    }

    #[test]
    fn command_side_distinguishes_ambiguous_response_events() {
        let reg = EventRegistry::build();
        assert_eq!(
            reg.get_props("HTTP_REQUEST")
                .and_then(EventProps::command_side),
            Some(ConnectionSide::Client)
        );
        assert_eq!(
            reg.get_props("HTTP_RESPONSE")
                .and_then(EventProps::command_side),
            Some(ConnectionSide::Server)
        );
        assert_eq!(
            reg.get_props("HTTP_PROXY_RESPONSE")
                .and_then(EventProps::command_side),
            None,
            "an ambiguous event without an explicit command side must abstain"
        );
    }

    #[test]
    fn implicit_release_requires_the_matching_setup_event_and_side() {
        let reg = EventRegistry::build();
        assert!(reg.data_event_releases_collection(
            "HTTP_RESPONSE_DATA",
            "HTTP_RESPONSE",
            "HTTP",
            ConnectionSide::Server,
        ));
        assert!(!reg.data_event_releases_collection(
            "HTTP_RESPONSE_DATA",
            "HTTP_REQUEST",
            "HTTP",
            ConnectionSide::Server,
        ));
        assert!(!reg.data_event_releases_collection(
            "HTTP_RESPONSE_DATA",
            "HTTP_RESPONSE",
            "HTTP",
            ConnectionSide::Client,
        ));
    }

    #[test]
    fn once_per_connection_check() {
        let reg = EventRegistry::build();
        assert!(reg.is_once_per_connection("CLIENT_ACCEPTED"));
        assert!(!reg.is_once_per_connection("HTTP_REQUEST"));
    }

    #[test]
    fn per_request_check() {
        let reg = EventRegistry::build();
        assert!(reg.is_per_request("HTTP_REQUEST"));
        assert!(!reg.is_per_request("CLIENT_ACCEPTED"));
    }

    #[test]
    fn master_order_starts_with_rule_init() {
        let reg = EventRegistry::build();
        assert_eq!(reg.master_order()[0].event, "RULE_INIT");
    }

    #[test]
    fn flow_chains_exist() {
        let reg = EventRegistry::build();
        assert!(!reg.flow_chains().is_empty());
        assert_eq!(reg.flow_chains()[0].chain_id, "plain_tcp");
    }

    #[test]
    fn event_scan_uses_top_level_rooted_normalised_owner() {
        assert_eq!(
            scan_when_events("::when http_request { if {1} { :::when client_data {} } }"),
            ["HTTP_REQUEST"]
        );
    }

    #[test]
    fn event_scan_ignores_nested_script_surfaces() {
        let source = r#"
            set payload {when CLIENT_DATA {}}
            set quoted "when SERVER_DATA {}"
            # when RULE_INIT {}
            ::when http_request { if {1} { :::when client_data {} } }
        "#;
        assert_eq!(scan_when_events(source), ["HTTP_REQUEST"]);
    }

    #[test]
    fn event_scan_ignores_case_and_unavailable_apply_when_words() {
        let registry = crate::model::ingress::static_context_for("f5-irules").commands();
        let source = r"
            switch -- $x { a { when CLIENT_DATA {} } default { when SERVER_DATA {} } }
            apply {{} { when HTTP_REQUEST {} }}
            set inert {when RULE_INIT {}}
        ";
        let events: Vec<_> = top_level_when_handlers_with_registry_and_head_resolver(
            source,
            registry,
            &WrittenHeadResolver,
        )
        .into_iter()
        .map(|handler| handler.event)
        .collect();
        assert!(events.is_empty());
    }

    #[test]
    fn non_irules_definition_bodies_are_not_event_handlers() {
        let tcl = crate::model::ingress::static_context_for("tcl9.0").commands();
        let source = r"
            oo::class create C {
                method m {} { when HTTP_REQUEST {} }
                self { method n {} { when CLIENT_DATA {} } }
                property p -get { when SERVER_DATA {} }
            }
        ";
        let events: Vec<_> = top_level_when_handlers_with_registry_and_head_resolver(
            source,
            tcl,
            &WrittenHeadResolver,
        )
        .into_iter()
        .map(|handler| handler.event)
        .collect();
        assert!(
            events.is_empty(),
            "Tcl's user-level `when` is not an iRules handler"
        );

        let source = r"
            snit::type S { method m {} { when RULE_INIT {} } }
            itcl::class I { public method m {} { when CLIENT_ACCEPTED {} } }
        ";
        let events: Vec<_> = top_level_when_handlers_with_registry_and_head_resolver(
            source,
            crate::model::ingress::static_context_for("tcl8.6").commands(),
            &WrittenHeadResolver,
        )
        .into_iter()
        .map(|handler| handler.event)
        .collect();
        assert!(
            events.is_empty(),
            "non-iRules dialects have no event-handler trait"
        );
    }

    #[test]
    fn a_user_proc_named_when_is_not_an_event_handler() {
        let source = r"
            proc when {event body} { puts $event }
            when HTTP_REQUEST {}
        ";
        let events: Vec<_> = top_level_when_handlers_with_registry_and_head_resolver(
            source,
            crate::model::ingress::static_context_for("tcl9.0").commands(),
            &WrittenHeadResolver,
        )
        .into_iter()
        .map(|handler| handler.event)
        .collect();
        assert!(events.is_empty());
    }

    #[test]
    fn declaration_source_facts_distinguish_closed_and_unterminated_braces() {
        let closed = "when HTTP_REQUEST { pool live }";
        let unterminated = "when HTTP_REQUEST { pool inert";
        for (source, expected) in [(closed, true), (unterminated, false)] {
            let command = tcl_syntax::event_handler::script_commands(
                source,
                LexerConfig::for_file_dialect("f5-irules"),
            )
            .into_iter()
            .next()
            .expect("one recovered command");
            let tokens: Vec<Token> = command.words.iter().skip(1).map(|word| word[0]).collect();
            let single: Vec<bool> = command
                .words
                .iter()
                .skip(1)
                .map(|word| word.len() == 1)
                .collect();
            let facts = closed_braced_argument_words(source, &tokens, &single)
                .expect("parallel argument facts");
            assert_eq!(facts.last().copied(), Some(expected), "{source:?}");
        }
    }
}
