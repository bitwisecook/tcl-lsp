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

//! GTM model projection from `553b71b6dd:dialects/f5/bigip/model/_gtm.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.
//! `PropertyAs` preserves the old Rust representation of a schema field.

use super::Field::{Model, Property, PropertyAs, PropertyNamed};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("gtm_datacenter"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["contact"]),
            Property(&["location"]),
            Property(&["description"]),
            Property(&["prober-pool"]),
            Property(&["prober-preference"]),
            Property(&["prober-fallback"]),
            Model("state", "String"),
        ],
    },
    Record {
        kind: Some("gtm_distributed_app"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("wide_ips", "Vec<String>"),
            Model("persist_cidr", "String"),
            Property(&["dependency-level"]),
        ],
    },
    Record {
        kind: Some("gtm_global_settings_general"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Property(&["auto-discovery"]),
            Property(&["synchronization"]),
            Property(&["synchronization-group-name"]),
        ],
    },
    Record {
        kind: Some("gtm_global_settings_load_balancing"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Property(&["topology-longest-match"]),
            Property(&["ignore-path-ttl"]),
            Model("respect_dependent_objects", "String"),
            Property(&["verify-vs-availability"]),
        ],
    },
    Record {
        kind: Some("gtm_global_settings_metrics"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            PropertyAs(&["metrics-collection-protocols"], "Vec<String>"),
        ],
    },
    Record {
        kind: Some("gtm_global_settings_metrics_exclusions"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            PropertyAs(&["addresses"], "String"),
        ],
    },
    Record {
        kind: Some("gtm_link"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["datacenter"]),
            Property(&["monitor"]),
            Model("prober_pool", "String"),
            Model("state", "String"),
            Model("weight", "String"),
        ],
    },
    Record {
        kind: Some("gtm_listener"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["address"]),
            Property(&["port"]),
            Property(&["ip-protocol"]),
            Property(&["mask"]),
            Property(&["pool"]),
            Property(&["profiles"]),
            Property(&["rules"]),
            Property(&["source-address-translation"]),
            Model("state", "String"),
            PropertyAs(&["vlans"], "Vec<String>"),
            PropertyAs(&["vlans-disabled"], "bool"),
            PropertyAs(&["vlans-enabled"], "bool"),
        ],
    },
    Record {
        kind: Some("gtm_listener_doh_proxy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["address"]),
            Property(&["port"]),
            Property(&["pool"]),
        ],
    },
    Record {
        kind: Some("gtm_listener_doh_server"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["address"]),
            Property(&["port"]),
            Property(&["pool"]),
        ],
    },
    Record {
        kind: Some("gtm_pool_a"),
        name: Some("BigipGtmPool"),
        embedded: false,
        fields: &[
            Model("record_type", "String"),
            PropertyAs(&["members"], "Vec<BigipGtmPoolMember>"),
            Property(&["monitor"]),
            Property(&["alternate-mode"]),
            Property(&["fallback-mode"]),
            Property(&["load-balancing-mode"]),
            Property(&["ttl"]),
            Property(&["description"]),
            Model("state", "String"),
            Property(&["verify-member-availability"]),
            Property(&["fallback-ip"]),
            Property(&["max-answers-returned"]),
            Property(&["qos-hit-ratio"]),
            Property(&["qos-hops"]),
            PropertyNamed(&["qos-kilobytes-second"], "qos_kbps"),
            Property(&["qos-lcs"]),
            Property(&["qos-packet-rate"]),
            Property(&["qos-rtt"]),
            Property(&["qos-topology"]),
            Property(&["qos-vs-capacity"]),
            Property(&["qos-vs-score"]),
        ],
    },
    Record {
        // The pool descriptor has keyed members without child properties.
        kind: Some("gtm_pool_a"),
        name: Some("BigipGtmPoolMember"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Model("description", "String"),
            Model("state", "String"),
            Model("member_order", "String"),
            Model("order", "String"),
            Model("service_port", "String"),
            Model("ratio", "String"),
            Model("monitor", "String"),
            Model("depends_on", "String"),
            Model("limit_max_bps", "String"),
            Model("limit_max_connections", "String"),
            Model("limit_max_pps", "String"),
            Model("static_target", "String"),
        ],
    },
    Record {
        kind: Some("gtm_prober_pool"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["load-balancing-mode"]),
            PropertyAs(&["members"], "Vec<String>"),
            Model("state", "String"),
        ],
    },
    Record {
        kind: Some("gtm_region"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            PropertyAs(&["region-members"], "Vec<String>"),
        ],
    },
    Record {
        kind: Some("gtm_rule"),
        name: None,
        embedded: false,
        fields: &[Model("source", "String"), Model("description", "String")],
    },
    Record {
        kind: Some("gtm_server"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["datacenter"]),
            Property(&["monitor"]),
            Property(&["product"]),
            PropertyAs(&["addresses"], "Vec<String>"),
            PropertyAs(&["virtual-servers"], "Vec<String>"),
            Property(&["description"]),
            Model("state", "String"),
            Property(&["prober-pool"]),
            Property(&["prober-preference"]),
            Property(&["prober-fallback"]),
            Property(&["virtual-server-discovery"]),
            Property(&["expose-route-domains"]),
            Property(&["iq-allow-path"]),
            Property(&["iq-allow-service-check"]),
            Property(&["iq-allow-snmp"]),
            Property(&["limit-max-bps"]),
            Property(&["limit-max-connections"]),
            Property(&["limit-max-pps"]),
        ],
    },
    Record {
        kind: Some("gtm_topology"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["order"]),
            Property(&["score"]),
        ],
    },
    Record {
        kind: Some("gtm_wideip_a"),
        name: Some("BigipGtmWideip"),
        embedded: false,
        fields: &[
            Model("record_type", "String"),
            PropertyAs(&["pools"], "Vec<String>"),
            PropertyAs(&["aliases"], "Vec<String>"),
            Property(&["pool-lb-mode"]),
            Property(&["last-resort-pool"]),
            Property(&["description"]),
            Model("state", "String"),
            Property(&["failure-rcode"]),
            Property(&["failure-rcode-response"]),
            Property(&["failure-rcode-ttl"]),
            Property(&["minimal-response"]),
            Property(&["persistence"]),
            Property(&["persist-cidr-ipv4"]),
            Property(&["persist-cidr-ipv6"]),
            Property(&["topology-prefer-edns0-client-subnet"]),
            Property(&["ttl-persistence"]),
        ],
    },
];
