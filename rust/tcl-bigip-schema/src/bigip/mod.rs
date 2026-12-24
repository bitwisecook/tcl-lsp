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

//! BIG-IP object registry — object/property specs.
//!
//! Each [`BigipObjectSpec`]
//! describes one tmsh object kind (its module, object-type words,
//! header keys) and the schema of its properties (value kind, enum
//! values, references to other kinds, list operators, defaults, …).
//!
//! The spec data (`data::ltm`, `data::apm`, `data::gtm`, … — one file per
//! tmsh module word) is hand-maintained `&'static` const
//! data; see `data/mod.rs` for provenance and the
//! `cargo xtask bigip-data-schema --check` consistency gate.

use std::cmp::Ordering;
use std::collections::HashMap;

mod analytics_report_reference_edges;
pub mod data;
mod listener_reference_edges;
pub mod model_dispatch;
mod monitor_reference_edges;
mod object_property_reference_edges;
mod persistence_reference_edges;
mod profile_reference_edges;
mod references;
mod route_domain_reference_edges;
mod snat_reference_edges;
pub mod tmsh_emit;
mod traffic_group_reference_edges;
mod virtual_server_reference_edges;
mod wideip_reference_edges;

use analytics_report_reference_edges::ANALYTICS_REPORT_DEVICE_GROUP_EDGES;
use listener_reference_edges::LISTENER_RULE_EDGES;
use monitor_reference_edges::MONITOR_DEFAULTS_FROM_EDGES;
use object_property_reference_edges::OBJECT_PROPERTY_EDGES;
use persistence_reference_edges::PERSISTENCE_DEFAULTS_FROM_EDGES;
use profile_reference_edges::PROFILE_DEFAULTS_FROM_EDGES;
use references::HISTORICAL_REFERENCE_EDGES;
use route_domain_reference_edges::ROUTE_DOMAIN_EDGES;
use snat_reference_edges::SNAT_POOL_EDGES;
use traffic_group_reference_edges::TRAFFIC_GROUP_EDGES;
use virtual_server_reference_edges::VIRTUAL_SERVER_EDGES;
use wideip_reference_edges::WIDEIP_POOL_EDGES;

/// A config-level reference edge of the BIG-IP object graph: property
/// [`property`](ReferenceEdge::property) of [`from_kind`](ReferenceEdge::from_kind)
/// — optionally scoped to a [`section`](ReferenceEdge::section) — may name any of
/// [`to_kinds`](ReferenceEdge::to_kinds). Kind names are the registry's canonical
/// underscore form (`ltm_pool`, `gtm_monitor_http`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceEdge {
    /// Source object kind (canonical underscore form).
    pub from_kind: &'static str,
    /// The property that carries the reference.
    pub property: &'static str,
    /// Sub-section the property sits in, when the reference is nested.
    pub section: Option<&'static str>,
    /// Candidate target kinds the property may name.
    pub to_kinds: &'static [&'static str],
}

const INHERITANCE_REFERENCE_EDGES: [ReferenceEdge;
    MONITOR_DEFAULTS_FROM_EDGES.len() + PERSISTENCE_DEFAULTS_FROM_EDGES.len()] =
    merge_reference_edges(MONITOR_DEFAULTS_FROM_EDGES, PERSISTENCE_DEFAULTS_FROM_EDGES);
const PROFILE_INHERITANCE_EDGES: [ReferenceEdge;
    INHERITANCE_REFERENCE_EDGES.len() + PROFILE_DEFAULTS_FROM_EDGES.len()] =
    merge_reference_edges(&INHERITANCE_REFERENCE_EDGES, PROFILE_DEFAULTS_FROM_EDGES);
const GTM_REFERENCE_EDGES: [ReferenceEdge; LISTENER_RULE_EDGES.len() + WIDEIP_POOL_EDGES.len()] =
    merge_reference_edges(LISTENER_RULE_EDGES, WIDEIP_POOL_EDGES);
const REPORT_AND_GTM_EDGES: [ReferenceEdge;
    ANALYTICS_REPORT_DEVICE_GROUP_EDGES.len() + GTM_REFERENCE_EDGES.len()] =
    merge_reference_edges(ANALYTICS_REPORT_DEVICE_GROUP_EDGES, &GTM_REFERENCE_EDGES);
const GENERATED_REFERENCE_EDGES: [ReferenceEdge;
    PROFILE_INHERITANCE_EDGES.len() + REPORT_AND_GTM_EDGES.len()] =
    merge_reference_edges(&PROFILE_INHERITANCE_EDGES, &REPORT_AND_GTM_EDGES);
const SCHEMA_REFERENCE_EDGES: [ReferenceEdge;
    GENERATED_REFERENCE_EDGES.len() + TRAFFIC_GROUP_EDGES.len()] =
    merge_reference_edges(&GENERATED_REFERENCE_EDGES, TRAFFIC_GROUP_EDGES);

const ROUTE_AND_SNAT_EDGES: [ReferenceEdge; ROUTE_DOMAIN_EDGES.len() + SNAT_POOL_EDGES.len()] =
    merge_reference_edges(ROUTE_DOMAIN_EDGES, SNAT_POOL_EDGES);
const ROUTE_SNAT_AND_VIRTUAL_EDGES: [ReferenceEdge;
    ROUTE_AND_SNAT_EDGES.len() + VIRTUAL_SERVER_EDGES.len()] =
    merge_reference_edges(&ROUTE_AND_SNAT_EDGES, VIRTUAL_SERVER_EDGES);
const ALL_GENERATED_REFERENCE_EDGES: [ReferenceEdge;
    SCHEMA_REFERENCE_EDGES.len() + ROUTE_SNAT_AND_VIRTUAL_EDGES.len()] =
    merge_reference_edges(&SCHEMA_REFERENCE_EDGES, &ROUTE_SNAT_AND_VIRTUAL_EDGES);

const SCHEMA_EDGES: [ReferenceEdge;
    ALL_GENERATED_REFERENCE_EDGES.len() + OBJECT_PROPERTY_EDGES.len()] =
    merge_reference_edges(&ALL_GENERATED_REFERENCE_EDGES, OBJECT_PROPERTY_EDGES);

/// Config-level reference edges of the BIG-IP object graph, ordered by
/// source kind, property and section.
pub static REFERENCE_EDGES: &[ReferenceEdge] = &merge_reference_edges::<
    { HISTORICAL_REFERENCE_EDGES.len() + SCHEMA_EDGES.len() },
>(HISTORICAL_REFERENCE_EDGES, &SCHEMA_EDGES);

const fn compare_edge_text(left: &str, right: &str) -> Ordering {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut index = 0;
    while index < left.len() && index < right.len() {
        if left[index] < right[index] {
            return Ordering::Less;
        }
        if left[index] > right[index] {
            return Ordering::Greater;
        }
        index += 1;
    }
    if left.len() < right.len() {
        Ordering::Less
    } else if left.len() > right.len() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

const fn compare_edge_keys(left: &ReferenceEdge, right: &ReferenceEdge) -> Ordering {
    match compare_edge_text(left.from_kind, right.from_kind) {
        Ordering::Equal => {}
        order => return order,
    }
    match compare_edge_text(left.property, right.property) {
        Ordering::Equal => {}
        order => return order,
    }
    match (left.section, right.section) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(left), Some(right)) => compare_edge_text(left, right),
    }
}

const fn merge_reference_edges<const N: usize>(
    historical: &[ReferenceEdge],
    generated: &[ReferenceEdge],
) -> [ReferenceEdge; N] {
    debug_assert!(N == historical.len() + generated.len());
    let mut output = [ReferenceEdge {
        from_kind: "",
        property: "",
        section: None,
        to_kinds: &[],
    }; N];
    let (mut historical_index, mut generated_index, mut index) = (0, 0, 0);
    while index < N {
        let edge = if generated_index == generated.len()
            || (historical_index < historical.len()
                && matches!(
                    compare_edge_keys(&historical[historical_index], &generated[generated_index]),
                    Ordering::Less
                )) {
            let next = historical[historical_index];
            historical_index += 1;
            next
        } else {
            let next = generated[generated_index];
            generated_index += 1;
            next
        };
        // Strict order rejects duplicates within or across either source,
        // along with an unsorted input, in debug builds.
        debug_assert!(
            index == 0 || matches!(compare_edge_keys(&output[index - 1], &edge), Ordering::Less),
            "reference-edge keys must be unique and in ascending order"
        );
        output[index] = edge;
        index += 1;
    }
    output
}

/// Reference edges declared for `from_kind`, in table order.
pub fn reference_edges_from(from_kind: &str) -> impl Iterator<Item = &'static ReferenceEdge> + '_ {
    REFERENCE_EDGES
        .iter()
        .filter(move |e| e.from_kind == from_kind)
}

/// The candidate target kinds `property` of `from_kind` may name — the first
/// matching edge's targets, or empty when there is none.
#[must_use]
pub fn reference_targets(from_kind: &str, property: &str) -> &'static [&'static str] {
    REFERENCE_EDGES
        .iter()
        .find(|e| e.from_kind == from_kind && e.property == property)
        .map_or(&[][..], |e| e.to_kinds)
}

/// Canonical property value-kind vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// `string`.
    String,
    /// `integer`.
    Integer,
    /// `float`.
    Float,
    /// `boolean`.
    Boolean,
    /// `enum` — value drawn from [`BigipPropertySpec::enum_values`].
    Enum,
    /// `reference` — names another object kind.
    Reference,
    /// `list`.
    List,
    /// `block` — nests sub-properties.
    Block,
    /// `unknown` / unclassified.
    Unknown,
    /// `ip-address`.
    IpAddress,
    /// `endpoint`.
    Endpoint,
    /// `object`.
    Object,
}

impl ValueKind {
    /// Stable wire tag matching `ValueKind` value
    /// (`"string"`, `"ip-address"`, …) — used by the audit dumper.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::Enum => "enum",
            Self::Reference => "reference",
            Self::List => "list",
            Self::Block => "block",
            Self::Unknown => "unknown",
            Self::IpAddress => "ip-address",
            Self::Endpoint => "endpoint",
            Self::Object => "object",
        }
    }
}

/// Address syntax admitted by an authored BIG-IP configuration property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressGrammar {
    /// Literal address with an optional route domain.
    Address,
    /// Literal or wildcard address.
    AddressOrWildcard,
    /// Address and prefix, or a default route.
    Network,
    /// Virtual-address reference and service.
    Destination,
    /// Pool member keys of node references and services.
    MemberKey,
    /// LTM monitor alias or endpoint.
    MonitorDestination,
    /// An address with an optional service, retaining both when present.
    Endpoint,
    /// A list of literal addresses with optional route domains.
    AddressList,
    /// A list of hosts with optional services.
    EndpointList,
    /// A contiguous IP mask or prefix.
    Mask,
    /// An ASCII DNS name.
    Fqdn,
    /// A numeric, named or wildcard transport service.
    Service,
    /// A GTM server and virtual-server key.
    GtmMemberKey,
}

/// Appliance coverage for an authored address property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressValidation {
    /// The registry has no matching appliance verdict for the local reader.
    Unmeasured,
    /// Validate syntax on SCF input identifying 21.1.
    Syntax21_1,
    /// Validate 21.1 syntax and resolve every explicit nonzero route domain.
    RouteDomain21_1,
}

impl AddressValidation {
    /// Whether the 21.1 reader can diagnose an invalid literal.
    #[must_use]
    pub const fn checks_syntax(self) -> bool {
        !matches!(self, Self::Unmeasured)
    }

    /// Whether the property requires a defined route domain.
    #[must_use]
    pub const fn requires_route_domain(self) -> bool {
        matches!(self, Self::RouteDomain21_1)
    }
}

/// Resolution metadata for one BIG-IP object kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigipObjectKindSpec {
    /// The registry's canonical kind name (e.g. `"ltm_virtual"`).
    pub kind: &'static str,
    /// Optional `BigipConfig` attribute name storing this kind.
    pub table_name: Option<&'static str>,
    /// Optional `BigipConfig` method name used to resolve references.
    pub resolver_name: Option<&'static str>,
    /// The tmsh module word (`ltm`, `gtm`, …).
    pub module: Option<&'static str>,
    /// tmsh object-type word(s) after the module (e.g. `"profile tcp"`).
    pub object_types: &'static [&'static str],
}

/// Target of a reference list in the historical graph and link readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphListTarget {
    /// A traffic-management iRule.
    LtmRule,
    /// A traffic-management policy.
    LtmPolicy,
    /// A network VLAN.
    NetVlan,
    /// A traffic-management profile family.
    LtmProfile,
    /// A traffic-management persistence profile family.
    LtmPersistence,
    /// An AFM rule list.
    FirewallRuleList,
    /// An AFM address list.
    FirewallAddressList,
}

impl GraphListTarget {
    /// Exact display spelling used by the graph's target resolver.
    const fn display_kind(self) -> &'static str {
        match self {
            Self::LtmRule => "ltm rule",
            Self::LtmPolicy => "ltm policy",
            Self::NetVlan => "net vlan",
            Self::LtmProfile => "ltm profile",
            Self::LtmPersistence => "ltm persistence",
            Self::FirewallRuleList => "security firewall rule-list",
            Self::FirewallAddressList => "security firewall address-list",
        }
    }
}

/// List form and display target selected by the graph and link readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphReferenceList {
    /// Each word names a target of the supplied display kind.
    Words(&'static str),
    /// Each keyed block's key names a target of the supplied display kind.
    Keys(&'static str),
}

/// Block form and display target selected by the graph and link readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphReferenceBlock {
    /// A source-translation block names this kind only in SNAT pool mode.
    SnatPool(&'static str),
    /// A keyed list of certificate, private key and chain references.
    CertKeyChain,
    /// A keyed list of AFM rules with endpoint lists and nested rule lists.
    FirewallRules,
}

/// A graph reference field in an SSL profile's certificate chain entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphCertificateField {
    /// The leaf certificate.
    Certificate,
    /// The private key.
    Key,
    /// The certificate chain.
    Chain,
}

impl GraphCertificateField {
    /// The exact spelling of the nested property.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Certificate => "cert",
            Self::Key => "key",
            Self::Chain => "chain",
        }
    }

    /// The graph's historical target kind for this field.
    ///
    /// The chain uses the certificate file target even though its validation
    /// descriptor lists different candidates.
    #[must_use]
    pub const fn display_kind(self) -> &'static str {
        match self {
            Self::Certificate | Self::Chain => "sys file ssl-cert",
            Self::Key => "sys file ssl-key",
        }
    }

    /// Classify an exact nested property name used by the graph.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Certificate, Self::Key, Self::Chain]
            .into_iter()
            .find(|field| field.name() == name)
    }
}

/// A field read from an AFM rule body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirewallRuleField {
    /// The rule action.
    Action,
    /// The IP protocol selector.
    IpProtocol,
    /// Whether to log matches.
    Log,
    /// A nested rule-list reference.
    RuleList,
    /// The source endpoint block.
    Source,
    /// The destination endpoint block.
    Destination,
}

impl FirewallRuleField {
    /// The exact property spelling used in TMSH.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::IpProtocol => "ip-protocol",
            Self::Log => "log",
            Self::RuleList => "rule-list",
            Self::Source => "source",
            Self::Destination => "destination",
        }
    }

    /// Classify an exact rule property name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Action,
            Self::IpProtocol,
            Self::Log,
            Self::RuleList,
            Self::Source,
            Self::Destination,
        ]
        .into_iter()
        .find(|field| field.name() == name)
    }
}

/// A list field in the source or destination of an AFM rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirewallEndpointField {
    /// References to port-list objects.
    PortLists,
    /// Inline ports and port ranges.
    Ports,
    /// References to address-list objects.
    AddressLists,
    /// Inline addresses.
    Addresses,
}

impl FirewallEndpointField {
    /// The exact property spelling used in TMSH.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PortLists => "port-lists",
            Self::Ports => "ports",
            Self::AddressLists => "address-lists",
            Self::Addresses => "addresses",
        }
    }

    /// Classify an exact endpoint property name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::PortLists,
            Self::Ports,
            Self::AddressLists,
            Self::Addresses,
        ]
        .into_iter()
        .find(|field| field.name() == name)
    }
}

/// Monitor family named by a top-level graph reference expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphMonitorFamily {
    /// An LTM monitor.
    Ltm,
    /// A GTM monitor.
    Gtm,
}

impl GraphMonitorFamily {
    /// Exact graph target spelling for the monitor family.
    #[must_use]
    pub const fn display_kind(self) -> &'static str {
        match self {
            Self::Ltm => "ltm monitor",
            Self::Gtm => "gtm monitor",
        }
    }
}

/// Parser selected by the graph and document-link readers for a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphPropertyReference {
    /// Simple words or keyed list items.
    List(GraphReferenceList),
    /// A monitor expression.
    Monitor(GraphMonitorFamily),
    /// A structured block.
    Block(GraphReferenceBlock),
}

/// Property metadata for schema/validation-aware tooling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BigipPropertySpec {
    /// Property identifier as it appears in tmsh.
    pub name: &'static str,
    /// Collapsed value tag.
    pub value_type: ValueKind,
    /// Parent sections this property may appear in.
    pub in_sections: &'static [&'static str],
    /// tmsh requires this field at create time.
    pub required: bool,
    /// Property may appear multiple times.
    pub repeated: bool,
    /// The literal `none` clears the value.
    pub allow_none: bool,
    /// Permitted value-space members (for `enum`).
    pub enum_values: &'static [&'static str],
    /// Inclusive lower bound.
    pub min_value: Option<f64>,
    /// Inclusive upper bound.
    pub max_value: Option<f64>,
    /// Optional regex constraint.
    pub pattern: &'static str,
    /// Object kinds this property may name — outbound graph edges.
    pub references: &'static [&'static str],
    /// Target of this property's historical graph list reader.
    pub graph_list_target: Option<GraphListTarget>,
    /// Reader for references named in a property block.
    pub graph_reference_block: Option<GraphReferenceBlock>,
    /// Monitor family targeted by this property's graph reference expression.
    pub graph_monitor_family: Option<GraphMonitorFamily>,
    /// Human-readable description.
    pub description: &'static str,
    /// Richer shape kind when `value_type` collapses the scalar.
    /// `None` when unset.
    pub shape_kind: Option<ValueKind>,
    /// Reader for an address-bearing scalar or keyed block.
    pub address_grammar: Option<AddressGrammar>,
    /// Appliance-backed validation for the property's reader.
    pub address_validation: AddressValidation,
    /// Documented default value.
    pub default: Option<&'static str>,
    /// Lifecycle flags (`deprecated`, `read_only`, `not_synced`, …).
    pub usage_flags: &'static [&'static str],
    /// tmsh list operators (`add` / `delete` / `replace-all-with`).
    pub list_operators: &'static [&'static str],
    /// Nested sub-properties for object-shaped blocks.
    pub block: &'static [BigipPropertySpec],
}

/// One table from property tables filed in several files, in the order given.
/// `N` is the sum of their lengths; a kind too large for one file builds its
/// table this way.
///
/// # Panics
///
/// At compile time, when `N` is not that sum.
#[must_use]
pub const fn join_property_tables<const N: usize>(
    parts: &[&[BigipPropertySpec]],
) -> [BigipPropertySpec; N] {
    let mut joined = [BigipPropertySpec::DEFAULT; N];
    let mut filled = 0;
    let mut part = 0;
    while part < parts.len() {
        let table = parts[part];
        let mut index = 0;
        while index < table.len() {
            assert!(filled < N, "the parts hold more properties than the table");
            joined[filled] = table[index];
            filled += 1;
            index += 1;
        }
        part += 1;
    }
    assert!(
        filled == N,
        "the parts hold fewer properties than the table"
    );
    joined
}

impl BigipPropertySpec {
    /// Const default — use with `..BigipPropertySpec::DEFAULT`.
    pub const DEFAULT: Self = Self {
        name: "",
        value_type: ValueKind::String,
        in_sections: &[],
        required: false,
        repeated: false,
        allow_none: false,
        enum_values: &[],
        min_value: None,
        max_value: None,
        pattern: "",
        references: &[],
        graph_list_target: None,
        graph_reference_block: None,
        graph_monitor_family: None,
        description: "",
        shape_kind: None,
        address_grammar: None,
        address_validation: AddressValidation::Unmeasured,
        default: None,
        usage_flags: &[],
        list_operators: &[],
        block: &[],
    };

    /// True when this property is a tmsh list (operator required).
    #[must_use]
    pub const fn is_list_valued(&self) -> bool {
        !self.list_operators.is_empty()
    }

    /// True when this property nests sub-properties as a block.
    #[must_use]
    pub const fn is_block(&self) -> bool {
        !self.block.is_empty()
    }
}

/// Complete registry metadata owned by one BIG-IP object kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BigipObjectSpec {
    /// Identity record.
    pub kind_spec: BigipObjectKindSpec,
    /// `(module, object-type)` tuples the parser keys this kind by.
    pub header_types: &'static [(&'static str, &'static str)],
    /// Property specs declared on this object kind.
    pub properties: &'static [BigipPropertySpec],
}

impl BigipObjectSpec {
    /// The canonical kind name.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        self.kind_spec.kind
    }
}

/// Lookup facade over the BIG-IP object specs.
#[derive(Debug, Clone)]
pub struct BigipRegistry {
    specs: Vec<&'static BigipObjectSpec>,
    by_kind: HashMap<&'static str, usize>,
    by_header: HashMap<(&'static str, &'static str), usize>,
}

impl BigipRegistry {
    /// Build the registry from the generated `&'static` spec data.
    #[must_use]
    pub fn build() -> Self {
        let specs: Vec<&'static BigipObjectSpec> = data::all_specs();
        let mut by_kind = HashMap::with_capacity(specs.len());
        let mut by_header = HashMap::new();
        for (i, spec) in specs.iter().enumerate() {
            by_kind.insert(spec.kind_spec.kind, i);
            for &h in spec.header_types {
                by_header.insert(h, i);
            }
        }
        Self {
            specs,
            by_kind,
            by_header,
        }
    }

    /// Number of registered object kinds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.specs.len()
    }

    /// Whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    /// All object specs, in registration order.
    #[must_use]
    pub fn specs(&self) -> &[&'static BigipObjectSpec] {
        &self.specs
    }

    /// Look up an object spec by its canonical kind name.
    #[must_use]
    pub fn get(&self, kind: &str) -> Option<&'static BigipObjectSpec> {
        self.by_kind.get(kind).map(|&i| self.specs[i])
    }

    /// Look up an object spec by a `(module, object-type)` header key.
    #[must_use]
    pub fn get_by_header(
        &self,
        module: &str,
        object_type: &str,
    ) -> Option<&'static BigipObjectSpec> {
        self.by_header
            .get(&(module, object_type))
            .map(|&i| self.specs[i])
    }

    /// Find a property descriptor, descending through named sections.
    #[must_use]
    pub fn property(
        &self,
        module: &str,
        object_type: &str,
        path: &[&str],
    ) -> Option<&'static BigipPropertySpec> {
        let (leaf, sections) = path.split_last()?;
        let properties = sections.iter().try_fold(
            self.get_by_header(module, object_type)?.properties,
            |properties, section| {
                Some(
                    properties
                        .iter()
                        .find(|field| field.name == *section)?
                        .block,
                )
            },
        )?;
        properties.iter().find(|field| field.name == *leaf)
    }

    /// Target of a flat list admitted by the historical graph and link readers.
    #[must_use]
    pub fn graph_list_target(
        &self,
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<&'static str> {
        match self.graph_reference_list(module, object_type, property)? {
            GraphReferenceList::Words(kind) => Some(kind),
            GraphReferenceList::Keys(_) => None,
        }
    }

    /// Select the historical graph list reader for a top-level property.
    #[must_use]
    pub fn graph_reference_list(
        &self,
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<GraphReferenceList> {
        Self::historical_graph_list(module, object_type, property).or_else(|| {
            self.get_by_header(module, object_type)?
                .properties
                .iter()
                .filter(|field| field.name == property)
                .find_map(Self::declared_graph_list)
        })
    }

    fn historical_graph_list(
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<GraphReferenceList> {
        // These top-level spellings have no validation descriptor.
        let target = match (module, object_type, property) {
            ("security", "firewall policy", "rule-lists") => GraphListTarget::FirewallRuleList,
            ("security", "firewall address-list", "address-lists") => {
                GraphListTarget::FirewallAddressList
            }
            _ => return None,
        };
        Some(GraphReferenceList::Words(target.display_kind()))
    }

    fn declared_graph_list(field: &BigipPropertySpec) -> Option<GraphReferenceList> {
        if !field.in_sections.is_empty() {
            return None;
        }
        let target = field.graph_list_target?;
        debug_assert_eq!(field.value_type, ValueKind::List);
        let kind = target.display_kind();
        Some(match target {
            GraphListTarget::LtmProfile | GraphListTarget::LtmPersistence => {
                GraphReferenceList::Keys(kind)
            }
            _ => GraphReferenceList::Words(kind),
        })
    }

    /// Select a property's graph reader, in list, monitor, then block order.
    #[must_use]
    pub fn graph_property_reference(
        &self,
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<GraphPropertyReference> {
        if let Some(list) = Self::historical_graph_list(module, object_type, property) {
            return Some(GraphPropertyReference::List(list));
        }

        let mut fields = self
            .get_by_header(module, object_type)
            .into_iter()
            .flat_map(|spec| spec.properties)
            .filter(|field| field.name == property);
        let first = fields.next();
        let mut monitor = None;
        for field in first.into_iter().chain(fields) {
            if let Some(list) = Self::declared_graph_list(field) {
                return Some(GraphPropertyReference::List(list));
            }
            if field.in_sections.is_empty() {
                monitor = monitor.or(field.graph_monitor_family);
            }
        }

        // The historical scanner knew the generic GTM pool header, while the
        // schema describes the concrete record-type headers individually.
        monitor
            .or_else(|| {
                matches!((module, object_type, property), ("gtm", "pool", "monitor"))
                    .then_some(GraphMonitorFamily::Gtm)
            })
            .map(GraphPropertyReference::Monitor)
            .or_else(|| {
                let block = first.and_then(|field| field.graph_reference_block);
                block
                    .or_else(|| {
                        // The historical server-SSL reader admits this block
                        // without an authored server-SSL property descriptor.
                        matches!(
                            (module, object_type, property),
                            ("ltm", "profile server-ssl", "cert-key-chain")
                        )
                        .then_some(GraphReferenceBlock::CertKeyChain)
                    })
                    .map(GraphPropertyReference::Block)
            })
    }

    /// Select the graph reference reader declared by a top-level block descriptor.
    #[must_use]
    pub fn graph_reference_block(
        &self,
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<GraphReferenceBlock> {
        self.property(module, object_type, &[property])?
            .graph_reference_block
    }

    /// Return the explicitly chosen grammar for a top-level TMSH property.
    #[must_use]
    pub fn address_grammar(
        &self,
        module: &str,
        object_type: &str,
        property: &str,
    ) -> Option<AddressGrammar> {
        self.property(module, object_type, &[property])?
            .address_grammar
    }

    /// All registered kind names, sorted.
    #[must_use]
    pub fn kind_names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.by_kind.keys().copied().collect();
        names.sort_unstable();
        names
    }

    // Object-registry query layer: the kind / candidate-kind lookup
    // functions. These are the registry-backed
    // half of the BIG-IP reference graph; the config-dependent resolution
    // (`resolve_kind_in_configs`) and the graph builder itself live in
    // `tcl-bigip`, which owns `BigipConfig`.

    /// Property specs declared for `name` on the `(module, object_type)`
    /// container. Empty when the
    /// container is unknown or declares no such property.
    fn property_specs_for_context(
        &self,
        name: &str,
        module: Option<&str>,
        object_type: Option<&str>,
    ) -> Vec<&'static BigipPropertySpec> {
        let (Some(m), Some(ot)) = (module, object_type) else {
            return Vec::new();
        };
        let Some(spec) = self.get_by_header(m, ot) else {
            return Vec::new();
        };
        spec.properties.iter().filter(|p| p.name == name).collect()
    }

    /// Collect the referenced kinds from `property_specs`, restricted to those
    /// matching `section` and prioritising section-constrained properties
    fn kinds_from_properties(
        property_specs: &[&'static BigipPropertySpec],
        section: Option<&str>,
    ) -> Vec<&'static str> {
        let mut matching: Vec<&'static BigipPropertySpec> = property_specs
            .iter()
            .copied()
            .filter(|p| p.matches_section(section))
            .collect();
        // Stable sort: section-constrained properties (non-empty `in_sections`)
        // before generic ones.
        matching.sort_by_key(|p| usize::from(p.in_sections.is_empty()));
        let mut kinds: Vec<&'static str> = Vec::new();
        for prop in matching {
            for &kind in prop.references {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
        kinds
    }

    /// Candidate object kinds a property `key` may reference on the given
    /// container.
    #[must_use]
    pub fn candidate_kinds_for_key(
        &self,
        key: &str,
        section: Option<&str>,
        container_module: Option<&str>,
        container_object_type: Option<&str>,
    ) -> Vec<&'static str> {
        let specs = self.property_specs_for_context(key, container_module, container_object_type);
        Self::kinds_from_properties(&specs, section)
    }

    /// Candidate object kinds the items of a list `section` may reference
    #[must_use]
    pub fn candidate_kinds_for_section_item(
        &self,
        section: &str,
        container_module: Option<&str>,
        container_object_type: Option<&str>,
    ) -> Vec<&'static str> {
        let specs =
            self.property_specs_for_context(section, container_module, container_object_type);
        Self::kinds_from_properties(&specs, Some(section))
    }

    /// The canonical kind for a `(module, object_type)` stanza header, or
    /// `None` when unregistered.
    #[must_use]
    pub fn kind_for_header(&self, module: &str, object_type: &str) -> Option<&'static str> {
        self.get_by_header(module, object_type)
            .map(|spec| spec.kind_spec.kind)
    }

    /// Map a `Reference.target_kind` display string (`"ltm pool"`, `"ltm
    /// monitor"`, …) to registry-key kinds.
    ///
    /// An exact `(module, object_type)` header gives a single kind; a bare
    /// family prefix (`"ltm monitor"`) fans out to every matching specific kind
    /// in registration order (so a downstream resolver can try each).
    #[must_use]
    pub fn candidate_registry_kinds_for_display(&self, display_kind: &str) -> Vec<&'static str> {
        if display_kind.is_empty() {
            return Vec::new();
        }
        let (module, object_type) = display_kind.split_once(' ').unwrap_or((display_kind, ""));
        if let Some(spec) = self.get_by_header(module, object_type) {
            return vec![spec.kind_spec.kind];
        }
        let prefix = if object_type.is_empty() {
            String::new()
        } else {
            format!("{object_type} ")
        };
        // Iterate specs (and their header types) in registration order — the
        // same order `HEADER_KIND_MAP.items()` yields.
        let mut matches = Vec::new();
        for spec in &self.specs {
            for &(mod_, obj) in spec.header_types {
                if mod_ != module {
                    continue;
                }
                if !prefix.is_empty() && !obj.starts_with(&prefix) {
                    continue;
                }
                if prefix.is_empty() && obj.contains(' ') {
                    continue;
                }
                matches.push(spec.kind_spec.kind);
            }
        }
        matches
    }
}

impl BigipPropertySpec {
    /// Whether this property is in scope for `section`: an unconstrained
    /// property matches
    /// any section; otherwise `section` (defaulting to `""`) must be listed.
    #[must_use]
    pub fn matches_section(&self, section: Option<&str>) -> bool {
        if self.in_sections.is_empty() {
            return true;
        }
        self.in_sections.contains(&section.unwrap_or(""))
    }
}

/// The process-wide default BIG-IP object registry (built once on first use).
#[must_use]
pub fn default_registry() -> &'static BigipRegistry {
    use std::sync::OnceLock;
    static REGISTRY: OnceLock<BigipRegistry> = OnceLock::new();
    REGISTRY.get_or_init(BigipRegistry::build)
}

/// Whether an explicit `sys provision` level enables the module.
///
/// Returns `None` when the level is missing or outside the registered values.
#[must_use]
pub fn provisioning_enabled(level: &str) -> Option<bool> {
    let spec = default_registry().get_by_header("sys", "provision")?;
    let property = spec
        .properties
        .iter()
        .find(|property| property.name == "level")?;
    property
        .enum_values
        .contains(&level)
        .then_some(level != "none")
}

/// Sparse explicit BIG-IP version knowledge for the config schema — the
/// enrichment point for `(kind, property)` version ranges. The schema's
/// ~13k spec literals are declared against the BIG-IP 15.0 axis baseline
/// (`VersionKey::BigipVersion.baseline_version()`), so only entries whose
/// introduction/removal release is explicitly known appear here; a
/// property key of `""` records the object kind itself. Query through
/// [`BigipRegistry::object_version_range`] /
/// [`BigipRegistry::property_version_range`], never by reading this table
/// directly.
const BIGIP_SCHEMA_VERSIONS: &[(&str, &str, Option<&str>, Option<&str>)] = &[];

impl BigipRegistry {
    /// The declared BIG-IP version range of object `kind`: explicit
    /// knowledge from the sparse overlay, else the 15.0 axis baseline
    /// with an open maximum.
    #[must_use]
    pub fn object_version_range(kind: &str) -> (Option<&'static str>, Option<&'static str>) {
        Self::schema_version_range(kind, "")
    }

    /// The declared BIG-IP version range of `property` on object `kind`
    /// (baseline semantics as [`Self::object_version_range`]).
    #[must_use]
    pub fn property_version_range(
        kind: &str,
        property: &str,
    ) -> (Option<&'static str>, Option<&'static str>) {
        Self::schema_version_range(kind, property)
    }

    fn schema_version_range(
        kind: &str,
        property: &str,
    ) -> (Option<&'static str>, Option<&'static str>) {
        BIGIP_SCHEMA_VERSIONS
            .iter()
            .find(|(k, p, _, _)| *k == kind && *p == property)
            .map_or(
                (
                    tcl_dialect::VersionKey::BigipVersion.baseline_version(),
                    None,
                ),
                |&(_, _, min, max)| (min, max),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_tables_join_in_order() {
        const FIRST: &[BigipPropertySpec] = &[BigipPropertySpec {
            name: "a",
            ..BigipPropertySpec::DEFAULT
        }];
        const REST: &[BigipPropertySpec] = &[
            BigipPropertySpec {
                name: "b",
                ..BigipPropertySpec::DEFAULT
            },
            BigipPropertySpec {
                name: "c",
                ..BigipPropertySpec::DEFAULT
            },
        ];
        let joined: [BigipPropertySpec; 3] = join_property_tables(&[FIRST, REST]);
        let names: Vec<&str> = joined.iter().map(|property| property.name).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn registry_builds_and_resolves() {
        let reg = BigipRegistry::build();
        // The generated object-spec data carries 798 object kinds.
        assert_eq!(
            reg.len(),
            798,
            "expected 798 object kinds, got {}",
            reg.len()
        );
        let ldap = reg.get("auth_ldap").expect("auth_ldap present");
        assert!(
            ldap.properties.len() > 20,
            "auth_ldap should carry rich properties, got {}",
            ldap.properties.len()
        );
        // The rich object data carries defaults / usage flags.
        let bind_dn = ldap
            .properties
            .iter()
            .find(|p| p.name == "bind-dn")
            .expect("bind-dn property");
        assert!(bind_dn.allow_none);
    }

    #[test]
    fn value_kind_tags_round_trip() {
        assert_eq!(ValueKind::IpAddress.as_str(), "ip-address");
        assert_eq!(ValueKind::Reference.as_str(), "reference");
    }

    #[test]
    fn kind_for_header_resolves_known_stanzas_and_round_trips() {
        let reg = default_registry();
        // A known stanza header resolves to a kind that maps back to a spec
        // carrying that same (module, object_type) header.
        let pool_kind = reg
            .kind_for_header("ltm", "pool")
            .expect("`ltm pool` is registered");
        let spec = reg.get(pool_kind).expect("kind round-trips to a spec");
        assert!(
            spec.header_types
                .iter()
                .any(|&(m, o)| m == "ltm" && o == "pool"),
            "the resolved kind's spec carries the ltm/pool header"
        );
        // An unregistered header resolves to nothing.
        assert!(reg.kind_for_header("ltm", "__not_a_real_type__").is_none());
        // The module disambiguates same-named object types across families.
        if let Some(gtm_pool) = reg.kind_for_header("gtm", "pool") {
            assert_ne!(
                pool_kind, gtm_pool,
                "ltm pool and gtm pool are distinct kinds"
            );
        }
    }

    #[test]
    fn candidate_registry_kinds_for_display_matches_header_and_fans_out() {
        let reg = default_registry();
        // An empty display string yields no candidates.
        assert_eq!(reg.candidate_registry_kinds_for_display("").len(), 0);
        // An exact `module object_type` display yields exactly the header kind.
        let by_display = reg.candidate_registry_kinds_for_display("ltm pool");
        let by_header = reg.kind_for_header("ltm", "pool").expect("`ltm pool`");
        assert_eq!(by_display, vec![by_header]);
        // A bare family prefix (`ltm monitor`) fans out to its specific subtypes,
        // each of which round-trips to a real spec.
        let monitors = reg.candidate_registry_kinds_for_display("ltm monitor");
        assert!(!monitors.is_empty(), "`ltm monitor` fans out to subtypes");
        for kind in &monitors {
            assert!(
                reg.get(kind).is_some(),
                "fanned-out kind {kind} round-trips"
            );
        }
    }

    #[test]
    fn reference_edges_are_broad_and_well_formed() {
        assert!(
            REFERENCE_EDGES.len() > 500,
            "expected a broad reference-edge set, got {}",
            REFERENCE_EDGES.len()
        );
        // Every edge names at least one target.
        assert!(REFERENCE_EDGES.iter().all(|e| !e.to_kinds.is_empty()));
        // A canonical edge: an ltm pool's members name ltm nodes.
        assert_eq!(reference_targets("ltm_pool", "members"), &["ltm_node"]);
        assert!(reference_edges_from("ltm_pool").count() >= 1);
        // An unknown source/property yields no targets.
        assert_eq!(reference_targets("ltm_pool", "__no_such_prop__").len(), 0);
        assert_eq!(reference_edges_from("__no_such_kind__").count(), 0);
    }

    #[test]
    fn reference_edge_source_kinds_mostly_resolve() {
        // Reference-edge source kinds use the registry's canonical kind naming,
        // so the vast majority resolve to a registered object spec.
        let reg = default_registry();
        let sources: std::collections::HashSet<&str> =
            REFERENCE_EDGES.iter().map(|e| e.from_kind).collect();
        let resolved = sources.iter().filter(|k| reg.get(k).is_some()).count();
        assert!(
            resolved * 100 >= sources.len() * 80,
            "expected ≥80% of edge source kinds to resolve, got {resolved}/{}",
            sources.len()
        );
    }
}

#[cfg(test)]
mod address_grammar_coverage {
    use super::{BigipPropertySpec, ValueKind, default_registry};

    fn check_fields(kind: &str, fields: &[BigipPropertySpec]) {
        for field in fields {
            if matches!(
                field.shape_kind,
                Some(ValueKind::IpAddress | ValueKind::Endpoint)
            ) || field.address_validation.checks_syntax()
            {
                assert!(field.address_grammar.is_some(), "{kind} {}", field.name);
            }
            check_fields(kind, field.block);
        }
    }

    #[test]
    fn address_shaped_registry_properties_declare_readers() {
        for spec in default_registry().specs() {
            check_fields(spec.kind_spec.kind, spec.properties);
        }
    }
}
