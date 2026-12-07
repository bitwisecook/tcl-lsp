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

//! CM model projection from `553b71b6dd:dialects/f5/bigip/model/_cm.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.
//! `PropertyAs` preserves the old Rust representation of a schema field.

use super::Field::{Model, Property, PropertyAs};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: None,
        name: Some("BigipCmCert"),
        embedded: false,
        fields: &[
            Model("cache_path", "String"),
            Model("checksum", "String"),
            Model("revision", "String"),
            Model("issuer", "String"),
            Model("subject", "String"),
            Model("subject_alternative_name", "String"),
            Model("expiration_date", "String"),
            Model("expiration_string", "String"),
            Model("fingerprint", "String"),
            Model("serial_number", "String"),
            Model("version", "String"),
            Model("key_type", "String"),
            Model("certificate_key_size", "String"),
            Model("is_bundle", "String"),
            Model("email", "String"),
            Model("source_path", "String"),
            Model("system_path", "String"),
            Model("size", "String"),
            Model("mode", "String"),
            Model("create_time", "String"),
            Model("created_by", "String"),
            Model("last_update_time", "String"),
            Model("updated_by", "String"),
        ],
    },
    Record {
        kind: Some("cm_device"),
        name: None,
        embedded: false,
        fields: &[
            Model("hostname", "String"),
            Model("management_ip", "String"),
            Model("base_mac", "String"),
            Model("build", "String"),
            Model("edition", "String"),
            Model("version", "String"),
            Model("product", "String"),
            Model("platform_id", "String"),
            Model("chassis_id", "String"),
            Model("marketing_name", "String"),
            Model("self_device", "String"),
            Model("time_zone", "String"),
            Model("cert", "String"),
            Model("key", "String"),
            Property(&["description"]),
            Property(&["comment"]),
            Property(&["contact"]),
            Property(&["location"]),
            Property(&["mirror-ip"]),
            Property(&["mirror-secondary-ip"]),
            Property(&["multicast-interface"]),
            Property(&["multicast-ip"]),
            Property(&["multicast-port"]),
            Property(&["unicast-address"]),
        ],
    },
    Record {
        kind: Some("cm_device_group"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["auto-sync"]),
            Property(&["network-failover"]),
            Model("hidden", "String"),
            Property(&["devices"]),
            Property(&["description"]),
            Property(&["type"]),
            Property(&["save-on-auto-sync"]),
            Property(&["full-load-on-sync"]),
            Property(&["asm-sync"]),
            Property(&["incremental-config-sync-size-max"]),
        ],
    },
    Record {
        kind: Some("cm_ha_group"),
        name: None,
        embedded: false,
        fields: &[
            Model("description", "String"),
            Model("enabled_state", "String"),
            Model("active_bonus", "String"),
            Model("pools", "Vec<String>"),
            Model("trunks", "Vec<String>"),
        ],
    },
    Record {
        kind: Some("cm_key"),
        name: None,
        embedded: false,
        fields: &[
            Model("cache_path", "String"),
            Model("checksum", "String"),
            Model("revision", "String"),
            Model("key_size", "String"),
            Model("key_type", "String"),
            Model("security_type", "String"),
            Model("source_path", "String"),
            Model("system_path", "String"),
            Model("size", "String"),
            Model("mode", "String"),
            Model("create_time", "String"),
            Model("created_by", "String"),
            Model("last_update_time", "String"),
            Model("updated_by", "String"),
        ],
    },
    Record {
        kind: Some("cm_traffic_group"),
        name: None,
        embedded: false,
        fields: &[
            Model("unit_id", "String"),
            Property(&["description"]),
            Model("default_device", "String"),
            Property(&["ha-load-factor"]),
            PropertyAs(&["ha-order"], "Vec<String>"),
            Property(&["ha-group"]),
            Property(&["auto-failback-enabled"]),
            Property(&["auto-failback-time"]),
            Property(&["mac"]),
        ],
    },
    Record {
        kind: Some("cm_trust_domain"),
        name: None,
        embedded: false,
        fields: &[
            Model("ca_cert", "String"),
            Model("ca_cert_bundle", "String"),
            Model("ca_key", "String"),
            Property(&["ca-devices"]),
            Model("guid", "String"),
            Model("status", "String"),
            Model("trust_group", "String"),
        ],
    },
];
