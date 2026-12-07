# Remaining BIG-IP reference edges on 21.1

Answers [21-1-reference-edge-evidence](questions/21-1-reference-edge-evidence.md) (name-handling plan item 119).
Measured on 7 December 2026 on the BIG-IP VE lab unit, BIG-IP 21.1.0.1 build 0.0.26 (`/VERSION`: Point Release 1,
changelist 3933368), with LTM, APM and ASM provisioned at `nominal`. GTM, AFM, PEM, AVR, CGNAT and FPS were not
provisioned and were not changed: other probes were using the unit, and a provisioning change restarts its daemons.
The capture is the owner's private extraction of the same release's ISO: the tmsh manual pages (`man1/*.1`, read
with `man | col -b`) and the shipped configuration. Only short observations from it are quoted here.

A second pass on the same day and unit ([O9](#o9)–[O13](#o13)) measured the rows left open for want of a module. With
the unit otherwise idle and the owner's authorisation, one module at a time was provisioned at `nominal` on top of
LTM, APM and ASM, measured, and set back to `none` before the next: GTM, then AFM, then PEM, then CGNAT. Rows that need
no extra module (message-routing transport-config siblings, `net stp` and `net bwc policy` VLAN lists,
`sys application service` device-group) were measured first with only LTM, APM and ASM. That pass's objects are
named `bnc7_*`. At its end provisioning was again LTM, APM and ASM at `nominal` and every other module `none`.

Rows are numbered by their position (1-based) in `HISTORICAL_REFERENCE_EDGES` in
`rust/tcl-bigip-schema/src/bigip/references.rs` at the time of measurement (421 rows; the 247 derived rows are not
re-examined). The authored descriptors were read from `default_registry()` through a scratch program outside the
repository; nothing in the repository was changed.

## Method

- Every `VERIFY` line is one configuration fragment merged with
  `tmsh -q load sys config merge file <fragment> verify` (the driver's `lab.load(conf, verify=True)`): nothing is
  written. Targets a fragment needs (`bnc5_tp` pool, `bnc5_tr` iRule, `bnc5_tv` VLAN, `bnc5_sp` SNAT pool) are defined
  in the same fragment. Each reference has a positive control, a missing name (`/Common/bnc5_missing`) and a
  wrong-kind name: an existing object of another kind with that name (stock `/Common/http` is a profile and a monitor
  but not a pool, iRule or VLAN; `/Common/clientssl` is a profile but not a monitor). The loader's
  `Unexpected Error: Validating configuration process failed.` suffix is dropped and temporary file names are
  shortened to `(line N)`.
- `MERGE` and `APPLIANCE` lines in [O2](#o2) committed objects to read back the stored form and in-use tracking. Every
  `bnc5_*` object (and the node created implicitly for the pool member) was checked absent first, deleted afterwards
  and checked absent again. A final `list recursive` of all folders showed no `bnc5` object, and the singletons
  touched by verify-only fragments (`auth remote-role`, `auth remote-user`, `net packet-filter-trusted`,
  `ltm default-node-monitor`) were unchanged. `tmsh save sys config` was never run.
- A verify acceptance shows that mcpd's validation accepts a name, not that the name is tracked; tracking was read
  only where [O2](#o2) says so.
- The second pass follows the same method with `bnc7_*` names (`bnc7_tp` pool, `bnc7_tr` iRule, `bnc7_tv` VLAN,
  `bnc7_sp` SNAT pool, missing name `/Common/bnc7_missing`). Where verify accepted a name without checking it, or the
  loader refused the component outright (`gtm listener`), a committed case (`tmsh create` or a merge without
  `verify`) follows, with every object checked absent first, deleted afterwards and checked absent again; the blocks
  that did so say so. A final `list / recursive` showed no `bnc7` object after each module's cases, before the module
  was set back to `none`. `tmsh save sys config` was never run.

## Status of the 421 historical rows

Counts after the second pass. The first pass's counts were 49 confirmed, 10 confirmed with different targets, 88
needing verification and 274 historical only. No first-pass status was contradicted. Of the 67 rows the second pass
settled, 42 are confirmed, 17 confirmed with different targets and 8 historical only. Two first-pass confirmed rows
(169–171/180 and 255) gained lsn-pool evidence, appended to their observation text.

| Status | Rows | Meaning |
|---|---|---|
| confirmed | 91 | property, section path and target kind observed on 21.1 as the row states (other target kinds in the row may be unmeasured; see the observation column) |
| confirmed, targets differ | 27 | a reference exists on 21.1, but its target kind or section path is not the one the row states |
| needs verification | 21 | not measured: module not provisioned, kind not loadable, or the name is accepted unchecked |
| historical only | 282 | not a stored object reference on 21.1: a tmsh verb, a display or command filter, a man-page example word, a string/enum/number/address value, or a kind absent from 21.1 tmsh |

| Rows | Module | Kind · property [section] → historical targets | Status | 21.1 observation |
|---|---|---|---|---|
| 1–52 | analytics | 15 kinds; acl-enforced-application, acl-enforced-rule-action, acl-enforced-source-ip, acl-mgmt-application, acl-staged-application, acl-staged-rule-action, acl-staged-source-ip, country-region … → auth_user; ltm_rule; net_vlan | historical only | analytics report show/save/send-mail view and drilldown options, not stored configuration ([O8](#o8)) |
| 53 | api-protection | `profile_apiprotection` defaults-from [create] → api_protection_profile_apiprotection | historical only | section is a man-page command or example word, not a configuration block (top-level defaults-from is already derived) ([O8](#o8)) |
| 54 | api-protection | `profile_apiprotection` partition [create] → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 55 | api-protection | `profile_apiprotection` use-pool → ltm_pool | historical only | use-pool is an enum ([O8](#o8)) |
| 56–57, 61, 63, 65 | apm | 5 kinds; pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind names refused ([O3](#o3)) |
| 82 | apm | `policy_agent_route_domain_selection` snatpool → ltm_snatpool | confirmed | LTM snatpool; LTM pool refused ([O3](#o3)) |
| 87, 92 | apm | `resource_remote_desktop_citrix` pool → ltm_pool; `resource_remote_desktop_vmware_view` pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind refused ([O3](#o3)) |
| 58, 62, 64, 67 | apm | `aaa_crldp` use-pool → ltm_pool; `aaa_ldap` use-pool → ltm_pool; `aaa_radius` use-pool → ltm_pool; `aaa_tacacsplus` use-pool → ltm_pool | historical only | use-pool is an enum ([O8](#o8)) |
| 59–60 | apm | `aaa_endpoint_management_system` username → auth_user; `aaa_http_connector_request` username → auth_user | historical only | value is a string, enum, number or address, not an object name (credential or user string) ([O6](#o6)) |
| 66 | apm | `aaa_tacacsplus` priv-lvl → auth_user | historical only | priv-lvl is an enum (max/min/user); `15` refused ([O6](#o6)) |
| 68 | apm | `access_info` logon-user → auth_user | historical only | apm access-info is a display command filter ([O8](#o8)) |
| 69, 75, 86 | apm | `access_info` partition → auth_partition; `policy_agent_endpoint_windows_browser_cache_cleaner` partition → auth_partition; `resource_address_space` partition → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 70 | apm | `epsec_epsec_package` device-group → cm_device_group | historical only | device-group is an `install` command option only ([O6](#o6)) |
| 71–72, 78 | apm | `oauth_oauth_claim` claim-value [create] → auth_user; `oauth_oauth_resource_server` resource-server-cert-dn [create] → auth_user; `policy_agent_logging` log-message [create] → auth_user | historical only | section is a man-page command or example word, not a configuration block; value is a string ([O8](#o8)) |
| 73–74, 76, 79–81, 84–85, 88, 91, 93–97 | apm | 13 kinds; certificate-type, claim-value, expression, header-name, name, store-location, userinfo-url, username-source → auth_user | historical only | value is a string, enum, number or address, not an object name ([O8](#o8)) |
| 77 | apm | `policy_agent_irule_event` edit → ltm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 83 | apm | `profile_oauth` defaults-from [create] → apm_profile_oauth | historical only | section is a man-page command or example word, not a configuration block (top-level defaults-from is already derived) ([O8](#o8)) |
| 89–90 | apm | `resource_remote_desktop_quest` pool → ltm_pool; `resource_remote_desktop_quest` username-source → auth_user | historical only | `apm resource remote-desktop quest` is not a 21.1 tmsh component (man page still shipped) ([O6](#o6)) |
| 98 | auth | `partition` default-route-domain → net_route_domain | confirmed | route domain by numeric ID; unknown ID refused ([O5](#o5)) |
| 106 | auth | `remote_user` default-partition → auth_partition | confirmed | auth_partition; sentinel `all`; unknown partition refused ([O5](#o5)) |
| 105 | auth | `remote_role` user-partition [dc1] → auth_partition, auth_user | confirmed, targets differ | real path is role-info.<entry>.user-partition; target auth_partition only (sentinel `all`); auth_user not a target ([O5](#o5)) |
| 99–104 | auth | one kind; attribute, console, firewall-manager, no-access, role → auth_user; ltm_rule | historical only | `dc1`/`dc2` are man-page example entry names; role-info fields are strings or enums ([O8](#o8)) |
| 107 | auth | `remote_user` operator → auth_user | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 108 | cli | `preference` mcp-state [prompt] → auth_user | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 109 | cm | `add_to_trust` username → auth_user | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 110–111 | cm | `device_group` edit → cm_device_group; `traffic_group` edit → cm_traffic_group | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 112–113 | cm | `trust_domain` username → auth_user; `trust_domain` username [add-device] → auth_user | historical only | value is a string, enum, number or address, not an object name (credential or user string) ([O6](#o6)) |
| 114, 150 | gtm | `datacenter` prober-pool → ltm_pool; `server` prober-pool → ltm_pool | confirmed, targets differ | target is gtm prober-pool; an LTM pool, missing and wrong-kind names refused; `none` refused while prober-preference is `pool` ([O10](#o10)) |
| 115, 145–146, 149 | gtm | `link` monitor → gtm_monitor_bigip … (32 kinds); `pool_a` monitor → gtm_monitor_bigip … (32 kinds); `pool_aaaa` monitor → gtm_monitor_bigip … (32 kinds); `server` monitor → gtm_monitor_bigip … (32 kinds) | confirmed | GTM monitors (stock and custom); LTM-only and custom LTM monitors refused as missing. Also at `members.<m>.monitor` (pools) and `virtual-servers.<vs>.monitor` (server). `none` is a sentinel (gtm_monitor_none is not a usable target); see the GTM section of the priority table ([O10](#o10)) |
| 116–127 | gtm | 3 kinds; last-hop-pool, pool, vlans → ltm_pool; ltm_snatpool, ltm_lsn_pool; net_vlan | confirmed | listener, listener-doh-proxy and listener-doh-server: pool and last-hop-pool name LTM pools (a GTM pool is refused), source-address-translation pool a snatpool (an LTM pool is refused), vlans VLANs; measured at commit because the loader refuses gtm listener components; lsn-pool unmeasured (needs GTM and CGNAT together) ([O10](#o10)) |
| 147 | gtm | `region` pool → ltm_pool | confirmed, targets differ | region member `pool <name>` names a GTM pool (a and aaaa accepted; an LTM pool is refused); tracked ([O10](#o10)) |
| 128–144 | gtm | 17 kinds; username → auth_user | historical only | value is a string, enum, number or address, not an object name (monitor credential; LTM counterparts accept an unknown user) ([O6](#o6)) |
| 148 | gtm | `rule` edit → gtm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 151 | ilx | `plugin` content → ltm_rule | historical only | iLX plugin content is not an iRule reference ([O8](#o8)) |
| 164, 168, 172, 176, 238–241 | ltm | 5 kinds; pool, request-log-error-pool, request-log-pool, response-log-error-pool, response-log-pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind refused ([O3](#o3)) |
| 169–171, 180 | ltm | `message_routing_generic_transport_config` pool [source-address-translation] → ltm_snatpool, ltm_lsn_pool; `message_routing_generic_transport_config` profiles → ltm_profile_analytics … (73 kinds); `message_routing_generic_transport_config` rules → ltm_rule; `message_routing_sip_transport_config` rules → ltm_rule | confirmed | observed on 21.1 (snatpool / LTM profiles / iRules); lsn-pool and other profile kinds unmeasured ([O3](#o3)). Later: lsn-pool accepted as the SNAT pool with CGNAT; diameter, mqtt and sip siblings measured ([O9](#o9), [O13](#o13)) |
| 203, 246 | ltm | `nat` vlans → net_vlan; `snat` vlans → net_vlan | confirmed | vlan (message also admits vlan groups and tunnels, unmeasured) ([O5](#o5)) |
| 204 | ltm | `node` monitor → ltm_monitor_diameter … (41 kinds) | confirmed | LTM monitors; applicability depends on monitor destination; sentinels `none`, `/Common/none`, `default` ([O1](#o1)) |
| 208, 210 | ltm | `persistence_hash` rule → ltm_rule; `persistence_universal` rule → ltm_rule | confirmed | iRule; `none` sentinel; missing and wrong-kind refused ([O4](#o4)) |
| 212, 214, 220 | ltm | `policy` clone-pool → ltm_pool; `policy` fallback-pool → ltm_pool; `policy` pool → ltm_pool | confirmed | LTM pool at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 222 | ltm | `policy` snatpool → ltm_snatpool | confirmed | LTM snatpool at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 225 | ltm | `policy` vlan → net_vlan | confirmed | vlan at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 228–229 | ltm | `pool` monitor → ltm_monitor_diameter … (41 kinds); `pool` monitor [members] → ltm_monitor_diameter … (41 kinds) | confirmed | LTM monitors; see priority section ([O1](#o1)) |
| 237 | ltm | `profile_pcp` rule → ltm_rule | confirmed | iRule; missing and wrong-kind refused ([O4](#o4)) |
| 248 | ltm | `virtual` fallback-persistence → ltm_persistence_cookie … (11 kinds) | confirmed | persistence profile; LTM http profile refused ([O4](#o4)) |
| 255 | ltm | `virtual` pool [source-address-translation] → ltm_snatpool, ltm_lsn_pool | confirmed | snatpool; LTM pool refused; lsn-pool unmeasured ([O3](#o3)). Later: lsn-pool accepted; the stored `type` follows the named pool's kind ([O13](#o13)) |
| 256 | ltm | `virtual` profiles → ltm_profile_analytics … (73 kinds) | confirmed | LTM profiles (observed kinds); monitor refused ([O4](#o4)) |
| 257 | ltm | `virtual` related-rules → ltm_rule | confirmed | iRule; `none` sentinel ([O4](#o4)) |
| 261 | ltm | `virtual` transparent-nexthop → net_vlan | confirmed | vlan (vlan_FK) ([O5](#o5)) |
| 154 | ltm | `cipher_group` allow → ltm_rule | confirmed, targets differ | target is ltm cipher rule (cipher_rule_FK); an iRule is refused ([O4](#o4)) |
| 160 | ltm | `default_node_monitor` rule → ltm_rule | confirmed, targets differ | default-node-monitor rule names LTM monitors (node-applicable), sentinel `none`; not an iRule ([O1](#o1)) |
| 161 | ltm | `dns_hpke_key` profile → ltm_profile_analytics … (73 kinds) | confirmed, targets differ | target is ltm dns hpke profile; ltm profile http refused ([O4](#o4)) |
| 219 | ltm | `policy` policy → ltm_policy | confirmed, targets differ | `asm enable policy` names an ASM policy; an LTM policy is refused ([O4](#o4)) |
| 231–232 | ltm | `pool` profiles → ltm_profile_analytics … (73 kinds); `pool` profiles [members] → ltm_profile_analytics … (73 kinds) | confirmed, targets differ | targets are net tunnel profiles (ipip, gre); LTM profiles refused (profile_FK) ([O4](#o4)) |
| 260 | ltm | `virtual` service-policy → security_firewall_policy, ltm_policy | confirmed, targets differ | target is net service-policy (service_policy_FK); LTM pool and LTM policy refused ([O7](#o7)) |
| 152 | ltm | `auth_profile` rule → ltm_rule | needs verification | ltm auth profile could not be loaded (LDAP authentication not licensed) ([O6](#o6)) |
| 155–156 | ltm | `cipher_group` exclude → ltm_rule; `cipher_group` require → ltm_rule | needs verification | exclude/require names are not checked at load (missing and wrong-kind accepted); man names cipher rules ([O4](#o4)) |
| 158 | ltm | `classification_ce` policies → ltm_policy | needs verification | classification not measured |
| 163 | ltm | `lsn_pool` profile [pcp] → ltm_profile_analytics … (73 kinds) | confirmed, targets differ | pcp.profile names an `ltm profile pcp` only; an http profile and a monitor are refused; top-level `profile` refused ([O13](#o13)) |
| 165–167, 173–175, 178–179 | ltm | 3 kinds; pool, profiles, rules → ltm_profile_analytics … (73 kinds); ltm_rule; ltm_snatpool, ltm_lsn_pool | confirmed | diameter, mqtt and sip transport-config: profiles (message-routing session profiles; an LTM http profile and `ltm profile mqtt` refused as transport-config profiles), rules (iRule), source-address-translation pool (snatpool; LTM pool refused; lsn-pool accepted with CGNAT) ([O9](#o9), [O13](#o13)) |
| 188, 201 | ltm | `monitor_module_score` pool → ltm_pool; `monitor_virtual_location` pool → ltm_pool | needs verification | pool name is not checked at load (missing and wrong-kind accepted) ([O3](#o3)) |
| 249, 251 | ltm | `virtual` fw-enforced-policy → security_firewall_policy, ltm_policy; `virtual` fw-staged-policy → security_firewall_policy, ltm_policy | confirmed, targets differ | firewall policy accepted; NAT policy and LTM policy refused (FK), so ltm_policy is not a target ([O7](#o7), [O11](#o11)) |
| 254 | ltm | `virtual` policy [security-nat-policy] → security_nat_policy, ltm_policy | confirmed, targets differ | NAT policy accepted; firewall policy and LTM policy refused (security_nat_policy_FK) ([O7](#o7), [O11](#o11)) |
| 153, 162, 177, 205–207, 230, 233–234, 245, 262 | ltm | 7 kinds; persist, persistence, search-type, session, state → auth_user; ltm_persistence_cookie … (11 kinds) | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 157, 242–244 | ltm | `cipher_rule` edit → ltm_rule; `rule` edit → ltm_rule; `rule` generate → ltm_rule; `rule` mv → ltm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 159, 247 | ltm | `classification_urldb_feed_list` user → auth_user; `tacdb_customdb` user → auth_user | historical only | value is a string, enum, number or address, not an object name (credential or user string) ([O6](#o6)) |
| 181–187, 189–200, 202 | ltm | 20 kinds; username → auth_user | historical only | value is a string, enum, number or address, not an object name (http, ftp, mssql accept an unknown user) ([O6](#o6)) |
| 209 | ltm | `persistence_persist_records` pool → ltm_pool | historical only | persist-records is a display/delete query filter ([O8](#o8)) |
| 211, 213, 215–217, 221, 223–224, 226–227 | ltm | one kind; by, connection, http-cookie, http-user-agent, internal, route-domain, universal, username … → auth_user; net_route_domain; net_vlan | historical only | policy condition operand or keyword (numbers, strings), not an object name ([O4](#o4)) |
| 218 | ltm | `policy` persist → ltm_persistence_cookie … (11 kinds) | historical only | persist action takes a method keyword, not a persistence profile ([O4](#o4)) |
| 235–236 | ltm | `profile_mssql` read-pool → ltm_pool; `profile_mssql` write-pool → ltm_pool | historical only | `ltm profile mssql` is not a 21.1 tmsh component (man page still shipped) ([O6](#o6)) |
| 250, 252, 259 | ltm | `virtual` fw-enforced-policy-rules → ltm_rule; `virtual` fw-staged-policy-rules → ltm_rule; `virtual` security-nat-rules → ltm_rule | historical only | show/reset-stats only, not configuration ([O7](#o7)) |
| 253 | ltm | `virtual` persist [metadata] → ltm_persistence_cookie … (11 kinds) | historical only | metadata entries do not take persist ([O7](#o7)) |
| 258 | ltm | `virtual` security-nat-policy → security_nat_policy | historical only | block property; the reference is the nested `policy` (row 254) ([O7](#o7)) |
| 272, 274, 286, 293 | net | `packet_filter` vlan → net_vlan; `packet_filter_trusted` vlans → net_vlan; `router_advertisement` vlan → net_vlan; `self` vlan → net_vlan | confirmed | vlan; missing and wrong-kind refused ([O5](#o5)) |
| 278 | net | `route` pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind refused ([O5](#o5)) |
| 285, 292 | net | `route_domain` service-policy → security_firewall_policy, ltm_policy; `self` service-policy → security_firewall_policy, ltm_policy | confirmed, targets differ | target is net service-policy (service_policy_FK); LTM pool and LTM policy refused ([O7](#o7)) |
| 294 | net | `stp` vlans → net_vlan | confirmed | vlan; vlan group, missing and wrong-kind refused; measured on the existing `cist` instance (a new instance is refused in the unit's STP mode) ([O9](#o9)) |
| 264 | net | `bwc_policy` vlans → net_vlan | historical only | `net bwc policy` has no vlans property (refused as unknown); the man page's `vlans` is in its virtual-server example ([O9](#o9)) |
| 279, 281, 288, 290 | net | `route_domain` fw-enforced-policy → security_firewall_policy, ltm_policy; `route_domain` fw-staged-policy → security_firewall_policy, ltm_policy; `self` fw-enforced-policy → security_firewall_policy, ltm_policy; `self` fw-staged-policy → security_firewall_policy, ltm_policy | confirmed, targets differ | firewall policy accepted; NAT policy and LTM policy refused (FK), so ltm_policy is not a target ([O7](#o7), [O11](#o11)) |
| 283 | net | `route_domain` security-nat-policy → security_nat_policy | confirmed | NAT policy; firewall policy and missing names refused (security_nat_policy_FK) ([O11](#o11)) |
| 263, 266 | net | `bwc_policy` partition [net] → auth_partition; `bwc_traffic_group` net → cm_traffic_group | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 265, 267, 295–296 | net | `bwc_traffic_group` edit → cm_traffic_group; `fdb_vlan` edit → net_vlan; `vlan` edit → net_vlan; `vlan_group` edit → net_vlan, net_vlan_group | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 268–269, 287 | net | `ipsec_ike_peer` my-id-type → auth_user; `ipsec_ike_peer` peers-id-type → auth_user; `self` address-source → auth_user | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 270–271, 276 | net | `ipsec_ike_sa` route-domain → net_route_domain; `ipsec_ipsec_sa` route-domain → net_route_domain; `packet_tester_security` src-vlan → net_vlan | historical only | command or display filter, not stored configuration ([O8](#o8)) |
| 273, 275 | net | `packet_filter` vlan [create] → net_vlan; `packet_filter_trusted` vlans [modify] → net_vlan | historical only | section is a man-page command or example word, not a configuration block (top-level row is confirmed) ([O5](#o5)) |
| 277 | net | `route` gw → net_self, net_route, ltm_virtual_address | historical only | gateway is an IP address; an object name is refused ([O5](#o5)) |
| 280, 282, 284, 289, 291 | net | 2 kinds; fw-enforced-policy-rules, fw-staged-policy-rules, security-nat-rules → ltm_rule | historical only | show/reset-stats only, not configuration ([O7](#o7)) |
| 297, 300 | pem | `forwarding_endpoint` pool → ltm_pool; `interception_endpoint` pool → ltm_pool | confirmed | LTM pool; snatpool, missing and wrong-kind refused ([O12](#o12)) |
| 303, 306 | pem | `policy` from-vlan [flow-info-filters] → net_vlan; `service_chain_endpoint` from-vlan [service-endpoints] → net_vlan | confirmed | vlan at rules.<r>.flow-info-filters.<f>.from-vlan and service-endpoints.<e>.from-vlan; missing and wrong-kind refused ([O12](#o12)) |
| 307 | pem | `subscriber` policies → pem_policy | confirmed | PEM policy; sentinel `default`; LTM policy refused ([O12](#o12)) |
| 298 | pem | `forwarding_endpoint` snat-pool → ltm_pool | confirmed, targets differ | target is an LTM snatpool; an LTM pool is refused ([O12](#o12)) |
| 299, 304 | pem | `global_settings_policy` mandatory-action-list → ltm_rule; `policy` l2-endpoint [flow-info-filters] → net_vlan | historical only | value is an enum: mandatory-action-list takes action keywords (`report-flow`), l2-endpoint is `disabled` or `vlan` ([O12](#o12)) |
| 301–302 | pem | `irule` edit → ltm_rule; `irule` when [modify] → ltm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 305, 308 | pem | `protocol_radius_avp` data-type → auth_user; `subscriber_attribute` well-known-attr-id → auth_user | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 309–312, 314–315, 317–319, 321–322 | saas | 4 kinds; api-domain-pool, api-svc-domain-pool, bas-domain-pool, domain-pool, mobile-shape-protection-pool, proxy-pool, shape-protection-pool, telemetry-domain-pool → ltm_pool | needs verification | SaaS profile not measured |
| 313, 316, 320 | saas | `ati_profile` partition → auth_partition; `bd_profile` partition → auth_partition; `csd_profile` partition → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 324–325, 327 | security | `anti_fraud_profile` alert-pool → ltm_pool; `anti_fraud_profile` cloud-service-pool → ltm_pool; `anti_fraud_profile` pool [server-side-missing-components] → ltm_pool | needs verification | FPS not provisioned |
| 329 | security | `debug_register` vlan [source] → net_vlan | confirmed | vlan at `security debug register r1`…`r4` source.vlan; missing and wrong-kind refused ([O11](#o11)) |
| 328 | security | `blacklist_publisher_profile` traffic-group → cm_traffic_group | historical only | deprecated on 21.1: any name is accepted with a warning and the value is reset to none ([O11](#o11)) |
| 333, 353, 361, 391, 401 | security | 5 kinds; vlans → net_vlan | confirmed | vlan at rules.<r>.source.vlans (firewall policy, rule list, NAT policy; vlan groups also accepted), entries.<e>.source.vlans (DoS network whitelist) and zone vlans; missing and wrong-kind refused ([O11](#o11)) |
| 345 | security | `firewall_management_ip_rules` vlans [source] → net_vlan | historical only | management-ip-rules source has no vlans property ([O11](#o11)) |
| 338, 352, 360 | security | `firewall_global_rules` service-policy → security_firewall_policy, ltm_policy; `firewall_policy` service-policy → security_firewall_policy, ltm_policy; `firewall_rule_list` service-policy → security_firewall_policy, ltm_policy | confirmed, targets differ | target is net service-policy (service_policy_FK), at rules.<r>.service-policy for policy and rule list; a firewall policy is refused ([O11](#o11)) |
| 351 | security | `firewall_policy` rule-list → ltm_rule | confirmed, targets differ | target is a firewall rule list at rules.<r>.rule-list; an iRule and a firewall policy are refused ([O11](#o11)) |
| 343, 358 | security | `firewall_management_ip_rules` rule-list → ltm_rule; `firewall_rule_list` rule-list → ltm_rule | historical only | rule-list rules have no rule-list property; management-ip-rules looks up a rule list but refuses every one (01071763) ([O11](#o11)) |
| 348, 355 | security | `firewall_policy` irule → ltm_rule; `firewall_rule_list` irule → ltm_rule | confirmed | iRule at rules.<r>.irule (top-level refused); sentinel `none`; missing and wrong-kind refused ([O11](#o11)) |
| 388, 390 | security | `nat_policy` pool [next-hop] → ltm_pool; `nat_policy` vlan [next-hop] → net_vlan | confirmed | rules.<r>.next-hop: vlan checked (next_hop_vlan_FK); pool not checked (missing and wrong-kind names stored) but an existing LTM pool is tracked ([O11](#o11)) |
| 393 | security | `packet_filter_default_rules` policy → ltm_policy | confirmed, targets differ | target is a security packet-filter policy (eh_filter_policyFK); LTM and firewall policies refused ([O11](#o11)) |
| 394 | security | `packet_filter_default_rules` policy [security] → ltm_policy | historical only | section is the module word, not a block; the reference is row 393 ([O11](#o11)) |
| 323, 326, 331, 364–365, 389, 396–397, 399 | security | 7 kinds; action, auto-update-interval, generic-malware, last-updated-time, origin, password, silverline, type … → auth_partition; auth_user; net_vlan | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 330, 335, 339 | security | `device_device_context` nat-rules → ltm_rule; `firewall_global_rules` enforced-policy-rules → ltm_rule; `firewall_global_rules` staged-policy-rules → ltm_rule | historical only | show/reset-stats only, not configuration ([O7](#o7)) |
| 332, 398 | security | `dos_dynamic_signatures` partition → auth_partition; `protocol_inspection_service` partition → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 334, 336, 340, 347, 354, 362–363, 392, 400 | security | 7 kinds; edit, reset-stats, run → auth_user; ltm_rule; net_route_domain | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 337, 344, 359, 395 | security | `firewall_global_rules` security → ltm_rule; `firewall_management_ip_rules` security → ltm_rule; `firewall_rule_list` security → ltm_rule; `packet_filter_default_rules` security → ltm_rule | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 341–342, 349–350, 356–357, 386–387 | security | 4 kinds; place-after, place-before → ltm_rule | historical only | place-after/place-before name a sibling firewall rule, not an iRule ([O8](#o8)) |
| 346, 366 | security | `firewall_matching_rule` vlan → net_vlan; `ip_intelligence_info` route-domain → net_route_domain | historical only | command or display filter, not stored configuration ([O8](#o8)) |
| 367–384 | security | one kind; field-list, timestamp, type → auth_user; ltm_rule; net_route_domain | historical only | log-profile format fields and keywords, not object names ([O8](#o8)) |
| 385 | security | `nat_policy` gw [next-hop] → net_self, net_route, ltm_virtual_address | historical only | next-hop gw is an IP address ([O8](#o8)) |
| 405, 409–410 | sys | `crypto_cert_validator_ocsp` proxy-server-pool → ltm_pool; `ha_group` pools → ltm_pool; `internal_proxy` proxy-server-pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind refused ([O5](#o5)) |
| 408 | sys | `folder` device-group → cm_device_group | confirmed | cm device-group; sentinel `default`; `none`/`non-default` constrained ([O5](#o5)) |
| 402 | sys | `application_service` device-group → cm_device_group | confirmed | cm device-group; missing and wrong-kind refused at create (verify accepts any name) ([O9](#o9)) |
| 403 | sys | `application_template` pool → ltm_pool | historical only | `pool` appears in template example text ([O8](#o8)) |
| 404, 412 | sys | `config` gateway [sys] → net_self, net_route, ltm_virtual_address; `log` security → auth_user | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 406 | sys | `failover` traffic-group → cm_traffic_group | historical only | command or display filter, not stored configuration ([O8](#o8)) |
| 407, 411 | sys | `file_rewrite_rule` edit → ltm_rule; `ipfix_irules` reset-stats → ltm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 413–414 | sys | `log_config_filter` icrd → ltm_rule; `log_config_filter` rewrite → ltm_rule | historical only | log filter source keywords, not iRules ([O8](#o8)) |
| 415, 417–418 | sys | `management_proxy_config` username → auth_user; `smtp_server` username → auth_user; `snmp` username [users] → auth_user | historical only | value is a string, enum, number or address, not an object name (credential or user string) ([O6](#o6)) |
| 416 | sys | `management_route` gateway → net_self, net_route, ltm_virtual_address | historical only | gateway is an IP address (man page; `net route gw` refuses an object name, [O5](#o5)) ([O8](#o8)) |
| 419 | vcmp | `guest` vlans → net_vlan | needs verification | vCMP guest needs vCMP-capable hardware |
| 420 | wam | `policy` partition → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 421 | wam | `policy` path-segment [cache-content] → auth_user | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |

## Priority: monitor `none` and LTM monitor section selection

| Module | Kind | Property | Section path | Accepted on 21.1 | Sentinels and aliases | Evidence |
|---|---|---|---|---|---|---|
| ltm | `ltm pool` | `monitor` | `ltm pool <p> { monitor <rule> }` | LTM monitor instances usable on pool members: stock `http`, `tcp`, `gateway_icmp`, `inband`, a custom `http` with `destination *:80`. Refused: `icmp` type, stock or custom ("can only be applied to node addresses", 01070587); stock `module_score` ("Cannot use default monitor template", 01070712); any non-monitor name ("monitor template … was not found", 01070022) | `none`, `"none"` and `/Common/none` are accepted and stored as `monitor none`; `default` is accepted and stored as `monitor none`; `none` is refused inside an `and` or `min` rule; `/Common/default` and `/<other folder>/none` are refused as missing monitors | [O1](#o1), [O2](#o2) |
| ltm | `ltm pool` member | `monitor` | `ltm pool <p> { members { <addr:port> { monitor <rule> } } }` | as for the pool (icmp refused, gateway_icmp accepted) | `none` and `/Common/none` stored as `monitor none`; `default` removes the member rule (nothing listed); `default` is refused inside `and` and `min` | [O1](#o1), [O2](#o2) |
| ltm | `ltm node` | `monitor` | `ltm node <n> { monitor <rule> }` | monitors usable on node addresses: `icmp`, `gateway_icmp`, a custom `http` with `destination *:80`. Stock `http` (destination `*:*`) refused ("can only be applied to pool members", 01070588) | `none` and `/Common/none` stored as `monitor none`; `default` stored as `monitor default` | [O1](#o1), [O2](#o2) |
| ltm | `ltm default-node-monitor` | `rule` | `ltm default-node-monitor { rule <rule> }` | the same node-applicable monitors; stock `http` refused (01070588); an iRule name (`/Common/_sys_https_redirect`) refused as a missing monitor | `none` | [O1](#o1) |

Rule grammar on all four paths: one name; `A and B` (a repeated name is accepted); `min N of { A B }` with
`N` no larger than the count. `require N from M { … }` is refused on all three of pool, member and node. Inside
`min … { }` the word `and` is read as a monitor name, so the manual's own example `monitor min 1 of {http and https}`
is refused ("The monitor template and was not found"). Monitor names may be relative (`http and tcp`). The words
`none`, `default` and `min` cannot be used as monitor names: `ltm monitor http /Common/none` is refused as read-only
(01070597), `/Common/default` and `/Common/min` as invalid names (01070088). A built-in `ltm monitor none none` object
exists and lists with `destination *:ircu-2`.

Wrong-section controls: `monitor` on `ltm virtual`, `monitor` inside a member's `fqdn { }` block and `monitors` on a
pool are each refused as an unknown property. Tracking: a monitor named in a pool `min` rule, a member rule or a node
`and` rule cannot be deleted while in use (01070083).

Authored descriptor facts for item 119 (not changed here): `ltm_pool` has three `monitor` descriptors (one nested in
the `members` block, one top-level with `in_sections: ["members"]`, one top-level unsectioned), so a cohort that
requires a unique descriptor per section cannot choose; 21.1 has exactly two paths. The pool descriptors have
`allow_none: false` though `none` is accepted on both paths; the node descriptor has `allow_none: true`. The
`ltm_default_node_monitor` `rule` descriptor targets `ltm_rule` and `ltm_rule_profiler`; 21.1 takes monitors there.
The GTM monitor rows (115, 145, 146, 149, whose historical targets include `gtm_monitor_none`) were not measured.

GTM monitor rules (second pass, GTM provisioned; [O10](#o10)):

| Module | Kind | Property | Section path | Accepted on 21.1 | Sentinels and aliases | Evidence |
|---|---|---|---|---|---|---|
| gtm | `gtm server` | `monitor` | `gtm server <s> { monitor <rule> }` | GTM monitors: stock `http`, `tcp`, `gateway_icmp`, a custom `gtm monitor http`. Refused: stock `bigip` on a generic-host server ("invalid type", 01071033); LTM-only (`inband`) and custom LTM monitors and non-monitor names ("monitor template … was not found", 01070022) | `none` and `"none"` accepted and stored as `monitor none`; `/Common/none` refused ("invalid type", 01071033); `default` refused as a missing monitor | [O10](#o10) |
| gtm | `gtm server` virtual server | `monitor` | `gtm server <s> { virtual-servers { <vs> { monitor <rule> } } }` | as for the server (`bigip` refused, 01071034) | as for the server | [O10](#o10) |
| gtm | `gtm link` | `monitor` | `gtm link <l> { monitor <rule> }` | only monitors that apply to addresses: `gateway_icmp`. Stock `http`, a custom `http` (both destination `*:*`), `bigip` and any `and`/`min` rule of them refused ("can only be applied to pool members", 01070588) | `none` and `"none"` accepted; `/Common/none` refused ("invalid type"); `default` refused | [O10](#o10) |
| gtm | `gtm pool a`, `gtm pool aaaa` | `monitor` | `gtm pool a <p> { monitor <rule> }` | GTM monitors including `bigip`; LTM-only, custom LTM and non-monitor names refused | `none` and `"none"` accepted (stored `none`); `/Common/none` refused ("Cannot assign a 'none' monitor to a GTM Pool", 01071628); `default` accepted and stored as `monitor default` | [O10](#o10) |
| gtm | `gtm pool a` member | `monitor` | `gtm pool a <p> { members { <server>:<vs> { monitor <rule> } } }` | as for the pool | `none`, `"none"` and `/Common/none` all accepted and stored as `monitor none`; `default` accepted and stored as `monitor default` | [O10](#o10) |

Rule grammar on the GTM paths: one name, `A and B`, and `min N of { … }` are accepted (not on a link, where the http
and tcp operands are refused as above); `require N from M { … }` is refused ("a require rule can only specify one
monitor" on servers and pools, "may not be specified" on links); `none` is refused inside `and`, `min` and `require`.
`gtm pool cname` has no `monitor` property (wrong-section control). Tracking: a custom GTM monitor named in a pool
`min` rule cannot be deleted while in use (01070083). A built-in `gtm monitor none none` object exists, as on LTM, but
it is not a usable monitor target on pools, servers or links: the reference is the sentinel.

## Observations

### O1

LTM monitor rules: pool, pool member, node and default-node-monitor (verify only).

```text
VERIFY [pool monitor /Common/http] ltm pool /Common/bnc5_p { monitor /Common/http } -> rc=0 
VERIFY [pool monitor http] ltm pool /Common/bnc5_p { monitor http } -> rc=0 
VERIFY [pool monitor none] ltm pool /Common/bnc5_p { monitor none } -> rc=0 
VERIFY [pool monitor /Common/none] ltm pool /Common/bnc5_p { monitor /Common/none } -> rc=0 
VERIFY [pool monitor "none"] ltm pool /Common/bnc5_p { monitor "none" } -> rc=0 
VERIFY [pool monitor /Common/bnc5_missing] ltm pool /Common/bnc5_p { monitor /Common/bnc5_missing } -> rc=1 01070022:3: The monitor template /Common/bnc5_missing was not found.
VERIFY [pool monitor /Common/clientssl] ltm pool /Common/bnc5_p { monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [pool monitor /Common/tcp] ltm pool /Common/bnc5_p { monitor /Common/tcp } -> rc=0 
VERIFY [pool monitor /Common/http and /Common/tcp] ltm pool /Common/bnc5_p { monitor /Common/http and /Common/tcp } -> rc=0 
VERIFY [pool monitor /Common/http and none] ltm pool /Common/bnc5_p { monitor /Common/http and none } -> rc=1 Syntax Error:(line 1) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool monitor min 1 of { /Common/http /Common/tcp }] ltm pool /Common/bnc5_p { monitor min 1 of { /Common/http /Common/tcp } } -> rc=0 
VERIFY [pool monitor min 1 of { none }] ltm pool /Common/bnc5_p { monitor min 1 of { none } } -> rc=1 Syntax Error:(line 1) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool monitor min 1 of { /Common/http none }] ltm pool /Common/bnc5_p { monitor min 1 of { /Common/http none } } -> rc=1 Syntax Error:(line 1) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool monitor min 2 of { /Common/http }] ltm pool /Common/bnc5_p { monitor min 2 of { /Common/http } } -> rc=1 Syntax Error:(line 1) invalid monitor rule, "min" must be less than or equal to the number of monitors
VERIFY [pool monitor min 1 of { /Common/clientssl }] ltm pool /Common/bnc5_p { monitor min 1 of { /Common/clientssl } } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [pool monitor /Common/icmp] ltm pool /Common/bnc5_p { monitor /Common/icmp } -> rc=1 01070587:7: The requested monitor rule (/Common/icmp on pool /Common/bnc5_p) can only be applied to node addresses.
VERIFY [pool monitor /Common/gateway_icmp] ltm pool /Common/bnc5_p { monitor /Common/gateway_icmp } -> rc=0 
VERIFY [pool monitor /Common/inband] ltm pool /Common/bnc5_p { monitor /Common/inband } -> rc=0 
VERIFY [pool monitor /Common/module_score] ltm pool /Common/bnc5_p { monitor /Common/module_score } -> rc=1 01070712:3: Cannot use default monitor template (/Common/module_score)
VERIFY [pool monitor /Common/http and /Common/http] ltm pool /Common/bnc5_p { monitor /Common/http and /Common/http } -> rc=0 
VERIFY [pool monitor /Common/__tcl_lsp_evtflow_efe_tcp_pool] ltm pool /Common/bnc5_p { monitor /Common/__tcl_lsp_evtflow_efe_tcp_pool } -> rc=1 01070022:3: The monitor template /Common/__tcl_lsp_evtflow_efe_tcp_pool was not found.
VERIFY [member monitor /Common/http] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/http } } } -> rc=0 
VERIFY [member monitor none] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor none } } } -> rc=0 
VERIFY [member monitor /Common/none] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/none } } } -> rc=0 
VERIFY [member monitor default] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor default } } } -> rc=0 
VERIFY [member monitor /Common/bnc5_missing] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/bnc5_missing } } } -> rc=1 01070022:3: The monitor template /Common/bnc5_missing was not found.
VERIFY [member monitor /Common/clientssl] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/clientssl } } } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [member monitor min 1 of { /Common/http /Common/tcp }] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor min 1 of { /Common/http /Common/tcp } } } } -> rc=0 
VERIFY [member monitor /Common/http and /Common/tcp] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/http and /Common/tcp } } } -> rc=0 
VERIFY [member monitor /Common/icmp] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/icmp } } } -> rc=1 01070587:7: The requested monitor rule (/Common/icmp on pool ) can only be applied to node addresses.
VERIFY [member monitor /Common/gateway_icmp] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/gateway_icmp } } } -> rc=0 
VERIFY [node monitor /Common/icmp] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/icmp } -> rc=0 
VERIFY [node monitor /Common/http] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/http } -> rc=1 01070588:7: The requested monitor rule (/Common/http) can only be applied to pool members.
VERIFY [node monitor none] ltm node /Common/bnc5_n { address 192.0.2.51 monitor none } -> rc=0 
VERIFY [node monitor /Common/none] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/none } -> rc=0 
VERIFY [node monitor default] ltm node /Common/bnc5_n { address 192.0.2.51 monitor default } -> rc=0 
VERIFY [node monitor /Common/bnc5_missing] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/bnc5_missing } -> rc=1 01070022:3: The monitor template /Common/bnc5_missing was not found.
VERIFY [node monitor /Common/clientssl] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [node monitor min 1 of { /Common/icmp /Common/gateway_icmp }] ltm node /Common/bnc5_n { address 192.0.2.51 monitor min 1 of { /Common/icmp /Common/gateway_icmp } } -> rc=0 
VERIFY [node monitor /Common/icmp and /Common/gateway_icmp] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/icmp and /Common/gateway_icmp } -> rc=0 
VERIFY [node monitor /Common/gateway_icmp] ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/gateway_icmp } -> rc=0 
VERIFY [wrong-section virtual monitor] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 monitor /Common/http } -> rc=1 Syntax Error:(line 1) "monitor" unknown property
VERIFY [wrong-section member fqdn monitor] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 fqdn { monitor /Common/http } } } } -> rc=1 Syntax Error:(line 1) "monitor" unknown property
VERIFY [wrong-section pool monitors] ltm pool /Common/bnc5_p { monitors /Common/http } -> rc=1 Syntax Error:(line 1) "monitors" unknown property
VERIFY [dnm rule /Common/icmp] ltm default-node-monitor { rule /Common/icmp } -> rc=0 
VERIFY [dnm rule none] ltm default-node-monitor { rule none } -> rc=0 
VERIFY [dnm rule /Common/icmp and /Common/gateway_icmp] ltm default-node-monitor { rule /Common/icmp and /Common/gateway_icmp } -> rc=0 
VERIFY [dnm rule min 1 of { /Common/icmp /Common/gateway_icmp }] ltm default-node-monitor { rule min 1 of { /Common/icmp /Common/gateway_icmp } } -> rc=0 
VERIFY [dnm rule /Common/bnc5_missing] ltm default-node-monitor { rule /Common/bnc5_missing } -> rc=1 01070022:3: The monitor template /Common/bnc5_missing was not found.
VERIFY [dnm rule /Common/clientssl] ltm default-node-monitor { rule /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [dnm rule /Common/_sys_https_redirect] ltm default-node-monitor { rule /Common/_sys_https_redirect } -> rc=1 01070022:3: The monitor template /Common/_sys_https_redirect was not found.
VERIFY [node custom http alias port] ltm monitor http /Common/bnc5_mh { defaults-from /Common/http destination *:80 } ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/bnc5_mh } -> rc=0 
VERIFY [pool custom http alias port] ltm monitor http /Common/bnc5_mh { defaults-from /Common/http destination *:80 } ltm pool /Common/bnc5_p { monitor /Common/bnc5_mh } -> rc=0 
VERIFY [pool custom icmp] ltm monitor icmp /Common/bnc5_mi { defaults-from /Common/icmp } ltm pool /Common/bnc5_p { monitor /Common/bnc5_mi } -> rc=1 01070587:7: The requested monitor rule (/Common/bnc5_mi on pool /Common/bnc5_p) can only be applied to node addresses.
VERIFY [node custom icmp] ltm monitor icmp /Common/bnc5_mi { defaults-from /Common/icmp } ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/bnc5_mi } -> rc=0 
VERIFY [pool monitor default] ltm pool /Common/bnc5_p { monitor default } -> rc=0 
VERIFY [pool require] ltm pool /Common/bnc5_p { monitor require 1 from 2 { /Common/http /Common/tcp } } -> rc=1 Syntax Error:(line 1) "require" invalid argument, "require" may not be specified
VERIFY [member require] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor require 1 from 2 { /Common/http /Common/tcp } } } } -> rc=1 Syntax Error:(line 1) "require" invalid argument, "require" may not be specified
VERIFY [node require] ltm node /Common/bnc5_n { address 192.0.2.51 monitor require 1 from 2 { /Common/icmp /Common/gateway_icmp } } -> rc=1 Syntax Error:(line 1) "require" invalid argument, "require" may not be specified
VERIFY [and wrong-kind 2nd] ltm pool /Common/bnc5_p { monitor /Common/http and /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [member default and http] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor default and /Common/http } } } -> rc=1 Syntax Error:(line 1) "and" unknown property
VERIFY [create http named none] ltm monitor http /Common/none { defaults-from /Common/http } -> rc=1 01070597:3: Monitor /Common/none is read only.
VERIFY [create http named default] ltm monitor http /Common/default { defaults-from /Common/http } -> rc=1 01070088:3: The requested object name (/Common/default) is invalid.
VERIFY [create http named min] ltm monitor http /Common/min { defaults-from /Common/http } -> rc=1 01070088:3: The requested object name (/Common/min) is invalid.
VERIFY [pool monitor min (bare name)] ltm pool /Common/bnc5_p { monitor min } -> rc=1 Syntax Error:(line 1) "}" invalid value, must be between 1 and 65535
VERIFY [pool monitor /Common/default] ltm pool /Common/bnc5_p { monitor /Common/default } -> rc=1 01070022:3: The monitor template /Common/default was not found.
VERIFY [pool monitor /Other/none] ltm pool /Common/bnc5_p { monitor /bnc5_nofolder/none } -> rc=1 01070022:3: The monitor template /bnc5_nofolder/none was not found.
VERIFY [pool monitor min 1 of single] ltm pool /Common/bnc5_p { monitor min 1 of { /Common/http } } -> rc=0 
VERIFY [pool monitor relative and] ltm pool /Common/bnc5_p { monitor http and tcp } -> rc=0 
VERIFY [pool monitor min 1 of default] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor min 1 of { default /Common/http } } } } -> rc=1 01070022:3: The monitor template default was not found.
VERIFY [pool man example min-of-and] ltm pool /Common/bnc5_p { monitor min 1 of { http and https } } -> rc=1 01070022:3: The monitor template and was not found.
VERIFY [dnm rule http (pool-member-only type)] ltm default-node-monitor { rule /Common/http } -> rc=1 01070588:7: The requested monitor rule (/Common/http) can only be applied to pool members.
VERIFY [node monitor min 1 of default] ltm node /Common/bnc5_n { address 192.0.2.51 monitor min 1 of { default } } -> rc=1 01070022:3: The monitor template default was not found.
```

### O2

Committed objects, read back and deleted.

```text
ABSENT-BEFORE ok: ltm pool /Common/bnc5_p, ltm node /Common/bnc5_n, ltm node /Common/192.0.2.50
MERGE ltm pool /Common/bnc5_p { monitor default } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p monitor
ltm pool bnc5_p {
    monitor none
}
MERGE ltm pool /Common/bnc5_p { monitor /Common/none } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p monitor
ltm pool bnc5_p {
    monitor none
}
MERGE ltm pool /Common/bnc5_p { monitor none } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p monitor
ltm pool bnc5_p {
    monitor none
}
MERGE ltm pool /Common/bnc5_p { monitor min 1 of { http tcp } } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p monitor
ltm pool bnc5_p {
    monitor min 1 of { http tcp }
}
MERGE ltm pool /Common/bnc5_p { members replace-all-with { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/none } } monitor http } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p members { monitor } monitor
Syntax Error: properties must be enclosed in braces  [listing command quoted wrongly over ssh; the member result is in the second run]
MERGE ltm pool /Common/bnc5_p { members replace-all-with { 192.0.2.50:80 { address 192.0.2.50 monitor default } } } -> rc=0
LIST $ tmsh -q list ltm pool /Common/bnc5_p members { monitor }
Syntax Error: properties must be enclosed in braces  [listing command quoted wrongly over ssh; the member result is in the second run]
MERGE ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/none } -> rc=0
LIST $ tmsh -q list ltm node /Common/bnc5_n monitor
ltm node bnc5_n {
    monitor none
}
MERGE ltm node /Common/bnc5_n { address 192.0.2.51 monitor default } -> rc=0
LIST $ tmsh -q list ltm node /Common/bnc5_n monitor
ltm node bnc5_n {
    monitor default
}
APPLIANCE $ tmsh list/show ltm monitor none none
ltm monitor none none {
    destination *:ircu-2
}
Syntax Error: "none" unexpected argument  [`show ltm monitor none` is not a command]
CLEANUP left: []
ABSENT-AFTER ltm pool /Common/bnc5_p: True
ABSENT-AFTER ltm node /Common/bnc5_n: True
ABSENT-AFTER ltm node /Common/192.0.2.50: True
```

```text
ABSENT-BEFORE ok: ltm pool /Common/bnc5_p, ltm node /Common/bnc5_n, ltm node /Common/192.0.2.50, ltm monitor http /Common/bnc5_mh, ltm monitor gateway-icmp /Common/bnc5_mg
MERGE ltm monitor http /Common/bnc5_mh { defaults-from /Common/http destination *:80 } ltm monitor gateway-icmp /Common/bnc5_mg { defaults-from /Common/gateway_icmp } -> rc=0
MERGE ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/none } } monitor min 1 of { /Common/bnc5_mh /Common/tcp } } -> rc=0
APPLIANCE $ tmsh -q list ltm pool /Common/bnc5_p
ltm pool bnc5_p {
    members {
        192.0.2.50:http {
            address 192.0.2.50
            monitor none
            session monitor-enabled
        }
    }
    monitor min 1 of { bnc5_mh tcp }
}
rc=0
APPLIANCE $ tmsh -q delete ltm monitor http /Common/bnc5_mh
01070083:3: Monitor /Common/bnc5_mh is in use.
rc=1
MERGE ltm pool /Common/bnc5_p { members replace-all-with { 192.0.2.50:80 { address 192.0.2.50 monitor /Common/bnc5_mg } } monitor none } -> rc=0
APPLIANCE $ tmsh -q list ltm pool /Common/bnc5_p
ltm pool bnc5_p {
    members {
        192.0.2.50:http {
            address 192.0.2.50
            monitor bnc5_mg
            session monitor-enabled
            state checking
        }
    }
}
rc=0
APPLIANCE $ tmsh -q delete ltm monitor gateway-icmp /Common/bnc5_mg
01070083:3: Monitor /Common/bnc5_mg is in use.
rc=1
MERGE ltm pool /Common/bnc5_p { members replace-all-with { 192.0.2.50:80 { address 192.0.2.50 monitor default } } } -> rc=0
APPLIANCE $ tmsh -q list ltm pool /Common/bnc5_p
ltm pool bnc5_p {
    members {
        192.0.2.50:http {
            address 192.0.2.50
        }
    }
}
rc=0
MERGE ltm node /Common/bnc5_n { address 192.0.2.51 monitor /Common/bnc5_mh and /Common/icmp } -> rc=0
APPLIANCE $ tmsh -q list ltm node /Common/bnc5_n monitor
ltm node bnc5_n {
    monitor bnc5_mh and icmp
}
rc=0
APPLIANCE $ tmsh -q delete ltm monitor http /Common/bnc5_mh
01070083:3: Monitor /Common/bnc5_mh is in use.
rc=1
CLEANUP left: []
ABSENT-AFTER ltm pool /Common/bnc5_p: True
ABSENT-AFTER ltm node /Common/bnc5_n: True
ABSENT-AFTER ltm node /Common/192.0.2.50: True
ABSENT-AFTER ltm monitor http /Common/bnc5_mh: True
ABSENT-AFTER ltm monitor gateway-icmp /Common/bnc5_mg: True
```

### O3

Pool and SNAT pool references (verify only).

```text
VERIFY [mr-generic-peer pool pos] ltm pool /Common/bnc5_tp { } ltm message-routing generic peer /Common/bnc5_mp { pool /Common/bnc5_tp } -> rc=0 
VERIFY [mr-generic-peer pool missing] ltm message-routing generic peer /Common/bnc5_mp { pool /Common/bnc5_missing } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/bnc5_missing.
VERIFY [mr-generic-peer pool wrongkind /Common/http] ltm message-routing generic peer /Common/bnc5_mp { pool /Common/http } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/http.
VERIFY [mr-diameter-peer pool pos] ltm pool /Common/bnc5_tp { } ltm message-routing diameter peer /Common/bnc5_mp { pool /Common/bnc5_tp } -> rc=0 
VERIFY [mr-diameter-peer pool missing] ltm message-routing diameter peer /Common/bnc5_mp { pool /Common/bnc5_missing } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/bnc5_missing.
VERIFY [mr-diameter-peer pool wrongkind /Common/http] ltm message-routing diameter peer /Common/bnc5_mp { pool /Common/http } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/http.
VERIFY [mr-sip-peer pool pos] ltm pool /Common/bnc5_tp { } ltm message-routing sip peer /Common/bnc5_mp { pool /Common/bnc5_tp } -> rc=0 
VERIFY [mr-sip-peer pool missing] ltm message-routing sip peer /Common/bnc5_mp { pool /Common/bnc5_missing } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/bnc5_missing.
VERIFY [mr-sip-peer pool wrongkind /Common/http] ltm message-routing sip peer /Common/bnc5_mp { pool /Common/http } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/http.
VERIFY [mr-mqtt-peer pool pos] ltm pool /Common/bnc5_tp { } ltm message-routing mqtt peer /Common/bnc5_mp { pool /Common/bnc5_tp } -> rc=0 
VERIFY [mr-mqtt-peer pool missing] ltm message-routing mqtt peer /Common/bnc5_mp { pool /Common/bnc5_missing } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/bnc5_missing.
VERIFY [mr-mqtt-peer pool wrongkind /Common/http] ltm message-routing mqtt peer /Common/bnc5_mp { pool /Common/http } -> rc=1 0107180c:3: Message-routing-peer /Common/bnc5_mp refers to non-existing pool /Common/http.
VERIFY [mr-generic-tc profiles pos] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } } -> rc=0 
VERIFY [mr-generic-tc profiles missing] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/bnc5_missing { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/bnc5_missing) was not found.
VERIFY [mr-generic-tc profiles wrongkind /Common/gateway_icmp] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/gateway_icmp { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/gateway_icmp) was not found.
VERIFY [mr-generic-tc rules pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } rules { /Common/bnc5_tr } } -> rc=0 
VERIFY [mr-generic-tc rules missing] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } rules { /Common/bnc5_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc5_tc references rule /Common/bnc5_missing which does not exist.
VERIFY [mr-generic-tc rules wrongkind /Common/http] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc5_tc references rule /Common/http which does not exist.
VERIFY [mr-generic-tc snat pool pos] ltm snatpool /Common/bnc5_sp { members { 192.0.2.70 } } ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_sp } } -> rc=0 
VERIFY [mr-generic-tc snat pool missing] ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc5_missing) of type (snatpool) doesn't exist.
VERIFY [mr-generic-tc snat pool wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } ltm message-routing generic transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc5_tp) of type (snatpool) doesn't exist.
VERIFY [mr-sip-tc rules pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm message-routing sip transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/bnc5_tr } } -> rc=0 
VERIFY [mr-sip-tc rules missing] ltm message-routing sip transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/bnc5_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc5_tc references rule /Common/bnc5_missing which does not exist.
VERIFY [mr-sip-tc rules wrongkind /Common/http] ltm message-routing sip transport-config /Common/bnc5_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc5_tc references rule /Common/http which does not exist.
VERIFY [mon virtual-location pool pos] ltm pool /Common/bnc5_tp { } ltm monitor virtual-location /Common/bnc5_vl { defaults-from /Common/virtual_location pool /Common/bnc5_tp } -> rc=0 
VERIFY [mon virtual-location pool missing] ltm monitor virtual-location /Common/bnc5_vl { defaults-from /Common/virtual_location pool /Common/bnc5_missing } -> rc=0 
VERIFY [mon virtual-location pool wrongkind /Common/http] ltm monitor virtual-location /Common/bnc5_vl { defaults-from /Common/virtual_location pool /Common/http } -> rc=0 
VERIFY [mon module-score pool pos] ltm pool /Common/bnc5_tp { } ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score pool /Common/bnc5_tp } -> rc=1 Data Input Error:(line 2) a value must be provided for "snmp-ip-address" attribute when creating "module-score"  [setup error; repeated with snmp-ip-address]
VERIFY [mon module-score pool missing] ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score pool /Common/bnc5_missing } -> rc=1 Data Input Error:(line 1) a value must be provided for "snmp-ip-address" attribute when creating "module-score"  [setup error; repeated with snmp-ip-address]
VERIFY [mon module-score pool wrongkind /Common/http] ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score pool /Common/http } -> rc=1 Data Input Error:(line 1) a value must be provided for "snmp-ip-address" attribute when creating "module-score"  [setup error; repeated with snmp-ip-address]
VERIFY [request-log request-log-pool pos] ltm pool /Common/bnc5_tp { } ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-pool /Common/bnc5_tp } -> rc=0 
VERIFY [request-log request-log-pool missing] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-pool /Common/bnc5_missing } -> rc=1 01070277:3: The requested Pool (/Common/bnc5_missing) was not found.
VERIFY [request-log request-log-pool wrongkind /Common/http] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-pool /Common/http } -> rc=1 01070277:3: The requested Pool (/Common/http) was not found.
VERIFY [request-log request-log-error-pool pos] ltm pool /Common/bnc5_tp { } ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-error-pool /Common/bnc5_tp } -> rc=0 
VERIFY [request-log request-log-error-pool missing] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-error-pool /Common/bnc5_missing } -> rc=1 01070277:3: The requested Pool (/Common/bnc5_missing) was not found.
VERIFY [request-log request-log-error-pool wrongkind /Common/http] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log request-log-error-pool /Common/http } -> rc=1 01070277:3: The requested Pool (/Common/http) was not found.
VERIFY [request-log response-log-pool pos] ltm pool /Common/bnc5_tp { } ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-pool /Common/bnc5_tp } -> rc=0 
VERIFY [request-log response-log-pool missing] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-pool /Common/bnc5_missing } -> rc=1 01070277:3: The requested Pool (/Common/bnc5_missing) was not found.
VERIFY [request-log response-log-pool wrongkind /Common/http] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-pool /Common/http } -> rc=1 01070277:3: The requested Pool (/Common/http) was not found.
VERIFY [request-log response-log-error-pool pos] ltm pool /Common/bnc5_tp { } ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-error-pool /Common/bnc5_tp } -> rc=0 
VERIFY [request-log response-log-error-pool missing] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-error-pool /Common/bnc5_missing } -> rc=1 01070277:3: The requested Pool (/Common/bnc5_missing) was not found.
VERIFY [request-log response-log-error-pool wrongkind /Common/http] ltm profile request-log /Common/bnc5_rl { defaults-from /Common/request-log response-log-error-pool /Common/http } -> rc=1 01070277:3: The requested Pool (/Common/http) was not found.
VERIFY [mon module-score pool pos] ltm pool /Common/bnc5_tp { } ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score snmp-ip-address 192.0.2.5 pool /Common/bnc5_tp } -> rc=0 
VERIFY [mon module-score pool missing] ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score snmp-ip-address 192.0.2.5 pool /Common/bnc5_missing } -> rc=0 
VERIFY [mon module-score pool wrongkind /Common/http] ltm monitor module-score /Common/bnc5_ms { defaults-from /Common/module_score snmp-ip-address 192.0.2.5 pool /Common/http } -> rc=0 
VERIFY [vs snat pool pos] ltm snatpool /Common/bnc5_sp { members { 192.0.2.70 } } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_sp } } -> rc=0 
VERIFY [vs snat pool missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc5_missing) of type (snatpool) doesn't exist.
VERIFY [vs snat pool wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type snat pool /Common/bnc5_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc5_tp) of type (snatpool) doesn't exist.
VERIFY [apm aaa active-directory pool pos] ltm pool /Common/bnc5_tp { } apm aaa active-directory /Common/bnc5_ad { domain example.com pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm aaa active-directory pool missing] apm aaa active-directory /Common/bnc5_ad { domain example.com pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm aaa active-directory pool wrongkind /Common/http] apm aaa active-directory /Common/bnc5_ad { domain example.com pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm aaa ldap pool pos] ltm pool /Common/bnc5_tp { } apm aaa ldap /Common/bnc5_ld { admin-dn cn=x admin-encrypted-password x pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm aaa ldap pool missing] apm aaa ldap /Common/bnc5_ld { admin-dn cn=x admin-encrypted-password x pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm aaa ldap pool wrongkind /Common/http] apm aaa ldap /Common/bnc5_ld { admin-dn cn=x admin-encrypted-password x pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm aaa radius pool pos] ltm pool /Common/bnc5_tp { } apm aaa radius /Common/bnc5_rad { secret x pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm aaa radius pool missing] apm aaa radius /Common/bnc5_rad { secret x pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm aaa radius pool wrongkind /Common/http] apm aaa radius /Common/bnc5_rad { secret x pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm aaa crldp pool pos] ltm pool /Common/bnc5_tp { } apm aaa crldp /Common/bnc5_crl { pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm aaa crldp pool missing] apm aaa crldp /Common/bnc5_crl { pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm aaa crldp pool wrongkind /Common/http] apm aaa crldp /Common/bnc5_crl { pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm remote-desktop citrix pool pos] ltm pool /Common/bnc5_tp { } apm resource remote-desktop citrix /Common/bnc5_cx { pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm remote-desktop citrix pool missing] apm resource remote-desktop citrix /Common/bnc5_cx { pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm remote-desktop citrix pool wrongkind /Common/http] apm resource remote-desktop citrix /Common/bnc5_cx { pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm remote-desktop vmware-view pool pos] ltm pool /Common/bnc5_tp { } apm resource remote-desktop vmware-view /Common/bnc5_vv { pool /Common/bnc5_tp } -> rc=0 
VERIFY [apm remote-desktop vmware-view pool missing] apm resource remote-desktop vmware-view /Common/bnc5_vv { pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [apm remote-desktop vmware-view pool wrongkind /Common/http] apm resource remote-desktop vmware-view /Common/bnc5_vv { pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [apm rds snatpool pos] ltm snatpool /Common/bnc5_sp { members { 192.0.2.70 } } apm policy agent route-domain-selection /Common/bnc5_rds { snatpool /Common/bnc5_sp } -> rc=0 
VERIFY [apm rds snatpool missing] apm policy agent route-domain-selection /Common/bnc5_rds { snatpool /Common/bnc5_missing } -> rc=1 01020036:3: The requested snatpool (/Common/bnc5_missing) was not found.
VERIFY [apm rds snatpool wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } apm policy agent route-domain-selection /Common/bnc5_rds { snatpool /Common/bnc5_tp } -> rc=1 01020036:3: The requested snatpool (/Common/bnc5_tp) was not found.
VERIFY [tac pos] ltm pool /Common/bnc5_tp { } apm aaa tacacsplus /Common/bnc5_tac { secret x pool /Common/bnc5_tp priv-lvl max } -> rc=0 
```

### O4

iRule, profile, persistence, cipher-rule, HPKE-profile and LTM policy action references (verify only).

```text
VERIFY [persist universal rule pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm persistence universal /Common/bnc5_pu { defaults-from /Common/universal rule /Common/bnc5_tr } -> rc=0 
VERIFY [persist universal rule missing] ltm persistence universal /Common/bnc5_pu { defaults-from /Common/universal rule /Common/bnc5_missing } -> rc=1 01020036:3: The requested rule (/Common/bnc5_missing) was not found.
VERIFY [persist universal rule wrongkind /Common/http] ltm persistence universal /Common/bnc5_pu { defaults-from /Common/universal rule /Common/http } -> rc=1 01020036:3: The requested rule (/Common/http) was not found.
VERIFY [persist universal rule none] ltm persistence universal /Common/bnc5_pu { defaults-from /Common/universal rule none } -> rc=0 
VERIFY [persist hash rule pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm persistence hash /Common/bnc5_ph { defaults-from /Common/hash rule /Common/bnc5_tr } -> rc=0 
VERIFY [persist hash rule missing] ltm persistence hash /Common/bnc5_ph { defaults-from /Common/hash rule /Common/bnc5_missing } -> rc=1 01020036:3: The requested rule (/Common/bnc5_missing) was not found.
VERIFY [persist hash rule wrongkind /Common/http] ltm persistence hash /Common/bnc5_ph { defaults-from /Common/hash rule /Common/http } -> rc=1 01020036:3: The requested rule (/Common/http) was not found.
VERIFY [pool profiles pos] ltm pool /Common/bnc5_p { profiles { /Common/ipip } } -> rc=0 
VERIFY [pool profiles missing] ltm pool /Common/bnc5_p { profiles { /Common/bnc5_missing } } -> rc=1 01020036:3: The requested profile (/Common/bnc5_missing) was not found.
VERIFY [pool profiles wrongkind /Common/http] ltm pool /Common/bnc5_p { profiles { /Common/http } } -> rc=1 01070712:3: Values (/Common/http) specified for pool profile (/Common/bnc5_p /Common/http): foreign key index (profile_FK) do not point at an item that exists in the database.
VERIFY [pool profiles gre] ltm pool /Common/bnc5_p { profiles { /Common/gre } } -> rc=0 
VERIFY [pool profiles tcp] ltm pool /Common/bnc5_p { profiles { /Common/tcp } } -> rc=1 01070712:3: Values (/Common/tcp) specified for pool profile (/Common/bnc5_p /Common/tcp): foreign key index (profile_FK) do not point at an item that exists in the database.
VERIFY [member profiles pos] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 profiles { /Common/ipip } } } } -> rc=1 0107007d:3: Cannot have pool member profile configured while inheriting pool profile (/Common/192.0.2.50).  [setup error: inherit-profile enabled; repeated with inherit-profile disabled]
VERIFY [member profiles missing] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 profiles { /Common/bnc5_missing } } } } -> rc=1 01020036:3: The requested profile (/Common/bnc5_missing) was not found.
VERIFY [member profiles wrongkind /Common/http] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 profiles { /Common/http } } } } -> rc=1 0107007d:3: Cannot have pool member profile configured while inheriting pool profile (/Common/192.0.2.50).  [setup error: inherit-profile enabled; repeated with inherit-profile disabled]
VERIFY [profile pcp rule pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm profile pcp /Common/bnc5_pcp { defaults-from /Common/pcp rule /Common/bnc5_tr } -> rc=0 
VERIFY [profile pcp rule missing] ltm profile pcp /Common/bnc5_pcp { defaults-from /Common/pcp rule /Common/bnc5_missing } -> rc=1 01020036:3: The requested rule (/Common/bnc5_missing) was not found.
VERIFY [profile pcp rule wrongkind /Common/http] ltm profile pcp /Common/bnc5_pcp { defaults-from /Common/pcp rule /Common/http } -> rc=1 01020036:3: The requested rule (/Common/http) was not found.
VERIFY [cipher group allow pos] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } } -> rc=0 
VERIFY [cipher group allow missing] ltm cipher group /Common/bnc5_cg { allow add { /Common/bnc5_missing } } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Cipher Group Rule (/Common/bnc5_cg 0 /Common/bnc5_missing): foreign key index (cipher_rule_FK) do not point at an item that exists in the database.
VERIFY [cipher group allow wrongkind /Common/bnc5_tr] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm cipher group /Common/bnc5_cg { allow add { /Common/bnc5_tr } } -> rc=1 01070712:3: Values (/Common/bnc5_tr) specified for Cipher Group Rule (/Common/bnc5_cg 0 /Common/bnc5_tr): foreign key index (cipher_rule_FK) do not point at an item that exists in the database.
VERIFY [cipher group exclude pos] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } exclude add { /Common/f5-ecc } } -> rc=1 01071b85:3: Cipher group (/Common/bnc5_cg): the resulting dh-groups list is empty.  [the excluded rule emptied the group; not a reference result]
VERIFY [cipher group exclude missing] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } exclude add { /Common/bnc5_missing } } -> rc=0 
VERIFY [cipher group exclude wrongkind /Common/http] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } exclude add { /Common/http } } -> rc=0 
VERIFY [cipher group require pos] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } require add { /Common/f5-ecc } } -> rc=0 
VERIFY [cipher group require missing] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } require add { /Common/bnc5_missing } } -> rc=0 
VERIFY [cipher group require wrongkind /Common/http] ltm cipher group /Common/bnc5_cg { allow add { /Common/f5-default } require add { /Common/http } } -> rc=0 
VERIFY [member profiles (inherit-profile disabled) pos] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 inherit-profile disabled profiles { /Common/ipip } } } } -> rc=0 
VERIFY [member profiles (inherit-profile disabled) missing] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 inherit-profile disabled profiles { /Common/bnc5_missing } } } } -> rc=1 01020036:3: The requested profile (/Common/bnc5_missing) was not found.
VERIFY [member profiles (inherit-profile disabled) wrongkind /Common/http] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 inherit-profile disabled profiles { /Common/http } } } } -> rc=1 01070712:3: Values (/Common/http) specified for pool member profile (/Common/http /Common/bnc5_p /Common/192.0.2.50 emwavemsg): foreign key index (profile_FK) do not point at an item that exists in the database.
VERIFY [vs fallback-persistence pos] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fallback-persistence /Common/source_addr } -> rc=1 01070396:3: Virtual server /Common/bnc5_v uses fallback persistence when no other persistence has been declared.  [setup error: no default persistence; repeated]
VERIFY [vs fallback-persistence missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fallback-persistence /Common/bnc5_missing } -> rc=1 01020036:3: The requested virtual server fallback persistence profile (/Common/bnc5_missing) was not found.
VERIFY [vs fallback-persistence wrongkind /Common/http] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fallback-persistence /Common/http } -> rc=1 01020036:3: The requested virtual server fallback persistence profile (/Common/http) was not found.
VERIFY [vs profiles pos] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } profiles add { /Common/http { } } } -> rc=0 
VERIFY [vs profiles missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } profiles add { /Common/bnc5_missing { } } } -> rc=1 01020036:3: The requested profile (/Common/bnc5_missing) was not found.
VERIFY [vs profiles wrongkind /Common/gateway_icmp] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } profiles add { /Common/gateway_icmp { } } } -> rc=1 01020036:3: The requested profile (/Common/gateway_icmp) was not found.
VERIFY [vs related-rules pos] ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } related-rules { /Common/bnc5_tr } } -> rc=0 
VERIFY [vs related-rules missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } related-rules { /Common/bnc5_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc5_v references rule /Common/bnc5_missing which does not exist.
VERIFY [vs related-rules wrongkind /Common/http] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } related-rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc5_v references rule /Common/http which does not exist.
VERIFY [vs related-rules none] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } related-rules none } -> rc=0 
VERIFY [policy forward pool pos] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } -> rc=0 
VERIFY [policy forward pool missing] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/bnc5_missing'.
VERIFY [policy forward pool wrongkind /Common/http] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/http } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/http'.
VERIFY [policy forward clone-pool pos] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select clone-pool /Common/bnc5_tp } } } } strategy /Common/first-match } -> rc=0 
VERIFY [policy forward clone-pool missing] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select clone-pool /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/bnc5_missing'.
VERIFY [policy forward clone-pool wrongkind /Common/http] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select clone-pool /Common/http } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/http'.
VERIFY [policy forward fallback-pool pos] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select fallback-pool /Common/bnc5_tp } } } } strategy /Common/first-match } -> rc=1 01071dae:3: Policy '/Common/bnc5_pol', rule 'r1'; target 'forward' action 'select' requires default pool. Please specify default pool along with fallback pool (/Common/bnc5_tp).
VERIFY [policy forward fallback-pool missing] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select fallback-pool /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/bnc5_missing'.
VERIFY [policy forward fallback-pool wrongkind /Common/http] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select fallback-pool /Common/http } } } } strategy /Common/first-match } -> rc=1 010716e5:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid pool '/Common/http'.
VERIFY [policy forward snatpool pos] ltm snatpool /Common/bnc5_sp { members { 192.0.2.70 } } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select snatpool /Common/bnc5_sp } } } } strategy /Common/first-match } -> rc=0 
VERIFY [policy forward snatpool missing] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select snatpool /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 010716e7:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid snatpool '/Common/bnc5_missing'.
VERIFY [policy forward snatpool wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select snatpool /Common/bnc5_tp } } } } strategy /Common/first-match } -> rc=1 010716e7:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid snatpool '/Common/bnc5_tp'.
VERIFY [policy forward vlan pos] net vlan /Common/bnc5_tv { } ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select vlan /Common/bnc5_tv } } } } strategy /Common/first-match } -> rc=0 
VERIFY [policy forward vlan missing] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select vlan /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 010716fb:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid vlan '/Common/bnc5_missing'.
VERIFY [policy forward vlan wrongkind /Common/http] ltm policy /Common/bnc5_pol { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select vlan /Common/http } } } } strategy /Common/first-match } -> rc=1 010716fb:3: Policy '/Common/bnc5_pol', rule 'r1'; action refers to an invalid vlan '/Common/http'.
VERIFY [policy condition username] ltm policy /Common/bnc5_pol { requires { http } rules { r1 { conditions { 0 { http-basic-auth username values { bnc5_nouser } } } } } strategy /Common/first-match } -> rc=0 
VERIFY [policy persist universal] ltm policy /Common/bnc5_pol { controls { persistence } requires { http } rules { r1 { actions { 0 { persist universal key x } } } } strategy /Common/first-match } -> rc=0 
VERIFY [vs fallback-persistence pos] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } persist replace-all-with { /Common/cookie { default yes } } profiles add { /Common/http { } } fallback-persistence /Common/source_addr } -> rc=0 
VERIFY [vs fallback-persistence wrongkind-profile] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } persist replace-all-with { /Common/cookie { default yes } } profiles add { /Common/http { } } fallback-persistence /Common/http } -> rc=1 01020036:3: The requested virtual server fallback persistence profile (/Common/http) was not found.
VERIFY [lp alone] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } -> rc=0 
VERIFY [vs policies ltm policy (control)] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } /Common/http { } } policies { /Common/bnc5_lp { } } } -> rc=0 
VERIFY [ltm dns hpke key profile] ltm dns hpke key /Common/bnc5_hk { profile /Common/bnc5_missing } -> rc=1 01b60029:3: HPKE Key /Common/bnc5_hk references nonexistent HPKE Profile /Common/bnc5_missing.
VERIFY [hpke key profile wrongkind ltm profile] ltm dns hpke key /Common/bnc5_hk { profile /Common/http } -> rc=1 01b60029:3: HPKE Key /Common/bnc5_hk references nonexistent HPKE Profile /Common/http.
VERIFY [hpke key profile pos] ltm dns hpke profile /Common/bnc5_hp { } ltm dns hpke key /Common/bnc5_hk { profile /Common/bnc5_hp } -> rc=0 
VERIFY [hpke key profile missing] ltm dns hpke key /Common/bnc5_hk { profile /Common/bnc5_missing } -> rc=1 01b60029:3: HPKE Key /Common/bnc5_hk references nonexistent HPKE Profile /Common/bnc5_missing.
VERIFY [hpke key profile wrongkind /Common/http] ltm dns hpke key /Common/bnc5_hk { profile /Common/http } -> rc=1 01b60029:3: HPKE Key /Common/bnc5_hk references nonexistent HPKE Profile /Common/http.
VERIFY [policy asm enable policy missing] ltm policy /Common/bnc5_pol { controls { asm } requires { http } rules { r1 { actions { 0 { asm enable policy /Common/bnc5_missing } } } } strategy /Common/first-match } -> rc=1 01020036:3: The requested policy action (/Common/bnc5_missing) was not found.
VERIFY [policy asm enable policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } ltm policy /Common/bnc5_pol { controls { asm } requires { http } rules { r1 { actions { 0 { asm enable policy /Common/bnc5_lp } } } } strategy /Common/first-match } -> rc=1 01020036:3: The requested policy action (/Common/bnc5_lp) was not found.
VERIFY [policy asm enable policy pos (existing ASM policy, referenced only)] ltm policy /Common/bnc5_pol { controls { asm } requires { http } rules { r1 { actions { 0 { asm enable policy /Common/__tcl_lsp_evtflow_efg_asm_blocking } } } } strategy /Common/first-match } -> rc=0 
```

### O5

VLAN, route, system and auth references (verify only).

```text
VERIFY [nat vlans pos] net vlan /Common/bnc5_tv { } ltm nat /Common/bnc5_nat { originating-address 192.0.2.80 translation-address 192.0.2.81 vlans { /Common/bnc5_tv } vlans-enabled } -> rc=0 
VERIFY [nat vlans missing] ltm nat /Common/bnc5_nat { originating-address 192.0.2.80 translation-address 192.0.2.81 vlans { /Common/bnc5_missing } vlans-enabled } -> rc=1 01070277:3: The requested vlan, vlangroup or tunnel (/Common/bnc5_missing) was not found.
VERIFY [nat vlans wrongkind /Common/http] ltm nat /Common/bnc5_nat { originating-address 192.0.2.80 translation-address 192.0.2.81 vlans { /Common/http } vlans-enabled } -> rc=1 01070277:3: The requested vlan, vlangroup or tunnel (/Common/http) was not found.
VERIFY [snat vlans pos] net vlan /Common/bnc5_tv { } ltm snat /Common/bnc5_sn { origins { 192.0.2.90/32 { } } translation 192.0.2.91 vlans { /Common/bnc5_tv } vlans-enabled } -> rc=0 
VERIFY [snat vlans missing] ltm snat /Common/bnc5_sn { origins { 192.0.2.90/32 { } } translation 192.0.2.91 vlans { /Common/bnc5_missing } vlans-enabled } -> rc=1 01070277:3: The requested unknown (/Common/bnc5_missing) was not found.
VERIFY [snat vlans wrongkind /Common/http] ltm snat /Common/bnc5_sn { origins { 192.0.2.90/32 { } } translation 192.0.2.91 vlans { /Common/http } vlans-enabled } -> rc=1 01070277:3: The requested unknown (/Common/http) was not found.
VERIFY [vs transparent-nexthop pos] net vlan /Common/bnc5_tv { } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } transparent-nexthop /Common/bnc5_tv } -> rc=0 
VERIFY [vs transparent-nexthop missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } transparent-nexthop /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Virtual Server (/Common/bnc5_v): foreign key index (vlan_FK) do not point at an item that exists in the database.
VERIFY [vs transparent-nexthop wrongkind /Common/http] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } transparent-nexthop /Common/http } -> rc=1 01070712:3: Values (/Common/http) specified for Virtual Server (/Common/bnc5_v): foreign key index (vlan_FK) do not point at an item that exists in the database.
VERIFY [net route pool pos] ltm pool /Common/bnc5_tp { } net route /Common/bnc5_rt { network 198.51.100.0/24 pool /Common/bnc5_tp } -> rc=0 
VERIFY [net route pool missing] net route /Common/bnc5_rt { network 198.51.100.0/24 pool /Common/bnc5_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc5_missing) was not found.
VERIFY [net route pool wrongkind /Common/http] net route /Common/bnc5_rt { network 198.51.100.0/24 pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [net route gw ip] net route /Common/bnc5_rt { network 198.51.100.0/24 gw 192.168.9.1 } -> rc=0 
VERIFY [net route gw objname] net route /Common/bnc5_rt { network 198.51.100.0/24 gw /Common/bnc5_tp } -> rc=1 Syntax Error:(line 1) Invalid IP address: "/Common/bnc5_tp"
VERIFY [net self vlan pos] net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv } -> rc=0 
VERIFY [net self vlan missing] net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_missing } -> rc=1 01070277:3: The requested vlan, vlangroup or tunnel (/Common/bnc5_missing) was not found.
VERIFY [net self vlan wrongkind /Common/http] net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/http } -> rc=1 01070277:3: The requested vlan, vlangroup or tunnel (/Common/http) was not found.
VERIFY [net router-advertisement vlan pos] net vlan /Common/bnc5_tv { } net router-advertisement /Common/bnc5_ra { vlan /Common/bnc5_tv } -> rc=0 
VERIFY [net router-advertisement vlan missing] net router-advertisement /Common/bnc5_ra { vlan /Common/bnc5_missing } -> rc=1 01070734:3: Configuration error: router-advertisement /Common/bnc5_ra defines vlan /Common/bnc5_missing which does not exist.
VERIFY [net router-advertisement vlan wrongkind /Common/http] net router-advertisement /Common/bnc5_ra { vlan /Common/http } -> rc=1 01070734:3: Configuration error: router-advertisement /Common/bnc5_ra defines vlan /Common/http which does not exist.
VERIFY [net packet-filter vlan pos] net vlan /Common/bnc5_tv { } net packet-filter /Common/bnc5_pf { action accept order 900 vlan /Common/bnc5_tv } -> rc=0 
VERIFY [net packet-filter vlan missing] net packet-filter /Common/bnc5_pf { action accept order 900 vlan /Common/bnc5_missing } -> rc=1 01070130:3: Vlan name /Common/bnc5_missing does not exist.
VERIFY [net packet-filter vlan wrongkind /Common/http] net packet-filter /Common/bnc5_pf { action accept order 900 vlan /Common/http } -> rc=1 01070130:3: Vlan name /Common/http does not exist.
VERIFY [net packet-filter-trusted vlans pos] net vlan /Common/bnc5_tv { } net packet-filter-trusted { vlans replace-all-with { /Common/bnc5_tv } } -> rc=0 
VERIFY [net packet-filter-trusted vlans missing] net packet-filter-trusted { vlans replace-all-with { /Common/bnc5_missing } } -> rc=1 01070130:3: Vlan name /Common/bnc5_missing does not exist.
VERIFY [net packet-filter-trusted vlans wrongkind /Common/http] net packet-filter-trusted { vlans replace-all-with { /Common/http } } -> rc=1 01070130:3: Vlan name /Common/http does not exist.
VERIFY [net self address-source] net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv address-source from-user } -> rc=0 
VERIFY [sys ha-group pools pos] ltm pool /Common/bnc5_tp { } sys ha-group /Common/bnc5_hg { pools { /Common/bnc5_tp { } } } -> rc=1 01070088:3: The requested object name (/Common/bnc5_hg) is invalid.  [setup error: ha-group names take no folder; repeated]
VERIFY [sys ha-group pools missing] sys ha-group /Common/bnc5_hg { pools { /Common/bnc5_missing { } } } -> rc=1 01070088:3: The requested object name (/Common/bnc5_hg) is invalid.  [setup error: ha-group names take no folder; repeated]
VERIFY [sys ha-group pools wrongkind /Common/http] sys ha-group /Common/bnc5_hg { pools { /Common/http { } } } -> rc=1 01070088:3: The requested object name (/Common/bnc5_hg) is invalid.  [setup error: ha-group names take no folder; repeated]
VERIFY [sys folder device-group pos] sys folder /bnc5_f { device-group /Common/gtm } -> rc=1 01070734:3: Configuration error: The floating traffic-group: /Common/traffic-group-1 must be set with the failover device-group: none on folder /bnc5_f  [setup error: folder traffic-group; repeated with traffic-group none]
VERIFY [sys folder device-group missing] sys folder /bnc5_f { device-group /Common/bnc5_missing } -> rc=1 01020036:3: The requested device group (/Common/bnc5_missing) was not found.
VERIFY [sys folder device-group wrongkind /Common/http] sys folder /bnc5_f { device-group /Common/http } -> rc=1 01020036:3: The requested device group (/Common/http) was not found.
VERIFY [sys folder device-group none] sys folder /bnc5_f { device-group none } -> rc=1 01070734:3: Configuration error: The floating traffic-group: /Common/traffic-group-1 can only be set on /bnc5_f if its device-group is inherited from the root folder
VERIFY [sys folder device-group default] sys folder /bnc5_f { device-group default } -> rc=0 
VERIFY [ocsp proxy-server-pool pos] ltm pool /Common/bnc5_tp { } sys crypto cert-validator ocsp /Common/bnc5_ocsp { responder-url http://192.0.2.1/ proxy-server-pool /Common/bnc5_tp } -> rc=0 
VERIFY [ocsp proxy-server-pool missing] sys crypto cert-validator ocsp /Common/bnc5_ocsp { responder-url http://192.0.2.1/ proxy-server-pool /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for OCSP Certificate Validator (/Common/bnc5_ocsp): foreign key index (proxy_server_pool_FK) do not point at an item that exists in the database.
VERIFY [ocsp proxy-server-pool wrongkind /Common/http] sys crypto cert-validator ocsp /Common/bnc5_ocsp { responder-url http://192.0.2.1/ proxy-server-pool /Common/http } -> rc=1 01070712:3: Values (/Common/http) specified for OCSP Certificate Validator (/Common/bnc5_ocsp): foreign key index (proxy_server_pool_FK) do not point at an item that exists in the database.
VERIFY [internal-proxy proxy-server-pool pos] ltm pool /Common/bnc5_tp { } sys internal-proxy /Common/bnc5_ip { proxy-server-pool /Common/bnc5_tp } -> rc=0 
VERIFY [internal-proxy proxy-server-pool missing] sys internal-proxy /Common/bnc5_ip { proxy-server-pool /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Internal Proxy (/Common/bnc5_ip): foreign key index (proxy_server_pool_FK) do not point at an item that exists in the database.
VERIFY [internal-proxy proxy-server-pool wrongkind /Common/http] sys internal-proxy /Common/bnc5_ip { proxy-server-pool /Common/http } -> rc=1 01070712:3: Values (/Common/http) specified for Internal Proxy (/Common/bnc5_ip): foreign key index (proxy_server_pool_FK) do not point at an item that exists in the database.
VERIFY [auth partition default-route-domain pos] auth partition bnc5_part { default-route-domain 0 } -> rc=0 
VERIFY [auth partition default-route-domain missing] auth partition bnc5_part { default-route-domain /Common/bnc5_missing } -> rc=1 Data Input Error:(line 1) "default-route-domain":"/Common/bnc5_missing" integer value is out of range 
VERIFY [auth partition default-route-domain wrongkind 4093] auth partition bnc5_part { default-route-domain 4093 } -> rc=1 01070277:3: The requested route-domain (4093) was not found.
VERIFY [auth remote-user default-partition pos] auth remote-user { default-partition Common } -> rc=0 
VERIFY [auth remote-user default-partition missing] auth remote-user { default-partition /Common/bnc5_missing } -> rc=1 01070911:3: The requested auth_partition object (/Common/bnc5_missing) does not exist for default_partition in remote_users (/Common/remote_users)
VERIFY [auth remote-user default-partition wrongkind bnc5_nopart] auth remote-user { default-partition bnc5_nopart } -> rc=1 01070911:3: The requested auth_partition object (bnc5_nopart) does not exist for default_partition in remote_users (/Common/remote_users)
VERIFY [auth remote-user default-partition all] auth remote-user { default-partition all } -> rc=0 
VERIFY [auth remote-role user-partition pos] auth remote-role { role-info add { bnc5_role { line-order 999 attribute memberOf=bnc5 role guest user-partition Common } } } -> rc=0 
VERIFY [auth remote-role user-partition missing] auth remote-role { role-info add { bnc5_role { line-order 999 attribute memberOf=bnc5 role guest user-partition /Common/bnc5_missing } } } -> rc=1 01070829:5: Input error: Invalid partition ID request, partition does not exist (/Common/bnc5_missing)
VERIFY [auth remote-role user-partition wrongkind bnc5_nopart] auth remote-role { role-info add { bnc5_role { line-order 999 attribute memberOf=bnc5 role guest user-partition bnc5_nopart } } } -> rc=1 01070829:5: Input error: Invalid partition ID request, partition does not exist (bnc5_nopart)
VERIFY [auth remote-role user-partition all] auth remote-role { role-info add { bnc5_role { line-order 999 attribute memberOf=bnc5 role guest user-partition all } } } -> rc=0 
VERIFY [sys ha-group pools pos] ltm pool /Common/bnc5_tp { } sys ha-group bnc5_hg { pools { /Common/bnc5_tp { } } } -> rc=1 010712e7:3: Ha group bnc5_hg component /Common/bnc5_tp weight must be >= 10 and <= 100.  [setup error: weight omitted; repeated with weight 10]
VERIFY [sys ha-group pools missing] sys ha-group bnc5_hg { pools { /Common/bnc5_missing { } } } -> rc=1 010712a5:3: Ha_group bnc5_hg unknown pool /Common/bnc5_missing.
VERIFY [sys ha-group pools wrongkind /Common/http] sys ha-group bnc5_hg { pools { /Common/http { } } } -> rc=1 010712a5:3: Ha_group bnc5_hg unknown pool /Common/http.
VERIFY [sys folder device-group pos] sys folder /bnc5_f { device-group /Common/gtm traffic-group none } -> rc=0 
VERIFY [sys folder device-group non-default] sys folder /bnc5_f { device-group non-default traffic-group none } -> rc=1 01070734:3: Configuration error: non-default cannot be used for a device group modification when creating a folder
VERIFY [sys ha-group pools pos weight] ltm pool /Common/bnc5_tp { } sys ha-group bnc5_hg { pools { /Common/bnc5_tp { weight 10 } } } -> rc=0 
```

### O6

Values that are not references, kinds absent from 21.1 tmsh, and blocked cases (verify only).

```text
VERIFY [mon http username nonexistent user] ltm monitor http /Common/bnc5_mu { defaults-from /Common/http username bnc5_nouser password x } -> rc=0 
VERIFY [mon ftp username nonexistent user] ltm monitor ftp /Common/bnc5_mu { defaults-from /Common/ftp username bnc5_nouser password x } -> rc=0 
VERIFY [mon mssql username nonexistent user] ltm monitor mssql /Common/bnc5_mu { defaults-from /Common/mssql username bnc5_nouser password x } -> rc=0 
VERIFY [node persist] ltm node /Common/bnc5_n { address 192.0.2.51 persist /Common/source_addr } -> rc=1 Syntax Error:(line 1) "persist" unknown property
VERIFY [node session/state enums] ltm node /Common/bnc5_n { address 192.0.2.51 session user-disabled state user-down } -> rc=0 
VERIFY [node session user name] ltm node /Common/bnc5_n { address 192.0.2.51 session admin } -> rc=1 Syntax Error:(line 1) invalid property value "session":"admin"
VERIFY [pool persist] ltm pool /Common/bnc5_p { persist /Common/source_addr } -> rc=1 Syntax Error:(line 1) "persist" unknown property
VERIFY [member session/state enums] ltm pool /Common/bnc5_p { members { 192.0.2.50:80 { address 192.0.2.50 session user-disabled state user-down } } } -> rc=0 
VERIFY [mssql read-pool missing] ltm profile mssql /Common/bnc5_ms { defaults-from /Common/mssql read-pool /Common/bnc5_missing write-pool /Common/bnc5_missing } -> rc=1 Syntax Error:(line 1) "mssql" unexpected argument
VERIFY [mssql read-pool wrongkind] ltm profile mssql /Common/bnc5_ms { defaults-from /Common/mssql read-pool /Common/http } -> rc=1 Syntax Error:(line 1) "mssql" unexpected argument
VERIFY [mssql read-pool pos] ltm pool /Common/bnc5_tp { } ltm profile mssql /Common/bnc5_ms { defaults-from /Common/mssql read-pool /Common/bnc5_tp write-pool /Common/bnc5_tp } -> rc=1 Syntax Error:(line 2) "mssql" unexpected argument
VERIFY [auth profile rule pos] ltm auth ldap /Common/bnc5_al { servers { 192.0.2.9 } } ltm rule /Common/bnc5_tr { when CLIENT_ACCEPTED { } } ltm auth profile /Common/bnc5_ap { configuration /Common/bnc5_al defaults-from /Common/ldap type ldap rule /Common/bnc5_tr } -> rc=1 01070356:3: LDAP authentication feature not licensed.
VERIFY [auth profile rule missing] ltm auth ldap /Common/bnc5_al { servers { 192.0.2.9 } } ltm auth profile /Common/bnc5_ap { configuration /Common/bnc5_al defaults-from /Common/ldap type ldap rule /Common/bnc5_missing } -> rc=1 01070356:3: LDAP authentication feature not licensed.
VERIFY [auth profile rule wrongkind /Common/http] ltm auth ldap /Common/bnc5_al { servers { 192.0.2.9 } } ltm auth profile /Common/bnc5_ap { configuration /Common/bnc5_al defaults-from /Common/ldap type ldap rule /Common/http } -> rc=1 01070356:3: LDAP authentication feature not licensed.
VERIFY [net ipsec ike-peer my-id-type] net ipsec ike-peer /Common/bnc5_ike { remote-address 192.0.2.77 my-id-type address peers-id-type address } -> rc=1 0107141d:3: Please specify the certificate file and the certificate key file for the local device.
VERIFY [sys smtp-server username] sys smtp-server /Common/bnc5_smtp { smtp-server-host-name mail.example.com username bnc5_nouser password x } -> rc=0 
VERIFY [apm aaa tacacsplus pool pos] ltm pool /Common/bnc5_tp { } apm aaa tacacsplus /Common/bnc5_tac { secret x servers { 192.0.2.3 } pool /Common/bnc5_tp } -> rc=1 Syntax Error:(line 2) "servers" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus pool missing] apm aaa tacacsplus /Common/bnc5_tac { secret x servers { 192.0.2.3 } pool /Common/bnc5_missing } -> rc=1 Syntax Error:(line 1) "servers" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus pool wrongkind /Common/http] apm aaa tacacsplus /Common/bnc5_tac { secret x servers { 192.0.2.3 } pool /Common/http } -> rc=1 Syntax Error:(line 1) "servers" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus priv-lvl] apm aaa tacacsplus /Common/bnc5_tac { secret x servers { 192.0.2.3 } priv-lvl 15 } -> rc=1 Syntax Error:(line 1) "servers" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm sso basic username-source] apm sso basic /Common/bnc5_sb { username-source session.logon.last.username } -> rc=0 
VERIFY [apm epsec device-group] apm epsec epsec-package /Common/bnc5_ep { device-group /Common/bnc5_missing } -> rc=1 Syntax Error:(line 1) "device-group" may not be specified in the context of the "create" command. "device-group" may be specified using the following commands: install
VERIFY [apm aaa tacacsplus pool pos] ltm pool /Common/bnc5_tp { } apm aaa tacacsplus /Common/bnc5_tac { secret x server 192.0.2.3 pool /Common/bnc5_tp } -> rc=1 Syntax Error:(line 2) "server" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus pool missing] apm aaa tacacsplus /Common/bnc5_tac { secret x server 192.0.2.3 pool /Common/bnc5_missing } -> rc=1 Syntax Error:(line 1) "server" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus pool wrongkind /Common/http] apm aaa tacacsplus /Common/bnc5_tac { secret x server 192.0.2.3 pool /Common/http } -> rc=1 Syntax Error:(line 1) "server" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm aaa tacacsplus priv-lvl] apm aaa tacacsplus /Common/bnc5_tac { secret x server 192.0.2.3 priv-lvl 15 } -> rc=1 Syntax Error:(line 1) "server" unknown property  [setup error: no such property; repeated without it]
VERIFY [apm remote-desktop quest pool pos] ltm pool /Common/bnc5_tp { } apm resource remote-desktop quest /Common/bnc5_q { pool /Common/bnc5_tp } -> rc=1 Syntax Error:(line 2) "quest" unexpected argument
VERIFY [apm remote-desktop quest pool missing] apm resource remote-desktop quest /Common/bnc5_q { pool /Common/bnc5_missing } -> rc=1 Syntax Error:(line 1) "quest" unexpected argument
VERIFY [apm remote-desktop quest pool wrongkind /Common/http] apm resource remote-desktop quest /Common/bnc5_q { pool /Common/http } -> rc=1 Syntax Error:(line 1) "quest" unexpected argument
```

### O7

Virtual server, self IP and route domain policy properties (verify only). The `fw-*` and NAT-policy positive controls
need AFM, which was not provisioned.

```text
VERIFY [vs service-policy missing (second name)] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } service-policy /Common/bnc5_missing2 } -> rc=1 01070712:3: Values (/Common/bnc5_missing2) specified for Virtual Server (/Common/bnc5_v): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [vs service-policy missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } service-policy /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Virtual Server (/Common/bnc5_v): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [vs service-policy wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } service-policy /Common/bnc5_tp } -> rc=1 01070712:3: Values (/Common/bnc5_tp) specified for Virtual Server (/Common/bnc5_v): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy missing (second name)] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc5_missing2 } -> rc=1 01070712:3: Values (/Common/bnc5_missing2) specified for Virtual Server (/Common/bnc5_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Virtual Server (/Common/bnc5_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy missing (bnc5_lp not defined in this fragment)] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc5_lp } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for Virtual Server (/Common/bnc5_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy policy missing (second name)] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc5_missing2 } } -> rc=1 01070712:3: Values (/Common/bnc5_missing2) specified for Virtual Server (/Common/bnc5_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy policy missing] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc5_missing } } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for Virtual Server (/Common/bnc5_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy policy wrongkind /Common/http] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/http } } -> rc=1 01070712:3: Values (/Common/http) specified for Virtual Server (/Common/bnc5_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-rules] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-rules { /Common/bnc5_missing } } -> rc=1 Syntax Error:(line 1) "security-nat-rules" may not be specified in the context of the "create" command. "security-nat-rules" may be specified using the following commands: reset-stats, show
VERIFY [vs metadata persist] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } metadata { m1 { persist /Common/source_addr } } } -> rc=1 Syntax Error:(line 1) invalid property value "persist":"/Common/source_addr"
VERIFY [net self service-policy missing (second name)] net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv service-policy /Common/bnc5_missing2 } -> rc=1 01070712:3: Values (/Common/bnc5_missing2) specified for self IP (/Common/bnc5_self): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [net self service-policy missing] net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv service-policy /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for self IP (/Common/bnc5_self): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [net self service-policy wrongkind /Common/bnc5_tp] net vlan /Common/bnc5_tv { } ltm pool /Common/bnc5_tp { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv service-policy /Common/bnc5_tp } -> rc=1 01070712:3: Values (/Common/bnc5_tp) specified for self IP (/Common/bnc5_self): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [net route-domain service-policy missing (second name)] net route-domain /Common/bnc5_rd { id 4091 service-policy /Common/bnc5_missing2 } -> rc=1 01070712:3: Values (/Common/bnc5_missing2) specified for route domain (/Common/bnc5_rd): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [net route-domain service-policy missing] net route-domain /Common/bnc5_rd { id 4091 service-policy /Common/bnc5_missing } -> rc=1 01070712:3: Values (/Common/bnc5_missing) specified for route domain (/Common/bnc5_rd): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [net route-domain service-policy wrongkind /Common/bnc5_tp] ltm pool /Common/bnc5_tp { } net route-domain /Common/bnc5_rd { id 4091 service-policy /Common/bnc5_tp } -> rc=1 01070712:3: Values (/Common/bnc5_tp) specified for route domain (/Common/bnc5_rd): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [svp create] net service-policy /Common/bnc5_svp { } -> rc=0 
VERIFY [vs service-policy pos] net service-policy /Common/bnc5_svp { } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } service-policy /Common/bnc5_svp } -> rc=0 
VERIFY [vs service-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } service-policy /Common/bnc5_lp } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [vs fw-enforced-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc5_lp } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [vs fw-staged-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-staged-policy /Common/bnc5_lp } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [vs security-nat-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc5_lp } } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [vs fw-enforced-policy-rules] ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy-rules { r1 } } -> rc=1 Syntax Error:(line 1) "fw-enforced-policy-rules" may not be specified in the context of the "create" command. "fw-enforced-policy-rules" may be specified using the following commands: reset-stats, show
VERIFY [self service-policy pos] net service-policy /Common/bnc5_svp { } net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv service-policy /Common/bnc5_svp } -> rc=0 
VERIFY [self fw-enforced-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv fw-enforced-policy /Common/bnc5_lp } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [rd service-policy pos] net service-policy /Common/bnc5_svp { } net route-domain /Common/bnc5_rd { id 4091 service-policy /Common/bnc5_svp } -> rc=0 
VERIFY [rd fw-enforced-policy wrongkind ltm policy] ltm policy /Common/bnc5_lp { requires { http } rules { } strategy /Common/first-match } net route-domain /Common/bnc5_rd { id 4091 fw-enforced-policy /Common/bnc5_lp } -> rc=1 Syntax Error:(line 1) one or more configuration identifiers must be provided  [setup error: the LTM policy in this fragment did not load; repeated in the next batch]
VERIFY [vs service-policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } /Common/http { } } service-policy /Common/bnc5_lp } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for Virtual Server (/Common/bnc5_v): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } /Common/http { } } fw-enforced-policy /Common/bnc5_lp } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for Virtual Server (/Common/bnc5_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc5_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } /Common/http { } } security-nat-policy { policy /Common/bnc5_lp } } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for Virtual Server (/Common/bnc5_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [self fw-enforced-policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } net vlan /Common/bnc5_tv { } net self /Common/bnc5_self { address 203.0.113.9/24 vlan /Common/bnc5_tv fw-enforced-policy /Common/bnc5_lp } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for self IP (/Common/bnc5_self): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [rd fw-enforced-policy wrongkind ltm policy] ltm pool /Common/bnc5_tp { } ltm policy /Common/bnc5_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc5_tp } } } } strategy /Common/first-match } net route-domain /Common/bnc5_rd { id 4091 fw-enforced-policy /Common/bnc5_lp } -> rc=1 01070712:3: Values (/Common/bnc5_lp) specified for route domain (/Common/bnc5_rd): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
```

### O8

Capture-only dispositions (21.1 tmsh manual pages; no lab case):

- `analytics … report` pages: the SYNTAX section is "Show, save or send an analytics … report"; `entity` and the
  `acl-*`, `os`, `subscriber`, `country-region` and `profiles` words are `view-by` / `drilldown` dimension keywords,
  and `save` / `send-mail` are the commands. No stored object carries them.
- Rows whose section is `create`, `modify`, `net`, `sys`, `apm`, `prompt` or `dc1`/`dc2`: the word is a tmsh command
  or a man-page example entry name, not a configuration block (for example `auth remote-role` lists
  `role-info { <name> { … } }`; `dc1` is the example's entry).
- Rows whose property is `edit`, `mv`, `generate`, `run`, `reset-stats` or `security`: tmsh verbs or module words.
- `partition` on APM, SaaS, security and WAM kinds: listed under DISPLAY or as `[string]`, not as an auth partition
  name the object stores.
- `use-pool` is `[false | true]` or `[enabled | disabled]`; `username-source`, `store-location`, `certificate-type`,
  `header-name`, `claim-value`, `expression`, `userinfo-url`, `log-message` are strings or enums.
- `apm access-info`, `ltm persistence persist-records`, `net ipsec ike-sa`/`ipsec-sa`, `net packet-tester`,
  `security firewall matching-rule`, `security ip-intelligence info` and `sys failover` take the named property as a
  display or command filter.
- `place-after` / `place-before` name a sibling rule in the same firewall rule list; `rule-list` names a
  `security firewall rule-list`.
- `security nat policy` `next-hop { gw [ip address] … }`; `sys management-route` `gateway [ip address]`.
- `sys log-config filter` `icrd` / `rewrite` are log sources; `sys application template` shows `pool $pool_name` in
  template example text; `ilx plugin` `content` is not an iRule.
- `ltm lsn-pool` `persistence { mode … timeout … }` and `ltm message-routing sip profile session`
  `persistence { persist-key … }` are blocks of settings.

### O9

Message-routing transport-config siblings, `net stp` and `net bwc policy` VLAN lists, and `sys application service`
`device-group` (LTM, APM, ASM provisioned; verify only, then one committed case). The first
`mqtt` attempt used `ltm profile mqtt` as the session profile and was refused for that reason
("requested transport config profile (/Common/mqtt) was not found"); it was rerun with `mqttsession` and only the
rerun is listed. A new `net stp` instance is refused in the unit's STP mode, so the VLAN list was verified as a merge into
the existing `cist` instance (verify only; `cist` was unchanged afterwards). The first `sys application service`
fragments omitted the `.app` folder and were refused for that reason; they were rerun with it.

```text
VERIFY [mr-diameter-tc profiles pos] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } } -> rc=0
VERIFY [mr-diameter-tc profiles missing] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/bnc7_missing { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/bnc7_missing) was not found.
VERIFY [mr-diameter-tc profiles wrongkind /Common/gateway_icmp] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/gateway_icmp { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/gateway_icmp) was not found.
VERIFY [mr-diameter-tc profiles other-protocol] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/http { } /Common/tcp { } } } -> rc=1 01020036:3: The requested transport config profile (/Common/http) was not found.
VERIFY [mr-diameter-tc rules pos] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } rules { /Common/bnc7_tr } } -> rc=0
VERIFY [mr-diameter-tc rules missing] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } rules { /Common/bnc7_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/bnc7_missing which does not exist.
VERIFY [mr-diameter-tc rules wrongkind /Common/http] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/http which does not exist.
VERIFY [mr-diameter-tc snat pool pos] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_sp } } -> rc=0
VERIFY [mr-diameter-tc snat pool missing] ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc7_missing) of type (snatpool) doesn't exist.
VERIFY [mr-diameter-tc snat pool wrongkind /Common/bnc7_tp] ltm pool /Common/bnc7_tp { } ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
VERIFY [mr-sip-tc profiles pos] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } } -> rc=0
VERIFY [mr-sip-tc profiles missing] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/bnc7_missing { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/bnc7_missing) was not found.
VERIFY [mr-sip-tc profiles wrongkind /Common/gateway_icmp] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/gateway_icmp { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/gateway_icmp) was not found.
VERIFY [mr-sip-tc profiles other-protocol] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/http { } /Common/tcp { } } } -> rc=1 01020036:3: The requested transport config profile (/Common/http) was not found.
VERIFY [mr-sip-tc rules pos] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/bnc7_tr } } -> rc=0
VERIFY [mr-sip-tc rules missing] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/bnc7_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/bnc7_missing which does not exist.
VERIFY [mr-sip-tc rules wrongkind /Common/http] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/http which does not exist.
VERIFY [mr-sip-tc snat pool pos] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_sp } } -> rc=0
VERIFY [mr-sip-tc snat pool missing] ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc7_missing) of type (snatpool) doesn't exist.
VERIFY [mr-sip-tc snat pool wrongkind /Common/bnc7_tp] ltm pool /Common/bnc7_tp { } ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
VERIFY [net stp vlans pos] net vlan /Common/bnc7_tv { } net stp /Common/bnc7_stp { instance-id 7 vlans { /Common/bnc7_tv } } -> rc=1 01070091:3: Request not valid in the current STP mode.
VERIFY [net stp vlans missing] net stp /Common/bnc7_stp { instance-id 7 vlans { /Common/bnc7_missing } } -> rc=1 01070091:3: Request not valid in the current STP mode.
VERIFY [net stp vlans wrongkind /Common/http] net stp /Common/bnc7_stp { instance-id 7 vlans { /Common/http } } -> rc=1 01070091:3: Request not valid in the current STP mode.
VERIFY [net stp vlans vlan-group] net vlan-group /Common/bnc7_vg { } net stp /Common/bnc7_stp { instance-id 7 vlans { /Common/bnc7_vg } } -> rc=1 01070091:3: Request not valid in the current STP mode.
VERIFY [net bwc policy pos] net bwc policy /Common/bnc7_bwc { max-rate 10000000 } -> rc=0
VERIFY [net bwc policy vlans] net vlan /Common/bnc7_tv { } net bwc policy /Common/bnc7_bwc { max-rate 10000000 vlans { /Common/bnc7_tv } } -> rc=1 Syntax Error:(line 2) "vlans" unknown property
VERIFY [mr-mqtt-tc profiles pos] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } } -> rc=0
VERIFY [mr-mqtt-tc profiles missing] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/bnc7_missing { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/bnc7_missing) was not found.
VERIFY [mr-mqtt-tc profiles wrongkind /Common/gateway_icmp] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/gateway_icmp { } /Common/tcp { } } } -> rc=1 01020036:3: The requested profile (/Common/gateway_icmp) was not found.
VERIFY [mr-mqtt-tc profiles ltm profile mqtt] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqtt { } /Common/tcp { } } } -> rc=1 01020036:3: The requested transport config profile (/Common/mqtt) was not found.
VERIFY [mr-mqtt-tc profiles diametersession (other message-routing protocol)] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } } -> rc=0
VERIFY [mr-mqtt-tc rules pos] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } rules { /Common/bnc7_tr } } -> rc=0
VERIFY [mr-mqtt-tc rules missing] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } rules { /Common/bnc7_missing } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/bnc7_missing which does not exist.
VERIFY [mr-mqtt-tc rules wrongkind /Common/http] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } rules { /Common/http } } -> rc=1 01070341:3: Virtual server /Common/bnc7_tc references rule /Common/http which does not exist.
VERIFY [mr-mqtt-tc snat pool pos] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_sp } } -> rc=0
VERIFY [mr-mqtt-tc snat pool missing] ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc7_missing) of type (snatpool) doesn't exist.
VERIFY [mr-mqtt-tc snat pool wrongkind /Common/bnc7_tp] ltm pool /Common/bnc7_tp { } ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
VERIFY [net stp cist vlans pos] net vlan /Common/bnc7_tv { } net stp /Common/cist { vlans { /Common/internal /Common/bnc7_tv } } -> rc=0
VERIFY [net stp cist vlans missing] net stp /Common/cist { vlans { /Common/internal /Common/bnc7_missing } } -> rc=1 01070094:3: Referenced vlan (/Common/bnc7_missing) is hidden, does not exist, or is already on another instance.
VERIFY [net stp cist vlans wrongkind /Common/http] net stp /Common/cist { vlans { /Common/internal /Common/http } } -> rc=1 01070094:3: Referenced vlan (/Common/http) is hidden, does not exist, or is already on another instance.
VERIFY [net stp cist vlans vlan-group] net vlan-group /Common/bnc7_vg { } net stp /Common/cist { vlans { /Common/internal /Common/bnc7_vg } } -> rc=1 01070094:3: Referenced vlan (/Common/bnc7_vg) is hidden, does not exist, or is already on another instance.
VERIFY [sys app service no dg] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { template /Common/bnc7_t } -> rc=0
VERIFY [sys app service device-group pos] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group /Common/gtm template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group missing] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group /Common/bnc7_missing template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group wrongkind /Common/http] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group /Common/http template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group none] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group none template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group default] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group default template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group non-default] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group non-default template /Common/bnc7_t traffic-group none } -> rc=0
VERIFY [sys app service device-group pos (no traffic-group)] sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } sys folder /Common/bnc7_s.app { } sys application service /Common/bnc7_s.app/bnc7_s { device-group /Common/gtm template /Common/bnc7_t } -> rc=0
ABSENT-BEFORE ok: sys application service /Common/bnc7_s.app/bnc7_s, sys folder /Common/bnc7_s.app, sys application template /Common/bnc7_t
MERGE sys application template /Common/bnc7_t { actions { definition { implementation { } presentation { } } } } -> rc=0
APPLIANCE $ tmsh -q create sys application service /Common/bnc7_s template /Common/bnc7_t device-group /Common/bnc7_missing
01020036:3: The requested device group (/Common/bnc7_missing) was not found.
rc=1
APPLIANCE $ tmsh -q create sys application service /Common/bnc7_s template /Common/bnc7_t device-group /Common/http
01020036:3: The requested device group (/Common/http) was not found.
rc=1
APPLIANCE $ tmsh -q create sys application service /Common/bnc7_s template /Common/bnc7_t device-group /Common/gtm traffic-group none
01070734:3: Configuration error: Invalid Devicegroup Reference. The app_instance (/Common/bnc7_s.app/bnc7_s) requires app_template (/Common/bnc7_t) to be syncd to the same devices
rc=1
APPLIANCE $ tmsh -q list sys application service /Common/bnc7_s.app/bnc7_s device-group traffic-group
01020036:3: The requested application instance (bnc7_s.app/bnc7_s) was not found.
rc=1
APPLIANCE $ tmsh -q list sys folder /Common/bnc7_s.app device-group traffic-group inherited-devicegroup
01020036:3: The requested folder (/Common/bnc7_s.app) was not found.
rc=1
CLEANUP left: []
ABSENT-AFTER sys application service /Common/bnc7_s.app/bnc7_s: True
ABSENT-AFTER sys folder /Common/bnc7_s.app: True
ABSENT-AFTER sys application template /Common/bnc7_t: True
```

### O10

GTM provisioned at `nominal` (LTM, APM, ASM unchanged). Verify-only monitor rules on server, server virtual
server, link, pool `a` and `aaaa` and pool member; prober-pool; region member pool; wide IP controls. The
stock GTM monitors `http`, `tcp`, `gateway_icmp`, `bigip`, `bigip_link` and `none` (`gtm monitor none none {
destination *:ircu-2 }`) exist. Every listener fragment was refused because the configuration loader does not
accept `gtm listener` components (one line per listener kind is kept below), so the listeners were measured with
`tmsh create`, which commits; see the committed block after this one.

```text
VERIFY [server monitor stock http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/http } -> rc=0
VERIFY [server monitor custom gtm http] gtm datacenter /Common/bnc7_dc { } gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/bnc7_gm } -> rc=0
VERIFY [server monitor gateway_icmp] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/gateway_icmp } -> rc=0
VERIFY [server monitor bigip] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/bigip } -> rc=1 01071033:3: Server (/Common/bnc7_srv) contains monitor (/Common/bigip) which is an invalid type.
VERIFY [server monitor none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor none } -> rc=0
VERIFY [server monitor /Common/none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/none } -> rc=1 01071033:3: Server (/Common/bnc7_srv) contains monitor (/Common/none) which is an invalid type.
VERIFY [server monitor "none"] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor "none" } -> rc=0
VERIFY [server monitor default] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor default } -> rc=1 01070022:3: The monitor template default was not found.
VERIFY [server monitor missing] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/bnc7_missing } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [server monitor wrongkind ltm-only inband] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/inband } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [server monitor wrongkind custom ltm http] gtm datacenter /Common/bnc7_dc { } ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/bnc7_lm } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [server monitor wrongkind profile clientssl] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [server monitor and] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/http and /Common/tcp } -> rc=0
VERIFY [server monitor and none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor /Common/http and none } -> rc=1 Syntax Error:(line 2) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [server monitor min] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor min 1 of { /Common/http /Common/tcp } } -> rc=0
VERIFY [server monitor require] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor require 1 from 2 { /Common/http /Common/tcp } } -> rc=1 Syntax Error:(line 2) invalid monitor rule, a "require" rule can only specify one monitor
VERIFY [server vs monitor stock http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/http } } } -> rc=0
VERIFY [server vs monitor custom gtm http] gtm datacenter /Common/bnc7_dc { } gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/bnc7_gm } } } -> rc=0
VERIFY [server vs monitor gateway_icmp] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/gateway_icmp } } } -> rc=0
VERIFY [server vs monitor bigip] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/bigip } } } -> rc=1 01071034:3: VS (vs1) of Server (/Common/bnc7_srv) contains monitor (/Common/bigip) which is an invalid type.
VERIFY [server vs monitor none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor none } } } -> rc=0
VERIFY [server vs monitor /Common/none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/none } } } -> rc=1 01071034:3: VS (vs1) of Server (/Common/bnc7_srv) contains monitor (/Common/none) which is an invalid type.
VERIFY [server vs monitor "none"] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor "none" } } } -> rc=0
VERIFY [server vs monitor default] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor default } } } -> rc=1 01070022:3: The monitor template default was not found.
VERIFY [server vs monitor missing] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/bnc7_missing } } } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [server vs monitor wrongkind ltm-only inband] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/inband } } } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [server vs monitor wrongkind custom ltm http] gtm datacenter /Common/bnc7_dc { } ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/bnc7_lm } } } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [server vs monitor wrongkind profile clientssl] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/clientssl } } } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [server vs monitor and] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/http and /Common/tcp } } } -> rc=0
VERIFY [server vs monitor and none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor /Common/http and none } } } -> rc=1 Syntax Error:(line 2) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [server vs monitor min] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor min 1 of { /Common/http /Common/tcp } } } } -> rc=0
VERIFY [server vs monitor require] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 monitor require 1 from 2 { /Common/http /Common/tcp } } } } -> rc=1 Syntax Error:(line 2) invalid monitor rule, a "require" rule can only specify one monitor
VERIFY [link monitor stock http] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/http } -> rc=1 01070588:7: The requested monitor rule (/Common/http) can only be applied to pool members.
VERIFY [link monitor custom gtm http] gtm datacenter /Common/bnc7_dc { } gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/bnc7_gm } -> rc=1 01070588:7: The requested monitor rule (/Common/bnc7_gm) can only be applied to pool members.
VERIFY [link monitor gateway_icmp] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/gateway_icmp } -> rc=0
VERIFY [link monitor bigip] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/bigip } -> rc=1 01070588:7: The requested monitor rule (/Common/bigip) can only be applied to pool members.
VERIFY [link monitor none] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor none } -> rc=0
VERIFY [link monitor /Common/none] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/none } -> rc=1 01071033:3: Link (/Common/bnc7_ln) contains monitor (/Common/none) which is an invalid type.
VERIFY [link monitor "none"] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor "none" } -> rc=0
VERIFY [link monitor default] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor default } -> rc=1 01070022:3: The monitor template default was not found.
VERIFY [link monitor missing] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/bnc7_missing } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [link monitor wrongkind ltm-only inband] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/inband } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [link monitor wrongkind custom ltm http] gtm datacenter /Common/bnc7_dc { } ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/bnc7_lm } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [link monitor wrongkind profile clientssl] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [link monitor and] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/http and /Common/tcp } -> rc=1 01070588:7: The requested monitor rule (/Common/http and /Common/tcp) can only be applied to pool members.
VERIFY [link monitor and none] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor /Common/http and none } -> rc=1 Syntax Error:(line 2) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [link monitor min] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor min 1 of { /Common/http /Common/tcp } } -> rc=1 01070588:7: The requested monitor rule (min 1 of /Common/http /Common/tcp) can only be applied to pool members.
VERIFY [link monitor require] gtm datacenter /Common/bnc7_dc { } gtm link /Common/bnc7_ln { datacenter /Common/bnc7_dc router-addresses { 192.0.2.92 { } } monitor require 1 from 2 { /Common/http /Common/tcp } } -> rc=1 Syntax Error:(line 2) "require" invalid argument, "require" may not be specified
VERIFY [pool a monitor stock http] gtm pool a /Common/bnc7_pa { monitor /Common/http } -> rc=0
VERIFY [pool a monitor custom gtm http] gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm pool a /Common/bnc7_pa { monitor /Common/bnc7_gm } -> rc=0
VERIFY [pool a monitor gateway_icmp] gtm pool a /Common/bnc7_pa { monitor /Common/gateway_icmp } -> rc=0
VERIFY [pool a monitor bigip] gtm pool a /Common/bnc7_pa { monitor /Common/bigip } -> rc=0
VERIFY [pool a monitor none] gtm pool a /Common/bnc7_pa { monitor none } -> rc=0
VERIFY [pool a monitor /Common/none] gtm pool a /Common/bnc7_pa { monitor /Common/none } -> rc=1 01071628:3: Cannot assign a 'none' monitor to a GTM Pool.
VERIFY [pool a monitor "none"] gtm pool a /Common/bnc7_pa { monitor "none" } -> rc=0
VERIFY [pool a monitor default] gtm pool a /Common/bnc7_pa { monitor default } -> rc=0
VERIFY [pool a monitor missing] gtm pool a /Common/bnc7_pa { monitor /Common/bnc7_missing } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [pool a monitor wrongkind ltm-only inband] gtm pool a /Common/bnc7_pa { monitor /Common/inband } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [pool a monitor wrongkind custom ltm http] ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm pool a /Common/bnc7_pa { monitor /Common/bnc7_lm } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [pool a monitor wrongkind profile clientssl] gtm pool a /Common/bnc7_pa { monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [pool a monitor and] gtm pool a /Common/bnc7_pa { monitor /Common/http and /Common/tcp } -> rc=0
VERIFY [pool a monitor and none] gtm pool a /Common/bnc7_pa { monitor /Common/http and none } -> rc=1 Syntax Error:(line 1) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool a monitor min] gtm pool a /Common/bnc7_pa { monitor min 1 of { /Common/http /Common/tcp } } -> rc=0
VERIFY [pool a monitor require] gtm pool a /Common/bnc7_pa { monitor require 1 from 2 { /Common/http /Common/tcp } } -> rc=1 Syntax Error:(line 1) invalid monitor rule, a "require" rule can only specify one monitor
VERIFY [pool a member monitor stock http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/http } } } -> rc=0
VERIFY [pool a member monitor custom gtm http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/bnc7_gm } } } -> rc=0
VERIFY [pool a member monitor gateway_icmp] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/gateway_icmp } } } -> rc=0
VERIFY [pool a member monitor bigip] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/bigip } } } -> rc=0
VERIFY [pool a member monitor none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor none } } } -> rc=0
VERIFY [pool a member monitor /Common/none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/none } } } -> rc=0
VERIFY [pool a member monitor "none"] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor "none" } } } -> rc=0
VERIFY [pool a member monitor default] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor default } } } -> rc=0
VERIFY [pool a member monitor missing] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/bnc7_missing } } } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [pool a member monitor wrongkind ltm-only inband] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/inband } } } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [pool a member monitor wrongkind custom ltm http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/bnc7_lm } } } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [pool a member monitor wrongkind profile clientssl] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/clientssl } } } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [pool a member monitor and] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/http and /Common/tcp } } } -> rc=0
VERIFY [pool a member monitor and none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor /Common/http and none } } } -> rc=1 Syntax Error:(line 3) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool a member monitor min] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor min 1 of { /Common/http /Common/tcp } } } } -> rc=0
VERIFY [pool a member monitor require] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { members { /Common/bnc7_srv:vs1 { monitor require 1 from 2 { /Common/http /Common/tcp } } } } -> rc=1 Syntax Error:(line 3) invalid monitor rule, a "require" rule can only specify one monitor
VERIFY [pool aaaa monitor stock http] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/http } -> rc=0
VERIFY [pool aaaa monitor custom gtm http] gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/bnc7_gm } -> rc=0
VERIFY [pool aaaa monitor gateway_icmp] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/gateway_icmp } -> rc=0
VERIFY [pool aaaa monitor bigip] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/bigip } -> rc=0
VERIFY [pool aaaa monitor none] gtm pool aaaa /Common/bnc7_paaaa { monitor none } -> rc=0
VERIFY [pool aaaa monitor /Common/none] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/none } -> rc=1 01071628:3: Cannot assign a 'none' monitor to a GTM Pool.
VERIFY [pool aaaa monitor "none"] gtm pool aaaa /Common/bnc7_paaaa { monitor "none" } -> rc=0
VERIFY [pool aaaa monitor default] gtm pool aaaa /Common/bnc7_paaaa { monitor default } -> rc=0
VERIFY [pool aaaa monitor missing] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/bnc7_missing } -> rc=1 01070022:3: The monitor template /Common/bnc7_missing was not found.
VERIFY [pool aaaa monitor wrongkind ltm-only inband] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/inband } -> rc=1 01070022:3: The monitor template /Common/inband was not found.
VERIFY [pool aaaa monitor wrongkind custom ltm http] ltm monitor http /Common/bnc7_lm { defaults-from /Common/http } gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/bnc7_lm } -> rc=1 01070022:3: The monitor template /Common/bnc7_lm was not found.
VERIFY [pool aaaa monitor wrongkind profile clientssl] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/clientssl } -> rc=1 01070022:3: The monitor template /Common/clientssl was not found.
VERIFY [pool aaaa monitor and] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/http and /Common/tcp } -> rc=0
VERIFY [pool aaaa monitor and none] gtm pool aaaa /Common/bnc7_paaaa { monitor /Common/http and none } -> rc=1 Syntax Error:(line 1) "none" may not be specified in an "and", "min" or "require" rule
VERIFY [pool aaaa monitor min] gtm pool aaaa /Common/bnc7_paaaa { monitor min 1 of { /Common/http /Common/tcp } } -> rc=0
VERIFY [pool aaaa monitor require] gtm pool aaaa /Common/bnc7_paaaa { monitor require 1 from 2 { /Common/http /Common/tcp } } -> rc=1 Syntax Error:(line 1) invalid monitor rule, a "require" rule can only specify one monitor
VERIFY [pool cname monitor (wrong-section control)] gtm pool cname /Common/bnc7_pc { monitor /Common/http } -> rc=1 Syntax Error:(line 1) "monitor" unknown property
VERIFY [datacenter prober-pool pos] gtm prober-pool /Common/bnc7_pp { } gtm datacenter /Common/bnc7_dc { prober-preference pool prober-pool /Common/bnc7_pp } -> rc=0
VERIFY [datacenter prober-pool missing] gtm datacenter /Common/bnc7_dc { prober-preference pool prober-pool /Common/bnc7_missing } -> rc=1 0107130d:3: Select a valid Prober Pool value for Data center /Common/bnc7_dc.
VERIFY [datacenter prober-pool wrongkind /Common/http] gtm datacenter /Common/bnc7_dc { prober-preference pool prober-pool /Common/http } -> rc=1 0107130d:3: Select a valid Prober Pool value for Data center /Common/bnc7_dc.
VERIFY [datacenter prober-pool ltm pool] ltm pool /Common/bnc7_tp { } gtm datacenter /Common/bnc7_dc { prober-preference pool prober-pool /Common/bnc7_tp } -> rc=1 0107130d:3: Select a valid Prober Pool value for Data center /Common/bnc7_dc.
VERIFY [datacenter prober-pool none] gtm datacenter /Common/bnc7_dc { prober-preference pool prober-pool none } -> rc=1 01071b57:3: The prober preference value for data center /Common/bnc7_dc requires a valid prober pool.
VERIFY [server prober-pool pos] gtm prober-pool /Common/bnc7_pp { } gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host prober-preference pool prober-pool /Common/bnc7_pp } -> rc=0
VERIFY [server prober-pool missing] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host prober-preference pool prober-pool /Common/bnc7_missing } -> rc=1 0107130e:3: Select a valid Prober Pool value for Server /Common/bnc7_srv.
VERIFY [server prober-pool wrongkind /Common/http] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host prober-preference pool prober-pool /Common/http } -> rc=1 0107130e:3: Select a valid Prober Pool value for Server /Common/bnc7_srv.
VERIFY [server prober-pool ltm pool] ltm pool /Common/bnc7_tp { } gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host prober-preference pool prober-pool /Common/bnc7_tp } -> rc=1 0107130e:3: Select a valid Prober Pool value for Server /Common/bnc7_srv.
VERIFY [server prober-pool none] gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host prober-preference pool prober-pool none } -> rc=1 01071b5d:3: The prober preference value 'pool' for server /Common/bnc7_srv requires a valid prober pool.
VERIFY [region member pool pos] gtm pool a /Common/bnc7_pa { } gtm region /Common/bnc7_rg { region-members { pool /Common/bnc7_pa { } } } -> rc=0
VERIFY [region member pool missing] gtm region /Common/bnc7_rg { region-members { pool /Common/bnc7_missing { } } } -> rc=1 01070245:3: Region refers to a nonexistent pool: /Common/bnc7_missing
VERIFY [region member pool wrongkind /Common/http] gtm region /Common/bnc7_rg { region-members { pool /Common/http { } } } -> rc=1 01070245:3: Region refers to a nonexistent pool: /Common/http
VERIFY [region member pool ltm pool] ltm pool /Common/bnc7_tp { } gtm region /Common/bnc7_rg { region-members { pool /Common/bnc7_tp { } } } -> rc=1 01070245:3: Region refers to a nonexistent pool: /Common/bnc7_tp
VERIFY [region member pool gtm pool aaaa] gtm pool aaaa /Common/bnc7_paaaa { } gtm region /Common/bnc7_rg { region-members { pool /Common/bnc7_paaaa { } } } -> rc=0
VERIFY [region member not pool] gtm pool a /Common/bnc7_pa { } gtm region /Common/bnc7_rg { region-members { not pool /Common/bnc7_pa { } } } -> rc=0
VERIFY [listener bare] gtm listener /Common/bnc7_l { address 192.0.2.93 } -> rc=1 Syntax Error:(line 1) "gtm-listener" component cannot be loaded because it is not a valid component.
VERIFY [listener-doh-proxy bare] gtm listener-doh-proxy /Common/bnc7_l { address 192.0.2.93 } -> rc=1 Syntax Error:(line 1) "gtm-listener-doh-proxy" component cannot be loaded because it is not a valid component.
VERIFY [listener-doh-server bare] gtm listener-doh-server /Common/bnc7_l { address 192.0.2.93 } -> rc=1 Syntax Error:(line 1) "gtm-listener-doh-server" component cannot be loaded because it is not a valid component.
VERIFY [wideip a pools pos] gtm pool a /Common/bnc7_pa { } gtm wideip a /Common/bnc7.example.com { pools { /Common/bnc7_pa { } } } -> rc=0
VERIFY [wideip a pools missing] gtm wideip a /Common/bnc7.example.com { pools { /Common/bnc7_missing { } } } -> rc=1 01070233:3: Wideip Pool refers to nonexistent Pool /Common/bnc7_missing
VERIFY [wideip a pools wrongkind /Common/http] gtm wideip a /Common/bnc7.example.com { pools { /Common/http { } } } -> rc=1 01070233:3: Wideip Pool refers to nonexistent Pool /Common/http
VERIFY [wideip a pools ltm pool] ltm pool /Common/bnc7_tp { } gtm wideip a /Common/bnc7.example.com { pools { /Common/bnc7_tp { } } } -> rc=1 01070233:3: Wideip Pool refers to nonexistent Pool /Common/bnc7_tp
VERIFY [wideip a pools gtm pool aaaa] gtm pool aaaa /Common/bnc7_paaaa { } gtm wideip a /Common/bnc7.example.com { pools { /Common/bnc7_paaaa { } } } -> rc=1 01070233:3: Wideip Pool refers to nonexistent Pool /Common/bnc7_paaaa
VERIFY [wideip a rules pos] gtm rule /Common/bnc7_gr { when DNS_REQUEST { } } gtm wideip a /Common/bnc7.example.com { rules { /Common/bnc7_gr } } -> rc=0
VERIFY [wideip a rules missing] gtm wideip a /Common/bnc7.example.com { rules { /Common/bnc7_missing } } -> rc=1 01070709:7: Wideip rule (/Common/bnc7_missing) not found
VERIFY [wideip a rules wrongkind /Common/http] gtm wideip a /Common/bnc7.example.com { rules { /Common/http } } -> rc=1 01070709:7: Wideip rule (/Common/http) not found
VERIFY [wideip a rules ltm rule] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } gtm wideip a /Common/bnc7.example.com { rules { /Common/bnc7_tr } } -> rc=1 01070709:7: Wideip rule (/Common/bnc7_tr) not found
VERIFY [wideip a last-resort-pool pos] gtm pool a /Common/bnc7_pa { } gtm wideip a /Common/bnc7.example.com { last-resort-pool a /Common/bnc7_pa } -> rc=0
VERIFY [wideip a last-resort-pool missing] gtm wideip a /Common/bnc7.example.com { last-resort-pool a /Common/bnc7_missing } -> rc=1 0107019c:3: Last resort pool /Common/bnc7_missing of type A specified for wide IP bnc7.example.com of type A does not exist
VERIFY [wideip a last-resort-pool wrongkind /Common/http] gtm wideip a /Common/bnc7.example.com { last-resort-pool a /Common/http } -> rc=1 0107019c:3: Last resort pool /Common/http of type A specified for wide IP bnc7.example.com of type A does not exist
```

Committed GTM cases: listener references (each accepted listener deleted at once), stored forms of the GTM monitor
sentinels, and in-use tracking. Pool-member attribute lines other than `monitor` are omitted from the listings. The
listener read-back command was malformed (tmsh refused the `source-address-translation` filter), so tracking of the
listener pool is shown by the refused pool delete instead.

```text
ABSENT-BEFORE ok: gtm listener /Common/bnc7_l, gtm listener-doh-proxy /Common/bnc7_l, gtm listener-doh-server /Common/bnc7_l, gtm region /Common/bnc7_rg, gtm pool a /Common/bnc7_pa, gtm pool a /Common/bnc7_pa2, gtm server /Common/bnc7_srv, gtm datacenter /Common/bnc7_dc, ltm virtual /Common/bnc7_l, ltm pool /Common/bnc7_tp, ltm snatpool /Common/bnc7_sp, net vlan /Common/bnc7_tv, gtm monitor http /Common/bnc7_gm
MERGE ltm pool /Common/bnc7_tp { } ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } net vlan /Common/bnc7_tv { } gtm monitor http /Common/bnc7_gm { defaults-from /Common/http } gtm datacenter /Common/bnc7_dc { } gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices { d1 { addresses { 192.0.2.90 { } } } } product generic-host virtual-servers { vs1 { destination 192.0.2.91:80 } } } gtm pool a /Common/bnc7_pa { } -> rc=0
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_missing
01020056:3: Error computing object status for pool (/Common/bnc7_missing).
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_pa
01020036:3: The requested pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_missing
01020036:3: The requested last hop pool (/Common/bnc7_missing) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 last-hop-pool /Common/bnc7_pa
01020036:3: The requested last hop pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 source-address-translation { type snat pool /Common/bnc7_tp }
0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/bnc7_missing }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/bnc7_missing
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/http }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/http
rc=1
APPLIANCE $ tmsh -q create gtm listener /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_tp source-address-translation { type snat pool /Common/bnc7_sp } vlans-enabled vlans replace-all-with { /Common/bnc7_tv }
rc=0
APPLIANCE $ tmsh -q list gtm listener /Common/bnc7_l pool last-hop-pool source-address-translation vlans; tmsh -q list ltm virtual /Common/bnc7_l pool last-hop-pool source-address-translation vlans 2>&1 | head -20
Syntax Error: a "{" must follow property group "source-address-translation"
rc=0
APPLIANCE $ tmsh -q delete ltm pool /Common/bnc7_tp
01070265:3: The Pool (/Common/bnc7_tp) cannot be deleted because it is in use by a Virtual Server (/Common/bnc7_l).
rc=1
APPLIANCE $ tmsh -q delete gtm listener /Common/bnc7_l
rc=0
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_missing
01020036:3: The requested pool (/Common/bnc7_missing) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_pa
01020036:3: The requested pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_missing
01020036:3: The requested last hop pool (/Common/bnc7_missing) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 last-hop-pool /Common/bnc7_pa
01020036:3: The requested last hop pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 source-address-translation { type snat pool /Common/bnc7_tp }
0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/bnc7_missing }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/bnc7_missing
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/http }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/http
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-proxy /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_tp source-address-translation { type snat pool /Common/bnc7_sp } vlans-enabled vlans replace-all-with { /Common/bnc7_tv }
rc=0
APPLIANCE $ tmsh -q list gtm listener-doh-proxy /Common/bnc7_l pool last-hop-pool source-address-translation vlans; tmsh -q list ltm virtual /Common/bnc7_l pool last-hop-pool source-address-translation vlans 2>&1 | head -20
Syntax Error: a "{" must follow property group "source-address-translation"
rc=0
APPLIANCE $ tmsh -q delete ltm pool /Common/bnc7_tp
01070265:3: The Pool (/Common/bnc7_tp) cannot be deleted because it is in use by a Virtual Server (/Common/bnc7_l).
rc=1
APPLIANCE $ tmsh -q delete gtm listener-doh-proxy /Common/bnc7_l
rc=0
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_missing
01020036:3: The requested pool (/Common/bnc7_missing) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_pa
01020036:3: The requested pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_missing
01020056:3: Error computing object status for pool (/Common/bnc7_missing).
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 last-hop-pool /Common/bnc7_pa
01020036:3: The requested last hop pool (/Common/bnc7_pa) was not found.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 source-address-translation { type snat pool /Common/bnc7_tp }
0107163f:3: Pool (/Common/bnc7_tp) of type (snatpool) doesn't exist.
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/bnc7_missing }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/bnc7_missing
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 vlans-enabled vlans replace-all-with { /Common/http }
01070335:3: Virtual Server /Common/bnc7_l refers to nonexistent Vlan /Common/http
rc=1
APPLIANCE $ tmsh -q create gtm listener-doh-server /Common/bnc7_l address 192.0.2.93 pool /Common/bnc7_tp last-hop-pool /Common/bnc7_tp source-address-translation { type snat pool /Common/bnc7_sp } vlans-enabled vlans replace-all-with { /Common/bnc7_tv }
rc=0
APPLIANCE $ tmsh -q list gtm listener-doh-server /Common/bnc7_l pool last-hop-pool source-address-translation vlans; tmsh -q list ltm virtual /Common/bnc7_l pool last-hop-pool source-address-translation vlans 2>&1 | head -20
Syntax Error: a "{" must follow property group "source-address-translation"
rc=0
APPLIANCE $ tmsh -q delete ltm pool /Common/bnc7_tp
01070265:3: The Pool (/Common/bnc7_tp) cannot be deleted because it is in use by a Virtual Server (/Common/bnc7_l).
rc=1
APPLIANCE $ tmsh -q delete gtm listener-doh-server /Common/bnc7_l
rc=0
MERGE gtm pool a /Common/bnc7_pa2 { monitor default members { /Common/bnc7_srv:vs1 { monitor /Common/none } } } -> rc=0
APPLIANCE $ tmsh -q list gtm pool a /Common/bnc7_pa2 monitor members
gtm pool a bnc7_pa2 {
    members {
        bnc7_srv:vs1 {
            monitor none
        }
    }
    monitor default
}
rc=0
MERGE gtm pool a /Common/bnc7_pa2 { monitor "none" members replace-all-with { /Common/bnc7_srv:vs1 { monitor default } } } -> rc=0
APPLIANCE $ tmsh -q list gtm pool a /Common/bnc7_pa2 monitor members
gtm pool a bnc7_pa2 {
    members {
        bnc7_srv:vs1 {
            monitor default
        }
    }
    monitor default
}
rc=0
MERGE gtm pool a /Common/bnc7_pa2 { monitor min 1 of { /Common/bnc7_gm /Common/tcp } members replace-all-with { /Common/bnc7_srv:vs1 { monitor none } } } -> rc=0
APPLIANCE $ tmsh -q list gtm pool a /Common/bnc7_pa2 monitor members
gtm pool a bnc7_pa2 {
    members {
        bnc7_srv:vs1 {
            monitor none
        }
    }
    monitor min 1 of { bnc7_gm tcp }
}
rc=0
APPLIANCE $ tmsh -q delete gtm monitor http /Common/bnc7_gm
01070083:3: Monitor /Common/bnc7_gm is in use.
rc=1
MERGE gtm server /Common/bnc7_srv { datacenter /Common/bnc7_dc devices replace-all-with { d1 { addresses { 192.0.2.90 { } } } } product generic-host monitor none virtual-servers replace-all-with { vs1 { destination 192.0.2.91:80 monitor "none" } } } -> rc=0
APPLIANCE $ tmsh -q list gtm server /Common/bnc7_srv monitor virtual-servers
gtm server bnc7_srv {
    monitor none
    virtual-servers {
        vs1 {
            monitor none
        }
    }
}
rc=0
MERGE gtm region /Common/bnc7_rg { region-members { pool /Common/bnc7_pa { } } } -> rc=0
APPLIANCE $ tmsh -q delete gtm pool a /Common/bnc7_pa
0107070b:7: Wideip pool (/Common/bnc7_pa) is referenced by one or more regions
rc=1
CLEANUP left: []
ABSENT-AFTER gtm listener /Common/bnc7_l: True
ABSENT-AFTER gtm listener-doh-proxy /Common/bnc7_l: True
ABSENT-AFTER gtm listener-doh-server /Common/bnc7_l: True
ABSENT-AFTER gtm region /Common/bnc7_rg: True
ABSENT-AFTER gtm pool a /Common/bnc7_pa: True
ABSENT-AFTER gtm pool a /Common/bnc7_pa2: True
ABSENT-AFTER gtm server /Common/bnc7_srv: True
ABSENT-AFTER gtm datacenter /Common/bnc7_dc: True
ABSENT-AFTER ltm virtual /Common/bnc7_l: True
ABSENT-AFTER ltm pool /Common/bnc7_tp: True
ABSENT-AFTER ltm snatpool /Common/bnc7_sp: True
ABSENT-AFTER net vlan /Common/bnc7_tv: True
ABSENT-AFTER gtm monitor http /Common/bnc7_gm: True
```

### O11

AFM provisioned at `nominal` (LTM, APM, ASM unchanged; GTM returned to `none` first). Verify-only fragments, then one
committed NAT next-hop case. Singletons touched by verify-only fragments (`security firewall management-ip-rules`,
`global-rules`, `security packet-filter default-rules`, `security debug register r1`,
`security dos network-whitelist`) were unchanged afterwards. The first `security blacklist-publisher profile`
fragments lacked the mandatory `route-domain` and then a next hop, and the first `security debug register` fragment
used a new name (only `r1`…`r4` exist); those setup refusals are omitted and the corrected cases are listed.

```text
VERIFY [setup fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } -> rc=0
VERIFY [setup rl] security firewall rule-list /Common/bnc7_rl { rules { r1 { action accept ip-protocol tcp } } } -> rc=0
VERIFY [setup np] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } -> rc=0
VERIFY [fw policy irule pos] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_fr } } } -> rc=0
VERIFY [fw policy irule missing] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_missing } } } -> rc=1 01020036:3: The requested iRule (/Common/bnc7_missing) was not found.
VERIFY [fw policy irule wrongkind /Common/http] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp irule /Common/http } } } -> rc=1 01020036:3: The requested iRule (/Common/http) was not found.
VERIFY [fw policy irule ltm rule CLIENT_ACCEPTED only] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_tr } } } -> rc=0
VERIFY [fw policy irule none] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp irule none } } } -> rc=0
VERIFY [fw policy rule-list pos] security firewall rule-list /Common/bnc7_rl { rules { r1 { action accept ip-protocol tcp } } } security firewall policy /Common/bnc7_fp2 { rules { r1 { rule-list /Common/bnc7_rl } } } -> rc=0
VERIFY [fw policy rule-list missing] security firewall policy /Common/bnc7_fp2 { rules { r1 { rule-list /Common/bnc7_missing } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_missing) was not found.
VERIFY [fw policy rule-list wrongkind /Common/bnc7_fr] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall policy /Common/bnc7_fp2 { rules { r1 { rule-list /Common/bnc7_fr } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_fr) was not found.
VERIFY [fw policy rule-list firewall policy] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall policy /Common/bnc7_fp2 { rules { r1 { rule-list /Common/bnc7_fp } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_fp) was not found.
VERIFY [fw policy source vlans pos] net vlan /Common/bnc7_tv { } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_tv } } } } } -> rc=0
VERIFY [fw policy source vlans missing] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_missing } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/bnc7_missing) was not found.
VERIFY [fw policy source vlans wrongkind /Common/http] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/http } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/http) was not found.
VERIFY [fw policy source vlans vlan-group] net vlan-group /Common/bnc7_vg { } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_vg } } } } } -> rc=0
VERIFY [fw policy service-policy pos] net service-policy /Common/bnc7_svp { } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_svp } } } -> rc=0
VERIFY [fw policy service-policy missing] security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_missing } } } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for firewall policy rule (/Common/bnc7_fp2 r1): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw policy service-policy wrongkind /Common/bnc7_fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall policy /Common/bnc7_fp2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_fp } } } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for firewall policy rule (/Common/bnc7_fp2 r1): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw policy top-level service-policy (wrong-section control)] net service-policy /Common/bnc7_svp { } security firewall policy /Common/bnc7_fp2 { service-policy /Common/bnc7_svp } -> rc=1 Syntax Error:(line 2) "service-policy" unknown property
VERIFY [fw policy top-level irule (wrong-section control)] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall policy /Common/bnc7_fp2 { irule /Common/bnc7_fr } -> rc=1 Syntax Error:(line 4) "irule" unknown property
VERIFY [fw rule-list irule pos] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_fr } } } -> rc=0
VERIFY [fw rule-list irule missing] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_missing } } } -> rc=1 01020036:3: The requested iRule (/Common/bnc7_missing) was not found.
VERIFY [fw rule-list irule wrongkind /Common/http] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp irule /Common/http } } } -> rc=1 01020036:3: The requested iRule (/Common/http) was not found.
VERIFY [fw rule-list irule ltm rule CLIENT_ACCEPTED only] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp irule /Common/bnc7_tr } } } -> rc=0
VERIFY [fw rule-list irule none] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp irule none } } } -> rc=0
VERIFY [fw rule-list rule-list pos] security firewall rule-list /Common/bnc7_rl { rules { r1 { action accept ip-protocol tcp } } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { rule-list /Common/bnc7_rl } } } -> rc=1 Syntax Error:(line 2) "rule-list" unknown property
VERIFY [fw rule-list rule-list missing] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { rule-list /Common/bnc7_missing } } } -> rc=1 Syntax Error:(line 1) "rule-list" unknown property
VERIFY [fw rule-list rule-list wrongkind /Common/bnc7_fr] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { rule-list /Common/bnc7_fr } } } -> rc=1 Syntax Error:(line 4) "rule-list" unknown property
VERIFY [fw rule-list rule-list firewall policy] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { rule-list /Common/bnc7_fp } } } -> rc=1 Syntax Error:(line 2) "rule-list" unknown property
VERIFY [fw rule-list source vlans pos] net vlan /Common/bnc7_tv { } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_tv } } } } } -> rc=0
VERIFY [fw rule-list source vlans missing] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_missing } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/bnc7_missing) was not found.
VERIFY [fw rule-list source vlans wrongkind /Common/http] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/http } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/http) was not found.
VERIFY [fw rule-list source vlans vlan-group] net vlan-group /Common/bnc7_vg { } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp source { vlans { /Common/bnc7_vg } } } } } -> rc=0
VERIFY [fw rule-list service-policy pos] net service-policy /Common/bnc7_svp { } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_svp } } } -> rc=0
VERIFY [fw rule-list service-policy missing] security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_missing } } } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for firewall rule group rule (/Common/bnc7_rl2 r1): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw rule-list service-policy wrongkind /Common/bnc7_fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall rule-list /Common/bnc7_rl2 { rules { r1 { action accept ip-protocol tcp service-policy /Common/bnc7_fp } } } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for firewall rule group rule (/Common/bnc7_rl2 r1): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw rule-list top-level service-policy (wrong-section control)] net service-policy /Common/bnc7_svp { } security firewall rule-list /Common/bnc7_rl2 { service-policy /Common/bnc7_svp } -> rc=1 Syntax Error:(line 2) "service-policy" unknown property
VERIFY [fw rule-list top-level irule (wrong-section control)] ltm rule /Common/bnc7_fr { when FLOW_INIT { } } security firewall rule-list /Common/bnc7_rl2 { irule /Common/bnc7_fr } -> rc=1 Syntax Error:(line 4) "irule" unknown property
VERIFY [fw policy rule-list self (policy in policy)] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall policy /Common/bnc7_fp2 { rules { r1 { rule-list /Common/bnc7_fp } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_fp) was not found.
VERIFY [fw mgmt-ip-rules rule-list pos] security firewall rule-list /Common/bnc7_rl { rules { r1 { action accept ip-protocol tcp } } } security firewall management-ip-rules { rules { bnc7_r1 { rule-list /Common/bnc7_rl } } } -> rc=1 01071763:3: A rule list may not be assigned to the management port.
VERIFY [fw mgmt-ip-rules rule-list missing] security firewall management-ip-rules { rules { bnc7_r1 { rule-list /Common/bnc7_missing } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_missing) was not found.
VERIFY [fw mgmt-ip-rules rule-list wrongkind /Common/bnc7_fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall management-ip-rules { rules { bnc7_r1 { rule-list /Common/bnc7_fp } } } -> rc=1 01020036:3: The requested rule list (/Common/bnc7_fp) was not found.
VERIFY [fw mgmt-ip-rules source vlans pos] net vlan /Common/bnc7_tv { } security firewall management-ip-rules { rules { bnc7_r1 { action accept source { vlans { /Common/bnc7_tv } } } } } -> rc=1 Syntax Error:(line 2) "vlans" unknown property
VERIFY [fw mgmt-ip-rules source vlans missing] security firewall management-ip-rules { rules { bnc7_r1 { action accept source { vlans { /Common/bnc7_missing } } } } } -> rc=1 Syntax Error:(line 1) "vlans" unknown property
VERIFY [fw mgmt-ip-rules source vlans wrongkind /Common/http] security firewall management-ip-rules { rules { bnc7_r1 { action accept source { vlans { /Common/http } } } } } -> rc=1 Syntax Error:(line 1) "vlans" unknown property
VERIFY [fw global-rules service-policy pos] net service-policy /Common/bnc7_svp { } security firewall global-rules { service-policy /Common/bnc7_svp } -> rc=0
VERIFY [fw global-rules service-policy missing] security firewall global-rules { service-policy /Common/bnc7_missing } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for firewall global rule container (/Common/global-firewall-rules): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw global-rules service-policy wrongkind /Common/bnc7_fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall global-rules { service-policy /Common/bnc7_fp } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for firewall global rule container (/Common/global-firewall-rules): foreign key index (service_policy_FK) do not point at an item that exists in the database.
VERIFY [fw global-rules enforced-policy pos] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security firewall global-rules { enforced-policy /Common/bnc7_fp } -> rc=0
VERIFY [fw global-rules enforced-policy missing] security firewall global-rules { enforced-policy /Common/bnc7_missing } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for firewall global rule container (/Common/global-firewall-rules): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [fw global-rules enforced-policy wrongkind /Common/bnc7_np] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } security firewall global-rules { enforced-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for firewall global rule container (/Common/global-firewall-rules): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [nat next-hop pool pos] ltm pool /Common/bnc7_tp { } security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_tp } } } } -> rc=0
VERIFY [nat next-hop pool missing] security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_missing } } } } -> rc=0
VERIFY [nat next-hop pool wrongkind /Common/http] security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/http } } } } -> rc=0
VERIFY [nat next-hop pool snatpool] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_sp } } } } -> rc=0
VERIFY [nat next-hop vlan pos] net vlan /Common/bnc7_tv { } security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type vlan vlan /Common/bnc7_tv } } } } -> rc=0
VERIFY [nat next-hop vlan missing] security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type vlan vlan /Common/bnc7_missing } } } } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for security nat policy rule (/Common/bnc7_np2 r1): foreign key index (next_hop_vlan_FK) do not point at an item that exists in the database.
VERIFY [nat next-hop vlan wrongkind /Common/http] security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type vlan vlan /Common/http } } } } -> rc=1 01070712:3: Values (/Common/http) specified for security nat policy rule (/Common/bnc7_np2 r1): foreign key index (next_hop_vlan_FK) do not point at an item that exists in the database.
VERIFY [nat source vlans pos] net vlan /Common/bnc7_tv { } security nat policy /Common/bnc7_np2 { rules { r1 { source { vlans { /Common/bnc7_tv } } } } } -> rc=0
VERIFY [nat source vlans missing] security nat policy /Common/bnc7_np2 { rules { r1 { source { vlans { /Common/bnc7_missing } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/bnc7_missing) was not found.
VERIFY [nat source vlans wrongkind /Common/http] security nat policy /Common/bnc7_np2 { rules { r1 { source { vlans { /Common/http } } } } } -> rc=1 01020036:3: The requested vlan, vlangroup, or tunnel (/Common/http) was not found.
VERIFY [nat next-hop type gateway] security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type gateway gw 192.0.2.1 } } } } -> rc=0
VERIFY [zone vlans pos] net vlan /Common/bnc7_tv { } security zone /Common/bnc7_z { vlans { /Common/bnc7_tv } } -> rc=0
VERIFY [zone vlans missing] security zone /Common/bnc7_z { vlans { /Common/bnc7_missing } } -> rc=1 01070130:3: Vlan name /Common/bnc7_missing does not exist.
VERIFY [zone vlans wrongkind /Common/http] security zone /Common/bnc7_z { vlans { /Common/http } } -> rc=1 01070130:3: Vlan name /Common/http does not exist.
VERIFY [dos network-whitelist source vlans pos] net vlan /Common/bnc7_tv { } security dos network-whitelist /Common/dos-network-whitelist { entries { bnc7_e1 { source { vlans /Common/bnc7_tv } } } } -> rc=0
VERIFY [dos network-whitelist source vlans missing] security dos network-whitelist /Common/dos-network-whitelist { entries { bnc7_e1 { source { vlans /Common/bnc7_missing } } } } -> rc=1 01020036:3: The requested vlan (/Common/bnc7_missing) was not found.
VERIFY [dos network-whitelist source vlans wrongkind /Common/http] security dos network-whitelist /Common/dos-network-whitelist { entries { bnc7_e1 { source { vlans /Common/http } } } } -> rc=1 01020036:3: The requested vlan (/Common/http) was not found.
VERIFY [packet-filter policy alone] security packet-filter policy /Common/bnc7_pfp { } -> rc=0
VERIFY [packet-filter default-rules policy pos] security packet-filter policy /Common/bnc7_pfp { } security packet-filter default-rules { policy /Common/bnc7_pfp } -> rc=0
VERIFY [packet-filter default-rules policy missing] security packet-filter default-rules { policy /Common/bnc7_missing } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for packet-filter default rule container (/Common/default-packet-filter-rules): foreign key index (eh_filter_policyFK) do not point at an item that exists in the database.
VERIFY [packet-filter default-rules policy wrongkind /Common/bnc7_fp] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } security packet-filter default-rules { policy /Common/bnc7_fp } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for packet-filter default rule container (/Common/default-packet-filter-rules): foreign key index (eh_filter_policyFK) do not point at an item that exists in the database.
VERIFY [packet-filter default-rules policy ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } security packet-filter default-rules { policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for packet-filter default rule container (/Common/default-packet-filter-rules): foreign key index (eh_filter_policyFK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy pos] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc7_fp } -> rc=0
VERIFY [vs fw-enforced-policy wrongkind nat policy] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for Virtual Server (/Common/bnc7_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-enforced-policy wrongkind ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-enforced-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for Virtual Server (/Common/bnc7_v): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-staged-policy pos] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-staged-policy /Common/bnc7_fp } -> rc=0
VERIFY [vs fw-staged-policy wrongkind nat policy] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-staged-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for Virtual Server (/Common/bnc7_v): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [vs fw-staged-policy wrongkind ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } fw-staged-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for Virtual Server (/Common/bnc7_v): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy pos] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc7_np } } -> rc=0
VERIFY [vs security-nat-policy wrongkind fw policy] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc7_fp } } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for Virtual Server (/Common/bnc7_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [vs security-nat-policy missing] ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } security-nat-policy { policy /Common/bnc7_missing } } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for Virtual Server (/Common/bnc7_v): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [self fw-enforced-policy pos] net vlan /Common/bnc7_tv { } security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-enforced-policy /Common/bnc7_fp } -> rc=0
VERIFY [self fw-enforced-policy wrongkind nat policy] net vlan /Common/bnc7_tv { } security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-enforced-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for self IP (/Common/bnc7_self): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [self fw-enforced-policy wrongkind ltm policy] net vlan /Common/bnc7_tv { } ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-enforced-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for self IP (/Common/bnc7_self): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [self fw-staged-policy pos] net vlan /Common/bnc7_tv { } security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-staged-policy /Common/bnc7_fp } -> rc=0
VERIFY [self fw-staged-policy wrongkind nat policy] net vlan /Common/bnc7_tv { } security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-staged-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for self IP (/Common/bnc7_self): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [self fw-staged-policy wrongkind ltm policy] net vlan /Common/bnc7_tv { } ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv fw-staged-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for self IP (/Common/bnc7_self): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [self security-nat-policy pos] net vlan /Common/bnc7_tv { } security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv security-nat-policy /Common/bnc7_np } -> rc=1 Syntax Error:(line 3) "security-nat-policy" unknown property
VERIFY [self security-nat-policy wrongkind fw policy] net vlan /Common/bnc7_tv { } security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv security-nat-policy /Common/bnc7_fp } -> rc=1 Syntax Error:(line 3) "security-nat-policy" unknown property
VERIFY [self security-nat-policy missing] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv security-nat-policy /Common/bnc7_missing } -> rc=1 Syntax Error:(line 2) "security-nat-policy" unknown property
VERIFY [rd fw-enforced-policy pos] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net route-domain /Common/bnc7_rd { id 4091 fw-enforced-policy /Common/bnc7_fp } -> rc=0
VERIFY [rd fw-enforced-policy wrongkind nat policy] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net route-domain /Common/bnc7_rd { id 4091 fw-enforced-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for route domain (/Common/bnc7_rd): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [rd fw-enforced-policy wrongkind ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } net route-domain /Common/bnc7_rd { id 4091 fw-enforced-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for route domain (/Common/bnc7_rd): foreign key index (fw_enforced_policy_FK) do not point at an item that exists in the database.
VERIFY [rd fw-staged-policy pos] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net route-domain /Common/bnc7_rd { id 4091 fw-staged-policy /Common/bnc7_fp } -> rc=0
VERIFY [rd fw-staged-policy wrongkind nat policy] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net route-domain /Common/bnc7_rd { id 4091 fw-staged-policy /Common/bnc7_np } -> rc=1 01070712:3: Values (/Common/bnc7_np) specified for route domain (/Common/bnc7_rd): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [rd fw-staged-policy wrongkind ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } net route-domain /Common/bnc7_rd { id 4091 fw-staged-policy /Common/bnc7_lp } -> rc=1 01070712:3: Values (/Common/bnc7_lp) specified for route domain (/Common/bnc7_rd): foreign key index (fw_staged_policy_FK) do not point at an item that exists in the database.
VERIFY [rd security-nat-policy pos] security nat policy /Common/bnc7_np { rules { r1 { source { addresses { 198.51.100.0/24 { } } } } } } net route-domain /Common/bnc7_rd { id 4091 security-nat-policy /Common/bnc7_np } -> rc=0
VERIFY [rd security-nat-policy wrongkind fw policy] security firewall policy /Common/bnc7_fp { rules { r1 { action accept ip-protocol tcp } } } net route-domain /Common/bnc7_rd { id 4091 security-nat-policy /Common/bnc7_fp } -> rc=1 01070712:3: Values (/Common/bnc7_fp) specified for route domain (/Common/bnc7_rd): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [rd security-nat-policy missing] net route-domain /Common/bnc7_rd { id 4091 security-nat-policy /Common/bnc7_missing } -> rc=1 01070712:3: Values (/Common/bnc7_missing) specified for route domain (/Common/bnc7_rd): foreign key index (security_nat_policy_FK) do not point at an item that exists in the database.
VERIFY [debug register r1 source vlan pos] net vlan /Common/bnc7_tv { } security debug register r1 { source { vlan /Common/bnc7_tv } } -> rc=0
VERIFY [debug register r1 source vlan missing] security debug register r1 { source { vlan /Common/bnc7_missing } } -> rc=1 01070277:3: The requested VLAN (/Common/bnc7_missing) was not found.
VERIFY [debug register r1 source vlan wrongkind /Common/http] security debug register r1 { source { vlan /Common/http } } -> rc=1 01070277:3: The requested VLAN (/Common/http) was not found.
VERIFY [blacklist-publisher profile traffic-group pos] security blacklist-publisher profile /Common/bnc7_bp { route-domain /Common/0 route-advertisement-nexthop 192.0.2.1 traffic-group /Common/traffic-group-1 } -> rc=0 There were warnings: / blacklist-publisher profile traffic-group is deprecated. Value is reset to none (empty string).
VERIFY [blacklist-publisher profile traffic-group missing] security blacklist-publisher profile /Common/bnc7_bp { route-domain /Common/0 route-advertisement-nexthop 192.0.2.1 traffic-group /Common/bnc7_missing } -> rc=0 There were warnings: / blacklist-publisher profile traffic-group is deprecated. Value is reset to none (empty string).
VERIFY [blacklist-publisher profile traffic-group wrongkind /Common/gtm] security blacklist-publisher profile /Common/bnc7_bp { route-domain /Common/0 route-advertisement-nexthop 192.0.2.1 traffic-group /Common/gtm } -> rc=0 There were warnings: / blacklist-publisher profile traffic-group is deprecated. Value is reset to none (empty string).
VERIFY [blacklist-publisher profile traffic-group traffic-group-local-only] security blacklist-publisher profile /Common/bnc7_bp { route-domain /Common/0 route-advertisement-nexthop 192.0.2.1 traffic-group /Common/traffic-group-local-only } -> rc=0 There were warnings: / blacklist-publisher profile traffic-group is deprecated. Value is reset to none (empty string).
VERIFY [blacklist-publisher profile route-domain missing] security blacklist-publisher profile /Common/bnc7_bp { route-domain /Common/bnc7_missing route-advertisement-nexthop 192.0.2.1 } -> rc=1 01070277:3: The requested Route Domain (/Common/bnc7_missing) was not found.
```

Committed NAT next-hop pool (rule attribute lines other than `pool` and `type` omitted):

```text
ABSENT-BEFORE ok: security nat policy /Common/bnc7_np2, ltm pool /Common/bnc7_tp, ltm snatpool /Common/bnc7_sp
MERGE security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_missing } } } } -> rc=0
APPLIANCE $ tmsh -q list security nat policy /Common/bnc7_np2 rules
security nat policy bnc7_np2 {
                pool bnc7_missing
                type pool
rc=0
APPLIANCE $ tmsh -q delete security nat policy /Common/bnc7_np2
rc=0
MERGE ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_sp } } } } -> rc=0
APPLIANCE $ tmsh -q list security nat policy /Common/bnc7_np2 rules
security nat policy bnc7_np2 {
                pool bnc7_sp
                type pool
rc=0
APPLIANCE $ tmsh -q delete security nat policy /Common/bnc7_np2
rc=0
MERGE ltm pool /Common/bnc7_tp { } security nat policy /Common/bnc7_np2 { rules { r1 { next-hop { type pool pool /Common/bnc7_tp } } } } -> rc=0
APPLIANCE $ tmsh -q list security nat policy /Common/bnc7_np2 rules
security nat policy bnc7_np2 {
                pool bnc7_tp
                type pool
rc=0
APPLIANCE $ tmsh -q delete ltm pool /Common/bnc7_tp
01070265:3: The Pool (/Common/bnc7_tp) cannot be deleted because it is in use by a security nat policy rule (/Common/bnc7_np2 r1).
rc=1
CLEANUP left: []
ABSENT-AFTER security nat policy /Common/bnc7_np2: True
ABSENT-AFTER ltm pool /Common/bnc7_tp: True
ABSENT-AFTER ltm snatpool /Common/bnc7_sp: True
```

### O12

PEM provisioned at `nominal` (LTM, APM, ASM unchanged; AFM returned to `none` first). Verify only. The first
`snat-pool` fragments lacked the mandatory `pool`, the first `pem subscriber` fragments used `subscriber-id-type
e164` with a non-numeric name, and the first `mandatory-action-list` fragments used the syntax line's `rules` word;
those setup refusals are omitted and the corrected cases are listed. `pem global-settings policy` was unchanged
afterwards.

```text
VERIFY [pem forwarding-endpoint pool pos] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp } -> rc=0
VERIFY [pem forwarding-endpoint pool missing] pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_missing } -> rc=1 01020036:3: The requested pool  (/Common/bnc7_missing) was not found.
VERIFY [pem forwarding-endpoint pool wrongkind /Common/http] pem forwarding-endpoint /Common/bnc7_fe { pool /Common/http } -> rc=1 01020036:3: The requested pool  (/Common/http) was not found.
VERIFY [pem forwarding-endpoint pool snatpool] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_sp } -> rc=1 01020036:3: The requested pool  (/Common/bnc7_sp) was not found.
VERIFY [pem interception-endpoint pool pos] ltm pool /Common/bnc7_tp { } pem interception-endpoint /Common/bnc7_ie { pool /Common/bnc7_tp } -> rc=0
VERIFY [pem interception-endpoint pool missing] pem interception-endpoint /Common/bnc7_ie { pool /Common/bnc7_missing } -> rc=1 01020036:3: The requested pool (/Common/bnc7_missing) was not found.
VERIFY [pem interception-endpoint pool wrongkind /Common/http] pem interception-endpoint /Common/bnc7_ie { pool /Common/http } -> rc=1 01020036:3: The requested pool (/Common/http) was not found.
VERIFY [pem policy flow-info-filters from-vlan pos] net vlan /Common/bnc7_tv { } pem policy /Common/bnc7_pp { rules { r1 { precedence 1 flow-info-filters { f1 { from-vlan /Common/bnc7_tv } } } } } -> rc=0
VERIFY [pem policy flow-info-filters from-vlan missing] pem policy /Common/bnc7_pp { rules { r1 { precedence 1 flow-info-filters { f1 { from-vlan /Common/bnc7_missing } } } } } -> rc=1 01020036:3: The requested from-vlan (/Common/bnc7_missing) was not found.
VERIFY [pem policy flow-info-filters from-vlan wrongkind /Common/http] pem policy /Common/bnc7_pp { rules { r1 { precedence 1 flow-info-filters { f1 { from-vlan /Common/http } } } } } -> rc=1 01020036:3: The requested from-vlan (/Common/http) was not found.
VERIFY [pem policy flow-info-filters l2-endpoint vlan] pem policy /Common/bnc7_pp { rules { r1 { precedence 1 flow-info-filters { f1 { l2-endpoint vlan } } } } } -> rc=0
VERIFY [pem policy flow-info-filters l2-endpoint vlan name] net vlan /Common/bnc7_tv { } pem policy /Common/bnc7_pp { rules { r1 { precedence 1 flow-info-filters { f1 { l2-endpoint /Common/bnc7_tv } } } } } -> rc=1 Syntax Error:(line 2) invalid property value "l2-endpoint":"/Common/bnc7_tv"
VERIFY [pem policy flow-info-filters from-vlan top-level (wrong-section control)] net vlan /Common/bnc7_tv { } pem policy /Common/bnc7_pp { from-vlan /Common/bnc7_tv } -> rc=1 Syntax Error:(line 2) "from-vlan" unknown property
VERIFY [pem service-chain-endpoint from-vlan pos] net vlan /Common/bnc7_tv { } ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp } pem service-chain-endpoint /Common/bnc7_sce { service-endpoints { e1 { order 1 forwarding-endpoint { to-endpoint /Common/bnc7_fe } from-vlan /Common/bnc7_tv } } } -> rc=0
VERIFY [pem service-chain-endpoint from-vlan missing] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp } pem service-chain-endpoint /Common/bnc7_sce { service-endpoints { e1 { order 1 forwarding-endpoint { to-endpoint /Common/bnc7_fe } from-vlan /Common/bnc7_missing } } } -> rc=1 01020036:3: The requested from-vlan (/Common/bnc7_missing) was not found.
VERIFY [pem service-chain-endpoint from-vlan wrongkind /Common/http] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp } pem service-chain-endpoint /Common/bnc7_sce { service-endpoints { e1 { order 1 forwarding-endpoint { to-endpoint /Common/bnc7_fe } from-vlan /Common/http } } } -> rc=1 01020036:3: The requested from-vlan (/Common/http) was not found.
VERIFY [pem forwarding-endpoint snat-pool pos] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp snat-pool /Common/bnc7_sp } -> rc=0
VERIFY [pem forwarding-endpoint snat-pool missing] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp snat-pool /Common/bnc7_missing } -> rc=1 01020036:3: The requested snatpool  (/Common/bnc7_missing) was not found.
VERIFY [pem forwarding-endpoint snat-pool wrongkind /Common/http] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp snat-pool /Common/http } -> rc=1 01020036:3: The requested snatpool  (/Common/http) was not found.
VERIFY [pem forwarding-endpoint snat-pool ltm pool] ltm pool /Common/bnc7_tp { } pem forwarding-endpoint /Common/bnc7_fe { pool /Common/bnc7_tp snat-pool /Common/bnc7_tp } -> rc=1 01020036:3: The requested snatpool  (/Common/bnc7_tp) was not found.
VERIFY [pem subscriber policies pos] pem policy /Common/bnc7_pp { rules { r1 { precedence 1 } } } pem subscriber /Common/bnc7_sub { subscriber-id-type private policies { /Common/bnc7_pp } } -> rc=0
VERIFY [pem subscriber policies missing] pem subscriber /Common/bnc7_sub { subscriber-id-type private policies { /Common/bnc7_missing } } -> rc=1 01020036:3: The requested pem policy (/Common/bnc7_missing) was not found.
VERIFY [pem subscriber policies wrongkind /Common/http] pem subscriber /Common/bnc7_sub { subscriber-id-type private policies { /Common/http } } -> rc=1 01020036:3: The requested pem policy (/Common/http) was not found.
VERIFY [pem subscriber policies ltm policy] ltm pool /Common/bnc7_tp { } ltm policy /Common/bnc7_lp { controls { forwarding } requires { http } rules { r1 { actions { 0 { forward select pool /Common/bnc7_tp } } } } strategy /Common/first-match } pem subscriber /Common/bnc7_sub { subscriber-id-type private policies { /Common/bnc7_lp } } -> rc=1 01020036:3: The requested pem policy (/Common/bnc7_lp) was not found.
VERIFY [pem subscriber policies default] pem subscriber /Common/bnc7_sub { subscriber-id-type private policies default } -> rc=0
VERIFY [pem global-settings policy mandatory-action-list ltm rule list] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } pem global-settings policy { mandatory-action-list { /Common/bnc7_tr } } -> rc=1 Syntax Error:(line 4) "mandatory-action-list", invalid value "/Common/bnc7_tr"
VERIFY [pem global-settings policy mandatory-action-list report-flow] pem global-settings policy { mandatory-action-list report-flow } -> rc=1 Syntax Error:(line 1) "report-flow" unexpected argument
VERIFY [pem global-settings policy mandatory-action-list ltm rule] ltm rule /Common/bnc7_tr { when CLIENT_ACCEPTED { } } pem global-settings policy { mandatory-action-list /Common/bnc7_tr } -> rc=1 Syntax Error:(line 4) "/Common/bnc7_tr" unexpected argument
VERIFY [pem global-settings policy mandatory-action-list { report-flow }] pem global-settings policy { mandatory-action-list { report-flow } } -> rc=1 01071d9c:3: PEM Mandatory-Action-List cannot be set when Single-Rule-Match-Mode is disabled.
VERIFY [pem global-settings policy mandatory-action-list { bnc7_word }] pem global-settings policy { mandatory-action-list { bnc7_word } } -> rc=1 Syntax Error:(line 1) "mandatory-action-list", invalid value "bnc7_word"
```

### O13

CGNAT provisioned at `nominal` (LTM, APM, ASM unchanged; PEM returned to `none` first). Verify only, then committed
read-back of the stored source-address-translation type. The first committed run used a malformed `list` filter; it
was rerun with `one-line` and only the rerun is listed.

```text
VERIFY [lsn-pool bare] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } -> rc=0
VERIFY [lsn-pool pcp stock profile] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile /Common/pcp selfip /Common/bnc7_self } } -> rc=0 There were warnings: / Warning: PCP requires inbound connections to be set to  'explicit' or 'automatic' in order to function properly.
VERIFY [lsn-pool pcp custom profile] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm profile pcp /Common/bnc7_pcp { defaults-from /Common/pcp } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile /Common/bnc7_pcp selfip /Common/bnc7_self } } -> rc=0 There were warnings: / Warning: PCP requires inbound connections to be set to  'explicit' or 'automatic' in order to function properly.
VERIFY [lsn-pool pcp missing] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile /Common/bnc7_missing selfip /Common/bnc7_self } } -> rc=1 01070277:3: The requested PCP profile (/Common/bnc7_missing) was not found.
VERIFY [lsn-pool pcp wrongkind http profile] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile /Common/http selfip /Common/bnc7_self } } -> rc=1 01070277:3: The requested PCP profile (/Common/http) was not found.
VERIFY [lsn-pool pcp wrongkind monitor gateway_icmp] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile /Common/gateway_icmp selfip /Common/bnc7_self } } -> rc=1 01070277:3: The requested PCP profile (/Common/gateway_icmp) was not found.
VERIFY [lsn-pool pcp none] net vlan /Common/bnc7_tv { } net self /Common/bnc7_self { address 203.0.113.9/24 vlan /Common/bnc7_tv } ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } persistence { mode address-port } pcp { profile none selfip /Common/bnc7_self } } -> rc=1 010717b7:3: LSN Pool (/Common/bnc7_lsn) PCP configuration with either SelfIP or DS-Lite Tunnel is incomplete without a PCP profile.
VERIFY [lsn-pool profile top-level (wrong-section control)] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } profile /Common/pcp } -> rc=1 Syntax Error:(line 1) "profile" unknown property
VERIFY [vs sat lsn pos] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=0
VERIFY [vs sat lsn wrongkind snatpool] ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_sp } } -> rc=0
VERIFY [vs sat snat wrongkind lsn-pool] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
VERIFY [mr-generic-tc sat lsn] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing generic transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=1 Syntax Error:(line 2) invalid property value "type":"lsn"
VERIFY [mr-generic-tc sat snat lsn-pool] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing generic transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
VERIFY [mr-diameter-tc sat lsn] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=1 Syntax Error:(line 2) invalid property value "type":"lsn"
VERIFY [mr-diameter-tc sat snat lsn-pool] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing diameter transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/diametersession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
VERIFY [mr-mqtt-tc sat lsn] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=1 Syntax Error:(line 2) invalid property value "type":"lsn"
VERIFY [mr-mqtt-tc sat snat lsn-pool] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing mqtt transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/mqttsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
VERIFY [mr-sip-tc sat lsn] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=1 Syntax Error:(line 2) invalid property value "type":"lsn"
VERIFY [mr-sip-tc sat snat lsn-pool] ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm message-routing sip transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/sipsession { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
VERIFY [vs sat lsn missing] ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_missing } } -> rc=1 0107163f:3: Pool (/Common/bnc7_missing) of type (lsn-pool) doesn't exist.
VERIFY [vs sat lsn wrongkind ltm pool] ltm pool /Common/bnc7_tp { } ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_tp } } -> rc=1 0107163f:3: Pool (/Common/bnc7_tp) of type (lsn-pool) doesn't exist.
VERIFY [vs sat lsn wrongkind /Common/http] ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/http } } -> rc=1 0107163f:3: Pool (/Common/http) of type (lsn-pool) doesn't exist.

ABSENT-BEFORE ok: ltm virtual /Common/bnc7_v, ltm message-routing generic transport-config /Common/bnc7_tc, ltm lsn-pool /Common/bnc7_lsn, ltm snatpool /Common/bnc7_sp
MERGE ltm lsn-pool /Common/bnc7_lsn { members { 198.51.100.0/28 } } ltm snatpool /Common/bnc7_sp { members { 192.0.2.70 } } -> rc=0
MERGE ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
APPLIANCE $ tmsh -q list ltm virtual /Common/bnc7_v one-line | grep -o 'source-address-translation { [^}]*}'
source-address-translation { pool bnc7_lsn type lsn }
rc=0
MERGE ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_sp } } -> rc=0
APPLIANCE $ tmsh -q list ltm virtual /Common/bnc7_v one-line | grep -o 'source-address-translation { [^}]*}'
source-address-translation { pool bnc7_sp type snat }
rc=0
MERGE ltm virtual /Common/bnc7_v { destination 192.0.2.52:80 mask 255.255.255.255 ip-protocol tcp profiles { /Common/tcp { } } source-address-translation { type lsn pool /Common/bnc7_lsn } } -> rc=0
APPLIANCE $ tmsh -q list ltm virtual /Common/bnc7_v one-line | grep -o 'source-address-translation { [^}]*}'
source-address-translation { pool bnc7_lsn type lsn }
rc=0
APPLIANCE $ tmsh -q delete ltm lsn-pool /Common/bnc7_lsn
0107160a:3: LSN Pool (/Common/bnc7_lsn) is referenced by one or more virtual servers
rc=1
MERGE ltm message-routing generic transport-config /Common/bnc7_tc { profiles replace-all-with { /Common/genericmsg { } /Common/tcp { } } source-address-translation { type snat pool /Common/bnc7_lsn } } -> rc=0
APPLIANCE $ tmsh -q list ltm message-routing generic transport-config /Common/bnc7_tc one-line | grep -o 'source-address-translation { [^}]*}'
source-address-translation { pool bnc7_lsn }
rc=0
CLEANUP left: []
ABSENT-AFTER ltm virtual /Common/bnc7_v: True
ABSENT-AFTER ltm message-routing generic transport-config /Common/bnc7_tc: True
ABSENT-AFTER ltm lsn-pool /Common/bnc7_lsn: True
ABSENT-AFTER ltm snatpool /Common/bnc7_sp: True
```
