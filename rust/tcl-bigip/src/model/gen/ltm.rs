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
//! Generated BIG-IP `ltm` model structs.

// Generated BIG-IP config records are flat data structs of
// independent, orthogonal boolean attributes (mirroring the tmsh
// object schema) — not state machines, so struct_excessive_bools is
// a false positive here and is allowed deliberately.
#![allow(clippy::struct_excessive_bools)]
#![allow(unused_imports)]

use super::*;

/// `BigipDataGroup`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipDataGroup {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `kind`
    pub kind: crate::model::DataGroupType,
    /// `value_type`
    pub value_type: String,
    /// `records`
    pub records: Vec<String>,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmAuthObject`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmAuthObject {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `kind`
    pub kind: String,
    /// `description`
    pub description: String,
    /// `defaults_from`
    pub defaults_from: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmCipherGroup`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmCipherGroup {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `allow`
    pub allow: Vec<String>,
    /// `require`
    pub require: Vec<String>,
    /// `exclude`
    pub exclude: Vec<String>,
    /// `ordering`
    pub ordering: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmCipherRule`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmCipherRule {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `cipher`
    pub cipher: String,
    /// `dh_groups`
    pub dh_groups: String,
    /// `signature_algorithms`
    pub signature_algorithms: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsAnalyticsGlobalSettings`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsAnalyticsGlobalSettings {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsCacheGlobalSettings`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsCacheGlobalSettings {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `expiry_time`
    pub expiry_time: String,
    /// `nameserver_ttl`
    pub nameserver_ttl: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsCacheRecord`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsCacheRecord {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `record_kind`
    pub record_kind: String,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsCacheResolver`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsCacheResolver {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `message_cache_size`
    pub message_cache_size: String,
    /// `resolver_cache_size`
    pub resolver_cache_size: String,
    /// `answer_default_zones`
    pub answer_default_zones: String,
    /// `forward_zones`
    pub forward_zones: Vec<String>,
    /// `route_domain`
    pub route_domain: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsCacheTransparent`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsCacheTransparent {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `message_cache_size`
    pub message_cache_size: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsCacheValidatingResolver`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsCacheValidatingResolver {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `message_cache_size`
    pub message_cache_size: String,
    /// `resolver_cache_size`
    pub resolver_cache_size: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsDnssecKey`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsDnssecKey {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `type_`
    pub type_: String,
    /// `algorithm`
    pub algorithm: String,
    /// `bit_width`
    pub bit_width: String,
    /// `rollover_period`
    pub rollover_period: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsDnssecZone`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsDnssecZone {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `keys`
    pub keys: Vec<String>,
    /// `enable`
    pub enable: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsHpkeKey`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsHpkeKey {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `algorithm`
    pub algorithm: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsHpkeProfile`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsHpkeProfile {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `defaults_from`
    pub defaults_from: String,
    /// `keys`
    pub keys: Vec<String>,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsNameserver`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsNameserver {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `address`
    pub address: String,
    /// `port`
    pub port: String,
    /// `tsig_key`
    pub tsig_key: String,
    /// `route_domain`
    pub route_domain: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsTsigKey`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsTsigKey {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `algorithm`
    pub algorithm: String,
    /// `secret`
    pub secret: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmDnsZone`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmDnsZone {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `dns_express_server`
    pub dns_express_server: String,
    /// `dns_express_allow_notify`
    pub dns_express_allow_notify: Vec<String>,
    /// `dns_express_enabled`
    pub dns_express_enabled: String,
    /// `response_policy`
    pub response_policy: String,
    /// `transfer_clients`
    pub transfer_clients: Vec<String>,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmEvictionPolicy`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmEvictionPolicy {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `high_water_mark`
    pub high_water_mark: String,
    /// `low_water_mark`
    pub low_water_mark: String,
    /// `slow_flow_throttle`
    pub slow_flow_throttle: String,
    /// `slow_flow_monitoring`
    pub slow_flow_monitoring: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmIfile`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmIfile {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `file_name`
    pub file_name: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmMessageRoutingObject`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmMessageRoutingObject {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `kind`
    pub kind: String,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmNat`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmNat {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `translation_address`
    pub translation_address: String,
    /// `originating_address`
    pub originating_address: String,
    /// `traffic_group`
    pub traffic_group: String,
    /// `vlans`
    pub vlans: Vec<String>,
    /// `vlans_disabled`
    pub vlans_disabled: bool,
    /// `vlans_enabled`
    pub vlans_enabled: bool,
    /// `mirror`
    pub mirror: String,
    /// `arp`
    pub arp: String,
    /// `state`
    pub state: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmPolicyStrategy`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmPolicyStrategy {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `strategy`
    pub strategy: String,
    /// `operands`
    pub operands: Vec<String>,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmRateClass`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmRateClass {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `rate`
    pub rate: String,
    /// `ceiling`
    pub ceiling: String,
    /// `burst_size`
    pub burst_size: String,
    /// `direction`
    pub direction: String,
    /// `queue_management`
    pub queue_management: String,
    /// `parent`
    pub parent: String,
    /// `drop_policy`
    pub drop_policy: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmSnat`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmSnat {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `origins`
    pub origins: Vec<String>,
    /// `translation`
    pub translation: String,
    /// `snatpool`
    pub snatpool: String,
    /// `vlans`
    pub vlans: Vec<String>,
    /// `vlans_disabled`
    pub vlans_disabled: bool,
    /// `vlans_enabled`
    pub vlans_enabled: bool,
    /// `automap`
    pub automap: bool,
    /// `mirror`
    pub mirror: String,
    /// `state`
    pub state: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmSnatTranslation`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmSnatTranslation {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `address`
    pub address: String,
    /// `inherited_traffic_group`
    pub inherited_traffic_group: String,
    /// `traffic_group`
    pub traffic_group: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `ip_idle_timeout`
    pub ip_idle_timeout: String,
    /// `tcp_idle_timeout`
    pub tcp_idle_timeout: String,
    /// `udp_idle_timeout`
    pub udp_idle_timeout: String,
    /// `state`
    pub state: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmTrafficClass`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmTrafficClass {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `classification`
    pub classification: String,
    /// `match_method`
    pub match_method: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipLtmTrafficMatchingCriteria`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipLtmTrafficMatchingCriteria {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `description`
    pub description: String,
    /// `destination_address_list`
    pub destination_address_list: String,
    /// `destination_address_inline`
    pub destination_address_inline: String,
    /// `destination_port_list`
    pub destination_port_list: String,
    /// `destination_port_inline`
    pub destination_port_inline: String,
    /// `source_address_list`
    pub source_address_list: String,
    /// `source_address_inline`
    pub source_address_inline: String,
    /// `source_port_list`
    pub source_port_list: String,
    /// `source_port_inline`
    pub source_port_inline: String,
    /// `protocol`
    pub protocol: String,
    /// `route_domain`
    pub route_domain: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipMonitor`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipMonitor {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `monitor_type`
    pub monitor_type: String,
    /// `defaults_from`
    pub defaults_from: String,
    /// `description`
    pub description: String,
    /// `interval`
    pub interval: String,
    /// `timeout`
    pub timeout: String,
    /// `destination`
    pub destination: String,
    /// `send`
    pub send: String,
    /// `recv`
    pub recv: String,
    /// `recv_disable`
    pub recv_disable: String,
    /// `username`
    pub username: String,
    /// `password`
    pub password: String,
    /// `base`
    pub base: String,
    /// `filter`
    pub filter: String,
    /// `count`
    pub count: String,
    /// `database`
    pub database: String,
    /// `args`
    pub args: String,
    /// `run`
    pub run: String,
    /// `adaptive`
    pub adaptive: String,
    /// `adaptive_divergence_type`
    pub adaptive_divergence_type: String,
    /// `adaptive_divergence_value`
    pub adaptive_divergence_value: String,
    /// `adaptive_limit`
    pub adaptive_limit: String,
    /// `adaptive_sampling_timespan`
    pub adaptive_sampling_timespan: String,
    /// `transparent`
    pub transparent: String,
    /// `reverse`
    pub reverse: String,
    /// `manual_resume`
    pub manual_resume: String,
    /// `ignore_down_response`
    pub ignore_down_response: String,
    /// `ip_dscp`
    pub ip_dscp: String,
    /// `up_interval`
    pub up_interval: String,
    /// `time_until_up`
    pub time_until_up: String,
    /// `cipherlist`
    pub cipherlist: String,
    /// `cert`
    pub cert: String,
    /// `key`
    pub key: String,
    /// `compatibility`
    pub compatibility: String,
    /// `community`
    pub community: String,
    /// `version`
    pub version: String,
    /// `agent_type`
    pub agent_type: String,
    /// `cpu_coefficient`
    pub cpu_coefficient: String,
    /// `cpu_threshold`
    pub cpu_threshold: String,
    /// `disk_coefficient`
    pub disk_coefficient: String,
    /// `disk_threshold`
    pub disk_threshold: String,
    /// `memory_coefficient`
    pub memory_coefficient: String,
    /// `memory_threshold`
    pub memory_threshold: String,
    /// `headers`
    pub headers: String,
    /// `request`
    pub request: String,
    /// `response`
    pub response: String,
    /// `mode`
    pub mode: String,
    /// `alias_address`
    pub alias_address: String,
    /// `alias_service_port`
    pub alias_service_port: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipNode`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipNode {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `address`
    pub address: Option<crate::value::Address>,
    /// `description`
    pub description: String,
    /// `monitor`
    pub monitor: String,
    /// `state`
    pub state: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `rate_limit`
    pub rate_limit: String,
    /// `ratio`
    pub ratio: String,
    /// `fqdn`
    pub fqdn: Option<crate::value::FQDN>,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipPersistence`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipPersistence {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `persistence_type`
    pub persistence_type: String,
    /// `defaults_from`
    pub defaults_from: String,
    /// `description`
    pub description: String,
    /// `timeout`
    pub timeout: String,
    /// `match_across_pools`
    pub match_across_pools: String,
    /// `match_across_services`
    pub match_across_services: String,
    /// `match_across_virtuals`
    pub match_across_virtuals: String,
    /// `mirror`
    pub mirror: String,
    /// `override_connection_limit`
    pub override_connection_limit: String,
    /// `always_send`
    pub always_send: String,
    /// `cookie_name`
    pub cookie_name: String,
    /// `cookie_encryption`
    pub cookie_encryption: String,
    /// `cookie_encryption_passphrase`
    pub cookie_encryption_passphrase: String,
    /// `httponly`
    pub httponly: String,
    /// `secure`
    pub secure: String,
    /// `expiration`
    pub expiration: String,
    /// `method`
    pub method: String,
    /// `hash_length`
    pub hash_length: String,
    /// `hash_offset`
    pub hash_offset: String,
    /// `mcp_encryption_passphrase`
    pub mcp_encryption_passphrase: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipPolicy`.
#[derive(Debug, Clone, PartialEq)]
pub struct BigipPolicy {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `strategy`
    pub strategy: String,
    /// `requires`
    pub requires: Vec<String>,
    /// `controls`
    pub controls: Vec<String>,
    /// `rules`
    pub rules: Vec<BigipPolicyRule>,
    /// `description`
    pub description: String,
    /// `status`
    pub status: String,
    /// `last_modified`
    pub last_modified: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

impl Default for BigipPolicy {
    fn default() -> Self {
        Self {
            name: String::new(),
            full_path: String::new(),
            strategy: "first-match".to_owned(),
            requires: Vec::new(),
            controls: Vec::new(),
            rules: Vec::new(),
            description: String::new(),
            status: String::new(),
            last_modified: String::new(),
            range: None,
        }
    }
}

/// `BigipPolicyAction`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipPolicyAction {
    /// `index`
    pub index: i64,
    /// `target`
    pub target: String,
    /// `verb`
    pub verb: String,
    /// `pool`
    pub pool: String,
    /// `location`
    pub location: String,
    /// `name`
    pub name: String,
    /// `value`
    pub value: String,
    /// `path`
    pub path: String,
    /// `query`
    pub query: String,
    /// `host`
    pub host: String,
    /// `event`
    pub event: String,
}

/// `BigipPolicyCondition`.
#[derive(Debug, Clone, PartialEq)]
pub struct BigipPolicyCondition {
    /// `index`
    pub index: i64,
    /// `operand`
    pub operand: String,
    /// `selector`
    pub selector: String,
    /// `operator`
    pub operator: String,
    /// `values`
    pub values: Vec<String>,
    /// `name`
    pub name: String,
    /// `negate`
    pub negate: bool,
    /// `case_insensitive`
    pub case_insensitive: bool,
    /// `event`
    pub event: String,
}

impl Default for BigipPolicyCondition {
    fn default() -> Self {
        Self {
            index: 0,
            operand: String::new(),
            selector: String::new(),
            operator: "equals".to_owned(),
            values: Vec::new(),
            name: String::new(),
            negate: false,
            case_insensitive: false,
            event: String::new(),
        }
    }
}

/// `BigipPolicyRule`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipPolicyRule {
    /// `name`
    pub name: String,
    /// `ordinal`
    pub ordinal: i64,
    /// `conditions`
    pub conditions: Vec<BigipPolicyCondition>,
    /// `actions`
    pub actions: Vec<BigipPolicyAction>,
}

/// `BigipPool`.
#[derive(Debug, Clone, PartialEq)]
pub struct BigipPool {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `module`
    pub module: String,
    /// `members`
    pub members: crate::value::BigipList,
    /// `monitor`
    pub monitor: String,
    /// `load_balancing_mode`
    pub load_balancing_mode: String,
    /// `description`
    pub description: String,
    /// `min_active_members`
    pub min_active_members: String,
    /// `min_up_members`
    pub min_up_members: String,
    /// `service_down_action`
    pub service_down_action: String,
    /// `slow_ramp_time`
    pub slow_ramp_time: String,
    /// `allow_snat`
    pub allow_snat: String,
    /// `allow_nat`
    pub allow_nat: String,
    /// `reselect_tries`
    pub reselect_tries: String,
    /// `queue_depth_limit`
    pub queue_depth_limit: String,
    /// `queue_time_limit`
    pub queue_time_limit: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `rate_limit`
    pub rate_limit: String,
    /// `ratio`
    pub ratio: String,
    /// `down_interval`
    pub down_interval: String,
    /// `interval`
    pub interval: String,
    /// `min_up_members_action`
    pub min_up_members_action: String,
    /// `min_up_members_checking`
    pub min_up_members_checking: String,
    /// `ip_tos_to_client`
    pub ip_tos_to_client: String,
    /// `ip_tos_to_server`
    pub ip_tos_to_server: String,
    /// `link_qos_to_client`
    pub link_qos_to_client: String,
    /// `link_qos_to_server`
    pub link_qos_to_server: String,
    /// `gateway_failsafe_device`
    pub gateway_failsafe_device: String,
    /// `ignore_persisted_weight`
    pub ignore_persisted_weight: String,
    /// `inherit_profile`
    pub inherit_profile: String,
    /// `queue_on_connection_limit`
    pub queue_on_connection_limit: String,
    /// `address_family`
    pub address_family: String,
    /// `autopopulate`
    pub autopopulate: String,
    /// `profiles`
    pub profiles: Vec<String>,
    /// `range`
    pub range: Option<crate::range::Range>,
}

impl Default for BigipPool {
    fn default() -> Self {
        Self {
            name: String::new(),
            full_path: String::new(),
            module: "ltm".to_owned(),
            members: crate::value::BigipList::default(),
            monitor: String::new(),
            load_balancing_mode: String::new(),
            description: String::new(),
            min_active_members: String::new(),
            min_up_members: String::new(),
            service_down_action: String::new(),
            slow_ramp_time: String::new(),
            allow_snat: String::new(),
            allow_nat: String::new(),
            reselect_tries: String::new(),
            queue_depth_limit: String::new(),
            queue_time_limit: String::new(),
            connection_limit: String::new(),
            rate_limit: String::new(),
            ratio: String::new(),
            down_interval: String::new(),
            interval: String::new(),
            min_up_members_action: String::new(),
            min_up_members_checking: String::new(),
            ip_tos_to_client: String::new(),
            ip_tos_to_server: String::new(),
            link_qos_to_client: String::new(),
            link_qos_to_server: String::new(),
            gateway_failsafe_device: String::new(),
            ignore_persisted_weight: String::new(),
            inherit_profile: String::new(),
            queue_on_connection_limit: String::new(),
            address_family: String::new(),
            autopopulate: String::new(),
            profiles: Vec::new(),
            range: None,
        }
    }
}

/// `BigipPoolMember`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipPoolMember {
    /// `name`
    pub name: String,
    /// `address`
    pub address: Option<crate::value::Address>,
    /// `port`
    pub port: i64,
    /// `monitor`
    pub monitor: String,
    /// `description`
    pub description: String,
    /// `state`
    pub state: String,
    /// `ratio`
    pub ratio: String,
    /// `priority_group`
    pub priority_group: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `rate_limit`
    pub rate_limit: String,
    /// `field_offsets`
    pub field_offsets: std::collections::HashMap<String, (usize, usize)>,
}

/// `BigipProfile`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipProfile {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `profile_type`
    pub profile_type: crate::model::ProfileType,
    /// `defaults_from`
    pub defaults_from: String,
    /// `description`
    pub description: String,
    /// `idle_timeout`
    pub idle_timeout: String,
    /// `insert_xforwarded_for`
    pub insert_xforwarded_for: String,
    /// `request_chunking`
    pub request_chunking: String,
    /// `response_chunking`
    pub response_chunking: String,
    /// `lws_max_columns`
    pub lws_max_columns: String,
    /// `lws_separator`
    pub lws_separator: String,
    /// `server_agent_name`
    pub server_agent_name: String,
    /// `via_request`
    pub via_request: String,
    /// `via_response`
    pub via_response: String,
    /// `ciphers`
    pub ciphers: String,
    /// `cipher_group`
    pub cipher_group: String,
    /// `cert`
    pub cert: String,
    /// `key`
    pub key: String,
    /// `chain`
    pub chain: String,
    /// `ca_file`
    pub ca_file: String,
    /// `crl_file`
    pub crl_file: String,
    /// `cert_extension_includes`
    pub cert_extension_includes: String,
    /// `options`
    pub options: String,
    /// `peer_cert_mode`
    pub peer_cert_mode: String,
    /// `sni_default`
    pub sni_default: String,
    /// `sni_require`
    pub sni_require: String,
    /// `server_name`
    pub server_name: String,
    /// `renegotiation`
    pub renegotiation: String,
    /// `secure_renegotiation`
    pub secure_renegotiation: String,
    /// `proxy_ca_cert`
    pub proxy_ca_cert: String,
    /// `proxy_ca_key`
    pub proxy_ca_key: String,
    /// `keep_alive_interval`
    pub keep_alive_interval: String,
    /// `ip_tos_to_client`
    pub ip_tos_to_client: String,
    /// `ip_tos_to_server`
    pub ip_tos_to_server: String,
    /// `link_qos_to_client`
    pub link_qos_to_client: String,
    /// `link_qos_to_server`
    pub link_qos_to_server: String,
    /// `nagle`
    pub nagle: String,
    /// `reset_on_timeout`
    pub reset_on_timeout: String,
    /// `send_buffer_size`
    pub send_buffer_size: String,
    /// `receive_window_size`
    pub receive_window_size: String,
    /// `proxy_buffer_low`
    pub proxy_buffer_low: String,
    /// `proxy_buffer_high`
    pub proxy_buffer_high: String,
    /// `pva_acceleration`
    pub pva_acceleration: String,
    /// `pva_dynamic_client_packets`
    pub pva_dynamic_client_packets: String,
    /// `pva_dynamic_server_packets`
    pub pva_dynamic_server_packets: String,
    /// `loose_close`
    pub loose_close: String,
    /// `loose_initialization`
    pub loose_initialization: String,
    /// `datagram_load_balancing`
    pub datagram_load_balancing: String,
    /// `allow_no_payload`
    pub allow_no_payload: String,
    /// `source_mask`
    pub source_mask: String,
    /// `idle_timeout_override`
    pub idle_timeout_override: String,
    /// `max_age`
    pub max_age: String,
    /// `max_reuse`
    pub max_reuse: String,
    /// `max_size`
    pub max_size: String,
    /// `source`
    pub source: String,
    /// `target`
    pub target: String,
    /// `pool`
    pub pool: String,
    /// `collected_stats_internal_logging`
    pub collected_stats_internal_logging: String,
    /// `collected_stats_external_logging`
    pub collected_stats_external_logging: String,
    /// `publisher`
    pub publisher: String,
    /// `maximum_bytes`
    pub maximum_bytes: String,
    /// `maximum_entries`
    pub maximum_entries: String,
    /// `maximum_non_json_bytes`
    pub maximum_non_json_bytes: String,
    /// `max_buffered_msg_bytes`
    pub max_buffered_msg_bytes: String,
    /// `max_field_name_size`
    pub max_field_name_size: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipRule`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipRule {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `source`
    pub source: String,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipSnatPool`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipSnatPool {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `members`
    pub members: crate::value::BigipList,
    /// `description`
    pub description: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipVirtualAddress`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipVirtualAddress {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `address`
    pub address: Option<crate::value::IPAddress>,
    /// `mask`
    pub mask: String,
    /// `arp`
    pub arp: String,
    /// `icmp_echo`
    pub icmp_echo: String,
    /// `auto_delete`
    pub auto_delete: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `traffic_group`
    pub traffic_group: String,
    /// `inherited_traffic_group`
    pub inherited_traffic_group: String,
    /// `route_advertisement`
    pub route_advertisement: String,
    /// `server_scope`
    pub server_scope: String,
    /// `spanning`
    pub spanning: String,
    /// `unit`
    pub unit: String,
    /// `description`
    pub description: String,
    /// `state`
    pub state: String,
    /// `floating`
    pub floating: String,
    /// `traffic_group_restored`
    pub traffic_group_restored: String,
    /// `range`
    pub range: Option<crate::range::Range>,
}

/// `BigipVirtualServer`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BigipVirtualServer {
    /// `name`
    pub name: String,
    /// `full_path`
    pub full_path: String,
    /// `destination`
    pub destination: Option<crate::value::Destination>,
    /// `pool`
    pub pool: String,
    /// `rules`
    pub rules: crate::value::BigipList,
    /// `profiles`
    pub profiles: crate::value::BigipList,
    /// `persist`
    pub persist: crate::value::BigipList,
    /// `policies`
    pub policies: crate::value::BigipList,
    /// `snatpool`
    pub snatpool: String,
    /// `source_address_translation`
    pub source_address_translation: String,
    /// `description`
    pub description: String,
    /// `mask`
    pub mask: String,
    /// `source`
    pub source: String,
    /// `ip_protocol`
    pub ip_protocol: String,
    /// `connection_limit`
    pub connection_limit: String,
    /// `rate_limit`
    pub rate_limit: String,
    /// `rate_limit_mode`
    pub rate_limit_mode: String,
    /// `rate_limit_dst_mask`
    pub rate_limit_dst_mask: String,
    /// `rate_limit_src_mask`
    pub rate_limit_src_mask: String,
    /// `auto_lasthop`
    pub auto_lasthop: String,
    /// `translate_address`
    pub translate_address: String,
    /// `translate_port`
    pub translate_port: String,
    /// `state`
    pub state: String,
    /// `address_status`
    pub address_status: String,
    /// `auto_discovery`
    pub auto_discovery: String,
    /// `cmp_enabled`
    pub cmp_enabled: String,
    /// `eviction_protected`
    pub eviction_protected: String,
    /// `dhcp_relay`
    pub dhcp_relay: bool,
    /// `internal`
    pub internal: bool,
    /// `ip_forward`
    pub ip_forward: bool,
    /// `l2_forward`
    pub l2_forward: bool,
    /// `reject`
    pub reject: bool,
    /// `nat64`
    pub nat64: String,
    /// `gtm_score`
    pub gtm_score: String,
    /// `mirror`
    pub mirror: String,
    /// `service_down_immediate_action`
    pub service_down_immediate_action: String,
    /// `source_port`
    pub source_port: String,
    /// `serverssl_use_sni`
    pub serverssl_use_sni: String,
    /// `rate_class`
    pub rate_class: String,
    /// `per_flow_request_access_policy`
    pub per_flow_request_access_policy: String,
    /// `transparent_nexthop`
    pub transparent_nexthop: String,
    /// `vlans`
    pub vlans: crate::value::BigipList,
    /// `vlans_disabled`
    pub vlans_disabled: bool,
    /// `vlans_enabled`
    pub vlans_enabled: bool,
    /// `fallback_persistence`
    pub fallback_persistence: String,
    /// `last_hop_pool`
    pub last_hop_pool: String,
    /// `fw_enforced_policy`
    pub fw_enforced_policy: String,
    /// `fw_staged_policy`
    pub fw_staged_policy: String,
    /// `flow_eviction_policy`
    pub flow_eviction_policy: String,
    /// `service_policy`
    pub service_policy: String,
    /// `auth_profiles`
    pub auth_profiles: Vec<String>,
    /// `traffic_classes`
    pub traffic_classes: Vec<String>,
    /// `clone_pools`
    pub clone_pools: Vec<String>,
    /// `pool_range`
    pub pool_range: Option<crate::range::Range>,
    /// `range`
    pub range: Option<crate::range::Range>,
}
