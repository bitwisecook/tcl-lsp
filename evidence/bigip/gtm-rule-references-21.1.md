# GTM pool references in `gtm rule` iRules on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26, with GTM provisioned at
`nominal` for this test only (it was set back to `none` afterwards). Answers the GTM row of
[object-path-resolution](questions/object-path-resolution.md): do GTM pool references follow the LTM rules?

`SETUP` and `APPLIANCE` lines are tmsh commands; each `VERIFY` line is one `gtm rule` checked with
`tmsh load sys config merge file … verify` (nothing written). Every object was deleted afterwards (`CLEANUP left` counts
what remained).

```text
SETUP $ tmsh -q create gtm datacenter /Common/bnc_dc
rc=0
SETUP $ tmsh -q create gtm server /Common/bnc_srv datacenter /Common/bnc_dc product generic-host addresses add { 192.0.2.60 } virtual-servers add { vs1 { destination 192.0.2.60:80 } }
[api-status-warning] gtm/server, properties : deprecated : addresses
rc=0
SETUP $ tmsh -q create gtm pool a /Common/bnc_gp members add { /Common/bnc_srv:vs1 }
rc=0
SETUP $ tmsh -q create auth partition TenantA
rc=0
SETUP $ tmsh -q create gtm pool a /TenantA/bnc_gp_t members add { /Common/bnc_srv:vs1 }
rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool bnc_gp } } -> rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool /Common/bnc_gp } } -> rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool bnq_no_such_gtm_pool } } -> rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool /Common/bnq_no_such_gtm_pool } } -> rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool bnc_gp_t } } -> rc=0
VERIFY gtm rule /TenantA/bnc_gr { when DNS_REQUEST { pool bnc_gp_t } } -> rc=0
VERIFY gtm rule /TenantA/bnc_gr { when DNS_REQUEST { pool bnc_gp } } -> rc=0
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool bnc_gp a } } -> 01070151:3: Rule [/Common/bnc_gr] error: /Common/bnc_gr:1: error: [invalid keyword "a" must be: ][a] rc=1
VERIFY gtm rule /Common/bnc_gr { when DNS_REQUEST { pool bnc_gp aaaa } } -> 01070151:3: Rule [/Common/bnc_gr] error: /Common/bnc_gr:1: error: [invalid keyword "aaaa" must be: ][aaaa] rc=1
APPLIANCE $ tmsh -q load sys config merge file /var/tmp/bnc_g.conf >/dev/null; rm -f /var/tmp/bnc_g.conf
rc=0
APPLIANCE $ tmsh -q delete gtm pool a /Common/bnc_gp
rc=0
APPLIANCE $ tmsh -q list gtm pool a /Common/bnc_gp one-line
01020036:3: The requested Pool (A /Common/bnc_gp) was not found.
rc=1
CLEANUP left: 0 0 
```

## What it shows

- The loader checks no GTM pool name in a `gtm rule`: relative, absolute, missing, and another partition's pool all load.
  Only the optional record-type keyword after the name is checked (`invalid keyword "a"`).
- The reference is not tracked: a GTM pool named by a loaded `gtm rule` can be deleted.
- This differs from LTM, where an absolute `pool` name is checked at load and tracked
  ([partition references](rule-partition-references-21.1.md)).
