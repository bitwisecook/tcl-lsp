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

//! Security model projection from `553b71b6dd:dialects/f5/bigip/model/_security.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.
//! `PropertyAs` preserves the old Rust representation of a schema field.

use super::Field::{Model, Property, PropertyAs};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("security_bot_defense_profile"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["app-service"]),
            Property(&["template"]),
        ],
    },
    Record {
        kind: Some("security_device_id_attribute"),
        name: None,
        embedded: false,
        fields: &[Model("id_", "String"), Model("description", "String")],
    },
    Record {
        kind: Some("security_dos_profile"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("app_service", "String"),
            Model("threshold_sensitivity", "String"),
        ],
    },
    Record {
        kind: Some("security_firewall_address_list"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["addresses"]),
            Model("address_lists", "Vec<String>"),
            Property(&["fqdns"]),
        ],
    },
    Record {
        kind: Some("security_firewall_config_change_log"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("log_publisher", "String"),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipSecurityFirewallConfigEntityId"),
        embedded: false,
        fields: &[Model("entity_id", "String"), Model("description", "String")],
    },
    Record {
        kind: Some("security_firewall_global_fqdn_policy"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Model("context", "String")],
    },
    Record {
        kind: Some("security_firewall_global_rules"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("rules", "Vec<String>"),
            Property(&["enforced-policy"]),
            Property(&["staged-policy"]),
        ],
    },
    Record {
        kind: Some("security_firewall_management_ip_rules"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["rules"])],
    },
    Record {
        kind: Some("security_firewall_on_demand_compilation"),
        name: None,
        embedded: false,
        fields: &[Model("description", "String")],
    },
    Record {
        kind: Some("security_firewall_on_demand_rule_deploy"),
        name: None,
        embedded: false,
        fields: &[Model("description", "String")],
    },
    Record {
        kind: Some("security_firewall_policy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["rules"]),
            Model("rule_lists", "Vec<String>"),
        ],
    },
    Record {
        kind: Some("security_firewall_port_list"),
        name: None,
        embedded: false,
        fields: &[Property(&["ports"]), Property(&["description"])],
    },
    Record {
        kind: Some("security_firewall_port_misuse_policy"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Model("default_log", "String")],
    },
    Record {
        kind: Some("security_firewall_rule_list"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["rules"]),
            Model("rule_objects", "Vec<crate::value::FirewallRule>"),
            Property(&["description"]),
        ],
    },
    Record {
        kind: Some("security_firewall_schedule"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["daily-hour-end"]),
            Property(&["daily-hour-start"]),
            PropertyAs(&["days-of-week"], "Vec<String>"),
            Property(&["date-valid-end"]),
            Property(&["date-valid-start"]),
        ],
    },
    Record {
        kind: Some("security_firewall_user_domain"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["domain"])],
    },
    Record {
        kind: Some("security_firewall_user_list"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("users", "Vec<String>"),
        ],
    },
    Record {
        kind: Some("security_firewall_uuid_default_autogenerate"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("auto_generate_uuid", "String"),
        ],
    },
    Record {
        kind: Some("security_http_profile"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["defaults-from"])],
    },
    Record {
        kind: Some("security_ip_intelligence_feed_list"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["feeds"])],
    },
    Record {
        kind: Some("security_ip_intelligence_global_policy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("log_blacklist_category", "String"),
            Model("log_publisher", "String"),
        ],
    },
    Record {
        kind: Some("security_ip_intelligence_policy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["default-action"]),
            Property(&["default-log-blacklist-hit-only"]),
            Model("default_log_blacklist_category", "String"),
        ],
    },
    Record {
        kind: Some("security_log_profile"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("application_data", "String"),
            Model("network_data", "String"),
        ],
    },
    Record {
        kind: Some("security_nat_destination_translation"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["type"]),
            Property(&["addresses"]),
            Property(&["ports"]),
        ],
    },
    Record {
        kind: Some("security_nat_policy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["rules"]),
            Model("rule_lists", "Vec<String>"),
        ],
    },
    Record {
        kind: Some("security_nat_source_translation"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["type"]),
            Property(&["addresses"]),
            Property(&["ports"]),
            Model("traffic_group", "String"),
            PropertyAs(&["egress-interfaces-disabled"], "bool"),
        ],
    },
    Record {
        kind: Some("security_packet_filter_default_rules"),
        name: None,
        embedded: false,
        fields: &[Model("description", "String"), Model("action", "String")],
    },
    Record {
        kind: Some("security_packet_filter_policy"),
        name: None,
        embedded: false,
        fields: &[Property(&["description"]), Property(&["rules"])],
    },
    Record {
        kind: Some("security_protected_zone"),
        name: None,
        embedded: false,
        fields: &[Model("description", "String"), Model("enabled", "String")],
    },
    Record {
        kind: None,
        name: Some("BigipSecurityProtocolInspectionComplianceMap"),
        embedded: false,
        fields: &[
            Model("insp_id", "String"),
            Model("key_type", "String"),
            Model("value_type", "String"),
            Model("description", "String"),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipSecurityProtocolInspectionComplianceObject"),
        embedded: false,
        fields: &[
            Model("insp_id", "String"),
            Model("type_", "String"),
            Model("description", "String"),
        ],
    },
    Record {
        kind: Some("security_ssh_profile"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("defaults_from", "String"),
            Property(&["timeout"]),
        ],
    },
    Record {
        kind: Some("security_zone"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Property(&["vlans"]),
            Model("tunnels", "Vec<String>"),
            Model("interfaces", "Vec<String>"),
        ],
    },
];
