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

//! Auth model projection from `553b71b6dd:dialects/f5/bigip/model/_auth.py`.
//!
//! Schema paths select the historical model's fields in order. `Model`
//! records parser or header fields that have no matching property descriptor.

use super::Field::{Model, Property};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: Some("auth_apm_auth"),
        name: None,
        embedded: false,
        fields: &[Model("profile", "String")],
    },
    Record {
        kind: Some("auth_cert_ldap"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["bind-dn"]),
            Property(&["bind-pw"]),
            Property(&["bind-timeout"]),
            Property(&["idle-timeout"]),
            Property(&["login-attribute"]),
            Property(&["port"]),
            Property(&["scope"]),
            Property(&["search-base-dn"]),
            Property(&["search-timeout"]),
            Property(&["servers"]),
            Property(&["ssl"]),
            Model("user_template", "String"),
            Property(&["version"]),
        ],
    },
    Record {
        kind: Some("auth_ldap"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["bind-dn"]),
            Property(&["bind-pw"]),
            Property(&["bind-timeout"]),
            Property(&["check-host-attr"]),
            Property(&["check-roles-group"]),
            Property(&["filter"]),
            Property(&["group-dn"]),
            Model("group_member_attribute", "String"),
            Property(&["idle-timeout"]),
            Property(&["ignore-auth-info-unavail"]),
            Property(&["ignore-unknown-user"]),
            Property(&["login-attribute"]),
            Property(&["port"]),
            Property(&["scope"]),
            Property(&["search-base-dn"]),
            Property(&["search-timeout"]),
            Property(&["servers"]),
            Property(&["ssl"]),
            Model("ssl_ca_cert", "String"),
            Property(&["ssl-check-peer"]),
            Property(&["ssl-client-cert"]),
            Property(&["ssl-client-key"]),
            Property(&["user-template"]),
            Property(&["version"]),
        ],
    },
    Record {
        // Historical empty record has no schema kind.
        kind: None,
        name: Some("BigipAuthLoginFailures"),
        embedded: false,
        fields: &[],
    },
    Record {
        kind: Some("auth_partition"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Property(&["default-route-domain"]),
            Model("inherited_traffic_group", "String"),
        ],
    },
    Record {
        kind: Some("auth_password"),
        name: None,
        embedded: false,
        fields: &[
            Model("expiration_warning", "String"),
            Model("minimum_length", "String"),
            Model("policy", "String"),
        ],
    },
    Record {
        kind: Some("auth_password_policy"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["expiration-warning"]),
            Property(&["max-duration"]),
            Property(&["max-login-failures"]),
            Property(&["min-duration"]),
            Property(&["minimum-length"]),
            Model("minimum_regular_characters", "String"),
            Property(&["password-memory"]),
            Property(&["policy-enforcement"]),
            Property(&["required-lowercase"]),
            Property(&["required-numeric"]),
            Property(&["required-special"]),
            Property(&["required-uppercase"]),
        ],
    },
    Record {
        kind: Some("auth_radius"),
        name: None,
        embedded: false,
        fields: &[Property(&["service-type"]), Property(&["servers"])],
    },
    Record {
        kind: Some("auth_radius_server"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["server"]),
            Property(&["port"]),
            Property(&["secret"]),
            Property(&["timeout"]),
        ],
    },
    Record {
        kind: Some("auth_remote_role"),
        name: None,
        embedded: false,
        fields: &[Property(&["role-info"])],
    },
    Record {
        kind: Some("auth_remote_user"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["default-partition"]),
            Property(&["default-role"]),
            Property(&["remote-console-access"]),
        ],
    },
    Record {
        kind: Some("auth_source"),
        name: None,
        embedded: false,
        fields: &[Property(&["fallback"]), Property(&["type"])],
    },
    Record {
        kind: Some("auth_tacacs"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["protocol"]),
            Property(&["secret"]),
            Property(&["service"]),
            Property(&["servers"]),
            Property(&["accounting"]),
            Property(&["authentication"]),
            Property(&["debug"]),
            Property(&["encryption"]),
        ],
    },
    Record {
        kind: Some("auth_user"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("partition", "String"),
            Property(&["shell"]),
            Model("encrypted_password", "String"),
            Property(&["partition-access"]),
        ],
    },
];
