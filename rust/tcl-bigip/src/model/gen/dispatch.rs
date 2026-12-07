// @generated — do not edit.
//! Generated strict header parser + typed dispatch tables.

// The generated routing functions have one arm per typed schema route.
#![allow(clippy::too_many_lines, clippy::wildcard_imports)]

use super::ModelObject;
use super::parsers::*;
use crate::model::BigipMinimalObject;
use crate::parser::scalar::{description, name_leaf, props_map};
use crate::range::Range;
use tcl_bigip_schema::model_dispatch::{
    LtmRoute, NamedRoute, SingletonRoute, StrictHeaderWidth, ltm_route, minimal_placement,
    named_route, singleton_route, strict_header_matches,
};

/// Strict header parse -> `(module, object_type, full_path)`.
#[must_use]
pub fn parse_header_strict(header: &str) -> Option<(String, String, String)> {
    // Quote-aware tokenisation (like the generic path): a quoted identifier
    // with spaces — `security bot-defense signature "/Common/Microsoft Access"`
    // — is one token, not truncated at the inner space (issue 188).
    let parts = crate::parser::helpers::tokenise_header(header);
    if parts.len() < 3 {
        return None;
    }
    let module = parts[0].clone();
    if parts.len() >= 6 {
        let four = parts[1..5].join(" ");
        if strict_header_matches(&four, StrictHeaderWidth::Four) {
            return Some((module, four, parts[5].clone()));
        }
    }
    if parts.len() >= 5 {
        let three = parts[1..4].join(" ");
        if strict_header_matches(&three, StrictHeaderWidth::Three) {
            return Some((module, three, parts[4].clone()));
        }
    }
    if parts.len() == 4 {
        let three = parts[1..4].join(" ");
        if strict_header_matches(&three, StrictHeaderWidth::Three) {
            return Some((module, three, String::new()));
        }
    }
    if parts.len() == 3 {
        let two = format!("{} {}", parts[1], parts[2]);
        if strict_header_matches(&two, StrictHeaderWidth::Two) {
            return Some((module, two, String::new()));
        }
    }
    if parts.len() >= 4 {
        let two = format!("{} {}", parts[1], parts[2]);
        if strict_header_matches(&two, StrictHeaderWidth::Two) {
            return Some((module, two, parts[3].clone()));
        }
    }
    Some((module, parts[1].clone(), parts[2].clone()))
}

/// Build a minimal object with its TMSH kind label.
#[must_use]
pub fn make_minimal(full_path: &str, body: &str, kind: &str, range: Range) -> BigipMinimalObject {
    let props = props_map(body);
    BigipMinimalObject {
        name: name_leaf(full_path),
        full_path: full_path.to_owned(),
        kind: kind.to_owned(),
        description: description(&props),
        range: Some(range),
    }
}

/// Place a named object selected by its strict header.
#[must_use]
pub fn dispatch_named(
    module: &str,
    object_type: &str,
    full_path: &str,
    body: &str,
    range: Range,
) -> Option<(&'static str, ModelObject)> {
    Some(match named_route(module, object_type)? {
        NamedRoute::ApmEphemeralAuthSshSecurityConfigs => (
            "apm_ephemeral_auth_ssh_security_configs",
            ModelObject::ApmEphemeralAuthSshSecurityConfig(
                parse_bigip_apm_ephemeral_auth_ssh_security_config(full_path, body, range),
            ),
        ),
        NamedRoute::ApmOauthDbInstances => (
            "apm_oauth_db_instances",
            ModelObject::ApmOauthDbInstance(parse_bigip_apm_oauth_db_instance(
                full_path, body, range,
            )),
        ),
        NamedRoute::ApmPolicyAccessPolicies => (
            "apm_policy_access_policies",
            ModelObject::ApmPolicyAccessPolicy(parse_bigip_apm_policy_access_policy(
                full_path, body, range,
            )),
        ),
        NamedRoute::ApmPolicyCustomizationSources => (
            "apm_policy_customization_sources",
            ModelObject::ApmPolicyCustomizationSource(parse_bigip_apm_policy_customization_source(
                full_path, body, range,
            )),
        ),
        NamedRoute::ApmPolicyItems => (
            "apm_policy_items",
            ModelObject::ApmPolicyItem(parse_bigip_apm_policy_item(full_path, body, range)),
        ),
        NamedRoute::AuthApmAuths => (
            "auth_apm_auths",
            ModelObject::AuthApmAuth(parse_bigip_auth_apm_auth(full_path, body, range)),
        ),
        NamedRoute::AuthCertLdaps => (
            "auth_cert_ldaps",
            ModelObject::AuthCertLdap(parse_bigip_auth_cert_ldap(full_path, body, range)),
        ),
        NamedRoute::AuthLdaps => (
            "auth_ldaps",
            ModelObject::AuthLdap(parse_bigip_auth_ldap(full_path, body, range)),
        ),
        NamedRoute::AuthPartitions => (
            "auth_partitions",
            ModelObject::AuthPartition(parse_bigip_auth_partition(full_path, body, range)),
        ),
        NamedRoute::AuthRadius => (
            "auth_radius",
            ModelObject::AuthRadius(parse_bigip_auth_radius(full_path, body, range)),
        ),
        NamedRoute::AuthRadiusServers => (
            "auth_radius_servers",
            ModelObject::AuthRadiusServer(parse_bigip_auth_radius_server(full_path, body, range)),
        ),
        NamedRoute::AuthTacacs => (
            "auth_tacacs",
            ModelObject::AuthTacacs(parse_bigip_auth_tacacs(full_path, body, range)),
        ),
        NamedRoute::AuthUsers => (
            "auth_users",
            ModelObject::AuthUser(parse_bigip_auth_user(full_path, body, range)),
        ),
        NamedRoute::CmCerts => (
            "cm_certs",
            ModelObject::CmCert(parse_bigip_cm_cert(full_path, body, range)),
        ),
        NamedRoute::CmDevices => (
            "cm_devices",
            ModelObject::CmDevice(parse_bigip_cm_device(full_path, body, range)),
        ),
        NamedRoute::CmDeviceGroups => (
            "cm_device_groups",
            ModelObject::CmDeviceGroup(parse_bigip_cm_device_group(full_path, body, range)),
        ),
        NamedRoute::CmHaGroups => (
            "cm_ha_groups",
            ModelObject::CmHaGroup(parse_bigip_cm_ha_group(full_path, body, range)),
        ),
        NamedRoute::CmKeys => (
            "cm_keys",
            ModelObject::CmKey(parse_bigip_cm_key(full_path, body, range)),
        ),
        NamedRoute::CmTrafficGroups => (
            "cm_traffic_groups",
            ModelObject::CmTrafficGroup(parse_bigip_cm_traffic_group(full_path, body, range)),
        ),
        NamedRoute::CmTrustDomains => (
            "cm_trust_domains",
            ModelObject::CmTrustDomain(parse_bigip_cm_trust_domain(full_path, body, range)),
        ),
        NamedRoute::GtmDatacenters => (
            "gtm_datacenters",
            ModelObject::GtmDatacenter(parse_bigip_gtm_datacenter(full_path, body, range)),
        ),
        NamedRoute::GtmDistributedApps => (
            "gtm_distributed_apps",
            ModelObject::GtmDistributedApp(parse_bigip_gtm_distributed_app(full_path, body, range)),
        ),
        NamedRoute::GtmLinks => (
            "gtm_links",
            ModelObject::GtmLink(parse_bigip_gtm_link(full_path, body, range)),
        ),
        NamedRoute::GtmListeners => (
            "gtm_listeners",
            ModelObject::GtmListener(parse_bigip_gtm_listener(full_path, body, range)),
        ),
        NamedRoute::GtmListenerDohProxies => (
            "gtm_listener_doh_proxies",
            ModelObject::GtmListenerDohProxy(parse_bigip_gtm_listener_doh_proxy(
                full_path, body, range,
            )),
        ),
        NamedRoute::GtmListenerDohServers => (
            "gtm_listener_doh_servers",
            ModelObject::GtmListenerDohServer(parse_bigip_gtm_listener_doh_server(
                full_path, body, range,
            )),
        ),
        NamedRoute::GtmProberPools => (
            "gtm_prober_pools",
            ModelObject::GtmProberPool(parse_bigip_gtm_prober_pool(full_path, body, range)),
        ),
        NamedRoute::GtmRegions => (
            "gtm_regions",
            ModelObject::GtmRegion(parse_bigip_gtm_region(full_path, body, range)),
        ),
        NamedRoute::GtmRules => (
            "gtm_rules",
            ModelObject::GtmRule(parse_bigip_gtm_rule(full_path, body, range)),
        ),
        NamedRoute::GtmServers => (
            "gtm_servers",
            ModelObject::GtmServer(parse_bigip_gtm_server(full_path, body, range)),
        ),
        NamedRoute::LtmCipherGroups => (
            "ltm_cipher_groups",
            ModelObject::LtmCipherGroup(parse_bigip_ltm_cipher_group(full_path, body, range)),
        ),
        NamedRoute::LtmCipherRules => (
            "ltm_cipher_rules",
            ModelObject::LtmCipherRule(parse_bigip_ltm_cipher_rule(full_path, body, range)),
        ),
        NamedRoute::LtmDnsCacheResolvers => (
            "ltm_dns_cache_resolvers",
            ModelObject::LtmDnsCacheResolver(parse_bigip_ltm_dns_cache_resolver(
                full_path, body, range,
            )),
        ),
        NamedRoute::LtmDnsCacheTransparent => (
            "ltm_dns_cache_transparent",
            ModelObject::LtmDnsCacheTransparent(parse_bigip_ltm_dns_cache_transparent(
                full_path, body, range,
            )),
        ),
        NamedRoute::LtmDnsCacheValidatingResolvers => (
            "ltm_dns_cache_validating_resolvers",
            ModelObject::LtmDnsCacheValidatingResolver(
                parse_bigip_ltm_dns_cache_validating_resolver(full_path, body, range),
            ),
        ),
        NamedRoute::LtmDnsDnssecKeys => (
            "ltm_dns_dnssec_keys",
            ModelObject::LtmDnsDnssecKey(parse_bigip_ltm_dns_dnssec_key(full_path, body, range)),
        ),
        NamedRoute::LtmDnsDnssecZones => (
            "ltm_dns_dnssec_zones",
            ModelObject::LtmDnsDnssecZone(parse_bigip_ltm_dns_dnssec_zone(full_path, body, range)),
        ),
        NamedRoute::LtmDnsHpkeKeys => (
            "ltm_dns_hpke_keys",
            ModelObject::LtmDnsHpkeKey(parse_bigip_ltm_dns_hpke_key(full_path, body, range)),
        ),
        NamedRoute::LtmDnsHpkeProfiles => (
            "ltm_dns_hpke_profiles",
            ModelObject::LtmDnsHpkeProfile(parse_bigip_ltm_dns_hpke_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::LtmDnsNameservers => (
            "ltm_dns_nameservers",
            ModelObject::LtmDnsNameserver(parse_bigip_ltm_dns_nameserver(full_path, body, range)),
        ),
        NamedRoute::LtmDnsTsigKeys => (
            "ltm_dns_tsig_keys",
            ModelObject::LtmDnsTsigKey(parse_bigip_ltm_dns_tsig_key(full_path, body, range)),
        ),
        NamedRoute::LtmDnsZones => (
            "ltm_dns_zones",
            ModelObject::LtmDnsZone(parse_bigip_ltm_dns_zone(full_path, body, range)),
        ),
        NamedRoute::LtmEvictionPolicies => (
            "ltm_eviction_policies",
            ModelObject::LtmEvictionPolicy(parse_bigip_ltm_eviction_policy(full_path, body, range)),
        ),
        NamedRoute::LtmIfiles => (
            "ltm_ifiles",
            ModelObject::LtmIfile(parse_bigip_ltm_ifile(full_path, body, range)),
        ),
        NamedRoute::LtmNats => (
            "ltm_nats",
            ModelObject::LtmNat(parse_bigip_ltm_nat(full_path, body, range)),
        ),
        NamedRoute::LtmPolicyStrategies => (
            "ltm_policy_strategies",
            ModelObject::LtmPolicyStrategy(parse_bigip_ltm_policy_strategy(full_path, body, range)),
        ),
        NamedRoute::LtmRateClasses => (
            "ltm_rate_classes",
            ModelObject::LtmRateClass(parse_bigip_ltm_rate_class(full_path, body, range)),
        ),
        NamedRoute::LtmSnats => (
            "ltm_snats",
            ModelObject::LtmSnat(parse_bigip_ltm_snat(full_path, body, range)),
        ),
        NamedRoute::LtmSnatTranslations => (
            "ltm_snat_translations",
            ModelObject::LtmSnatTranslation(parse_bigip_ltm_snat_translation(
                full_path, body, range,
            )),
        ),
        NamedRoute::LtmTrafficClasses => (
            "ltm_traffic_classes",
            ModelObject::LtmTrafficClass(parse_bigip_ltm_traffic_class(full_path, body, range)),
        ),
        NamedRoute::LtmTrafficMatchingCriteria => (
            "ltm_traffic_matching_criteria",
            ModelObject::LtmTrafficMatchingCriteria(parse_bigip_ltm_traffic_matching_criteria(
                full_path, body, range,
            )),
        ),
        NamedRoute::NetDnsResolvers => (
            "net_dns_resolvers",
            ModelObject::NetDnsResolver(parse_bigip_net_dns_resolver(full_path, body, range)),
        ),
        NamedRoute::NetInterfaces => (
            "net_interfaces",
            ModelObject::NetInterface(parse_bigip_net_interface(full_path, body, range)),
        ),
        NamedRoute::NetPortLists => (
            "net_port_lists",
            ModelObject::NetPortList(parse_bigip_net_port_list(full_path, body, range)),
        ),
        NamedRoute::NetRoutes => (
            "net_routes",
            ModelObject::NetRoute(parse_bigip_net_route(full_path, body, range)),
        ),
        NamedRoute::NetRouteDomains => (
            "net_route_domains",
            ModelObject::NetRouteDomain(parse_bigip_net_route_domain(full_path, body, range)),
        ),
        NamedRoute::NetSelves => (
            "net_selves",
            ModelObject::NetSelf(parse_bigip_net_self(full_path, body, range)),
        ),
        NamedRoute::NetStps => (
            "net_stps",
            ModelObject::NetStp(parse_bigip_net_stp(full_path, body, range)),
        ),
        NamedRoute::NetTunnels => (
            "net_tunnels",
            ModelObject::NetTunnel(parse_bigip_net_tunnel(full_path, body, range)),
        ),
        NamedRoute::NetVlans => (
            "net_vlans",
            ModelObject::NetVlan(parse_bigip_net_vlan(full_path, body, range)),
        ),
        NamedRoute::PemForwardingEndpoints => (
            "pem_forwarding_endpoints",
            ModelObject::PemForwardingEndpoint(parse_bigip_pem_forwarding_endpoint(
                full_path, body, range,
            )),
        ),
        NamedRoute::PemInterceptionEndpoints => (
            "pem_interception_endpoints",
            ModelObject::PemInterceptionEndpoint(parse_bigip_pem_interception_endpoint(
                full_path, body, range,
            )),
        ),
        NamedRoute::PemRules => (
            "pem_rules",
            ModelObject::PemRule(parse_bigip_pem_rule(full_path, body, range)),
        ),
        NamedRoute::PemListeners => (
            "pem_listeners",
            ModelObject::PemListener(parse_bigip_pem_listener(full_path, body, range)),
        ),
        NamedRoute::PemPolicies => (
            "pem_policies",
            ModelObject::PemPolicy(parse_bigip_pem_policy(full_path, body, range)),
        ),
        NamedRoute::PemRatingGroups => (
            "pem_rating_groups",
            ModelObject::PemRatingGroup(parse_bigip_pem_rating_group(full_path, body, range)),
        ),
        NamedRoute::PemServiceChainEndpoints => (
            "pem_service_chain_endpoints",
            ModelObject::PemServiceChainEndpoint(parse_bigip_pem_service_chain_endpoint(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityBotDefenseProfiles => (
            "security_bot_defense_profiles",
            ModelObject::SecurityBotDefenseProfile(parse_bigip_security_bot_defense_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityDeviceIdAttributes => (
            "security_device_id_attributes",
            ModelObject::SecurityDeviceIdAttribute(parse_bigip_security_device_id_attribute(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityDosProfiles => (
            "security_dos_profiles",
            ModelObject::SecurityDosProfile(parse_bigip_security_dos_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallAddressLists => (
            "security_firewall_address_lists",
            ModelObject::SecurityFirewallAddressList(parse_bigip_security_firewall_address_list(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallConfigEntityIds => (
            "security_firewall_config_entity_ids",
            ModelObject::SecurityFirewallConfigEntityId(
                parse_bigip_security_firewall_config_entity_id(full_path, body, range),
            ),
        ),
        NamedRoute::SecurityFirewallPolicies => (
            "security_firewall_policies",
            ModelObject::SecurityFirewallPolicy(parse_bigip_security_firewall_policy(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallPortLists => (
            "security_firewall_port_lists",
            ModelObject::SecurityFirewallPortList(parse_bigip_security_firewall_port_list(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallPortMisusePolicies => (
            "security_firewall_port_misuse_policies",
            ModelObject::SecurityFirewallPortMisusePolicy(
                parse_bigip_security_firewall_port_misuse_policy(full_path, body, range),
            ),
        ),
        NamedRoute::SecurityFirewallRuleLists => (
            "security_firewall_rule_lists",
            ModelObject::SecurityFirewallRuleList(parse_bigip_security_firewall_rule_list(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallSchedules => (
            "security_firewall_schedules",
            ModelObject::SecurityFirewallSchedule(parse_bigip_security_firewall_schedule(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallUserDomains => (
            "security_firewall_user_domains",
            ModelObject::SecurityFirewallUserDomain(parse_bigip_security_firewall_user_domain(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityFirewallUserLists => (
            "security_firewall_user_lists",
            ModelObject::SecurityFirewallUserList(parse_bigip_security_firewall_user_list(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityHttpProfiles => (
            "security_http_profiles",
            ModelObject::SecurityHttpProfile(parse_bigip_security_http_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityIpIntelligenceFeedLists => (
            "security_ip_intelligence_feed_lists",
            ModelObject::SecurityIpIntelligenceFeedList(
                parse_bigip_security_ip_intelligence_feed_list(full_path, body, range),
            ),
        ),
        NamedRoute::SecurityIpIntelligencePolicies => (
            "security_ip_intelligence_policies",
            ModelObject::SecurityIpIntelligencePolicy(parse_bigip_security_ip_intelligence_policy(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityLogProfiles => (
            "security_log_profiles",
            ModelObject::SecurityLogProfile(parse_bigip_security_log_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityNatDestinationTranslations => (
            "security_nat_destination_translations",
            ModelObject::SecurityNatDestinationTranslation(
                parse_bigip_security_nat_destination_translation(full_path, body, range),
            ),
        ),
        NamedRoute::SecurityNatPolicies => (
            "security_nat_policies",
            ModelObject::SecurityNatPolicy(parse_bigip_security_nat_policy(full_path, body, range)),
        ),
        NamedRoute::SecurityNatSourceTranslations => (
            "security_nat_source_translations",
            ModelObject::SecurityNatSourceTranslation(parse_bigip_security_nat_source_translation(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityPacketFilterPolicies => (
            "security_packet_filter_policies",
            ModelObject::SecurityPacketFilterPolicy(parse_bigip_security_packet_filter_policy(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityProtectedZones => (
            "security_protected_zones",
            ModelObject::SecurityProtectedZone(parse_bigip_security_protected_zone(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityPiComplianceMaps => (
            "security_pi_compliance_maps",
            ModelObject::SecurityProtocolInspectionComplianceMap(
                parse_bigip_security_protocol_inspection_compliance_map(full_path, body, range),
            ),
        ),
        NamedRoute::SecurityPiComplianceObjects => (
            "security_pi_compliance_objects",
            ModelObject::SecurityProtocolInspectionComplianceObject(
                parse_bigip_security_protocol_inspection_compliance_object(full_path, body, range),
            ),
        ),
        NamedRoute::SecuritySshProfiles => (
            "security_ssh_profiles",
            ModelObject::SecuritySshProfile(parse_bigip_security_ssh_profile(
                full_path, body, range,
            )),
        ),
        NamedRoute::SecurityZones => (
            "security_zones",
            ModelObject::SecurityZone(parse_bigip_security_zone(full_path, body, range)),
        ),
        NamedRoute::SysFileSslCerts => (
            "sys_file_ssl_certs",
            ModelObject::SysFileSslCert(parse_bigip_sys_file_ssl_cert(full_path, body, range)),
        ),
        NamedRoute::SysFileSslKeys => (
            "sys_file_ssl_keys",
            ModelObject::SysFileSslKey(parse_bigip_sys_file_ssl_key(full_path, body, range)),
        ),
        NamedRoute::SysFolders => (
            "sys_folders",
            ModelObject::SysFolder(parse_bigip_sys_folder(full_path, body, range)),
        ),
        NamedRoute::SysManagementRoutes => (
            "sys_management_routes",
            ModelObject::SysManagementRoute(parse_bigip_sys_management_route(
                full_path, body, range,
            )),
        ),
        NamedRoute::SysProvisions => (
            "sys_provisions",
            ModelObject::SysProvision(parse_bigip_sys_provision(full_path, body, range)),
        ),
    })
}

/// Place a singleton selected by its strict header.
#[must_use]
pub fn dispatch_singleton(
    module: &str,
    object_type: &str,
    full_path: &str,
    body: &str,
    range: Range,
) -> Option<(&'static str, ModelObject)> {
    Some(match singleton_route(module, object_type)? {
        SingletonRoute::ApmReportDefaultReport => (
            "apm_report_default_report",
            ModelObject::ApmReportDefaultReport(parse_bigip_apm_report_default_report(
                full_path, body, range,
            )),
        ),
        SingletonRoute::AuthLoginFailures => (
            "auth_login_failures",
            ModelObject::AuthLoginFailures(parse_bigip_auth_login_failures(full_path, body, range)),
        ),
        SingletonRoute::AuthPassword => (
            "auth_password",
            ModelObject::AuthPassword(parse_bigip_auth_password(full_path, body, range)),
        ),
        SingletonRoute::AuthPasswordPolicy => (
            "auth_password_policy",
            ModelObject::AuthPasswordPolicy(parse_bigip_auth_password_policy(
                full_path, body, range,
            )),
        ),
        SingletonRoute::AuthRemoteRole => (
            "auth_remote_role",
            ModelObject::AuthRemoteRole(parse_bigip_auth_remote_role(full_path, body, range)),
        ),
        SingletonRoute::AuthRemoteUser => (
            "auth_remote_user",
            ModelObject::AuthRemoteUser(parse_bigip_auth_remote_user(full_path, body, range)),
        ),
        SingletonRoute::AuthSource => (
            "auth_source",
            ModelObject::AuthSource(parse_bigip_auth_source(full_path, body, range)),
        ),
        SingletonRoute::GtmGlobalSettingsGeneral => (
            "gtm_global_settings_general",
            ModelObject::GtmGlobalSettingsGeneral(parse_bigip_gtm_global_settings_general(
                full_path, body, range,
            )),
        ),
        SingletonRoute::GtmGlobalSettingsLoadBalancing => (
            "gtm_global_settings_load_balancing",
            ModelObject::GtmGlobalSettingsLoadBalancing(
                parse_bigip_gtm_global_settings_load_balancing(full_path, body, range),
            ),
        ),
        SingletonRoute::GtmGlobalSettingsMetrics => (
            "gtm_global_settings_metrics",
            ModelObject::GtmGlobalSettingsMetrics(parse_bigip_gtm_global_settings_metrics(
                full_path, body, range,
            )),
        ),
        SingletonRoute::GtmGlobalSettingsMetricsExclusions => (
            "gtm_global_settings_metrics_exclusions",
            ModelObject::GtmGlobalSettingsMetricsExclusions(
                parse_bigip_gtm_global_settings_metrics_exclusions(full_path, body, range),
            ),
        ),
        SingletonRoute::LtmDnsAnalyticsGlobalSettings => (
            "ltm_dns_analytics_global_settings",
            ModelObject::LtmDnsAnalyticsGlobalSettings(
                parse_bigip_ltm_dns_analytics_global_settings(full_path, body, range),
            ),
        ),
        SingletonRoute::LtmDnsCacheGlobalSettings => (
            "ltm_dns_cache_global_settings",
            ModelObject::LtmDnsCacheGlobalSettings(parse_bigip_ltm_dns_cache_global_settings(
                full_path, body, range,
            )),
        ),
        SingletonRoute::SecurityFirewallConfigChangeLog => (
            "security_firewall_config_change_log",
            ModelObject::SecurityFirewallConfigChangeLog(
                parse_bigip_security_firewall_config_change_log(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityFirewallGlobalFqdnPolicy => (
            "security_firewall_global_fqdn_policy",
            ModelObject::SecurityFirewallGlobalFqdnPolicy(
                parse_bigip_security_firewall_global_fqdn_policy(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityFirewallGlobalRules => (
            "security_firewall_global_rules",
            ModelObject::SecurityFirewallGlobalRules(parse_bigip_security_firewall_global_rules(
                full_path, body, range,
            )),
        ),
        SingletonRoute::SecurityFirewallManagementIpRules => (
            "security_firewall_management_ip_rules",
            ModelObject::SecurityFirewallManagementIpRules(
                parse_bigip_security_firewall_management_ip_rules(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityFirewallOnDemandCompilation => (
            "security_firewall_on_demand_compilation",
            ModelObject::SecurityFirewallOnDemandCompilation(
                parse_bigip_security_firewall_on_demand_compilation(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityFirewallOnDemandRuleDeploy => (
            "security_firewall_on_demand_rule_deploy",
            ModelObject::SecurityFirewallOnDemandRuleDeploy(
                parse_bigip_security_firewall_on_demand_rule_deploy(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityFirewallUuidDefaultAutogenerate => (
            "security_firewall_uuid_default_autogenerate",
            ModelObject::SecurityFirewallUuidDefaultAutogenerate(
                parse_bigip_security_firewall_uuid_default_autogenerate(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityIpIntelligenceGlobalPolicy => (
            "security_ip_intelligence_global_policy",
            ModelObject::SecurityIpIntelligenceGlobalPolicy(
                parse_bigip_security_ip_intelligence_global_policy(full_path, body, range),
            ),
        ),
        SingletonRoute::SecurityPacketFilterDefaultRules => (
            "security_packet_filter_default_rules",
            ModelObject::SecurityPacketFilterDefaultRules(
                parse_bigip_security_packet_filter_default_rules(full_path, body, range),
            ),
        ),
        SingletonRoute::SysDns => (
            "sys_dns",
            ModelObject::SysDns(parse_bigip_sys_dns(full_path, body, range)),
        ),
        SingletonRoute::SysGlobalSettings => (
            "sys_global_settings",
            ModelObject::SysGlobalSettings(parse_bigip_sys_global_settings(full_path, body, range)),
        ),
        SingletonRoute::SysNtp => (
            "sys_ntp",
            ModelObject::SysNtp(parse_bigip_sys_ntp(full_path, body, range)),
        ),
        SingletonRoute::SysSnmp => (
            "sys_snmp",
            ModelObject::SysSnmp(parse_bigip_sys_snmp(full_path, body, range)),
        ),
    })
}

/// Place a minimal object selected by its strict header.
#[must_use]
pub fn dispatch_minimal(
    module: &str,
    object_type: &str,
    full_path: &str,
    body: &str,
    range: Range,
) -> Option<(&'static str, ModelObject)> {
    let attr = minimal_placement(module, object_type)?;
    let kind = format!("{module} {object_type}");
    Some((
        attr,
        ModelObject::Minimal(make_minimal(full_path, body, &kind, range)),
    ))
}

/// Generated rich LTM auth and message-routing dispatch.
#[must_use]
pub fn dispatch_ltm_tables(
    module: &str,
    object_type: &str,
    full_path: &str,
    body: &str,
    range: Range,
) -> Option<(&'static str, ModelObject)> {
    Some(match ltm_route(module, object_type)? {
        LtmRoute::LtmAuthCrldpServers => (
            "ltm_auth_crldp_servers",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthKerberosDelegations => (
            "ltm_auth_kerberos_delegations",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthLdap => (
            "ltm_auth_ldap",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthOcspResponders => (
            "ltm_auth_ocsp_responders",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthProfiles => (
            "ltm_auth_profiles",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthRadius => (
            "ltm_auth_radius",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthRadiusServers => (
            "ltm_auth_radius_servers",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthSslCcLdap => (
            "ltm_auth_ssl_cc_ldap",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthSslCrldp => (
            "ltm_auth_ssl_crldp",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthSslOcsp => (
            "ltm_auth_ssl_ocsp",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmAuthTacacs => (
            "ltm_auth_tacacs",
            ModelObject::LtmAuthObject(parse_bigip_ltm_auth_object(full_path, body, range)),
        ),
        LtmRoute::LtmMrDiameterPeers => (
            "ltm_mr_diameter_peers",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrDiameterProfileRouter => (
            "ltm_mr_diameter_profile_router",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrDiameterProfileSession => (
            "ltm_mr_diameter_profile_session",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrDiameterRoutes => (
            "ltm_mr_diameter_routes",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrDiameterTransportConfig => (
            "ltm_mr_diameter_transport_config",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrGenericPeers => (
            "ltm_mr_generic_peers",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrGenericProtocols => (
            "ltm_mr_generic_protocols",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrGenericRoutes => (
            "ltm_mr_generic_routes",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrGenericRouters => (
            "ltm_mr_generic_routers",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrGenericTransportConfig => (
            "ltm_mr_generic_transport_config",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrMqttPeers => (
            "ltm_mr_mqtt_peers",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrMqttProfileRouter => (
            "ltm_mr_mqtt_profile_router",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrMqttProfileSession => (
            "ltm_mr_mqtt_profile_session",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrMqttRoutes => (
            "ltm_mr_mqtt_routes",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrMqttTransportConfig => (
            "ltm_mr_mqtt_transport_config",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrSipPeers => (
            "ltm_mr_sip_peers",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrSipProfileRouter => (
            "ltm_mr_sip_profile_router",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrSipProfileSession => (
            "ltm_mr_sip_profile_session",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrSipRoutes => (
            "ltm_mr_sip_routes",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
        LtmRoute::LtmMrSipTransportConfig => (
            "ltm_mr_sip_transport_config",
            ModelObject::LtmMessageRoutingObject(parse_bigip_ltm_message_routing_object(
                full_path, body, range,
            )),
        ),
    })
}

#[cfg(test)]
mod header_quote_tests {
    use super::parse_header_strict;

    #[test]
    fn quoted_identifier_with_space_is_not_truncated() {
        // A quoted full-path containing a space must survive whole on the
        // typed-object (strict) path, matching the quote-aware generic path —
        // not truncate at the inner space (issue 188).
        let (module, otype, full_path) =
            parse_header_strict("security bot-defense signature \"/Common/Microsoft Access\"")
                .expect("known typed object");
        assert_eq!(module, "security");
        assert_eq!(otype, "bot-defense signature");
        assert_eq!(full_path, "/Common/Microsoft Access");
    }

    #[test]
    fn unquoted_identifier_still_parses() {
        let (module, otype, full_path) =
            parse_header_strict("security bot-defense signature /Common/plain")
                .expect("known typed object");
        assert_eq!(module, "security");
        assert_eq!(otype, "bot-defense signature");
        assert_eq!(full_path, "/Common/plain");
    }
}
