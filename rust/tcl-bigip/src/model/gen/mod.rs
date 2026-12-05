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
//! Generated BIG-IP model structs, grouped by tmsh module.

mod apm;
mod auth;
pub mod canon;
mod cm;
pub mod dispatch;
mod gtm;
mod ltm;
mod net;
pub mod object;
pub mod parsers;
mod pem;
mod security;
mod sys;

pub use apm::{
    BigipApmEphemeralAuthSshSecurityConfig, BigipApmOauthDbInstance, BigipApmPolicyAccessPolicy,
    BigipApmPolicyAgent, BigipApmPolicyCustomizationSource, BigipApmPolicyItem,
    BigipApmReportDefaultReport,
};
pub use auth::{
    BigipAuthApmAuth, BigipAuthCertLdap, BigipAuthLdap, BigipAuthLoginFailures, BigipAuthPartition,
    BigipAuthPassword, BigipAuthPasswordPolicy, BigipAuthRadius, BigipAuthRadiusServer,
    BigipAuthRemoteRole, BigipAuthRemoteUser, BigipAuthSource, BigipAuthTacacs, BigipAuthUser,
};
pub use cm::{
    BigipCmCert, BigipCmDevice, BigipCmDeviceGroup, BigipCmHaGroup, BigipCmKey,
    BigipCmTrafficGroup, BigipCmTrustDomain,
};
pub use gtm::{
    BigipGtmDatacenter, BigipGtmDistributedApp, BigipGtmGlobalSettingsGeneral,
    BigipGtmGlobalSettingsLoadBalancing, BigipGtmGlobalSettingsMetrics,
    BigipGtmGlobalSettingsMetricsExclusions, BigipGtmLink, BigipGtmListener,
    BigipGtmListenerDohProxy, BigipGtmListenerDohServer, BigipGtmPool, BigipGtmPoolMember,
    BigipGtmProberPool, BigipGtmRegion, BigipGtmRule, BigipGtmServer, BigipGtmTopology,
    BigipGtmWideip,
};
pub use ltm::{
    BigipDataGroup, BigipLtmAuthObject, BigipLtmCipherGroup, BigipLtmCipherRule,
    BigipLtmDnsAnalyticsGlobalSettings, BigipLtmDnsCacheGlobalSettings, BigipLtmDnsCacheRecord,
    BigipLtmDnsCacheResolver, BigipLtmDnsCacheTransparent, BigipLtmDnsCacheValidatingResolver,
    BigipLtmDnsDnssecKey, BigipLtmDnsDnssecZone, BigipLtmDnsHpkeKey, BigipLtmDnsHpkeProfile,
    BigipLtmDnsNameserver, BigipLtmDnsTsigKey, BigipLtmDnsZone, BigipLtmEvictionPolicy,
    BigipLtmIfile, BigipLtmMessageRoutingObject, BigipLtmNat, BigipLtmPolicyStrategy,
    BigipLtmRateClass, BigipLtmSnat, BigipLtmSnatTranslation, BigipLtmTrafficClass,
    BigipLtmTrafficMatchingCriteria, BigipMonitor, BigipNode, BigipPersistence, BigipPolicy,
    BigipPolicyAction, BigipPolicyCondition, BigipPolicyRule, BigipPool, BigipPoolMember,
    BigipProfile, BigipRule, BigipSnatPool, BigipVirtualAddress, BigipVirtualServer,
};
pub use net::{
    BigipNetDnsResolver, BigipNetInterface, BigipNetPortList, BigipNetRoute, BigipNetRouteDomain,
    BigipNetSelf, BigipNetStp, BigipNetTunnel, BigipNetVlan,
};
pub use object::ModelObject;
pub use pem::{
    BigipPemForwardingEndpoint, BigipPemInterceptionEndpoint, BigipPemListener, BigipPemPolicy,
    BigipPemProfile, BigipPemRatingGroup, BigipPemRule, BigipPemServiceChainEndpoint,
};
pub use security::{
    BigipSecurityBotDefenseProfile, BigipSecurityDeviceIdAttribute, BigipSecurityDosProfile,
    BigipSecurityFirewallAddressList, BigipSecurityFirewallConfigChangeLog,
    BigipSecurityFirewallConfigEntityId, BigipSecurityFirewallGlobalFqdnPolicy,
    BigipSecurityFirewallGlobalRules, BigipSecurityFirewallManagementIpRules,
    BigipSecurityFirewallOnDemandCompilation, BigipSecurityFirewallOnDemandRuleDeploy,
    BigipSecurityFirewallPolicy, BigipSecurityFirewallPortList,
    BigipSecurityFirewallPortMisusePolicy, BigipSecurityFirewallRuleList,
    BigipSecurityFirewallSchedule, BigipSecurityFirewallUserDomain, BigipSecurityFirewallUserList,
    BigipSecurityFirewallUuidDefaultAutogenerate, BigipSecurityHttpProfile,
    BigipSecurityIpIntelligenceFeedList, BigipSecurityIpIntelligenceGlobalPolicy,
    BigipSecurityIpIntelligencePolicy, BigipSecurityLogProfile,
    BigipSecurityNatDestinationTranslation, BigipSecurityNatPolicy,
    BigipSecurityNatSourceTranslation, BigipSecurityPacketFilterDefaultRules,
    BigipSecurityPacketFilterPolicy, BigipSecurityProtectedZone,
    BigipSecurityProtocolInspectionComplianceMap, BigipSecurityProtocolInspectionComplianceObject,
    BigipSecuritySshProfile, BigipSecurityZone,
};
pub use sys::{
    BigipSysDns, BigipSysFileSslCert, BigipSysFileSslKey, BigipSysFolder, BigipSysGlobalSettings,
    BigipSysManagementRoute, BigipSysNtp, BigipSysNtpRestrict, BigipSysProvision, BigipSysSnmp,
    BigipSysSnmpDiskMonitor, BigipSysSnmpProcessMonitor, BigipSysSnmpTrap, BigipSysSnmpUser,
};
