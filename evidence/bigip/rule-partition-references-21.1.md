# Rule-to-pool references across partitions on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. This answers
bigip-name-checks section 6 item 26 (TS-08, `bigip-report-gen-rust` `certs::orphan_reachability_is_partition_aware`)
and part of the [object path resolution request](../../experiments/name-handling/f5/questions/object-path-resolution.md);
the question file is [questions/rule-partition-references.md](questions/rule-partition-references.md). Only load
acceptance and mcpd's reference tracking were observed (a delete refused with `referenced by one or more rules` shows
a tracked reference). No traffic was sent, so which pool TMM selects at run time for a relative name remains open.
Partitions, pools, nodes and rules were deleted and proved absent; the configuration was never saved.

## Results

- A rule in `/TenantA` with `pool web_b`, where `web_b` exists only in `/TenantB`, loads with no warning.
- A rule in `/TenantA` naming a pool that exists nowhere (`pool bnq_no_such_pool_anywhere`) also loads.
- A rule in `/TenantA` with `pool web_c`, where both `/TenantA/web_c` and `/Common/web_c` exist, records no reference
  to either: both pools could be deleted while the rule still named them. The same holds for `pool web_a` with only
  `/TenantA/web_a`.
- The same rule with an absolute `pool /TenantB/web_b` records the reference: deleting `/TenantB/web_b` is refused with
  `01070340:3: pool (/TenantB/web_b) is referenced by one or more rules`.
- For comparison, a relative `pool bnc_q24` in a `/Common` rule is tracked (`tmsh mv` refused to move it; see
  [tmsh-mv-21.1.md](tmsh-mv-21.1.md)).

So a relative pool name in a rule outside `/Common` is not resolved or tracked at load on this release; a report that
treats such a rule as keeping a pool alive, or as reaching another partition's pool, has no loader support for it.

## Transcripts

```text
SETUP $ tmsh -q create auth partition TenantA
rc=0
SETUP $ tmsh -q create auth partition TenantB
rc=0
SETUP $ tmsh -q create ltm pool /TenantB/web_b members add { 192.0.2.21:80 }
rc=0
SETUP $ tmsh -q create ltm pool /TenantA/web_a members add { 192.0.2.22:80 }
rc=0
LOAD rc=0 ltm rule /TenantA/bnc_rts08 { when HTTP_REQUEST { pool web_b } }
LOAD rc=0 ltm rule /TenantA/bnc_rts08b { when HTTP_REQUEST { pool web_a } }
LOAD rc=0 ltm rule /TenantA/bnc_rts08c { when HTTP_REQUEST { pool bnq_no_such_pool_anywhere } }
APPLIANCE $ tmsh -q list ltm rule /TenantA/bnc_rts08
ltm rule /TenantA/bnc_rts08 {
    partition TenantA
when HTTP_REQUEST { pool web_b }
}
rc=0
APPLIANCE $ tmsh -q list ltm rule /TenantA/bnc_rts08b
ltm rule /TenantA/bnc_rts08b {
    partition TenantA
when HTTP_REQUEST { pool web_a }
}
rc=0
APPLIANCE $ tmsh -q delete ltm pool /TenantB/web_b
rc=0
APPLIANCE $ tmsh -q delete ltm pool /TenantA/web_a
rc=0
APPLIANCE $ tmsh -q list ltm pool /TenantB/web_b /TenantA/web_a one-line
01020036:3: The requested Pool (/TenantB/web_b) was not found.
rc=1
LOAD rc=0 ltm rule /TenantA/bnc_rts08 { when HTTP_REQUEST { pool /TenantB/web_b } }
APPLIANCE $ tmsh -q delete ltm pool /TenantB/web_b
01070340:3: pool (/TenantB/web_b) is referenced by one or more rules
rc=1
$ tmsh -q create auth partition TenantA
rc=0
$ tmsh -q create ltm pool /TenantA/web_c members add { 192.0.2.23:80 }
rc=0
$ tmsh -q create ltm pool /Common/web_c members add { 192.0.2.24:80 }
rc=0
$ printf 'ltm rule /TenantA/bnc_rts08d {\nwhen HTTP_REQUEST { pool web_c }\n}\n' > /var/tmp/bnc_r.conf && tmsh -q load sys config merge file /var/tmp/bnc_r.conf >/dev/null; rm -f /var/tmp/bnc_r.conf
rc=0
$ tmsh -q delete ltm pool /TenantA/web_c
rc=0
$ tmsh -q delete ltm pool /Common/web_c
rc=0
```
