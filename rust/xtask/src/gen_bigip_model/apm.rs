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

//! APM model projection from `553b71b6dd:dialects/f5/bigip/model/_apm.py`.
//!
//! Policy and report shapes absent from the schema remain model-only.

use super::Field::{Model, Property};
use super::Record;

pub(super) const RECORDS: &[Record] = &[
    Record {
        kind: None,
        name: Some("BigipApmEphemeralAuthSshSecurityConfig"),
        embedded: false,
        fields: &[
            Model("ciphers", "Vec<String>"),
            Model("hmacs", "Vec<String>"),
            Model("kex_methods", "Vec<String>"),
            Model("compressions", "Vec<String>"),
            Model("description", "String"),
        ],
    },
    Record {
        kind: Some("apm_oauth_db_instance"),
        name: None,
        embedded: false,
        fields: &[
            Property(&["description"]),
            Model("db_name", "String"),
            Property(&["purge-frequency"]),
            Property(&["purge-time"]),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipApmPolicyAccessPolicy"),
        embedded: false,
        fields: &[
            Model("start_item", "String"),
            Model("default_ending", "String"),
            Model("items", "Vec<String>"),
            Model("description", "String"),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipApmPolicyAgent"),
        embedded: false,
        fields: &[
            Model("agent_type", "String"),
            Model("customization_group", "String"),
            Model("auth", "String"),
            Model("max_logon_attempt", "String"),
            Model("auth_max_logon_attempt", "String"),
            Model("fetch_nested_groups", "String"),
            Model("fetch_primary_groups", "String"),
            Model("password_source", "String"),
            Model("query", "String"),
            Model("query_attrname", "String"),
            Model("query_filter", "String"),
            Model("server", "String"),
            Model("show_extended_error", "String"),
            Model("upn", "String"),
            Model("username_source", "String"),
            Model("attribute_consuming_service", "String"),
            Model("attr_consuming_service_session_var", "String"),
            Model("hints", "String"),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipApmPolicyCustomizationSource"),
        embedded: false,
        fields: &[Model("description", "String")],
    },
    Record {
        kind: None,
        name: Some("BigipApmPolicyItem"),
        embedded: false,
        fields: &[
            Model("caption", "String"),
            Model("color", "String"),
            Model("item_type", "String"),
            Model("agents", "Vec<String>"),
            Model("description", "String"),
        ],
    },
    Record {
        kind: None,
        name: Some("BigipApmReportDefaultReport"),
        embedded: false,
        fields: &[Model("report_name", "String"), Model("user", "String")],
    },
];
