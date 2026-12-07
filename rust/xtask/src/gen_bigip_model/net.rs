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

//! Net model projection from `553b71b6dd:dialects/f5/bigip/model/_net.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.
//! `PropertyAs` preserves the legacy Rust representation of a schema field.

use super::Field::{Model, Property, PropertyAs};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("net_dns_resolver"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["route-domain"]),
            Property(&["forward-zones"]),
            Property(&["description"]),
            Property(&["cache-size"]),
            Property(&["randomize-query-name-case"]),
            Property(&["use-ipv4"]),
            Property(&["use-ipv6"]),
            Property(&["use-tcp"]),
            Property(&["use-udp"]),
            Property(&["nameservers"]),
            Property(&["answer-default-zones"]),
            Property(&["prefetch"]),
            Property(&["nameserver-min-rtt"]),
            Property(&["nameserver-ttl"]),
            Property(&["outbound-msg-retry"]),
        ],
    },
    Record {
        kind: Some("net_interface"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["media-fixed"]),
            Property(&["description"]),
            Model("enabled", "bool"),
            Model("disabled", "bool"),
            Property(&["bundle"]),
            Property(&["bundle-speed"]),
            Property(&["lldp-admin"]),
            Model("mtu", "String"),
            Property(&["flow-control"]),
            Model("mac_address", "String"),
            Model("media_active", "String"),
            Model("media_max", "String"),
            Property(&["media-sfp"]),
            Property(&["port-fwd-mode"]),
            Property(&["qinq-ethertype"]),
            Property(&["stp"]),
            Property(&["stp-edge-port"]),
            Property(&["stp-link-type"]),
            Property(&["stp-auto-edge-port"]),
            Property(&["stp-reset"]),
            Model("sflow_poll_interval", "String"),
            Model("sflow_poll_interval_global", "String"),
            Model("vendor", "String"),
            Model("vendor_oui", "String"),
            Model("vendor_partnum", "String"),
            Model("vendor_revision", "String"),
            Model("virtual_wire", "String"),
            Model("transmitter_technology", "String"),
            Property(&["lacp-port-priority"]),
        ],
    },
    Record {
        kind: Some("net_port_list"),
        name: None,
        embedded: false,
        fields: &[Property(&["ports"]), Property(&["description"])],
    },
    Record {
        kind: Some("net_route"),
        name: None,
        embedded: false,
        fields: &[
            PropertyAs(&["network"], "Option<crate::value::Network>"),
            Model("is_default_route", "bool"),
            PropertyAs(&["gw"], "Option<crate::value::IPAddress>"),
            Property(&["pool"]),
            Property(&["description"]),
            Property(&["mtu"]),
            PropertyAs(&["blackhole"], "bool"),
            Property(&["interface"]),
        ],
    },
    Record {
        kind: Some("net_route_domain"),
        name: None,
        embedded: false,
        fields: &[
            PropertyAs(&["id"], "i64"),
            PropertyAs(&["vlans"], "Vec<String>"),
            Property(&["description"]),
            Property(&["parent"]),
            Property(&["strict"]),
            Property(&["fw-enforced-policy"]),
            Property(&["fw-staged-policy"]),
            Property(&["bwc-policy"]),
            Property(&["connection-limit"]),
            Property(&["flow-eviction-policy"]),
            PropertyAs(&["routing-protocol"], "Vec<String>"),
            Property(&["security-nat-policy"]),
            Property(&["service-policy"]),
        ],
    },
    Record {
        kind: Some("net_self"),
        name: None,
        embedded: false,
        fields: &[
            PropertyAs(&["address"], "Option<crate::value::Network>"),
            Property(&["vlan"]),
            Property(&["traffic-group"]),
            PropertyAs(&["allow-service"], "Vec<String>"),
            Property(&["description"]),
            Model("floating", "String"),
            Model("unit", "String"),
            Property(&["service-policy"]),
            Property(&["fw-enforced-policy"]),
            Property(&["fw-staged-policy"]),
            Model("inherited_traffic_group", "String"),
            Property(&["address-source"]),
        ],
    },
    Record {
        kind: Some("net_stp"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["interfaces"]),
            Property(&["description"]),
            Model("mode", "String"),
            Property(&["priority"]),
            Property(&["external-path-cost"]),
            Property(&["internal-path-cost"]),
            Property(&["vlans"]),
        ],
    },
    Record {
        kind: Some("net_tunnels_tunnel"),
        name: Some("BigipNetTunnel"),
        embedded: false,
        fields: &[
            Property(&["profile"]),
            Property(&["local-address"]),
            Property(&["remote-address"]),
            Property(&["description"]),
            Property(&["mtu"]),
            Property(&["mode"]),
            Property(&["idle-timeout"]),
            Property(&["auto-lasthop"]),
            Property(&["secondary-address"]),
            Property(&["traffic-group"]),
            Property(&["transparent"]),
            Property(&["key"]),
            Property(&["use-pmtu"]),
            Property(&["tos"]),
        ],
    },
    Record {
        kind: Some("net_vlan"),
        name: None,
        embedded: false,
        fields: &[
            PropertyAs(&["tag"], "i64"),
            PropertyAs(&["interfaces"], "Vec<String>"),
            Property(&["description"]),
            Property(&["mtu"]),
            Property(&["cmp-hash"]),
            Property(&["failsafe"]),
            Property(&["failsafe-action"]),
            Property(&["failsafe-timeout"]),
            Property(&["fwd-mode"]),
            Property(&["hardware-syncookie"]),
            Property(&["learning"]),
            Property(&["tag-mode"]),
            Model("virtual_wire", "String"),
            Property(&["auto-lasthop"]),
            Model("source_check", "String"),
            Property(&["source-checking"]),
            Property(&["syn-flood-rate-limit"]),
            Property(&["syncache-threshold"]),
            Model("service_policy", "String"),
        ],
    },
];
