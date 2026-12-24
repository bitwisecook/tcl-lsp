# Which remaining BIG-IP reference kinds and property sections can the 21.1 evidence confirm?

- **Status:** answered on 21.1 for VE; `vcmp guest` `vlans` needs hardware
- **Asked by:** [name-handling plan](../../../docs/work/name-handling/plan.md#big-ip-and-irules-questions), item 119, following Q2 and Q4.
- **Waiting on it:** The historical rows in `rust/tcl-bigip-schema/src/bigip/references.rs`, `cargo xtask gen-bigip-reference-edges --check`, and the public schema, graph and document-link readers.
- **Releases wanted:** BIG-IP 21.1 only. Identify the exact build and relevant module set for every measured case.

## Why it is asked

The existing projection derives 247 rows. The other 421 rows still come
from the historical table. All 668 public rows retain their original order
and target order. Some remaining rows lack a clear descriptor path or
register a pseudo-target such as monitor `none`, whose lookup behaviour can
differ from that of a named object. The historical table is the compatibility
baseline while the relationship is investigated.

## What is needed

- For an ambiguous row, record its module, object kind, property spelling,
  complete section path, accepted target kind or kinds, and any explicit
  sentinel or alias handling. Include positive controls and a wrong-kind or
  wrong-section control where acceptance alone leaves the target ambiguous.
- Identify which facts are present in the capture, which need independent
  verification, and which remain historical compatibility facts. One
  configured instance establishes the observed use, with other accepted kinds
  and historical release coverage still open unless independently evidenced.

## Procedure

Start with the authored descriptors and the owner's private 21.1 material.
Where the capture leaves an ambiguity, use the approved lab workflow and a
minimal TMSH verify-only case. Report rows in a compact status table with
links to the observations. Give priority to monitor `none` and the LTM pool
monitor descriptors whose section selection is ambiguous. Leave changes to
the reference generator and public table to the consuming item 119 work.
[BIG-IP lab workflow](../README.md#answering-a-question)

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-07 | 21.1.0.1 build 0.0.26 (VE; LTM, APM, ASM nominal) | `tmsh load sys config merge … verify` fragments with positive, missing and wrong-kind controls; committed read-back for monitor sentinels and in-use tracking; 21.1 tmsh manual pages | Of the 421 historical rows: 49 confirmed, 10 confirmed with different targets or section path, 88 need verification, 274 historical only. LTM monitor paths are `ltm pool { monitor }`, `members { <m> { monitor } }`, `ltm node { monitor }` and `ltm default-node-monitor { rule }`; `none`, `"none"`, `/Common/none` store as `none`, `default` is a further sentinel, and neither may appear in `and`/`min` rules | [reference-edges-21.1](../reference-edges-21.1.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 (VE; LTM, APM, ASM nominal, plus GTM, then AFM, then PEM, then CGNAT one at a time at nominal) | verify-only fragments with positive, missing and wrong-kind controls; committed cases where verify does not check (GTM listeners, NAT next-hop pool, application service device-group, lsn-pool SNAT type) | Second pass settled 67 of the 88 open rows; totals now 91 confirmed, 27 confirmed with different targets, 21 need verification, 282 historical only, none contradicting the first pass. GTM monitor rules name GTM monitors with `none` as a sentinel (`/Common/none` refused except on pool members; `default` accepted on GTM pools and members only); prober-pool and region `pool` name GTM objects; listeners name LTM pools, snatpools and VLANs; AFM firewall/NAT policy references reject LTM policies | [reference-edges-21.1](../reference-edges-21.1.md#o9) |
| 2026-12-24 | 21.1.0.4 build 0.0.3 | VE, two module sets | 20 of the 21 open rows are settled, and the commit behaviour, the GTM listener, tunnels, VLAN groups and profile kinds | [Reference rows](../lab3-2026-12-24/README.md#reference-rows) |

## What the answers mean

- Monitor `none` is a sentinel on 21.1, not a reference to a configurable monitor: every spelling (`none`,
  `"none"`, `/Common/none`) is stored as the literal `monitor none`, `none` is refused inside `and` and `min` rules,
  and the only object of that name is the read-only built-in `ltm monitor none none`. `default` is a second sentinel
  (pool: stored as `none`; member: removes the member rule; node: stored as `default`). The words `none`, `default` and
  `min` cannot be monitor names.
- The LTM pool monitor section selection has exactly two paths, top-level `monitor` and
  `members.<member>.monitor`; the authored `ltm_pool` descriptors declare three, which is why a unique-descriptor
  cohort cannot select one. Accepted monitor kinds on each path depend on the monitor instance's destination
  (icmp is node-only; a stock `*:*` http is member-only; an http with an alias port works on both), not on kind
  alone. The default-node-monitor `rule` names monitors, not iRules, so its historical `ltm_rule` row and its
  authored `ltm_rule`/`ltm_rule_profiler` targets are both wrong for 21.1.
- Ten rows point at a real 21.1 reference with the wrong target: cipher group `allow` (cipher rule), HPKE key
  `profile` (HPKE profile), LTM policy `asm enable policy` (ASM policy), pool and member `profiles` (net tunnel
  profiles such as ipip and gre), virtual / self IP / route domain `service-policy` (net service-policy), remote-role
  `user-partition` (path `role-info.<entry>`, partition only), and default-node-monitor `rule` (monitors).
- The firewall and NAT policy rows refuse an LTM policy (foreign key) on 21.1, so the `ltm_policy` half of their
  targets is contradicted; the firewall-policy half was not measured.
- Most historical-only rows come from man-page words (verbs, examples, display filters, value keywords) rather than
  configuration references. Two kinds named in rows have 21.1 man pages but are not tmsh components on 21.1
  (`apm resource remote-desktop quest`, `ltm profile mssql`).
- Some names are accepted without a check: `virtual-location` and `module-score` monitor `pool`, and cipher group
  `exclude`/`require`. Whether they are references for the graph is a design choice for item 119.

Second pass (GTM, AFM, PEM, CGNAT and the unprovisioned siblings):

- GTM monitor rules (link, server, server virtual server, pool `a`/`aaaa` and pool member) name GTM monitors; LTM-only
  and custom LTM monitors are refused as missing, so the GTM and LTM monitor namespaces are separate. `none` is a
  sentinel here too: `none` and `"none"` are accepted everywhere, but `/Common/none` (the built-in
  `gtm monitor none`) is refused on servers, links and pools and accepted only on pool members, where it is stored as
  `none`. `default` is accepted on GTM pools and members (stored as `default`) and refused on servers and links. So
  `gtm_monitor_none` is not a usable target, and the sentinel set differs by path. Links take only monitors that
  apply to addresses; `require` is refused on every GTM path.
- Rows naming LTM pools from GTM are wrong in two places: datacenter and server `prober-pool` name a
  `gtm prober-pool`, and region member `pool` names a GTM pool (a or aaaa). GTM listener `pool` and `last-hop-pool`
  do name LTM pools (a GTM pool is refused), so the authored `gtm_listener` descriptors that target GTM pools are wrong
  for 21.1. The listener is not a loadable configuration component, so it can only be created with tmsh.
- AFM: `fw-enforced-policy`, `fw-staged-policy` and `security-nat-policy` take firewall and NAT policies
  respectively and refuse the other kind and LTM policies, so `ltm_policy` is not a target. Firewall `service-policy`
  names a net service-policy, firewall `rule-list` a firewall rule list, packet-filter default-rules `policy` a
  packet-filter policy. Firewall `irule` is an iRule at `rules.<r>.irule`. Most firewall and NAT properties live under
  `rules.<r>`, not at the top level the rows record. NAT `next-hop.pool` is not checked when the name is missing but is
  tracked when it names an LTM pool.
- PEM endpoints name LTM pools and snatpools, flow filters and service-chain endpoints name VLANs, and subscriber
  `policies` names PEM policies (sentinel `default`). `mandatory-action-list` and `l2-endpoint` are enums.
- CGNAT: lsn-pool `pcp.profile` names an `ltm profile pcp` only. The SNAT pool on virtual servers and message-routing
  transport-configs accepts lsn-pools as well as snatpools, and the stored virtual-server `type` is rewritten to match
  the named pool's kind, so `ltm_lsn_pool` is a real target of those rows.
- Siblings with no extra module: diameter, mqtt and sip transport-config behave as the generic one. `net stp`
  `vlans` names VLANs (not vlan groups). `net bwc policy` has no `vlans`. `sys application service` `device-group`
  names a device group, checked at create but not at verify.

The consuming changes still need the generated-edge check, ordered comparison of all 668 historical public rows,
and public reference tests.

## Still open

- 21 rows need verification (listed in the evidence table): SaaS profile pools (11 rows) and FPS anti-fraud pools
  (3) were not measured; vCMP guest `vlans` needs vCMP-capable hardware; `ltm auth profile` `rule` was blocked (LDAP
  authentication not licensed); `ltm classification ce` `policies` was not measured; cipher group `exclude`/`require`
  and monitor `module-score`/`virtual-location` `pool` are accepted unchecked at verify (commit behaviour unmeasured).
- GTM listener SNAT to an lsn-pool (needs GTM and CGNAT provisioned together; not attempted for memory).
- Other target kinds in confirmed rows that were not exercised: tunnels for VLAN lists, vlan groups outside AFM
  rules and `net stp`, and the full set of LTM profile kinds for `profiles`. (`ltm_lsn_pool` for SNAT-pool references
  was measured in the second pass.)
- Commit-time behaviour of the names accepted unchecked at verify (cipher group `exclude`/`require`, monitor
  `pool`).
- Releases other than 21.1 are out of scope.

**24 December 2026:** answered in [Reference rows](../lab3-2026-12-24/README.md#reference-rows), except `vcmp guest` `vlans`, which needs vCMP hardware.
