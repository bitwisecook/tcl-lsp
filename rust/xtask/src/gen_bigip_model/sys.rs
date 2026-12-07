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

//! Sys model projection from `553b71b6dd:dialects/f5/bigip/model/_sys.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.
//! `PropertyAs` preserves the old Rust representation of a schema field.

use super::Field::{Model, Property, PropertyAs};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("sys_dns"),
        name: None,
        embedded: false,
        fields: &[Property(&["name-servers"]), Property(&["search"])],
    },
    Record {
        kind: Some("sys_file_ssl_cert"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["source-path"]),
            Model("cache_path", "String"),
            Model("revision", "String"),
            Model("description", "String"),
            Model("issuer", "String"),
            Model("subject", "String"),
            Model("expiration_string", "String"),
            Model("expiration_date", "String"),
            Model("fingerprint", "String"),
            Model("key_size", "String"),
            Model("key_type", "String"),
            Model("is_bundle", "String"),
            Model("certificate_key_size", "String"),
            Property(&["issuer-cert"]),
            Model("serial_number", "String"),
            Model("version", "String"),
            Model("subject_alternative_name", "String"),
            Model("bundle_certificates", "Vec<String>"),
            PropertyAs(&["cert-validation-options"], "Vec<String>"),
            PropertyAs(&["cert-validators"], "Vec<String>"),
            Model("checksum", "String"),
            Model("mode", "String"),
            Model("size", "String"),
            Model("create_time", "String"),
            Model("created_by", "String"),
            Model("last_update_time", "String"),
            Model("updated_by", "String"),
        ],
    },
    Record {
        kind: Some("sys_file_ssl_key"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["source-path"]),
            Model("cache_path", "String"),
            Model("revision", "String"),
            Property(&["passphrase"]),
            Model("description", "String"),
            Model("key_size", "String"),
            Model("key_type", "String"),
            Model("security_type", "String"),
            Model("checksum", "String"),
            Model("mode", "String"),
            Model("size", "String"),
            Model("create_time", "String"),
            Model("created_by", "String"),
            Model("last_update_time", "String"),
            Model("updated_by", "String"),
        ],
    },
    Record {
        kind: Some("sys_folder"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["device-group"]),
            Property(&["traffic-group"]),
            Model("hidden", "String"),
            Property(&["description"]),
            Model("inherited_device_group", "String"),
            Model("inherited_traffic_group", "String"),
        ],
    },
    Record {
        kind: Some("sys_global_settings"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["hostname"]),
            Property(&["gui-setup"]),
            Property(&["mgmt-dhcp"]),
        ],
    },
    Record {
        kind: Some("sys_management_route"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["gateway"]),
            Property(&["network"]),
            Property(&["mtu"]),
            Property(&["description"]),
        ],
    },
    Record {
        kind: Some("sys_ntp"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["servers"]),
            Property(&["timezone"]),
            PropertyAs(&["restrict"], "Vec<BigipSysNtpRestrict>"),
        ],
    },
    Record {
        kind: Some("sys_ntp"),
        name: Some("BigipSysNtpRestrict"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Property(&["restrict", "address"]),
            Property(&["restrict", "mask"]),
            Property(&["restrict", "default-entry"]),
            Model("flags", "Vec<String>"),
            Property(&["restrict", "description"]),
        ],
    },
    Record {
        kind: Some("sys_provision"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["level"]),
            Property(&["cpu-ratio"]),
            Property(&["memory-ratio"]),
            Property(&["disk-ratio"]),
        ],
    },
    Record {
        kind: Some("sys_snmp"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["agent-addresses"]),
            Property(&["communities"]),
            Property(&["sys-contact"]),
            Property(&["sys-location"]),
            Property(&["sys-services"]),
            Property(&["trap-community"]),
            PropertyAs(&["users"], "Vec<BigipSysSnmpUser>"),
            PropertyAs(&["traps"], "Vec<BigipSysSnmpTrap>"),
            PropertyAs(&["process-monitors"], "Vec<BigipSysSnmpProcessMonitor>"),
            PropertyAs(&["disk-monitors"], "Vec<BigipSysSnmpDiskMonitor>"),
        ],
    },
    Record {
        kind: Some("sys_snmp"),
        name: Some("BigipSysSnmpDiskMonitor"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Model("partition", "String"),
            Model("min_space", "String"),
            Property(&["disk-monitors", "description"]),
        ],
    },
    Record {
        kind: Some("sys_snmp"),
        name: Some("BigipSysSnmpProcessMonitor"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Property(&["process-monitors", "process"]),
            Property(&["process-monitors", "max-processes"]),
            Property(&["process-monitors", "min-processes"]),
            Property(&["process-monitors", "description"]),
        ],
    },
    Record {
        kind: Some("sys_snmp"),
        name: Some("BigipSysSnmpTrap"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Property(&["traps", "host"]),
            Property(&["traps", "port"]),
            Property(&["traps", "version"]),
            Property(&["traps", "community"]),
            Property(&["traps", "security-name"]),
            Property(&["traps", "security-level"]),
            Property(&["traps", "auth-protocol"]),
            Property(&["traps", "privacy-protocol"]),
            Model("network", "String"),
            Property(&["traps", "description"]),
        ],
    },
    Record {
        kind: Some("sys_snmp"),
        name: Some("BigipSysSnmpUser"),
        embedded: true,
        fields: &[
            Model("name", "String"),
            Property(&["users", "username"]),
            Property(&["users", "security-level"]),
            Property(&["users", "auth-protocol"]),
            Property(&["users", "privacy-protocol"]),
            Property(&["users", "oid-subset"]),
            Property(&["users", "description"]),
        ],
    },
];
