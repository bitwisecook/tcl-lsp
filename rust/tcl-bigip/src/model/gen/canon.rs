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

// @generated — do not edit.
//! Generated `Canon` (canonical JSON) impls for the model structs.

// Generated file: glob re-exports and long per-struct impls are inherent to
// codegen and not hand-fixable without editing the generator.
#![allow(clippy::wildcard_imports, clippy::too_many_lines)]

use super::*;

impl crate::canonical::Canon for BigipApmEphemeralAuthSshSecurityConfig {
    fn canon_type(&self) -> &'static str {
        "BigipApmEphemeralAuthSshSecurityConfig"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "ciphers".to_owned(),
            crate::canonical::vec_str(&self.ciphers),
        );
        o.insert("hmacs".to_owned(), crate::canonical::vec_str(&self.hmacs));
        o.insert(
            "kex_methods".to_owned(),
            crate::canonical::vec_str(&self.kex_methods),
        );
        o.insert(
            "compressions".to_owned(),
            crate::canonical::vec_str(&self.compressions),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmOauthDbInstance {
    fn canon_type(&self) -> &'static str {
        "BigipApmOauthDbInstance"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "db_name".to_owned(),
            serde_json::Value::String(self.db_name.clone()),
        );
        o.insert(
            "purge_frequency".to_owned(),
            serde_json::Value::String(self.purge_frequency.clone()),
        );
        o.insert(
            "purge_time".to_owned(),
            serde_json::Value::String(self.purge_time.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmPolicyAccessPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipApmPolicyAccessPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "start_item".to_owned(),
            serde_json::Value::String(self.start_item.clone()),
        );
        o.insert(
            "default_ending".to_owned(),
            serde_json::Value::String(self.default_ending.clone()),
        );
        o.insert("items".to_owned(), crate::canonical::vec_str(&self.items));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmPolicyAgent {
    fn canon_type(&self) -> &'static str {
        "BigipApmPolicyAgent"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "agent_type".to_owned(),
            serde_json::Value::String(self.agent_type.clone()),
        );
        o.insert(
            "customization_group".to_owned(),
            serde_json::Value::String(self.customization_group.clone()),
        );
        o.insert(
            "auth".to_owned(),
            serde_json::Value::String(self.auth.clone()),
        );
        o.insert(
            "max_logon_attempt".to_owned(),
            serde_json::Value::String(self.max_logon_attempt.clone()),
        );
        o.insert(
            "auth_max_logon_attempt".to_owned(),
            serde_json::Value::String(self.auth_max_logon_attempt.clone()),
        );
        o.insert(
            "fetch_nested_groups".to_owned(),
            serde_json::Value::String(self.fetch_nested_groups.clone()),
        );
        o.insert(
            "fetch_primary_groups".to_owned(),
            serde_json::Value::String(self.fetch_primary_groups.clone()),
        );
        o.insert(
            "password_source".to_owned(),
            serde_json::Value::String(self.password_source.clone()),
        );
        o.insert(
            "query".to_owned(),
            serde_json::Value::String(self.query.clone()),
        );
        o.insert(
            "query_attrname".to_owned(),
            serde_json::Value::String(self.query_attrname.clone()),
        );
        o.insert(
            "query_filter".to_owned(),
            serde_json::Value::String(self.query_filter.clone()),
        );
        o.insert(
            "server".to_owned(),
            serde_json::Value::String(self.server.clone()),
        );
        o.insert(
            "show_extended_error".to_owned(),
            serde_json::Value::String(self.show_extended_error.clone()),
        );
        o.insert(
            "upn".to_owned(),
            serde_json::Value::String(self.upn.clone()),
        );
        o.insert(
            "username_source".to_owned(),
            serde_json::Value::String(self.username_source.clone()),
        );
        o.insert(
            "attribute_consuming_service".to_owned(),
            serde_json::Value::String(self.attribute_consuming_service.clone()),
        );
        o.insert(
            "attr_consuming_service_session_var".to_owned(),
            serde_json::Value::String(self.attr_consuming_service_session_var.clone()),
        );
        o.insert(
            "hints".to_owned(),
            serde_json::Value::String(self.hints.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmPolicyCustomizationSource {
    fn canon_type(&self) -> &'static str {
        "BigipApmPolicyCustomizationSource"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmPolicyItem {
    fn canon_type(&self) -> &'static str {
        "BigipApmPolicyItem"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "caption".to_owned(),
            serde_json::Value::String(self.caption.clone()),
        );
        o.insert(
            "color".to_owned(),
            serde_json::Value::String(self.color.clone()),
        );
        o.insert(
            "item_type".to_owned(),
            serde_json::Value::String(self.item_type.clone()),
        );
        o.insert("agents".to_owned(), crate::canonical::vec_str(&self.agents));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipApmReportDefaultReport {
    fn canon_type(&self) -> &'static str {
        "BigipApmReportDefaultReport"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "report_name".to_owned(),
            serde_json::Value::String(self.report_name.clone()),
        );
        o.insert(
            "user".to_owned(),
            serde_json::Value::String(self.user.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthApmAuth {
    fn canon_type(&self) -> &'static str {
        "BigipAuthApmAuth"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "profile".to_owned(),
            serde_json::Value::String(self.profile.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthCertLdap {
    fn canon_type(&self) -> &'static str {
        "BigipAuthCertLdap"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "bind_dn".to_owned(),
            serde_json::Value::String(self.bind_dn.clone()),
        );
        o.insert(
            "bind_pw".to_owned(),
            serde_json::Value::String(self.bind_pw.clone()),
        );
        o.insert(
            "bind_timeout".to_owned(),
            serde_json::Value::String(self.bind_timeout.clone()),
        );
        o.insert(
            "idle_timeout".to_owned(),
            serde_json::Value::String(self.idle_timeout.clone()),
        );
        o.insert(
            "login_attribute".to_owned(),
            serde_json::Value::String(self.login_attribute.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "scope".to_owned(),
            serde_json::Value::String(self.scope.clone()),
        );
        o.insert(
            "search_base_dn".to_owned(),
            serde_json::Value::String(self.search_base_dn.clone()),
        );
        o.insert(
            "search_timeout".to_owned(),
            serde_json::Value::String(self.search_timeout.clone()),
        );
        o.insert(
            "servers".to_owned(),
            crate::canonical::vec_str(&self.servers),
        );
        o.insert(
            "ssl".to_owned(),
            serde_json::Value::String(self.ssl.clone()),
        );
        o.insert(
            "user_template".to_owned(),
            serde_json::Value::String(self.user_template.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthLdap {
    fn canon_type(&self) -> &'static str {
        "BigipAuthLdap"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "bind_dn".to_owned(),
            serde_json::Value::String(self.bind_dn.clone()),
        );
        o.insert(
            "bind_pw".to_owned(),
            serde_json::Value::String(self.bind_pw.clone()),
        );
        o.insert(
            "bind_timeout".to_owned(),
            serde_json::Value::String(self.bind_timeout.clone()),
        );
        o.insert(
            "check_host_attr".to_owned(),
            serde_json::Value::String(self.check_host_attr.clone()),
        );
        o.insert(
            "check_roles_group".to_owned(),
            serde_json::Value::String(self.check_roles_group.clone()),
        );
        o.insert(
            "filter_".to_owned(),
            serde_json::Value::String(self.filter_.clone()),
        );
        o.insert(
            "group_dn".to_owned(),
            serde_json::Value::String(self.group_dn.clone()),
        );
        o.insert(
            "group_member_attribute".to_owned(),
            serde_json::Value::String(self.group_member_attribute.clone()),
        );
        o.insert(
            "idle_timeout".to_owned(),
            serde_json::Value::String(self.idle_timeout.clone()),
        );
        o.insert(
            "ignore_auth_info_unavail".to_owned(),
            serde_json::Value::String(self.ignore_auth_info_unavail.clone()),
        );
        o.insert(
            "ignore_unknown_user".to_owned(),
            serde_json::Value::String(self.ignore_unknown_user.clone()),
        );
        o.insert(
            "login_attribute".to_owned(),
            serde_json::Value::String(self.login_attribute.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "scope".to_owned(),
            serde_json::Value::String(self.scope.clone()),
        );
        o.insert(
            "search_base_dn".to_owned(),
            serde_json::Value::String(self.search_base_dn.clone()),
        );
        o.insert(
            "search_timeout".to_owned(),
            serde_json::Value::String(self.search_timeout.clone()),
        );
        o.insert(
            "servers".to_owned(),
            crate::canonical::vec_str(&self.servers),
        );
        o.insert(
            "ssl".to_owned(),
            serde_json::Value::String(self.ssl.clone()),
        );
        o.insert(
            "ssl_ca_cert".to_owned(),
            serde_json::Value::String(self.ssl_ca_cert.clone()),
        );
        o.insert(
            "ssl_check_peer".to_owned(),
            serde_json::Value::String(self.ssl_check_peer.clone()),
        );
        o.insert(
            "ssl_client_cert".to_owned(),
            serde_json::Value::String(self.ssl_client_cert.clone()),
        );
        o.insert(
            "ssl_client_key".to_owned(),
            serde_json::Value::String(self.ssl_client_key.clone()),
        );
        o.insert(
            "user_template".to_owned(),
            serde_json::Value::String(self.user_template.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthLoginFailures {
    fn canon_type(&self) -> &'static str {
        "BigipAuthLoginFailures"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthPartition {
    fn canon_type(&self) -> &'static str {
        "BigipAuthPartition"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "default_route_domain".to_owned(),
            serde_json::Value::String(self.default_route_domain.clone()),
        );
        o.insert(
            "inherited_traffic_group".to_owned(),
            serde_json::Value::String(self.inherited_traffic_group.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthPassword {
    fn canon_type(&self) -> &'static str {
        "BigipAuthPassword"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "expiration_warning".to_owned(),
            serde_json::Value::String(self.expiration_warning.clone()),
        );
        o.insert(
            "minimum_length".to_owned(),
            serde_json::Value::String(self.minimum_length.clone()),
        );
        o.insert(
            "policy".to_owned(),
            serde_json::Value::String(self.policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthPasswordPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipAuthPasswordPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "expiration_warning".to_owned(),
            serde_json::Value::String(self.expiration_warning.clone()),
        );
        o.insert(
            "max_duration".to_owned(),
            serde_json::Value::String(self.max_duration.clone()),
        );
        o.insert(
            "max_login_failures".to_owned(),
            serde_json::Value::String(self.max_login_failures.clone()),
        );
        o.insert(
            "min_duration".to_owned(),
            serde_json::Value::String(self.min_duration.clone()),
        );
        o.insert(
            "minimum_length".to_owned(),
            serde_json::Value::String(self.minimum_length.clone()),
        );
        o.insert(
            "minimum_regular_characters".to_owned(),
            serde_json::Value::String(self.minimum_regular_characters.clone()),
        );
        o.insert(
            "password_memory".to_owned(),
            serde_json::Value::String(self.password_memory.clone()),
        );
        o.insert(
            "policy_enforcement".to_owned(),
            serde_json::Value::String(self.policy_enforcement.clone()),
        );
        o.insert(
            "required_lowercase".to_owned(),
            serde_json::Value::String(self.required_lowercase.clone()),
        );
        o.insert(
            "required_numeric".to_owned(),
            serde_json::Value::String(self.required_numeric.clone()),
        );
        o.insert(
            "required_special".to_owned(),
            serde_json::Value::String(self.required_special.clone()),
        );
        o.insert(
            "required_uppercase".to_owned(),
            serde_json::Value::String(self.required_uppercase.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthRadius {
    fn canon_type(&self) -> &'static str {
        "BigipAuthRadius"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "service_type".to_owned(),
            serde_json::Value::String(self.service_type.clone()),
        );
        o.insert(
            "servers".to_owned(),
            crate::canonical::vec_str(&self.servers),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthRadiusServer {
    fn canon_type(&self) -> &'static str {
        "BigipAuthRadiusServer"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "server".to_owned(),
            serde_json::Value::String(self.server.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "secret".to_owned(),
            serde_json::Value::String(self.secret.clone()),
        );
        o.insert(
            "timeout".to_owned(),
            serde_json::Value::String(self.timeout.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthRemoteRole {
    fn canon_type(&self) -> &'static str {
        "BigipAuthRemoteRole"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "role_info".to_owned(),
            crate::canonical::vec_str(&self.role_info),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthRemoteUser {
    fn canon_type(&self) -> &'static str {
        "BigipAuthRemoteUser"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "default_partition".to_owned(),
            serde_json::Value::String(self.default_partition.clone()),
        );
        o.insert(
            "default_role".to_owned(),
            serde_json::Value::String(self.default_role.clone()),
        );
        o.insert(
            "remote_console_access".to_owned(),
            serde_json::Value::String(self.remote_console_access.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthSource {
    fn canon_type(&self) -> &'static str {
        "BigipAuthSource"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "fallback".to_owned(),
            serde_json::Value::String(self.fallback.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthTacacs {
    fn canon_type(&self) -> &'static str {
        "BigipAuthTacacs"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "protocol".to_owned(),
            serde_json::Value::String(self.protocol.clone()),
        );
        o.insert(
            "secret".to_owned(),
            serde_json::Value::String(self.secret.clone()),
        );
        o.insert(
            "service".to_owned(),
            serde_json::Value::String(self.service.clone()),
        );
        o.insert(
            "servers".to_owned(),
            crate::canonical::vec_str(&self.servers),
        );
        o.insert(
            "accounting".to_owned(),
            serde_json::Value::String(self.accounting.clone()),
        );
        o.insert(
            "authentication".to_owned(),
            serde_json::Value::String(self.authentication.clone()),
        );
        o.insert(
            "debug".to_owned(),
            serde_json::Value::String(self.debug.clone()),
        );
        o.insert(
            "encryption".to_owned(),
            serde_json::Value::String(self.encryption.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipAuthUser {
    fn canon_type(&self) -> &'static str {
        "BigipAuthUser"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "partition".to_owned(),
            serde_json::Value::String(self.partition.clone()),
        );
        o.insert(
            "shell".to_owned(),
            serde_json::Value::String(self.shell.clone()),
        );
        o.insert(
            "encrypted_password".to_owned(),
            serde_json::Value::String(self.encrypted_password.clone()),
        );
        o.insert(
            "partition_access".to_owned(),
            crate::canonical::vec_str(&self.partition_access),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmCert {
    fn canon_type(&self) -> &'static str {
        "BigipCmCert"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "cache_path".to_owned(),
            serde_json::Value::String(self.cache_path.clone()),
        );
        o.insert(
            "checksum".to_owned(),
            serde_json::Value::String(self.checksum.clone()),
        );
        o.insert(
            "revision".to_owned(),
            serde_json::Value::String(self.revision.clone()),
        );
        o.insert(
            "issuer".to_owned(),
            serde_json::Value::String(self.issuer.clone()),
        );
        o.insert(
            "subject".to_owned(),
            serde_json::Value::String(self.subject.clone()),
        );
        o.insert(
            "subject_alternative_name".to_owned(),
            serde_json::Value::String(self.subject_alternative_name.clone()),
        );
        o.insert(
            "expiration_date".to_owned(),
            serde_json::Value::String(self.expiration_date.clone()),
        );
        o.insert(
            "expiration_string".to_owned(),
            serde_json::Value::String(self.expiration_string.clone()),
        );
        o.insert(
            "fingerprint".to_owned(),
            serde_json::Value::String(self.fingerprint.clone()),
        );
        o.insert(
            "serial_number".to_owned(),
            serde_json::Value::String(self.serial_number.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert(
            "key_type".to_owned(),
            serde_json::Value::String(self.key_type.clone()),
        );
        o.insert(
            "certificate_key_size".to_owned(),
            serde_json::Value::String(self.certificate_key_size.clone()),
        );
        o.insert(
            "is_bundle".to_owned(),
            serde_json::Value::String(self.is_bundle.clone()),
        );
        o.insert(
            "email".to_owned(),
            serde_json::Value::String(self.email.clone()),
        );
        o.insert(
            "source_path".to_owned(),
            serde_json::Value::String(self.source_path.clone()),
        );
        o.insert(
            "system_path".to_owned(),
            serde_json::Value::String(self.system_path.clone()),
        );
        o.insert(
            "size".to_owned(),
            serde_json::Value::String(self.size.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "create_time".to_owned(),
            serde_json::Value::String(self.create_time.clone()),
        );
        o.insert(
            "created_by".to_owned(),
            serde_json::Value::String(self.created_by.clone()),
        );
        o.insert(
            "last_update_time".to_owned(),
            serde_json::Value::String(self.last_update_time.clone()),
        );
        o.insert(
            "updated_by".to_owned(),
            serde_json::Value::String(self.updated_by.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmDevice {
    fn canon_type(&self) -> &'static str {
        "BigipCmDevice"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "hostname".to_owned(),
            serde_json::Value::String(self.hostname.clone()),
        );
        o.insert(
            "management_ip".to_owned(),
            serde_json::Value::String(self.management_ip.clone()),
        );
        o.insert(
            "base_mac".to_owned(),
            serde_json::Value::String(self.base_mac.clone()),
        );
        o.insert(
            "build".to_owned(),
            serde_json::Value::String(self.build.clone()),
        );
        o.insert(
            "edition".to_owned(),
            serde_json::Value::String(self.edition.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert(
            "product".to_owned(),
            serde_json::Value::String(self.product.clone()),
        );
        o.insert(
            "platform_id".to_owned(),
            serde_json::Value::String(self.platform_id.clone()),
        );
        o.insert(
            "chassis_id".to_owned(),
            serde_json::Value::String(self.chassis_id.clone()),
        );
        o.insert(
            "marketing_name".to_owned(),
            serde_json::Value::String(self.marketing_name.clone()),
        );
        o.insert(
            "self_device".to_owned(),
            serde_json::Value::String(self.self_device.clone()),
        );
        o.insert(
            "time_zone".to_owned(),
            serde_json::Value::String(self.time_zone.clone()),
        );
        o.insert(
            "cert".to_owned(),
            serde_json::Value::String(self.cert.clone()),
        );
        o.insert(
            "key".to_owned(),
            serde_json::Value::String(self.key.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "comment".to_owned(),
            serde_json::Value::String(self.comment.clone()),
        );
        o.insert(
            "contact".to_owned(),
            serde_json::Value::String(self.contact.clone()),
        );
        o.insert(
            "location".to_owned(),
            serde_json::Value::String(self.location.clone()),
        );
        o.insert(
            "mirror_ip".to_owned(),
            serde_json::Value::String(self.mirror_ip.clone()),
        );
        o.insert(
            "mirror_secondary_ip".to_owned(),
            serde_json::Value::String(self.mirror_secondary_ip.clone()),
        );
        o.insert(
            "multicast_interface".to_owned(),
            serde_json::Value::String(self.multicast_interface.clone()),
        );
        o.insert(
            "multicast_ip".to_owned(),
            serde_json::Value::String(self.multicast_ip.clone()),
        );
        o.insert(
            "multicast_port".to_owned(),
            serde_json::Value::String(self.multicast_port.clone()),
        );
        o.insert(
            "unicast_address".to_owned(),
            crate::canonical::vec_str(&self.unicast_address),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmDeviceGroup {
    fn canon_type(&self) -> &'static str {
        "BigipCmDeviceGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "auto_sync".to_owned(),
            serde_json::Value::String(self.auto_sync.clone()),
        );
        o.insert(
            "network_failover".to_owned(),
            serde_json::Value::String(self.network_failover.clone()),
        );
        o.insert(
            "hidden".to_owned(),
            serde_json::Value::String(self.hidden.clone()),
        );
        o.insert(
            "devices".to_owned(),
            crate::canonical::vec_str(&self.devices),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "save_on_auto_sync".to_owned(),
            serde_json::Value::String(self.save_on_auto_sync.clone()),
        );
        o.insert(
            "full_load_on_sync".to_owned(),
            serde_json::Value::String(self.full_load_on_sync.clone()),
        );
        o.insert(
            "asm_sync".to_owned(),
            serde_json::Value::String(self.asm_sync.clone()),
        );
        o.insert(
            "incremental_config_sync_size_max".to_owned(),
            serde_json::Value::String(self.incremental_config_sync_size_max.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmHaGroup {
    fn canon_type(&self) -> &'static str {
        "BigipCmHaGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "enabled_state".to_owned(),
            serde_json::Value::String(self.enabled_state.clone()),
        );
        o.insert(
            "active_bonus".to_owned(),
            serde_json::Value::String(self.active_bonus.clone()),
        );
        o.insert("pools".to_owned(), crate::canonical::vec_str(&self.pools));
        o.insert("trunks".to_owned(), crate::canonical::vec_str(&self.trunks));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmKey {
    fn canon_type(&self) -> &'static str {
        "BigipCmKey"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "cache_path".to_owned(),
            serde_json::Value::String(self.cache_path.clone()),
        );
        o.insert(
            "checksum".to_owned(),
            serde_json::Value::String(self.checksum.clone()),
        );
        o.insert(
            "revision".to_owned(),
            serde_json::Value::String(self.revision.clone()),
        );
        o.insert(
            "key_size".to_owned(),
            serde_json::Value::String(self.key_size.clone()),
        );
        o.insert(
            "key_type".to_owned(),
            serde_json::Value::String(self.key_type.clone()),
        );
        o.insert(
            "security_type".to_owned(),
            serde_json::Value::String(self.security_type.clone()),
        );
        o.insert(
            "source_path".to_owned(),
            serde_json::Value::String(self.source_path.clone()),
        );
        o.insert(
            "system_path".to_owned(),
            serde_json::Value::String(self.system_path.clone()),
        );
        o.insert(
            "size".to_owned(),
            serde_json::Value::String(self.size.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "create_time".to_owned(),
            serde_json::Value::String(self.create_time.clone()),
        );
        o.insert(
            "created_by".to_owned(),
            serde_json::Value::String(self.created_by.clone()),
        );
        o.insert(
            "last_update_time".to_owned(),
            serde_json::Value::String(self.last_update_time.clone()),
        );
        o.insert(
            "updated_by".to_owned(),
            serde_json::Value::String(self.updated_by.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmTrafficGroup {
    fn canon_type(&self) -> &'static str {
        "BigipCmTrafficGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "unit_id".to_owned(),
            serde_json::Value::String(self.unit_id.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "default_device".to_owned(),
            serde_json::Value::String(self.default_device.clone()),
        );
        o.insert(
            "ha_load_factor".to_owned(),
            serde_json::Value::String(self.ha_load_factor.clone()),
        );
        o.insert(
            "ha_order".to_owned(),
            crate::canonical::vec_str(&self.ha_order),
        );
        o.insert(
            "ha_group".to_owned(),
            serde_json::Value::String(self.ha_group.clone()),
        );
        o.insert(
            "auto_failback_enabled".to_owned(),
            serde_json::Value::String(self.auto_failback_enabled.clone()),
        );
        o.insert(
            "auto_failback_time".to_owned(),
            serde_json::Value::String(self.auto_failback_time.clone()),
        );
        o.insert(
            "mac".to_owned(),
            serde_json::Value::String(self.mac.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipCmTrustDomain {
    fn canon_type(&self) -> &'static str {
        "BigipCmTrustDomain"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "ca_cert".to_owned(),
            serde_json::Value::String(self.ca_cert.clone()),
        );
        o.insert(
            "ca_cert_bundle".to_owned(),
            serde_json::Value::String(self.ca_cert_bundle.clone()),
        );
        o.insert(
            "ca_key".to_owned(),
            serde_json::Value::String(self.ca_key.clone()),
        );
        o.insert(
            "ca_devices".to_owned(),
            crate::canonical::vec_str(&self.ca_devices),
        );
        o.insert(
            "guid".to_owned(),
            serde_json::Value::String(self.guid.clone()),
        );
        o.insert(
            "status".to_owned(),
            serde_json::Value::String(self.status.clone()),
        );
        o.insert(
            "trust_group".to_owned(),
            serde_json::Value::String(self.trust_group.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmDatacenter {
    fn canon_type(&self) -> &'static str {
        "BigipGtmDatacenter"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "contact".to_owned(),
            serde_json::Value::String(self.contact.clone()),
        );
        o.insert(
            "location".to_owned(),
            serde_json::Value::String(self.location.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "prober_pool".to_owned(),
            serde_json::Value::String(self.prober_pool.clone()),
        );
        o.insert(
            "prober_preference".to_owned(),
            serde_json::Value::String(self.prober_preference.clone()),
        );
        o.insert(
            "prober_fallback".to_owned(),
            serde_json::Value::String(self.prober_fallback.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmDistributedApp {
    fn canon_type(&self) -> &'static str {
        "BigipGtmDistributedApp"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "wide_ips".to_owned(),
            crate::canonical::vec_str(&self.wide_ips),
        );
        o.insert(
            "persist_cidr".to_owned(),
            serde_json::Value::String(self.persist_cidr.clone()),
        );
        o.insert(
            "dependency_level".to_owned(),
            serde_json::Value::String(self.dependency_level.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmGlobalSettingsGeneral {
    fn canon_type(&self) -> &'static str {
        "BigipGtmGlobalSettingsGeneral"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "auto_discovery".to_owned(),
            serde_json::Value::String(self.auto_discovery.clone()),
        );
        o.insert(
            "synchronization".to_owned(),
            serde_json::Value::String(self.synchronization.clone()),
        );
        o.insert(
            "synchronization_group_name".to_owned(),
            serde_json::Value::String(self.synchronization_group_name.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmGlobalSettingsLoadBalancing {
    fn canon_type(&self) -> &'static str {
        "BigipGtmGlobalSettingsLoadBalancing"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "topology_longest_match".to_owned(),
            serde_json::Value::String(self.topology_longest_match.clone()),
        );
        o.insert(
            "ignore_path_ttl".to_owned(),
            serde_json::Value::String(self.ignore_path_ttl.clone()),
        );
        o.insert(
            "respect_dependent_objects".to_owned(),
            serde_json::Value::String(self.respect_dependent_objects.clone()),
        );
        o.insert(
            "verify_vs_availability".to_owned(),
            serde_json::Value::String(self.verify_vs_availability.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmGlobalSettingsMetrics {
    fn canon_type(&self) -> &'static str {
        "BigipGtmGlobalSettingsMetrics"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "metrics_collection_protocols".to_owned(),
            crate::canonical::vec_str(&self.metrics_collection_protocols),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmGlobalSettingsMetricsExclusions {
    fn canon_type(&self) -> &'static str {
        "BigipGtmGlobalSettingsMetricsExclusions"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "addresses".to_owned(),
            serde_json::Value::String(self.addresses.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmLink {
    fn canon_type(&self) -> &'static str {
        "BigipGtmLink"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "datacenter".to_owned(),
            serde_json::Value::String(self.datacenter.clone()),
        );
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "prober_pool".to_owned(),
            serde_json::Value::String(self.prober_pool.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "weight".to_owned(),
            serde_json::Value::String(self.weight.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmListener {
    fn canon_type(&self) -> &'static str {
        "BigipGtmListener"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "ip_protocol".to_owned(),
            serde_json::Value::String(self.ip_protocol.clone()),
        );
        o.insert(
            "mask".to_owned(),
            serde_json::Value::String(self.mask.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "profiles".to_owned(),
            crate::canonical::vec_str(&self.profiles),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert(
            "source_address_translation".to_owned(),
            serde_json::Value::String(self.source_address_translation.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert(
            "vlans_disabled".to_owned(),
            serde_json::json!(self.vlans_disabled),
        );
        o.insert(
            "vlans_enabled".to_owned(),
            serde_json::json!(self.vlans_enabled),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmListenerDohProxy {
    fn canon_type(&self) -> &'static str {
        "BigipGtmListenerDohProxy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmListenerDohServer {
    fn canon_type(&self) -> &'static str {
        "BigipGtmListenerDohServer"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmPool {
    fn canon_type(&self) -> &'static str {
        "BigipGtmPool"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "record_type".to_owned(),
            serde_json::Value::String(self.record_type.clone()),
        );
        o.insert(
            "members".to_owned(),
            crate::canonical::vec_tagged(&self.members),
        );
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "alternate_mode".to_owned(),
            serde_json::Value::String(self.alternate_mode.clone()),
        );
        o.insert(
            "fallback_mode".to_owned(),
            serde_json::Value::String(self.fallback_mode.clone()),
        );
        o.insert(
            "load_balancing_mode".to_owned(),
            serde_json::Value::String(self.load_balancing_mode.clone()),
        );
        o.insert(
            "ttl".to_owned(),
            serde_json::Value::String(self.ttl.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "verify_member_availability".to_owned(),
            serde_json::Value::String(self.verify_member_availability.clone()),
        );
        o.insert(
            "fallback_ip".to_owned(),
            serde_json::Value::String(self.fallback_ip.clone()),
        );
        o.insert(
            "max_answers_returned".to_owned(),
            serde_json::Value::String(self.max_answers_returned.clone()),
        );
        o.insert(
            "qos_hit_ratio".to_owned(),
            serde_json::Value::String(self.qos_hit_ratio.clone()),
        );
        o.insert(
            "qos_hops".to_owned(),
            serde_json::Value::String(self.qos_hops.clone()),
        );
        o.insert(
            "qos_kbps".to_owned(),
            serde_json::Value::String(self.qos_kbps.clone()),
        );
        o.insert(
            "qos_lcs".to_owned(),
            serde_json::Value::String(self.qos_lcs.clone()),
        );
        o.insert(
            "qos_packet_rate".to_owned(),
            serde_json::Value::String(self.qos_packet_rate.clone()),
        );
        o.insert(
            "qos_rtt".to_owned(),
            serde_json::Value::String(self.qos_rtt.clone()),
        );
        o.insert(
            "qos_topology".to_owned(),
            serde_json::Value::String(self.qos_topology.clone()),
        );
        o.insert(
            "qos_vs_capacity".to_owned(),
            serde_json::Value::String(self.qos_vs_capacity.clone()),
        );
        o.insert(
            "qos_vs_score".to_owned(),
            serde_json::Value::String(self.qos_vs_score.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmPoolMember {
    fn canon_type(&self) -> &'static str {
        "BigipGtmPoolMember"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "member_order".to_owned(),
            serde_json::Value::String(self.member_order.clone()),
        );
        o.insert(
            "order".to_owned(),
            serde_json::Value::String(self.order.clone()),
        );
        o.insert(
            "service_port".to_owned(),
            serde_json::Value::String(self.service_port.clone()),
        );
        o.insert(
            "ratio".to_owned(),
            serde_json::Value::String(self.ratio.clone()),
        );
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "depends_on".to_owned(),
            serde_json::Value::String(self.depends_on.clone()),
        );
        o.insert(
            "limit_max_bps".to_owned(),
            serde_json::Value::String(self.limit_max_bps.clone()),
        );
        o.insert(
            "limit_max_connections".to_owned(),
            serde_json::Value::String(self.limit_max_connections.clone()),
        );
        o.insert(
            "limit_max_pps".to_owned(),
            serde_json::Value::String(self.limit_max_pps.clone()),
        );
        o.insert(
            "static_target".to_owned(),
            serde_json::Value::String(self.static_target.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmProberPool {
    fn canon_type(&self) -> &'static str {
        "BigipGtmProberPool"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "load_balancing_mode".to_owned(),
            serde_json::Value::String(self.load_balancing_mode.clone()),
        );
        o.insert(
            "members".to_owned(),
            crate::canonical::vec_str(&self.members),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmRegion {
    fn canon_type(&self) -> &'static str {
        "BigipGtmRegion"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "region_members".to_owned(),
            crate::canonical::vec_str(&self.region_members),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmRule {
    fn canon_type(&self) -> &'static str {
        "BigipGtmRule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "source".to_owned(),
            serde_json::Value::String(self.source.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmServer {
    fn canon_type(&self) -> &'static str {
        "BigipGtmServer"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "datacenter".to_owned(),
            serde_json::Value::String(self.datacenter.clone()),
        );
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "product".to_owned(),
            serde_json::Value::String(self.product.clone()),
        );
        o.insert(
            "addresses".to_owned(),
            crate::canonical::vec_str(&self.addresses),
        );
        o.insert(
            "virtual_servers".to_owned(),
            crate::canonical::vec_str(&self.virtual_servers),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "prober_pool".to_owned(),
            serde_json::Value::String(self.prober_pool.clone()),
        );
        o.insert(
            "prober_preference".to_owned(),
            serde_json::Value::String(self.prober_preference.clone()),
        );
        o.insert(
            "prober_fallback".to_owned(),
            serde_json::Value::String(self.prober_fallback.clone()),
        );
        o.insert(
            "virtual_server_discovery".to_owned(),
            serde_json::Value::String(self.virtual_server_discovery.clone()),
        );
        o.insert(
            "expose_route_domains".to_owned(),
            serde_json::Value::String(self.expose_route_domains.clone()),
        );
        o.insert(
            "iq_allow_path".to_owned(),
            serde_json::Value::String(self.iq_allow_path.clone()),
        );
        o.insert(
            "iq_allow_service_check".to_owned(),
            serde_json::Value::String(self.iq_allow_service_check.clone()),
        );
        o.insert(
            "iq_allow_snmp".to_owned(),
            serde_json::Value::String(self.iq_allow_snmp.clone()),
        );
        o.insert(
            "limit_max_bps".to_owned(),
            serde_json::Value::String(self.limit_max_bps.clone()),
        );
        o.insert(
            "limit_max_connections".to_owned(),
            serde_json::Value::String(self.limit_max_connections.clone()),
        );
        o.insert(
            "limit_max_pps".to_owned(),
            serde_json::Value::String(self.limit_max_pps.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmTopology {
    fn canon_type(&self) -> &'static str {
        "BigipGtmTopology"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "order".to_owned(),
            serde_json::Value::String(self.order.clone()),
        );
        o.insert(
            "score".to_owned(),
            serde_json::Value::String(self.score.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipGtmWideip {
    fn canon_type(&self) -> &'static str {
        "BigipGtmWideip"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "record_type".to_owned(),
            serde_json::Value::String(self.record_type.clone()),
        );
        o.insert("pools".to_owned(), crate::canonical::vec_str(&self.pools));
        o.insert(
            "aliases".to_owned(),
            crate::canonical::vec_str(&self.aliases),
        );
        o.insert(
            "pool_lb_mode".to_owned(),
            serde_json::Value::String(self.pool_lb_mode.clone()),
        );
        o.insert(
            "last_resort_pool".to_owned(),
            serde_json::Value::String(self.last_resort_pool.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "failure_rcode".to_owned(),
            serde_json::Value::String(self.failure_rcode.clone()),
        );
        o.insert(
            "failure_rcode_response".to_owned(),
            serde_json::Value::String(self.failure_rcode_response.clone()),
        );
        o.insert(
            "failure_rcode_ttl".to_owned(),
            serde_json::Value::String(self.failure_rcode_ttl.clone()),
        );
        o.insert(
            "minimal_response".to_owned(),
            serde_json::Value::String(self.minimal_response.clone()),
        );
        o.insert(
            "persistence".to_owned(),
            serde_json::Value::String(self.persistence.clone()),
        );
        o.insert(
            "persist_cidr_ipv4".to_owned(),
            serde_json::Value::String(self.persist_cidr_ipv4.clone()),
        );
        o.insert(
            "persist_cidr_ipv6".to_owned(),
            serde_json::Value::String(self.persist_cidr_ipv6.clone()),
        );
        o.insert(
            "topology_prefer_edns0_client_subnet".to_owned(),
            serde_json::Value::String(self.topology_prefer_edns0_client_subnet.clone()),
        );
        o.insert(
            "ttl_persistence".to_owned(),
            serde_json::Value::String(self.ttl_persistence.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipDataGroup {
    fn canon_type(&self) -> &'static str {
        "BigipDataGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "kind".to_owned(),
            serde_json::json!({"e": self.kind.py_name()}),
        );
        o.insert(
            "value_type".to_owned(),
            serde_json::Value::String(self.value_type.clone()),
        );
        o.insert(
            "records".to_owned(),
            crate::canonical::vec_str(&self.records),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmAuthObject {
    fn canon_type(&self) -> &'static str {
        "BigipLtmAuthObject"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "kind".to_owned(),
            serde_json::Value::String(self.kind.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmCipherGroup {
    fn canon_type(&self) -> &'static str {
        "BigipLtmCipherGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("allow".to_owned(), crate::canonical::vec_str(&self.allow));
        o.insert(
            "require".to_owned(),
            crate::canonical::vec_str(&self.require),
        );
        o.insert(
            "exclude".to_owned(),
            crate::canonical::vec_str(&self.exclude),
        );
        o.insert(
            "ordering".to_owned(),
            serde_json::Value::String(self.ordering.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmCipherRule {
    fn canon_type(&self) -> &'static str {
        "BigipLtmCipherRule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "cipher".to_owned(),
            serde_json::Value::String(self.cipher.clone()),
        );
        o.insert(
            "dh_groups".to_owned(),
            serde_json::Value::String(self.dh_groups.clone()),
        );
        o.insert(
            "signature_algorithms".to_owned(),
            serde_json::Value::String(self.signature_algorithms.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsAnalyticsGlobalSettings {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsAnalyticsGlobalSettings"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsCacheGlobalSettings {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsCacheGlobalSettings"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "expiry_time".to_owned(),
            serde_json::Value::String(self.expiry_time.clone()),
        );
        o.insert(
            "nameserver_ttl".to_owned(),
            serde_json::Value::String(self.nameserver_ttl.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsCacheRecord {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsCacheRecord"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "record_kind".to_owned(),
            serde_json::Value::String(self.record_kind.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsCacheResolver {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsCacheResolver"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "message_cache_size".to_owned(),
            serde_json::Value::String(self.message_cache_size.clone()),
        );
        o.insert(
            "resolver_cache_size".to_owned(),
            serde_json::Value::String(self.resolver_cache_size.clone()),
        );
        o.insert(
            "answer_default_zones".to_owned(),
            serde_json::Value::String(self.answer_default_zones.clone()),
        );
        o.insert(
            "forward_zones".to_owned(),
            crate::canonical::vec_str(&self.forward_zones),
        );
        o.insert(
            "route_domain".to_owned(),
            serde_json::Value::String(self.route_domain.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsCacheTransparent {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsCacheTransparent"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "message_cache_size".to_owned(),
            serde_json::Value::String(self.message_cache_size.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsCacheValidatingResolver {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsCacheValidatingResolver"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "message_cache_size".to_owned(),
            serde_json::Value::String(self.message_cache_size.clone()),
        );
        o.insert(
            "resolver_cache_size".to_owned(),
            serde_json::Value::String(self.resolver_cache_size.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsDnssecKey {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsDnssecKey"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "algorithm".to_owned(),
            serde_json::Value::String(self.algorithm.clone()),
        );
        o.insert(
            "bit_width".to_owned(),
            serde_json::Value::String(self.bit_width.clone()),
        );
        o.insert(
            "rollover_period".to_owned(),
            serde_json::Value::String(self.rollover_period.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsDnssecZone {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsDnssecZone"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("keys".to_owned(), crate::canonical::vec_str(&self.keys));
        o.insert(
            "enable".to_owned(),
            serde_json::Value::String(self.enable.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsHpkeKey {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsHpkeKey"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "algorithm".to_owned(),
            serde_json::Value::String(self.algorithm.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsHpkeProfile {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsHpkeProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert("keys".to_owned(), crate::canonical::vec_str(&self.keys));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsNameserver {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsNameserver"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "tsig_key".to_owned(),
            serde_json::Value::String(self.tsig_key.clone()),
        );
        o.insert(
            "route_domain".to_owned(),
            serde_json::Value::String(self.route_domain.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsTsigKey {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsTsigKey"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "algorithm".to_owned(),
            serde_json::Value::String(self.algorithm.clone()),
        );
        o.insert(
            "secret".to_owned(),
            serde_json::Value::String(self.secret.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmDnsZone {
    fn canon_type(&self) -> &'static str {
        "BigipLtmDnsZone"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "dns_express_server".to_owned(),
            serde_json::Value::String(self.dns_express_server.clone()),
        );
        o.insert(
            "dns_express_allow_notify".to_owned(),
            crate::canonical::vec_str(&self.dns_express_allow_notify),
        );
        o.insert(
            "dns_express_enabled".to_owned(),
            serde_json::Value::String(self.dns_express_enabled.clone()),
        );
        o.insert(
            "response_policy".to_owned(),
            serde_json::Value::String(self.response_policy.clone()),
        );
        o.insert(
            "transfer_clients".to_owned(),
            crate::canonical::vec_str(&self.transfer_clients),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmEvictionPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipLtmEvictionPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "high_water_mark".to_owned(),
            serde_json::Value::String(self.high_water_mark.clone()),
        );
        o.insert(
            "low_water_mark".to_owned(),
            serde_json::Value::String(self.low_water_mark.clone()),
        );
        o.insert(
            "slow_flow_throttle".to_owned(),
            serde_json::Value::String(self.slow_flow_throttle.clone()),
        );
        o.insert(
            "slow_flow_monitoring".to_owned(),
            serde_json::Value::String(self.slow_flow_monitoring.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmIfile {
    fn canon_type(&self) -> &'static str {
        "BigipLtmIfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "file_name".to_owned(),
            serde_json::Value::String(self.file_name.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmMessageRoutingObject {
    fn canon_type(&self) -> &'static str {
        "BigipLtmMessageRoutingObject"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "kind".to_owned(),
            serde_json::Value::String(self.kind.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmNat {
    fn canon_type(&self) -> &'static str {
        "BigipLtmNat"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "translation_address".to_owned(),
            serde_json::Value::String(self.translation_address.clone()),
        );
        o.insert(
            "originating_address".to_owned(),
            serde_json::Value::String(self.originating_address.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert(
            "vlans_disabled".to_owned(),
            serde_json::json!(self.vlans_disabled),
        );
        o.insert(
            "vlans_enabled".to_owned(),
            serde_json::json!(self.vlans_enabled),
        );
        o.insert(
            "mirror".to_owned(),
            serde_json::Value::String(self.mirror.clone()),
        );
        o.insert(
            "arp".to_owned(),
            serde_json::Value::String(self.arp.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmPolicyStrategy {
    fn canon_type(&self) -> &'static str {
        "BigipLtmPolicyStrategy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "strategy".to_owned(),
            serde_json::Value::String(self.strategy.clone()),
        );
        o.insert(
            "operands".to_owned(),
            crate::canonical::vec_str(&self.operands),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmRateClass {
    fn canon_type(&self) -> &'static str {
        "BigipLtmRateClass"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "rate".to_owned(),
            serde_json::Value::String(self.rate.clone()),
        );
        o.insert(
            "ceiling".to_owned(),
            serde_json::Value::String(self.ceiling.clone()),
        );
        o.insert(
            "burst_size".to_owned(),
            serde_json::Value::String(self.burst_size.clone()),
        );
        o.insert(
            "direction".to_owned(),
            serde_json::Value::String(self.direction.clone()),
        );
        o.insert(
            "queue_management".to_owned(),
            serde_json::Value::String(self.queue_management.clone()),
        );
        o.insert(
            "parent".to_owned(),
            serde_json::Value::String(self.parent.clone()),
        );
        o.insert(
            "drop_policy".to_owned(),
            serde_json::Value::String(self.drop_policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmSnat {
    fn canon_type(&self) -> &'static str {
        "BigipLtmSnat"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "origins".to_owned(),
            crate::canonical::vec_str(&self.origins),
        );
        o.insert(
            "translation".to_owned(),
            serde_json::Value::String(self.translation.clone()),
        );
        o.insert(
            "snatpool".to_owned(),
            serde_json::Value::String(self.snatpool.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert(
            "vlans_disabled".to_owned(),
            serde_json::json!(self.vlans_disabled),
        );
        o.insert(
            "vlans_enabled".to_owned(),
            serde_json::json!(self.vlans_enabled),
        );
        o.insert("automap".to_owned(), serde_json::json!(self.automap));
        o.insert(
            "mirror".to_owned(),
            serde_json::Value::String(self.mirror.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmSnatTranslation {
    fn canon_type(&self) -> &'static str {
        "BigipLtmSnatTranslation"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "inherited_traffic_group".to_owned(),
            serde_json::Value::String(self.inherited_traffic_group.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "ip_idle_timeout".to_owned(),
            serde_json::Value::String(self.ip_idle_timeout.clone()),
        );
        o.insert(
            "tcp_idle_timeout".to_owned(),
            serde_json::Value::String(self.tcp_idle_timeout.clone()),
        );
        o.insert(
            "udp_idle_timeout".to_owned(),
            serde_json::Value::String(self.udp_idle_timeout.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmTrafficClass {
    fn canon_type(&self) -> &'static str {
        "BigipLtmTrafficClass"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "classification".to_owned(),
            serde_json::Value::String(self.classification.clone()),
        );
        o.insert(
            "match_method".to_owned(),
            serde_json::Value::String(self.match_method.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipLtmTrafficMatchingCriteria {
    fn canon_type(&self) -> &'static str {
        "BigipLtmTrafficMatchingCriteria"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "destination_address_list".to_owned(),
            serde_json::Value::String(self.destination_address_list.clone()),
        );
        o.insert(
            "destination_address_inline".to_owned(),
            serde_json::Value::String(self.destination_address_inline.clone()),
        );
        o.insert(
            "destination_port_list".to_owned(),
            serde_json::Value::String(self.destination_port_list.clone()),
        );
        o.insert(
            "destination_port_inline".to_owned(),
            serde_json::Value::String(self.destination_port_inline.clone()),
        );
        o.insert(
            "source_address_list".to_owned(),
            serde_json::Value::String(self.source_address_list.clone()),
        );
        o.insert(
            "source_address_inline".to_owned(),
            serde_json::Value::String(self.source_address_inline.clone()),
        );
        o.insert(
            "source_port_list".to_owned(),
            serde_json::Value::String(self.source_port_list.clone()),
        );
        o.insert(
            "source_port_inline".to_owned(),
            serde_json::Value::String(self.source_port_inline.clone()),
        );
        o.insert(
            "protocol".to_owned(),
            serde_json::Value::String(self.protocol.clone()),
        );
        o.insert(
            "route_domain".to_owned(),
            serde_json::Value::String(self.route_domain.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipMonitor {
    fn canon_type(&self) -> &'static str {
        "BigipMonitor"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "monitor_type".to_owned(),
            serde_json::Value::String(self.monitor_type.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "interval".to_owned(),
            serde_json::Value::String(self.interval.clone()),
        );
        o.insert(
            "timeout".to_owned(),
            serde_json::Value::String(self.timeout.clone()),
        );
        o.insert(
            "destination".to_owned(),
            serde_json::Value::String(self.destination.clone()),
        );
        o.insert(
            "send".to_owned(),
            serde_json::Value::String(self.send.clone()),
        );
        o.insert(
            "recv".to_owned(),
            serde_json::Value::String(self.recv.clone()),
        );
        o.insert(
            "recv_disable".to_owned(),
            serde_json::Value::String(self.recv_disable.clone()),
        );
        o.insert(
            "username".to_owned(),
            serde_json::Value::String(self.username.clone()),
        );
        o.insert(
            "password".to_owned(),
            serde_json::Value::String(self.password.clone()),
        );
        o.insert(
            "base".to_owned(),
            serde_json::Value::String(self.base.clone()),
        );
        o.insert(
            "filter".to_owned(),
            serde_json::Value::String(self.filter.clone()),
        );
        o.insert(
            "count".to_owned(),
            serde_json::Value::String(self.count.clone()),
        );
        o.insert(
            "database".to_owned(),
            serde_json::Value::String(self.database.clone()),
        );
        o.insert(
            "args".to_owned(),
            serde_json::Value::String(self.args.clone()),
        );
        o.insert(
            "run".to_owned(),
            serde_json::Value::String(self.run.clone()),
        );
        o.insert(
            "adaptive".to_owned(),
            serde_json::Value::String(self.adaptive.clone()),
        );
        o.insert(
            "adaptive_divergence_type".to_owned(),
            serde_json::Value::String(self.adaptive_divergence_type.clone()),
        );
        o.insert(
            "adaptive_divergence_value".to_owned(),
            serde_json::Value::String(self.adaptive_divergence_value.clone()),
        );
        o.insert(
            "adaptive_limit".to_owned(),
            serde_json::Value::String(self.adaptive_limit.clone()),
        );
        o.insert(
            "adaptive_sampling_timespan".to_owned(),
            serde_json::Value::String(self.adaptive_sampling_timespan.clone()),
        );
        o.insert(
            "transparent".to_owned(),
            serde_json::Value::String(self.transparent.clone()),
        );
        o.insert(
            "reverse".to_owned(),
            serde_json::Value::String(self.reverse.clone()),
        );
        o.insert(
            "manual_resume".to_owned(),
            serde_json::Value::String(self.manual_resume.clone()),
        );
        o.insert(
            "ignore_down_response".to_owned(),
            serde_json::Value::String(self.ignore_down_response.clone()),
        );
        o.insert(
            "ip_dscp".to_owned(),
            serde_json::Value::String(self.ip_dscp.clone()),
        );
        o.insert(
            "up_interval".to_owned(),
            serde_json::Value::String(self.up_interval.clone()),
        );
        o.insert(
            "time_until_up".to_owned(),
            serde_json::Value::String(self.time_until_up.clone()),
        );
        o.insert(
            "cipherlist".to_owned(),
            serde_json::Value::String(self.cipherlist.clone()),
        );
        o.insert(
            "cert".to_owned(),
            serde_json::Value::String(self.cert.clone()),
        );
        o.insert(
            "key".to_owned(),
            serde_json::Value::String(self.key.clone()),
        );
        o.insert(
            "compatibility".to_owned(),
            serde_json::Value::String(self.compatibility.clone()),
        );
        o.insert(
            "community".to_owned(),
            serde_json::Value::String(self.community.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert(
            "agent_type".to_owned(),
            serde_json::Value::String(self.agent_type.clone()),
        );
        o.insert(
            "cpu_coefficient".to_owned(),
            serde_json::Value::String(self.cpu_coefficient.clone()),
        );
        o.insert(
            "cpu_threshold".to_owned(),
            serde_json::Value::String(self.cpu_threshold.clone()),
        );
        o.insert(
            "disk_coefficient".to_owned(),
            serde_json::Value::String(self.disk_coefficient.clone()),
        );
        o.insert(
            "disk_threshold".to_owned(),
            serde_json::Value::String(self.disk_threshold.clone()),
        );
        o.insert(
            "memory_coefficient".to_owned(),
            serde_json::Value::String(self.memory_coefficient.clone()),
        );
        o.insert(
            "memory_threshold".to_owned(),
            serde_json::Value::String(self.memory_threshold.clone()),
        );
        o.insert(
            "headers".to_owned(),
            serde_json::Value::String(self.headers.clone()),
        );
        o.insert(
            "request".to_owned(),
            serde_json::Value::String(self.request.clone()),
        );
        o.insert(
            "response".to_owned(),
            serde_json::Value::String(self.response.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "alias_address".to_owned(),
            serde_json::Value::String(self.alias_address.clone()),
        );
        o.insert(
            "alias_service_port".to_owned(),
            serde_json::Value::String(self.alias_service_port.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNode {
    fn canon_type(&self) -> &'static str {
        "BigipNode"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "address".to_owned(),
            crate::canonical::opt_scalar(self.address.as_ref()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "rate_limit".to_owned(),
            serde_json::Value::String(self.rate_limit.clone()),
        );
        o.insert(
            "ratio".to_owned(),
            serde_json::Value::String(self.ratio.clone()),
        );
        o.insert(
            "fqdn".to_owned(),
            crate::canonical::opt_scalar(self.fqdn.as_ref()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPersistence {
    fn canon_type(&self) -> &'static str {
        "BigipPersistence"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "persistence_type".to_owned(),
            serde_json::Value::String(self.persistence_type.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "timeout".to_owned(),
            serde_json::Value::String(self.timeout.clone()),
        );
        o.insert(
            "match_across_pools".to_owned(),
            serde_json::Value::String(self.match_across_pools.clone()),
        );
        o.insert(
            "match_across_services".to_owned(),
            serde_json::Value::String(self.match_across_services.clone()),
        );
        o.insert(
            "match_across_virtuals".to_owned(),
            serde_json::Value::String(self.match_across_virtuals.clone()),
        );
        o.insert(
            "mirror".to_owned(),
            serde_json::Value::String(self.mirror.clone()),
        );
        o.insert(
            "override_connection_limit".to_owned(),
            serde_json::Value::String(self.override_connection_limit.clone()),
        );
        o.insert(
            "always_send".to_owned(),
            serde_json::Value::String(self.always_send.clone()),
        );
        o.insert(
            "cookie_name".to_owned(),
            serde_json::Value::String(self.cookie_name.clone()),
        );
        o.insert(
            "cookie_encryption".to_owned(),
            serde_json::Value::String(self.cookie_encryption.clone()),
        );
        o.insert(
            "cookie_encryption_passphrase".to_owned(),
            serde_json::Value::String(self.cookie_encryption_passphrase.clone()),
        );
        o.insert(
            "httponly".to_owned(),
            serde_json::Value::String(self.httponly.clone()),
        );
        o.insert(
            "secure".to_owned(),
            serde_json::Value::String(self.secure.clone()),
        );
        o.insert(
            "expiration".to_owned(),
            serde_json::Value::String(self.expiration.clone()),
        );
        o.insert(
            "method".to_owned(),
            serde_json::Value::String(self.method.clone()),
        );
        o.insert(
            "hash_length".to_owned(),
            serde_json::Value::String(self.hash_length.clone()),
        );
        o.insert(
            "hash_offset".to_owned(),
            serde_json::Value::String(self.hash_offset.clone()),
        );
        o.insert(
            "mcp_encryption_passphrase".to_owned(),
            serde_json::Value::String(self.mcp_encryption_passphrase.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "strategy".to_owned(),
            serde_json::Value::String(self.strategy.clone()),
        );
        o.insert(
            "requires".to_owned(),
            crate::canonical::vec_str(&self.requires),
        );
        o.insert(
            "controls".to_owned(),
            crate::canonical::vec_str(&self.controls),
        );
        o.insert(
            "rules".to_owned(),
            crate::canonical::vec_tagged(&self.rules),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "status".to_owned(),
            serde_json::Value::String(self.status.clone()),
        );
        o.insert(
            "last_modified".to_owned(),
            serde_json::Value::String(self.last_modified.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPolicyAction {
    fn canon_type(&self) -> &'static str {
        "BigipPolicyAction"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert("index".to_owned(), serde_json::json!(self.index));
        o.insert(
            "target".to_owned(),
            serde_json::Value::String(self.target.clone()),
        );
        o.insert(
            "verb".to_owned(),
            serde_json::Value::String(self.verb.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "location".to_owned(),
            serde_json::Value::String(self.location.clone()),
        );
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "value".to_owned(),
            serde_json::Value::String(self.value.clone()),
        );
        o.insert(
            "path".to_owned(),
            serde_json::Value::String(self.path.clone()),
        );
        o.insert(
            "query".to_owned(),
            serde_json::Value::String(self.query.clone()),
        );
        o.insert(
            "host".to_owned(),
            serde_json::Value::String(self.host.clone()),
        );
        o.insert(
            "event".to_owned(),
            serde_json::Value::String(self.event.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPolicyCondition {
    fn canon_type(&self) -> &'static str {
        "BigipPolicyCondition"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert("index".to_owned(), serde_json::json!(self.index));
        o.insert(
            "operand".to_owned(),
            serde_json::Value::String(self.operand.clone()),
        );
        o.insert(
            "selector".to_owned(),
            serde_json::Value::String(self.selector.clone()),
        );
        o.insert(
            "operator".to_owned(),
            serde_json::Value::String(self.operator.clone()),
        );
        o.insert("values".to_owned(), crate::canonical::vec_str(&self.values));
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert("negate".to_owned(), serde_json::json!(self.negate));
        o.insert(
            "case_insensitive".to_owned(),
            serde_json::json!(self.case_insensitive),
        );
        o.insert(
            "event".to_owned(),
            serde_json::Value::String(self.event.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPolicyRule {
    fn canon_type(&self) -> &'static str {
        "BigipPolicyRule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert("ordinal".to_owned(), serde_json::json!(self.ordinal));
        o.insert(
            "conditions".to_owned(),
            crate::canonical::vec_tagged(&self.conditions),
        );
        o.insert(
            "actions".to_owned(),
            crate::canonical::vec_tagged(&self.actions),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPool {
    fn canon_type(&self) -> &'static str {
        "BigipPool"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "module".to_owned(),
            serde_json::Value::String(self.module.clone()),
        );
        o.insert("members".to_owned(), crate::canonical::list(&self.members));
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "load_balancing_mode".to_owned(),
            serde_json::Value::String(self.load_balancing_mode.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "min_active_members".to_owned(),
            serde_json::Value::String(self.min_active_members.clone()),
        );
        o.insert(
            "min_up_members".to_owned(),
            serde_json::Value::String(self.min_up_members.clone()),
        );
        o.insert(
            "service_down_action".to_owned(),
            serde_json::Value::String(self.service_down_action.clone()),
        );
        o.insert(
            "slow_ramp_time".to_owned(),
            serde_json::Value::String(self.slow_ramp_time.clone()),
        );
        o.insert(
            "allow_snat".to_owned(),
            serde_json::Value::String(self.allow_snat.clone()),
        );
        o.insert(
            "allow_nat".to_owned(),
            serde_json::Value::String(self.allow_nat.clone()),
        );
        o.insert(
            "reselect_tries".to_owned(),
            serde_json::Value::String(self.reselect_tries.clone()),
        );
        o.insert(
            "queue_depth_limit".to_owned(),
            serde_json::Value::String(self.queue_depth_limit.clone()),
        );
        o.insert(
            "queue_time_limit".to_owned(),
            serde_json::Value::String(self.queue_time_limit.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "rate_limit".to_owned(),
            serde_json::Value::String(self.rate_limit.clone()),
        );
        o.insert(
            "ratio".to_owned(),
            serde_json::Value::String(self.ratio.clone()),
        );
        o.insert(
            "down_interval".to_owned(),
            serde_json::Value::String(self.down_interval.clone()),
        );
        o.insert(
            "interval".to_owned(),
            serde_json::Value::String(self.interval.clone()),
        );
        o.insert(
            "min_up_members_action".to_owned(),
            serde_json::Value::String(self.min_up_members_action.clone()),
        );
        o.insert(
            "min_up_members_checking".to_owned(),
            serde_json::Value::String(self.min_up_members_checking.clone()),
        );
        o.insert(
            "ip_tos_to_client".to_owned(),
            serde_json::Value::String(self.ip_tos_to_client.clone()),
        );
        o.insert(
            "ip_tos_to_server".to_owned(),
            serde_json::Value::String(self.ip_tos_to_server.clone()),
        );
        o.insert(
            "link_qos_to_client".to_owned(),
            serde_json::Value::String(self.link_qos_to_client.clone()),
        );
        o.insert(
            "link_qos_to_server".to_owned(),
            serde_json::Value::String(self.link_qos_to_server.clone()),
        );
        o.insert(
            "gateway_failsafe_device".to_owned(),
            serde_json::Value::String(self.gateway_failsafe_device.clone()),
        );
        o.insert(
            "ignore_persisted_weight".to_owned(),
            serde_json::Value::String(self.ignore_persisted_weight.clone()),
        );
        o.insert(
            "inherit_profile".to_owned(),
            serde_json::Value::String(self.inherit_profile.clone()),
        );
        o.insert(
            "queue_on_connection_limit".to_owned(),
            serde_json::Value::String(self.queue_on_connection_limit.clone()),
        );
        o.insert(
            "address_family".to_owned(),
            serde_json::Value::String(self.address_family.clone()),
        );
        o.insert(
            "autopopulate".to_owned(),
            serde_json::Value::String(self.autopopulate.clone()),
        );
        o.insert(
            "profiles".to_owned(),
            crate::canonical::vec_str(&self.profiles),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPoolMember {
    fn canon_type(&self) -> &'static str {
        "BigipPoolMember"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "address".to_owned(),
            crate::canonical::opt_scalar(self.address.as_ref()),
        );
        o.insert("port".to_owned(), serde_json::json!(self.port));
        o.insert(
            "monitor".to_owned(),
            serde_json::Value::String(self.monitor.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "ratio".to_owned(),
            serde_json::Value::String(self.ratio.clone()),
        );
        o.insert(
            "priority_group".to_owned(),
            serde_json::Value::String(self.priority_group.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "rate_limit".to_owned(),
            serde_json::Value::String(self.rate_limit.clone()),
        );
        o.insert(
            "field_offsets".to_owned(),
            crate::canonical::field_offsets(&self.field_offsets),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipProfile {
    fn canon_type(&self) -> &'static str {
        "BigipProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "profile_type".to_owned(),
            serde_json::json!({"e": self.profile_type.py_name()}),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "idle_timeout".to_owned(),
            serde_json::Value::String(self.idle_timeout.clone()),
        );
        o.insert(
            "insert_xforwarded_for".to_owned(),
            serde_json::Value::String(self.insert_xforwarded_for.clone()),
        );
        o.insert(
            "request_chunking".to_owned(),
            serde_json::Value::String(self.request_chunking.clone()),
        );
        o.insert(
            "response_chunking".to_owned(),
            serde_json::Value::String(self.response_chunking.clone()),
        );
        o.insert(
            "lws_max_columns".to_owned(),
            serde_json::Value::String(self.lws_max_columns.clone()),
        );
        o.insert(
            "lws_separator".to_owned(),
            serde_json::Value::String(self.lws_separator.clone()),
        );
        o.insert(
            "server_agent_name".to_owned(),
            serde_json::Value::String(self.server_agent_name.clone()),
        );
        o.insert(
            "via_request".to_owned(),
            serde_json::Value::String(self.via_request.clone()),
        );
        o.insert(
            "via_response".to_owned(),
            serde_json::Value::String(self.via_response.clone()),
        );
        o.insert(
            "ciphers".to_owned(),
            serde_json::Value::String(self.ciphers.clone()),
        );
        o.insert(
            "cipher_group".to_owned(),
            serde_json::Value::String(self.cipher_group.clone()),
        );
        o.insert(
            "cert".to_owned(),
            serde_json::Value::String(self.cert.clone()),
        );
        o.insert(
            "key".to_owned(),
            serde_json::Value::String(self.key.clone()),
        );
        o.insert(
            "chain".to_owned(),
            serde_json::Value::String(self.chain.clone()),
        );
        o.insert(
            "ca_file".to_owned(),
            serde_json::Value::String(self.ca_file.clone()),
        );
        o.insert(
            "crl_file".to_owned(),
            serde_json::Value::String(self.crl_file.clone()),
        );
        o.insert(
            "cert_extension_includes".to_owned(),
            serde_json::Value::String(self.cert_extension_includes.clone()),
        );
        o.insert(
            "options".to_owned(),
            serde_json::Value::String(self.options.clone()),
        );
        o.insert(
            "peer_cert_mode".to_owned(),
            serde_json::Value::String(self.peer_cert_mode.clone()),
        );
        o.insert(
            "sni_default".to_owned(),
            serde_json::Value::String(self.sni_default.clone()),
        );
        o.insert(
            "sni_require".to_owned(),
            serde_json::Value::String(self.sni_require.clone()),
        );
        o.insert(
            "server_name".to_owned(),
            serde_json::Value::String(self.server_name.clone()),
        );
        o.insert(
            "renegotiation".to_owned(),
            serde_json::Value::String(self.renegotiation.clone()),
        );
        o.insert(
            "secure_renegotiation".to_owned(),
            serde_json::Value::String(self.secure_renegotiation.clone()),
        );
        o.insert(
            "proxy_ca_cert".to_owned(),
            serde_json::Value::String(self.proxy_ca_cert.clone()),
        );
        o.insert(
            "proxy_ca_key".to_owned(),
            serde_json::Value::String(self.proxy_ca_key.clone()),
        );
        o.insert(
            "keep_alive_interval".to_owned(),
            serde_json::Value::String(self.keep_alive_interval.clone()),
        );
        o.insert(
            "ip_tos_to_client".to_owned(),
            serde_json::Value::String(self.ip_tos_to_client.clone()),
        );
        o.insert(
            "ip_tos_to_server".to_owned(),
            serde_json::Value::String(self.ip_tos_to_server.clone()),
        );
        o.insert(
            "link_qos_to_client".to_owned(),
            serde_json::Value::String(self.link_qos_to_client.clone()),
        );
        o.insert(
            "link_qos_to_server".to_owned(),
            serde_json::Value::String(self.link_qos_to_server.clone()),
        );
        o.insert(
            "nagle".to_owned(),
            serde_json::Value::String(self.nagle.clone()),
        );
        o.insert(
            "reset_on_timeout".to_owned(),
            serde_json::Value::String(self.reset_on_timeout.clone()),
        );
        o.insert(
            "send_buffer_size".to_owned(),
            serde_json::Value::String(self.send_buffer_size.clone()),
        );
        o.insert(
            "receive_window_size".to_owned(),
            serde_json::Value::String(self.receive_window_size.clone()),
        );
        o.insert(
            "proxy_buffer_low".to_owned(),
            serde_json::Value::String(self.proxy_buffer_low.clone()),
        );
        o.insert(
            "proxy_buffer_high".to_owned(),
            serde_json::Value::String(self.proxy_buffer_high.clone()),
        );
        o.insert(
            "pva_acceleration".to_owned(),
            serde_json::Value::String(self.pva_acceleration.clone()),
        );
        o.insert(
            "pva_dynamic_client_packets".to_owned(),
            serde_json::Value::String(self.pva_dynamic_client_packets.clone()),
        );
        o.insert(
            "pva_dynamic_server_packets".to_owned(),
            serde_json::Value::String(self.pva_dynamic_server_packets.clone()),
        );
        o.insert(
            "loose_close".to_owned(),
            serde_json::Value::String(self.loose_close.clone()),
        );
        o.insert(
            "loose_initialization".to_owned(),
            serde_json::Value::String(self.loose_initialization.clone()),
        );
        o.insert(
            "datagram_load_balancing".to_owned(),
            serde_json::Value::String(self.datagram_load_balancing.clone()),
        );
        o.insert(
            "allow_no_payload".to_owned(),
            serde_json::Value::String(self.allow_no_payload.clone()),
        );
        o.insert(
            "source_mask".to_owned(),
            serde_json::Value::String(self.source_mask.clone()),
        );
        o.insert(
            "idle_timeout_override".to_owned(),
            serde_json::Value::String(self.idle_timeout_override.clone()),
        );
        o.insert(
            "max_age".to_owned(),
            serde_json::Value::String(self.max_age.clone()),
        );
        o.insert(
            "max_reuse".to_owned(),
            serde_json::Value::String(self.max_reuse.clone()),
        );
        o.insert(
            "max_size".to_owned(),
            serde_json::Value::String(self.max_size.clone()),
        );
        o.insert(
            "source".to_owned(),
            serde_json::Value::String(self.source.clone()),
        );
        o.insert(
            "target".to_owned(),
            serde_json::Value::String(self.target.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "collected_stats_internal_logging".to_owned(),
            serde_json::Value::String(self.collected_stats_internal_logging.clone()),
        );
        o.insert(
            "collected_stats_external_logging".to_owned(),
            serde_json::Value::String(self.collected_stats_external_logging.clone()),
        );
        o.insert(
            "publisher".to_owned(),
            serde_json::Value::String(self.publisher.clone()),
        );
        o.insert(
            "maximum_bytes".to_owned(),
            serde_json::Value::String(self.maximum_bytes.clone()),
        );
        o.insert(
            "maximum_entries".to_owned(),
            serde_json::Value::String(self.maximum_entries.clone()),
        );
        o.insert(
            "maximum_non_json_bytes".to_owned(),
            serde_json::Value::String(self.maximum_non_json_bytes.clone()),
        );
        o.insert(
            "max_buffered_msg_bytes".to_owned(),
            serde_json::Value::String(self.max_buffered_msg_bytes.clone()),
        );
        o.insert(
            "max_field_name_size".to_owned(),
            serde_json::Value::String(self.max_field_name_size.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipRule {
    fn canon_type(&self) -> &'static str {
        "BigipRule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "source".to_owned(),
            serde_json::Value::String(self.source.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSnatPool {
    fn canon_type(&self) -> &'static str {
        "BigipSnatPool"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("members".to_owned(), crate::canonical::list(&self.members));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipVirtualAddress {
    fn canon_type(&self) -> &'static str {
        "BigipVirtualAddress"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "address".to_owned(),
            crate::canonical::opt_scalar(self.address.as_ref()),
        );
        o.insert(
            "mask".to_owned(),
            serde_json::Value::String(self.mask.clone()),
        );
        o.insert(
            "arp".to_owned(),
            serde_json::Value::String(self.arp.clone()),
        );
        o.insert(
            "icmp_echo".to_owned(),
            serde_json::Value::String(self.icmp_echo.clone()),
        );
        o.insert(
            "auto_delete".to_owned(),
            serde_json::Value::String(self.auto_delete.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "inherited_traffic_group".to_owned(),
            serde_json::Value::String(self.inherited_traffic_group.clone()),
        );
        o.insert(
            "route_advertisement".to_owned(),
            serde_json::Value::String(self.route_advertisement.clone()),
        );
        o.insert(
            "server_scope".to_owned(),
            serde_json::Value::String(self.server_scope.clone()),
        );
        o.insert(
            "spanning".to_owned(),
            serde_json::Value::String(self.spanning.clone()),
        );
        o.insert(
            "unit".to_owned(),
            serde_json::Value::String(self.unit.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "floating".to_owned(),
            serde_json::Value::String(self.floating.clone()),
        );
        o.insert(
            "traffic_group_restored".to_owned(),
            serde_json::Value::String(self.traffic_group_restored.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipVirtualServer {
    fn canon_type(&self) -> &'static str {
        "BigipVirtualServer"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "destination".to_owned(),
            crate::canonical::opt_scalar(self.destination.as_ref()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::list(&self.rules));
        o.insert(
            "profiles".to_owned(),
            crate::canonical::list(&self.profiles),
        );
        o.insert("persist".to_owned(), crate::canonical::list(&self.persist));
        o.insert(
            "policies".to_owned(),
            crate::canonical::list(&self.policies),
        );
        o.insert(
            "snatpool".to_owned(),
            serde_json::Value::String(self.snatpool.clone()),
        );
        o.insert(
            "source_address_translation".to_owned(),
            serde_json::Value::String(self.source_address_translation.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "mask".to_owned(),
            serde_json::Value::String(self.mask.clone()),
        );
        o.insert(
            "source".to_owned(),
            serde_json::Value::String(self.source.clone()),
        );
        o.insert(
            "ip_protocol".to_owned(),
            serde_json::Value::String(self.ip_protocol.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "rate_limit".to_owned(),
            serde_json::Value::String(self.rate_limit.clone()),
        );
        o.insert(
            "rate_limit_mode".to_owned(),
            serde_json::Value::String(self.rate_limit_mode.clone()),
        );
        o.insert(
            "rate_limit_dst_mask".to_owned(),
            serde_json::Value::String(self.rate_limit_dst_mask.clone()),
        );
        o.insert(
            "rate_limit_src_mask".to_owned(),
            serde_json::Value::String(self.rate_limit_src_mask.clone()),
        );
        o.insert(
            "auto_lasthop".to_owned(),
            serde_json::Value::String(self.auto_lasthop.clone()),
        );
        o.insert(
            "translate_address".to_owned(),
            serde_json::Value::String(self.translate_address.clone()),
        );
        o.insert(
            "translate_port".to_owned(),
            serde_json::Value::String(self.translate_port.clone()),
        );
        o.insert(
            "state".to_owned(),
            serde_json::Value::String(self.state.clone()),
        );
        o.insert(
            "address_status".to_owned(),
            serde_json::Value::String(self.address_status.clone()),
        );
        o.insert(
            "auto_discovery".to_owned(),
            serde_json::Value::String(self.auto_discovery.clone()),
        );
        o.insert(
            "cmp_enabled".to_owned(),
            serde_json::Value::String(self.cmp_enabled.clone()),
        );
        o.insert(
            "eviction_protected".to_owned(),
            serde_json::Value::String(self.eviction_protected.clone()),
        );
        o.insert("dhcp_relay".to_owned(), serde_json::json!(self.dhcp_relay));
        o.insert("internal".to_owned(), serde_json::json!(self.internal));
        o.insert("ip_forward".to_owned(), serde_json::json!(self.ip_forward));
        o.insert("l2_forward".to_owned(), serde_json::json!(self.l2_forward));
        o.insert("reject".to_owned(), serde_json::json!(self.reject));
        o.insert(
            "nat64".to_owned(),
            serde_json::Value::String(self.nat64.clone()),
        );
        o.insert(
            "gtm_score".to_owned(),
            serde_json::Value::String(self.gtm_score.clone()),
        );
        o.insert(
            "mirror".to_owned(),
            serde_json::Value::String(self.mirror.clone()),
        );
        o.insert(
            "service_down_immediate_action".to_owned(),
            serde_json::Value::String(self.service_down_immediate_action.clone()),
        );
        o.insert(
            "source_port".to_owned(),
            serde_json::Value::String(self.source_port.clone()),
        );
        o.insert(
            "serverssl_use_sni".to_owned(),
            serde_json::Value::String(self.serverssl_use_sni.clone()),
        );
        o.insert(
            "rate_class".to_owned(),
            serde_json::Value::String(self.rate_class.clone()),
        );
        o.insert(
            "per_flow_request_access_policy".to_owned(),
            serde_json::Value::String(self.per_flow_request_access_policy.clone()),
        );
        o.insert(
            "transparent_nexthop".to_owned(),
            serde_json::Value::String(self.transparent_nexthop.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::list(&self.vlans));
        o.insert(
            "vlans_disabled".to_owned(),
            serde_json::json!(self.vlans_disabled),
        );
        o.insert(
            "vlans_enabled".to_owned(),
            serde_json::json!(self.vlans_enabled),
        );
        o.insert(
            "fallback_persistence".to_owned(),
            serde_json::Value::String(self.fallback_persistence.clone()),
        );
        o.insert(
            "last_hop_pool".to_owned(),
            serde_json::Value::String(self.last_hop_pool.clone()),
        );
        o.insert(
            "fw_enforced_policy".to_owned(),
            serde_json::Value::String(self.fw_enforced_policy.clone()),
        );
        o.insert(
            "fw_staged_policy".to_owned(),
            serde_json::Value::String(self.fw_staged_policy.clone()),
        );
        o.insert(
            "flow_eviction_policy".to_owned(),
            serde_json::Value::String(self.flow_eviction_policy.clone()),
        );
        o.insert(
            "service_policy".to_owned(),
            serde_json::Value::String(self.service_policy.clone()),
        );
        o.insert(
            "auth_profiles".to_owned(),
            crate::canonical::vec_str(&self.auth_profiles),
        );
        o.insert(
            "traffic_classes".to_owned(),
            crate::canonical::vec_str(&self.traffic_classes),
        );
        o.insert(
            "clone_pools".to_owned(),
            crate::canonical::vec_str(&self.clone_pools),
        );
        o.insert(
            "pool_range".to_owned(),
            crate::canonical::opt_range(self.pool_range),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetDnsResolver {
    fn canon_type(&self) -> &'static str {
        "BigipNetDnsResolver"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "route_domain".to_owned(),
            serde_json::Value::String(self.route_domain.clone()),
        );
        o.insert(
            "forward_zones".to_owned(),
            crate::canonical::vec_str(&self.forward_zones),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "cache_size".to_owned(),
            serde_json::Value::String(self.cache_size.clone()),
        );
        o.insert(
            "randomize_query_name_case".to_owned(),
            serde_json::Value::String(self.randomize_query_name_case.clone()),
        );
        o.insert(
            "use_ipv4".to_owned(),
            serde_json::Value::String(self.use_ipv4.clone()),
        );
        o.insert(
            "use_ipv6".to_owned(),
            serde_json::Value::String(self.use_ipv6.clone()),
        );
        o.insert(
            "use_tcp".to_owned(),
            serde_json::Value::String(self.use_tcp.clone()),
        );
        o.insert(
            "use_udp".to_owned(),
            serde_json::Value::String(self.use_udp.clone()),
        );
        o.insert(
            "nameservers".to_owned(),
            crate::canonical::vec_str(&self.nameservers),
        );
        o.insert(
            "answer_default_zones".to_owned(),
            serde_json::Value::String(self.answer_default_zones.clone()),
        );
        o.insert(
            "prefetch".to_owned(),
            serde_json::Value::String(self.prefetch.clone()),
        );
        o.insert(
            "nameserver_min_rtt".to_owned(),
            serde_json::Value::String(self.nameserver_min_rtt.clone()),
        );
        o.insert(
            "nameserver_ttl".to_owned(),
            serde_json::Value::String(self.nameserver_ttl.clone()),
        );
        o.insert(
            "outbound_msg_retry".to_owned(),
            serde_json::Value::String(self.outbound_msg_retry.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetInterface {
    fn canon_type(&self) -> &'static str {
        "BigipNetInterface"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "media_fixed".to_owned(),
            serde_json::Value::String(self.media_fixed.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("enabled".to_owned(), serde_json::json!(self.enabled));
        o.insert("disabled".to_owned(), serde_json::json!(self.disabled));
        o.insert(
            "bundle".to_owned(),
            serde_json::Value::String(self.bundle.clone()),
        );
        o.insert(
            "bundle_speed".to_owned(),
            serde_json::Value::String(self.bundle_speed.clone()),
        );
        o.insert(
            "lldp_admin".to_owned(),
            serde_json::Value::String(self.lldp_admin.clone()),
        );
        o.insert(
            "mtu".to_owned(),
            serde_json::Value::String(self.mtu.clone()),
        );
        o.insert(
            "flow_control".to_owned(),
            serde_json::Value::String(self.flow_control.clone()),
        );
        o.insert(
            "mac_address".to_owned(),
            serde_json::Value::String(self.mac_address.clone()),
        );
        o.insert(
            "media_active".to_owned(),
            serde_json::Value::String(self.media_active.clone()),
        );
        o.insert(
            "media_max".to_owned(),
            serde_json::Value::String(self.media_max.clone()),
        );
        o.insert(
            "media_sfp".to_owned(),
            serde_json::Value::String(self.media_sfp.clone()),
        );
        o.insert(
            "port_fwd_mode".to_owned(),
            serde_json::Value::String(self.port_fwd_mode.clone()),
        );
        o.insert(
            "qinq_ethertype".to_owned(),
            serde_json::Value::String(self.qinq_ethertype.clone()),
        );
        o.insert(
            "stp".to_owned(),
            serde_json::Value::String(self.stp.clone()),
        );
        o.insert(
            "stp_edge_port".to_owned(),
            serde_json::Value::String(self.stp_edge_port.clone()),
        );
        o.insert(
            "stp_link_type".to_owned(),
            serde_json::Value::String(self.stp_link_type.clone()),
        );
        o.insert(
            "stp_auto_edge_port".to_owned(),
            serde_json::Value::String(self.stp_auto_edge_port.clone()),
        );
        o.insert(
            "stp_reset".to_owned(),
            serde_json::Value::String(self.stp_reset.clone()),
        );
        o.insert(
            "sflow_poll_interval".to_owned(),
            serde_json::Value::String(self.sflow_poll_interval.clone()),
        );
        o.insert(
            "sflow_poll_interval_global".to_owned(),
            serde_json::Value::String(self.sflow_poll_interval_global.clone()),
        );
        o.insert(
            "vendor".to_owned(),
            serde_json::Value::String(self.vendor.clone()),
        );
        o.insert(
            "vendor_oui".to_owned(),
            serde_json::Value::String(self.vendor_oui.clone()),
        );
        o.insert(
            "vendor_partnum".to_owned(),
            serde_json::Value::String(self.vendor_partnum.clone()),
        );
        o.insert(
            "vendor_revision".to_owned(),
            serde_json::Value::String(self.vendor_revision.clone()),
        );
        o.insert(
            "virtual_wire".to_owned(),
            serde_json::Value::String(self.virtual_wire.clone()),
        );
        o.insert(
            "transmitter_technology".to_owned(),
            serde_json::Value::String(self.transmitter_technology.clone()),
        );
        o.insert(
            "lacp_port_priority".to_owned(),
            serde_json::Value::String(self.lacp_port_priority.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetPortList {
    fn canon_type(&self) -> &'static str {
        "BigipNetPortList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("ports".to_owned(), crate::canonical::vec_str(&self.ports));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetRoute {
    fn canon_type(&self) -> &'static str {
        "BigipNetRoute"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "network".to_owned(),
            crate::canonical::opt_scalar(self.network.as_ref()),
        );
        o.insert(
            "is_default_route".to_owned(),
            serde_json::json!(self.is_default_route),
        );
        o.insert(
            "gw".to_owned(),
            crate::canonical::opt_scalar(self.gw.as_ref()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "mtu".to_owned(),
            serde_json::Value::String(self.mtu.clone()),
        );
        o.insert("blackhole".to_owned(), serde_json::json!(self.blackhole));
        o.insert(
            "interface".to_owned(),
            serde_json::Value::String(self.interface.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetRouteDomain {
    fn canon_type(&self) -> &'static str {
        "BigipNetRouteDomain"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("id".to_owned(), serde_json::json!(self.id));
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "parent".to_owned(),
            serde_json::Value::String(self.parent.clone()),
        );
        o.insert(
            "strict".to_owned(),
            serde_json::Value::String(self.strict.clone()),
        );
        o.insert(
            "fw_enforced_policy".to_owned(),
            serde_json::Value::String(self.fw_enforced_policy.clone()),
        );
        o.insert(
            "fw_staged_policy".to_owned(),
            serde_json::Value::String(self.fw_staged_policy.clone()),
        );
        o.insert(
            "bwc_policy".to_owned(),
            serde_json::Value::String(self.bwc_policy.clone()),
        );
        o.insert(
            "connection_limit".to_owned(),
            serde_json::Value::String(self.connection_limit.clone()),
        );
        o.insert(
            "flow_eviction_policy".to_owned(),
            serde_json::Value::String(self.flow_eviction_policy.clone()),
        );
        o.insert(
            "routing_protocol".to_owned(),
            crate::canonical::vec_str(&self.routing_protocol),
        );
        o.insert(
            "security_nat_policy".to_owned(),
            serde_json::Value::String(self.security_nat_policy.clone()),
        );
        o.insert(
            "service_policy".to_owned(),
            serde_json::Value::String(self.service_policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetSelf {
    fn canon_type(&self) -> &'static str {
        "BigipNetSelf"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "address".to_owned(),
            crate::canonical::opt_scalar(self.address.as_ref()),
        );
        o.insert(
            "vlan".to_owned(),
            serde_json::Value::String(self.vlan.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "allow_service".to_owned(),
            crate::canonical::vec_str(&self.allow_service),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "floating".to_owned(),
            serde_json::Value::String(self.floating.clone()),
        );
        o.insert(
            "unit".to_owned(),
            serde_json::Value::String(self.unit.clone()),
        );
        o.insert(
            "service_policy".to_owned(),
            serde_json::Value::String(self.service_policy.clone()),
        );
        o.insert(
            "fw_enforced_policy".to_owned(),
            serde_json::Value::String(self.fw_enforced_policy.clone()),
        );
        o.insert(
            "fw_staged_policy".to_owned(),
            serde_json::Value::String(self.fw_staged_policy.clone()),
        );
        o.insert(
            "inherited_traffic_group".to_owned(),
            serde_json::Value::String(self.inherited_traffic_group.clone()),
        );
        o.insert(
            "address_source".to_owned(),
            serde_json::Value::String(self.address_source.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetStp {
    fn canon_type(&self) -> &'static str {
        "BigipNetStp"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "interfaces".to_owned(),
            crate::canonical::vec_str(&self.interfaces),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "priority".to_owned(),
            serde_json::Value::String(self.priority.clone()),
        );
        o.insert(
            "external_path_cost".to_owned(),
            serde_json::Value::String(self.external_path_cost.clone()),
        );
        o.insert(
            "internal_path_cost".to_owned(),
            serde_json::Value::String(self.internal_path_cost.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetTunnel {
    fn canon_type(&self) -> &'static str {
        "BigipNetTunnel"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "profile".to_owned(),
            serde_json::Value::String(self.profile.clone()),
        );
        o.insert(
            "local_address".to_owned(),
            serde_json::Value::String(self.local_address.clone()),
        );
        o.insert(
            "remote_address".to_owned(),
            serde_json::Value::String(self.remote_address.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "mtu".to_owned(),
            serde_json::Value::String(self.mtu.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "idle_timeout".to_owned(),
            serde_json::Value::String(self.idle_timeout.clone()),
        );
        o.insert(
            "auto_lasthop".to_owned(),
            serde_json::Value::String(self.auto_lasthop.clone()),
        );
        o.insert(
            "secondary_address".to_owned(),
            serde_json::Value::String(self.secondary_address.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "transparent".to_owned(),
            serde_json::Value::String(self.transparent.clone()),
        );
        o.insert(
            "key".to_owned(),
            serde_json::Value::String(self.key.clone()),
        );
        o.insert(
            "use_pmtu".to_owned(),
            serde_json::Value::String(self.use_pmtu.clone()),
        );
        o.insert(
            "tos".to_owned(),
            serde_json::Value::String(self.tos.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipNetVlan {
    fn canon_type(&self) -> &'static str {
        "BigipNetVlan"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("tag".to_owned(), serde_json::json!(self.tag));
        o.insert(
            "interfaces".to_owned(),
            crate::canonical::vec_str(&self.interfaces),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "mtu".to_owned(),
            serde_json::Value::String(self.mtu.clone()),
        );
        o.insert(
            "cmp_hash".to_owned(),
            serde_json::Value::String(self.cmp_hash.clone()),
        );
        o.insert(
            "failsafe".to_owned(),
            serde_json::Value::String(self.failsafe.clone()),
        );
        o.insert(
            "failsafe_action".to_owned(),
            serde_json::Value::String(self.failsafe_action.clone()),
        );
        o.insert(
            "failsafe_timeout".to_owned(),
            serde_json::Value::String(self.failsafe_timeout.clone()),
        );
        o.insert(
            "fwd_mode".to_owned(),
            serde_json::Value::String(self.fwd_mode.clone()),
        );
        o.insert(
            "hardware_syncookie".to_owned(),
            serde_json::Value::String(self.hardware_syncookie.clone()),
        );
        o.insert(
            "learning".to_owned(),
            serde_json::Value::String(self.learning.clone()),
        );
        o.insert(
            "tag_mode".to_owned(),
            serde_json::Value::String(self.tag_mode.clone()),
        );
        o.insert(
            "virtual_wire".to_owned(),
            serde_json::Value::String(self.virtual_wire.clone()),
        );
        o.insert(
            "auto_lasthop".to_owned(),
            serde_json::Value::String(self.auto_lasthop.clone()),
        );
        o.insert(
            "source_check".to_owned(),
            serde_json::Value::String(self.source_check.clone()),
        );
        o.insert(
            "source_checking".to_owned(),
            serde_json::Value::String(self.source_checking.clone()),
        );
        o.insert(
            "syn_flood_rate_limit".to_owned(),
            serde_json::Value::String(self.syn_flood_rate_limit.clone()),
        );
        o.insert(
            "syncache_threshold".to_owned(),
            serde_json::Value::String(self.syncache_threshold.clone()),
        );
        o.insert(
            "service_policy".to_owned(),
            serde_json::Value::String(self.service_policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemForwardingEndpoint {
    fn canon_type(&self) -> &'static str {
        "BigipPemForwardingEndpoint"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "snat_pool".to_owned(),
            serde_json::Value::String(self.snat_pool.clone()),
        );
        o.insert(
            "source_ip".to_owned(),
            serde_json::Value::String(self.source_ip.clone()),
        );
        o.insert(
            "destination_ip".to_owned(),
            serde_json::Value::String(self.destination_ip.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "persistence".to_owned(),
            serde_json::Value::String(self.persistence.clone()),
        );
        o.insert(
            "translate_address".to_owned(),
            serde_json::Value::String(self.translate_address.clone()),
        );
        o.insert(
            "translate_service".to_owned(),
            serde_json::Value::String(self.translate_service.clone()),
        );
        o.insert(
            "fallback".to_owned(),
            serde_json::Value::String(self.fallback.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemInterceptionEndpoint {
    fn canon_type(&self) -> &'static str {
        "BigipPemInterceptionEndpoint"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "pool".to_owned(),
            serde_json::Value::String(self.pool.clone()),
        );
        o.insert(
            "persistence".to_owned(),
            serde_json::Value::String(self.persistence.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemListener {
    fn canon_type(&self) -> &'static str {
        "BigipPemListener"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "profile_spm".to_owned(),
            serde_json::Value::String(self.profile_spm.clone()),
        );
        o.insert(
            "profile_subscriber_mgmt".to_owned(),
            serde_json::Value::String(self.profile_subscriber_mgmt.clone()),
        );
        o.insert(
            "virtual_servers".to_owned(),
            crate::canonical::vec_str(&self.virtual_servers),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipPemPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemProfile {
    fn canon_type(&self) -> &'static str {
        "BigipPemProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "profile_type".to_owned(),
            serde_json::Value::String(self.profile_type.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemRatingGroup {
    fn canon_type(&self) -> &'static str {
        "BigipPemRatingGroup"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "rating_group_id".to_owned(),
            serde_json::Value::String(self.rating_group_id.clone()),
        );
        o.insert(
            "default_quota".to_owned(),
            serde_json::Value::String(self.default_quota.clone()),
        );
        o.insert(
            "default_quota_holding_time".to_owned(),
            serde_json::Value::String(self.default_quota_holding_time.clone()),
        );
        o.insert(
            "default_validity_time".to_owned(),
            serde_json::Value::String(self.default_validity_time.clone()),
        );
        o.insert(
            "default_threshold".to_owned(),
            serde_json::Value::String(self.default_threshold.clone()),
        );
        o.insert(
            "total_octets".to_owned(),
            serde_json::Value::String(self.total_octets.clone()),
        );
        o.insert(
            "input_octets".to_owned(),
            serde_json::Value::String(self.input_octets.clone()),
        );
        o.insert(
            "output_octets".to_owned(),
            serde_json::Value::String(self.output_octets.clone()),
        );
        o.insert(
            "time".to_owned(),
            serde_json::Value::String(self.time.clone()),
        );
        o.insert(
            "consumption_time".to_owned(),
            serde_json::Value::String(self.consumption_time.clone()),
        );
        o.insert(
            "usage_time".to_owned(),
            serde_json::Value::String(self.usage_time.clone()),
        );
        o.insert(
            "volume".to_owned(),
            serde_json::Value::String(self.volume.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemRule {
    fn canon_type(&self) -> &'static str {
        "BigipPemRule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "source".to_owned(),
            serde_json::Value::String(self.source.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipPemServiceChainEndpoint {
    fn canon_type(&self) -> &'static str {
        "BigipPemServiceChainEndpoint"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "service_endpoints".to_owned(),
            crate::canonical::vec_str(&self.service_endpoints),
        );
        o.insert(
            "steering_policy".to_owned(),
            serde_json::Value::String(self.steering_policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityBotDefenseProfile {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityBotDefenseProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "app_service".to_owned(),
            serde_json::Value::String(self.app_service.clone()),
        );
        o.insert(
            "template".to_owned(),
            serde_json::Value::String(self.template.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityDeviceIdAttribute {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityDeviceIdAttribute"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "id_".to_owned(),
            serde_json::Value::String(self.id_.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityDosProfile {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityDosProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "app_service".to_owned(),
            serde_json::Value::String(self.app_service.clone()),
        );
        o.insert(
            "threshold_sensitivity".to_owned(),
            serde_json::Value::String(self.threshold_sensitivity.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallAddressList {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallAddressList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "addresses".to_owned(),
            crate::canonical::vec_str(&self.addresses),
        );
        o.insert(
            "address_lists".to_owned(),
            crate::canonical::vec_str(&self.address_lists),
        );
        o.insert("fqdns".to_owned(), crate::canonical::vec_str(&self.fqdns));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallConfigChangeLog {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallConfigChangeLog"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "log_publisher".to_owned(),
            serde_json::Value::String(self.log_publisher.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallConfigEntityId {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallConfigEntityId"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "entity_id".to_owned(),
            serde_json::Value::String(self.entity_id.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallGlobalFqdnPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallGlobalFqdnPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "context".to_owned(),
            serde_json::Value::String(self.context.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallGlobalRules {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallGlobalRules"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert(
            "enforced_policy".to_owned(),
            serde_json::Value::String(self.enforced_policy.clone()),
        );
        o.insert(
            "staged_policy".to_owned(),
            serde_json::Value::String(self.staged_policy.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallManagementIpRules {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallManagementIpRules"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallOnDemandCompilation {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallOnDemandCompilation"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallOnDemandRuleDeploy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallOnDemandRuleDeploy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert(
            "rule_lists".to_owned(),
            crate::canonical::vec_str(&self.rule_lists),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallPortList {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallPortList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("ports".to_owned(), crate::canonical::vec_str(&self.ports));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallPortMisusePolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallPortMisusePolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "default_log".to_owned(),
            serde_json::Value::String(self.default_log.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallRuleList {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallRuleList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert(
            "rule_objects".to_owned(),
            crate::canonical::vec_tagged(&self.rule_objects),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallSchedule {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallSchedule"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "daily_hour_end".to_owned(),
            serde_json::Value::String(self.daily_hour_end.clone()),
        );
        o.insert(
            "daily_hour_start".to_owned(),
            serde_json::Value::String(self.daily_hour_start.clone()),
        );
        o.insert(
            "days_of_week".to_owned(),
            crate::canonical::vec_str(&self.days_of_week),
        );
        o.insert(
            "date_valid_end".to_owned(),
            serde_json::Value::String(self.date_valid_end.clone()),
        );
        o.insert(
            "date_valid_start".to_owned(),
            serde_json::Value::String(self.date_valid_start.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallUserDomain {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallUserDomain"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "domain".to_owned(),
            serde_json::Value::String(self.domain.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallUserList {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallUserList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("users".to_owned(), crate::canonical::vec_str(&self.users));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityFirewallUuidDefaultAutogenerate {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityFirewallUuidDefaultAutogenerate"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "auto_generate_uuid".to_owned(),
            serde_json::Value::String(self.auto_generate_uuid.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityHttpProfile {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityHttpProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityIpIntelligenceFeedList {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityIpIntelligenceFeedList"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("feeds".to_owned(), crate::canonical::vec_str(&self.feeds));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityIpIntelligenceGlobalPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityIpIntelligenceGlobalPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "log_blacklist_category".to_owned(),
            serde_json::Value::String(self.log_blacklist_category.clone()),
        );
        o.insert(
            "log_publisher".to_owned(),
            serde_json::Value::String(self.log_publisher.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityIpIntelligencePolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityIpIntelligencePolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "default_action".to_owned(),
            serde_json::Value::String(self.default_action.clone()),
        );
        o.insert(
            "default_log_blacklist_hit_only".to_owned(),
            serde_json::Value::String(self.default_log_blacklist_hit_only.clone()),
        );
        o.insert(
            "default_log_blacklist_category".to_owned(),
            serde_json::Value::String(self.default_log_blacklist_category.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityLogProfile {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityLogProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "application_data".to_owned(),
            serde_json::Value::String(self.application_data.clone()),
        );
        o.insert(
            "network_data".to_owned(),
            serde_json::Value::String(self.network_data.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityNatDestinationTranslation {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityNatDestinationTranslation"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "addresses".to_owned(),
            crate::canonical::vec_str(&self.addresses),
        );
        o.insert("ports".to_owned(), crate::canonical::vec_str(&self.ports));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityNatPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityNatPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert(
            "rule_lists".to_owned(),
            crate::canonical::vec_str(&self.rule_lists),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityNatSourceTranslation {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityNatSourceTranslation"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "addresses".to_owned(),
            crate::canonical::vec_str(&self.addresses),
        );
        o.insert("ports".to_owned(), crate::canonical::vec_str(&self.ports));
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "egress_interfaces_disabled".to_owned(),
            serde_json::json!(self.egress_interfaces_disabled),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityPacketFilterDefaultRules {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityPacketFilterDefaultRules"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "action".to_owned(),
            serde_json::Value::String(self.action.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityPacketFilterPolicy {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityPacketFilterPolicy"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("rules".to_owned(), crate::canonical::vec_str(&self.rules));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityProtectedZone {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityProtectedZone"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "enabled".to_owned(),
            serde_json::Value::String(self.enabled.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityProtocolInspectionComplianceMap {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityProtocolInspectionComplianceMap"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "insp_id".to_owned(),
            serde_json::Value::String(self.insp_id.clone()),
        );
        o.insert(
            "key_type".to_owned(),
            serde_json::Value::String(self.key_type.clone()),
        );
        o.insert(
            "value_type".to_owned(),
            serde_json::Value::String(self.value_type.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityProtocolInspectionComplianceObject {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityProtocolInspectionComplianceObject"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "insp_id".to_owned(),
            serde_json::Value::String(self.insp_id.clone()),
        );
        o.insert(
            "type_".to_owned(),
            serde_json::Value::String(self.type_.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecuritySshProfile {
    fn canon_type(&self) -> &'static str {
        "BigipSecuritySshProfile"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "defaults_from".to_owned(),
            serde_json::Value::String(self.defaults_from.clone()),
        );
        o.insert(
            "timeout".to_owned(),
            serde_json::Value::String(self.timeout.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSecurityZone {
    fn canon_type(&self) -> &'static str {
        "BigipSecurityZone"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("vlans".to_owned(), crate::canonical::vec_str(&self.vlans));
        o.insert(
            "tunnels".to_owned(),
            crate::canonical::vec_str(&self.tunnels),
        );
        o.insert(
            "interfaces".to_owned(),
            crate::canonical::vec_str(&self.interfaces),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysDns {
    fn canon_type(&self) -> &'static str {
        "BigipSysDns"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "name_servers".to_owned(),
            crate::canonical::vec_str(&self.name_servers),
        );
        o.insert("search".to_owned(), crate::canonical::vec_str(&self.search));
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysFileSslCert {
    fn canon_type(&self) -> &'static str {
        "BigipSysFileSslCert"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "source_path".to_owned(),
            serde_json::Value::String(self.source_path.clone()),
        );
        o.insert(
            "cache_path".to_owned(),
            serde_json::Value::String(self.cache_path.clone()),
        );
        o.insert(
            "revision".to_owned(),
            serde_json::Value::String(self.revision.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "issuer".to_owned(),
            serde_json::Value::String(self.issuer.clone()),
        );
        o.insert(
            "subject".to_owned(),
            serde_json::Value::String(self.subject.clone()),
        );
        o.insert(
            "expiration_string".to_owned(),
            serde_json::Value::String(self.expiration_string.clone()),
        );
        o.insert(
            "expiration_date".to_owned(),
            serde_json::Value::String(self.expiration_date.clone()),
        );
        o.insert(
            "fingerprint".to_owned(),
            serde_json::Value::String(self.fingerprint.clone()),
        );
        o.insert(
            "key_size".to_owned(),
            serde_json::Value::String(self.key_size.clone()),
        );
        o.insert(
            "key_type".to_owned(),
            serde_json::Value::String(self.key_type.clone()),
        );
        o.insert(
            "is_bundle".to_owned(),
            serde_json::Value::String(self.is_bundle.clone()),
        );
        o.insert(
            "certificate_key_size".to_owned(),
            serde_json::Value::String(self.certificate_key_size.clone()),
        );
        o.insert(
            "issuer_cert".to_owned(),
            serde_json::Value::String(self.issuer_cert.clone()),
        );
        o.insert(
            "serial_number".to_owned(),
            serde_json::Value::String(self.serial_number.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert(
            "subject_alternative_name".to_owned(),
            serde_json::Value::String(self.subject_alternative_name.clone()),
        );
        o.insert(
            "bundle_certificates".to_owned(),
            crate::canonical::vec_str(&self.bundle_certificates),
        );
        o.insert(
            "cert_validation_options".to_owned(),
            crate::canonical::vec_str(&self.cert_validation_options),
        );
        o.insert(
            "cert_validators".to_owned(),
            crate::canonical::vec_str(&self.cert_validators),
        );
        o.insert(
            "checksum".to_owned(),
            serde_json::Value::String(self.checksum.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "size".to_owned(),
            serde_json::Value::String(self.size.clone()),
        );
        o.insert(
            "create_time".to_owned(),
            serde_json::Value::String(self.create_time.clone()),
        );
        o.insert(
            "created_by".to_owned(),
            serde_json::Value::String(self.created_by.clone()),
        );
        o.insert(
            "last_update_time".to_owned(),
            serde_json::Value::String(self.last_update_time.clone()),
        );
        o.insert(
            "updated_by".to_owned(),
            serde_json::Value::String(self.updated_by.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysFileSslKey {
    fn canon_type(&self) -> &'static str {
        "BigipSysFileSslKey"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "source_path".to_owned(),
            serde_json::Value::String(self.source_path.clone()),
        );
        o.insert(
            "cache_path".to_owned(),
            serde_json::Value::String(self.cache_path.clone()),
        );
        o.insert(
            "revision".to_owned(),
            serde_json::Value::String(self.revision.clone()),
        );
        o.insert(
            "passphrase".to_owned(),
            serde_json::Value::String(self.passphrase.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "key_size".to_owned(),
            serde_json::Value::String(self.key_size.clone()),
        );
        o.insert(
            "key_type".to_owned(),
            serde_json::Value::String(self.key_type.clone()),
        );
        o.insert(
            "security_type".to_owned(),
            serde_json::Value::String(self.security_type.clone()),
        );
        o.insert(
            "checksum".to_owned(),
            serde_json::Value::String(self.checksum.clone()),
        );
        o.insert(
            "mode".to_owned(),
            serde_json::Value::String(self.mode.clone()),
        );
        o.insert(
            "size".to_owned(),
            serde_json::Value::String(self.size.clone()),
        );
        o.insert(
            "create_time".to_owned(),
            serde_json::Value::String(self.create_time.clone()),
        );
        o.insert(
            "created_by".to_owned(),
            serde_json::Value::String(self.created_by.clone()),
        );
        o.insert(
            "last_update_time".to_owned(),
            serde_json::Value::String(self.last_update_time.clone()),
        );
        o.insert(
            "updated_by".to_owned(),
            serde_json::Value::String(self.updated_by.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysFolder {
    fn canon_type(&self) -> &'static str {
        "BigipSysFolder"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "device_group".to_owned(),
            serde_json::Value::String(self.device_group.clone()),
        );
        o.insert(
            "traffic_group".to_owned(),
            serde_json::Value::String(self.traffic_group.clone()),
        );
        o.insert(
            "hidden".to_owned(),
            serde_json::Value::String(self.hidden.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert(
            "inherited_device_group".to_owned(),
            serde_json::Value::String(self.inherited_device_group.clone()),
        );
        o.insert(
            "inherited_traffic_group".to_owned(),
            serde_json::Value::String(self.inherited_traffic_group.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysGlobalSettings {
    fn canon_type(&self) -> &'static str {
        "BigipSysGlobalSettings"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "hostname".to_owned(),
            serde_json::Value::String(self.hostname.clone()),
        );
        o.insert(
            "gui_setup".to_owned(),
            serde_json::Value::String(self.gui_setup.clone()),
        );
        o.insert(
            "mgmt_dhcp".to_owned(),
            serde_json::Value::String(self.mgmt_dhcp.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysManagementRoute {
    fn canon_type(&self) -> &'static str {
        "BigipSysManagementRoute"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "gateway".to_owned(),
            serde_json::Value::String(self.gateway.clone()),
        );
        o.insert(
            "network".to_owned(),
            serde_json::Value::String(self.network.clone()),
        );
        o.insert(
            "mtu".to_owned(),
            serde_json::Value::String(self.mtu.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysNtp {
    fn canon_type(&self) -> &'static str {
        "BigipSysNtp"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "servers".to_owned(),
            crate::canonical::vec_str(&self.servers),
        );
        o.insert(
            "timezone".to_owned(),
            serde_json::Value::String(self.timezone.clone()),
        );
        o.insert(
            "restrict".to_owned(),
            crate::canonical::vec_tagged(&self.restrict),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysNtpRestrict {
    fn canon_type(&self) -> &'static str {
        "BigipSysNtpRestrict"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "address".to_owned(),
            serde_json::Value::String(self.address.clone()),
        );
        o.insert(
            "mask".to_owned(),
            serde_json::Value::String(self.mask.clone()),
        );
        o.insert(
            "default_entry".to_owned(),
            serde_json::Value::String(self.default_entry.clone()),
        );
        o.insert("flags".to_owned(), crate::canonical::vec_str(&self.flags));
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysProvision {
    fn canon_type(&self) -> &'static str {
        "BigipSysProvision"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "level".to_owned(),
            serde_json::Value::String(self.level.clone()),
        );
        o.insert(
            "cpu_ratio".to_owned(),
            serde_json::Value::String(self.cpu_ratio.clone()),
        );
        o.insert(
            "memory_ratio".to_owned(),
            serde_json::Value::String(self.memory_ratio.clone()),
        );
        o.insert(
            "disk_ratio".to_owned(),
            serde_json::Value::String(self.disk_ratio.clone()),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysSnmp {
    fn canon_type(&self) -> &'static str {
        "BigipSysSnmp"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "full_path".to_owned(),
            serde_json::Value::String(self.full_path.clone()),
        );
        o.insert(
            "agent_addresses".to_owned(),
            crate::canonical::vec_str(&self.agent_addresses),
        );
        o.insert(
            "communities".to_owned(),
            crate::canonical::vec_str(&self.communities),
        );
        o.insert(
            "sys_contact".to_owned(),
            serde_json::Value::String(self.sys_contact.clone()),
        );
        o.insert(
            "sys_location".to_owned(),
            serde_json::Value::String(self.sys_location.clone()),
        );
        o.insert(
            "sys_services".to_owned(),
            serde_json::Value::String(self.sys_services.clone()),
        );
        o.insert(
            "trap_community".to_owned(),
            serde_json::Value::String(self.trap_community.clone()),
        );
        o.insert(
            "users".to_owned(),
            crate::canonical::vec_tagged(&self.users),
        );
        o.insert(
            "traps".to_owned(),
            crate::canonical::vec_tagged(&self.traps),
        );
        o.insert(
            "process_monitors".to_owned(),
            crate::canonical::vec_tagged(&self.process_monitors),
        );
        o.insert(
            "disk_monitors".to_owned(),
            crate::canonical::vec_tagged(&self.disk_monitors),
        );
        o.insert("range".to_owned(), crate::canonical::opt_range(self.range));
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysSnmpDiskMonitor {
    fn canon_type(&self) -> &'static str {
        "BigipSysSnmpDiskMonitor"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "partition".to_owned(),
            serde_json::Value::String(self.partition.clone()),
        );
        o.insert(
            "min_space".to_owned(),
            serde_json::Value::String(self.min_space.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysSnmpProcessMonitor {
    fn canon_type(&self) -> &'static str {
        "BigipSysSnmpProcessMonitor"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "process".to_owned(),
            serde_json::Value::String(self.process.clone()),
        );
        o.insert(
            "max_processes".to_owned(),
            serde_json::Value::String(self.max_processes.clone()),
        );
        o.insert(
            "min_processes".to_owned(),
            serde_json::Value::String(self.min_processes.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysSnmpTrap {
    fn canon_type(&self) -> &'static str {
        "BigipSysSnmpTrap"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "host".to_owned(),
            serde_json::Value::String(self.host.clone()),
        );
        o.insert(
            "port".to_owned(),
            serde_json::Value::String(self.port.clone()),
        );
        o.insert(
            "version".to_owned(),
            serde_json::Value::String(self.version.clone()),
        );
        o.insert(
            "community".to_owned(),
            serde_json::Value::String(self.community.clone()),
        );
        o.insert(
            "security_name".to_owned(),
            serde_json::Value::String(self.security_name.clone()),
        );
        o.insert(
            "security_level".to_owned(),
            serde_json::Value::String(self.security_level.clone()),
        );
        o.insert(
            "auth_protocol".to_owned(),
            serde_json::Value::String(self.auth_protocol.clone()),
        );
        o.insert(
            "privacy_protocol".to_owned(),
            serde_json::Value::String(self.privacy_protocol.clone()),
        );
        o.insert(
            "network".to_owned(),
            serde_json::Value::String(self.network.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        serde_json::Value::Object(o)
    }
}

impl crate::canonical::Canon for BigipSysSnmpUser {
    fn canon_type(&self) -> &'static str {
        "BigipSysSnmpUser"
    }
    fn canon_fields(&self) -> serde_json::Value {
        let mut o = serde_json::Map::new();
        o.insert(
            "name".to_owned(),
            serde_json::Value::String(self.name.clone()),
        );
        o.insert(
            "username".to_owned(),
            serde_json::Value::String(self.username.clone()),
        );
        o.insert(
            "security_level".to_owned(),
            serde_json::Value::String(self.security_level.clone()),
        );
        o.insert(
            "auth_protocol".to_owned(),
            serde_json::Value::String(self.auth_protocol.clone()),
        );
        o.insert(
            "privacy_protocol".to_owned(),
            serde_json::Value::String(self.privacy_protocol.clone()),
        );
        o.insert(
            "oid_subset".to_owned(),
            serde_json::Value::String(self.oid_subset.clone()),
        );
        o.insert(
            "description".to_owned(),
            serde_json::Value::String(self.description.clone()),
        );
        serde_json::Value::Object(o)
    }
}
