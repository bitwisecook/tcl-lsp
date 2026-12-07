# Remaining BIG-IP reference edges on 21.1

Answers [21-1-reference-edge-evidence](questions/21-1-reference-edge-evidence.md) (name-handling plan item 119).
Measured on 7 December 2026 on the BIG-IP VE lab unit, BIG-IP 21.1.0.1 build 0.0.26 (`/VERSION`: Point Release 1,
changelist 3933368), with LTM, APM and ASM provisioned at `nominal`. GTM, AFM, PEM, AVR, CGNAT and FPS were not
provisioned and were not changed: other probes were using the unit, and a provisioning change restarts its daemons.
The capture is the owner's private extraction of the same release's ISO: the tmsh manual pages (`man1/*.1`, read
with `man | col -b`) and the shipped configuration. Only short observations from it are quoted here.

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

## Status of the 421 historical rows

| Status | Rows | Meaning |
|---|---|---|
| confirmed | 49 | property, section path and target kind observed on 21.1 as the row states (other target kinds in the row may be unmeasured; see the observation column) |
| confirmed, targets differ | 10 | a reference exists on 21.1, but its target kind or section path is not the one the row states |
| needs verification | 88 | not measured: module not provisioned, kind not loadable, or the name is accepted unchecked |
| historical only | 274 | not a stored object reference on 21.1: a tmsh verb, a display or command filter, a man-page example word, a string/enum/number/address value, or a kind absent from 21.1 tmsh |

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
| 114, 150 | gtm | `datacenter` prober-pool → ltm_pool; `server` prober-pool → ltm_pool | needs verification | GTM not provisioned; capture describes a prober pool, so ltm_pool is doubtful |
| 115, 145–146, 149 | gtm | `link` monitor → gtm_monitor_bigip … (32 kinds); `pool_a` monitor → gtm_monitor_bigip … (32 kinds); `pool_aaaa` monitor → gtm_monitor_bigip … (32 kinds); `server` monitor → gtm_monitor_bigip … (32 kinds) | needs verification | GTM monitor rule; GTM not provisioned on the lab unit |
| 116–127 | gtm | 3 kinds; last-hop-pool, pool, vlans → ltm_pool; ltm_snatpool, ltm_lsn_pool; net_vlan | needs verification | GTM listener; GTM not provisioned on the lab unit |
| 147 | gtm | `region` pool → ltm_pool | needs verification | GTM region member pool; GTM not provisioned |
| 128–144 | gtm | 17 kinds; username → auth_user | historical only | value is a string, enum, number or address, not an object name (monitor credential; LTM counterparts accept an unknown user) ([O6](#o6)) |
| 148 | gtm | `rule` edit → gtm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 151 | ilx | `plugin` content → ltm_rule | historical only | iLX plugin content is not an iRule reference ([O8](#o8)) |
| 164, 168, 172, 176, 238–241 | ltm | 5 kinds; pool, request-log-error-pool, request-log-pool, response-log-error-pool, response-log-pool → ltm_pool | confirmed | LTM pool; missing and wrong-kind refused ([O3](#o3)) |
| 169–171, 180 | ltm | `message_routing_generic_transport_config` pool [source-address-translation] → ltm_snatpool, ltm_lsn_pool; `message_routing_generic_transport_config` profiles → ltm_profile_analytics … (73 kinds); `message_routing_generic_transport_config` rules → ltm_rule; `message_routing_sip_transport_config` rules → ltm_rule | confirmed | observed on 21.1 (snatpool / LTM profiles / iRules); lsn-pool and other profile kinds unmeasured ([O3](#o3)) |
| 203, 246 | ltm | `nat` vlans → net_vlan; `snat` vlans → net_vlan | confirmed | vlan (message also admits vlan groups and tunnels, unmeasured) ([O5](#o5)) |
| 204 | ltm | `node` monitor → ltm_monitor_diameter … (41 kinds) | confirmed | LTM monitors; applicability depends on monitor destination; sentinels `none`, `/Common/none`, `default` ([O1](#o1)) |
| 208, 210 | ltm | `persistence_hash` rule → ltm_rule; `persistence_universal` rule → ltm_rule | confirmed | iRule; `none` sentinel; missing and wrong-kind refused ([O4](#o4)) |
| 212, 214, 220 | ltm | `policy` clone-pool → ltm_pool; `policy` fallback-pool → ltm_pool; `policy` pool → ltm_pool | confirmed | LTM pool at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 222 | ltm | `policy` snatpool → ltm_snatpool | confirmed | LTM snatpool at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 225 | ltm | `policy` vlan → net_vlan | confirmed | vlan at rules.<rule>.actions.<n> `forward select` ([O4](#o4)) |
| 228–229 | ltm | `pool` monitor → ltm_monitor_diameter … (41 kinds); `pool` monitor [members] → ltm_monitor_diameter … (41 kinds) | confirmed | LTM monitors; see priority section ([O1](#o1)) |
| 237 | ltm | `profile_pcp` rule → ltm_rule | confirmed | iRule; missing and wrong-kind refused ([O4](#o4)) |
| 248 | ltm | `virtual` fallback-persistence → ltm_persistence_cookie … (11 kinds) | confirmed | persistence profile; LTM http profile refused ([O4](#o4)) |
| 255 | ltm | `virtual` pool [source-address-translation] → ltm_snatpool, ltm_lsn_pool | confirmed | snatpool; LTM pool refused; lsn-pool unmeasured ([O3](#o3)) |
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
| 163 | ltm | `lsn_pool` profile [pcp] → ltm_profile_analytics … (73 kinds) | needs verification | CGNAT not provisioned |
| 165–167, 173–175, 178–179 | ltm | 3 kinds; pool, profiles, rules → ltm_profile_analytics … (73 kinds); ltm_rule; ltm_snatpool, ltm_lsn_pool | needs verification | sibling transport-config kinds not measured (generic and sip rules were) ([O3](#o3)) |
| 188, 201 | ltm | `monitor_module_score` pool → ltm_pool; `monitor_virtual_location` pool → ltm_pool | needs verification | pool name is not checked at load (missing and wrong-kind accepted) ([O3](#o3)) |
| 249, 251 | ltm | `virtual` fw-enforced-policy → security_firewall_policy, ltm_policy; `virtual` fw-staged-policy → security_firewall_policy, ltm_policy | needs verification | LTM policy refused (FK); firewall-policy positive needs AFM ([O7](#o7)) |
| 254 | ltm | `virtual` policy [security-nat-policy] → security_nat_policy, ltm_policy | needs verification | LTM policy refused (FK); NAT-policy positive needs AFM ([O7](#o7)) |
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
| 264, 294 | net | `bwc_policy` vlans → net_vlan; `stp` vlans → net_vlan | needs verification | vlan list not measured (module not provisioned or not tested) |
| 279, 281, 288, 290 | net | `route_domain` fw-enforced-policy → security_firewall_policy, ltm_policy; `route_domain` fw-staged-policy → security_firewall_policy, ltm_policy; `self` fw-enforced-policy → security_firewall_policy, ltm_policy; `self` fw-staged-policy → security_firewall_policy, ltm_policy | needs verification | LTM policy refused (FK); firewall-policy positive needs AFM ([O7](#o7)) |
| 283 | net | `route_domain` security-nat-policy → security_nat_policy | needs verification | LTM policy refused (FK); NAT-policy positive needs AFM ([O7](#o7)) |
| 263, 266 | net | `bwc_policy` partition [net] → auth_partition; `bwc_traffic_group` net → cm_traffic_group | historical only | word from man-page prose or syntax, not a property of this kind ([O8](#o8)) |
| 265, 267, 295–296 | net | `bwc_traffic_group` edit → cm_traffic_group; `fdb_vlan` edit → net_vlan; `vlan` edit → net_vlan; `vlan_group` edit → net_vlan, net_vlan_group | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 268–269, 287 | net | `ipsec_ike_peer` my-id-type → auth_user; `ipsec_ike_peer` peers-id-type → auth_user; `self` address-source → auth_user | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 270–271, 276 | net | `ipsec_ike_sa` route-domain → net_route_domain; `ipsec_ipsec_sa` route-domain → net_route_domain; `packet_tester_security` src-vlan → net_vlan | historical only | command or display filter, not stored configuration ([O8](#o8)) |
| 273, 275 | net | `packet_filter` vlan [create] → net_vlan; `packet_filter_trusted` vlans [modify] → net_vlan | historical only | section is a man-page command or example word, not a configuration block (top-level row is confirmed) ([O5](#o5)) |
| 277 | net | `route` gw → net_self, net_route, ltm_virtual_address | historical only | gateway is an IP address; an object name is refused ([O5](#o5)) |
| 280, 282, 284, 289, 291 | net | 2 kinds; fw-enforced-policy-rules, fw-staged-policy-rules, security-nat-rules → ltm_rule | historical only | show/reset-stats only, not configuration ([O7](#o7)) |
| 297–300, 303–304, 306–307 | pem | 6 kinds; from-vlan, l2-endpoint, mandatory-action-list, policies, pool, snat-pool → various | needs verification | PEM not provisioned |
| 301–302 | pem | `irule` edit → ltm_rule; `irule` when [modify] → ltm_rule | historical only | tmsh command verb or command-only option, not stored configuration ([O8](#o8)) |
| 305, 308 | pem | `protocol_radius_avp` data-type → auth_user; `subscriber_attribute` well-known-attr-id → auth_user | historical only | value is a string, enum, number or address, not an object name or not a property of this kind ([O6](#o6)) |
| 309–312, 314–315, 317–319, 321–322 | saas | 4 kinds; api-domain-pool, api-svc-domain-pool, bas-domain-pool, domain-pool, mobile-shape-protection-pool, proxy-pool, shape-protection-pool, telemetry-domain-pool → ltm_pool | needs verification | SaaS profile not measured |
| 313, 316, 320 | saas | `ati_profile` partition → auth_partition; `bd_profile` partition → auth_partition; `csd_profile` partition → auth_partition | historical only | partition is a display or string field, not an auth_partition reference ([O8](#o8)) |
| 324–325, 327 | security | `anti_fraud_profile` alert-pool → ltm_pool; `anti_fraud_profile` cloud-service-pool → ltm_pool; `anti_fraud_profile` pool [server-side-missing-components] → ltm_pool | needs verification | FPS not provisioned |
| 328–329 | security | `blacklist_publisher_profile` traffic-group → cm_traffic_group; `debug_register` vlan [source] → net_vlan | needs verification | not measured |
| 333, 345, 353, 361, 391, 401 | security | 6 kinds; vlans → net_vlan | needs verification | vlan list not measured (module not provisioned or not tested) |
| 338, 352, 360 | security | `firewall_global_rules` service-policy → security_firewall_policy, ltm_policy; `firewall_policy` service-policy → security_firewall_policy, ltm_policy; `firewall_rule_list` service-policy → security_firewall_policy, ltm_policy | needs verification | AFM not provisioned; virtual/self/route-domain service-policy names net service-policy ([O7](#o7)) |
| 343, 351, 358 | security | `firewall_management_ip_rules` rule-list → ltm_rule; `firewall_policy` rule-list → ltm_rule; `firewall_rule_list` rule-list → ltm_rule | needs verification | AFM not provisioned; capture says rule-list names a firewall rule list, not an iRule |
| 348, 355, 388, 390, 393–394 | security | 4 kinds; irule, policy, pool, vlan → various | needs verification | AFM not provisioned |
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
| 402 | sys | `application_service` device-group → cm_device_group | needs verification | application service device-group not measured (folder counterpart confirmed) ([O5](#o5)) |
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
