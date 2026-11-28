# Object-name spellings in iRules on 21.1: repeated slashes, colons, `node` and `SSL::profile`

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Part of the answer to
[object-path-resolution](questions/object-path-resolution.md), rows 5 and 8. Each `VERIFY` line is one rule, alone in
`ltm rule /Common/bnc_rpr { … }`, checked with `tmsh load sys config merge file … verify` (no configuration written);
`$` lines are tmsh commands. Pools and nodes were deleted afterwards and proved absent.

```text
$ tmsh -q create ltm pool /Common/bnc_pp members add { 192.0.2.50:80 }
rc=0
$ tmsh -q create ltm pool /Common/bnc_p:colon members add { 192.0.2.51:80 }
01070088:3: The requested object name (/Common/bnc_p:colon) is invalid.
rc=1
$ tmsh -q create ltm pool //Common//bnc_pp2 members add { 192.0.2.52:80 }
rc=0
$ tmsh -q list ltm pool one-line | grep -o 'ltm pool [^ ]*bnc_p[^ ]*'
ltm pool bnc_pp
ltm pool bnc_pp2
rc=0
VERIFY `when HTTP_REQUEST { pool //Common/bnc_pp }` -> 01070151:3: Rule [/Common/bnc_rpr] error: Unable to find pool (//Common/bnc_pp) referenced at line 1: [pool //Common/bnc_pp] rc=1
VERIFY `when HTTP_REQUEST { pool /Common//bnc_pp }` -> 01070151:3: Rule [/Common/bnc_rpr] error: Unable to find pool (/Common//bnc_pp) referenced at line 1: [pool /Common//bnc_pp] rc=1
VERIFY `when HTTP_REQUEST { pool Common/bnc_pp }` -> rc=0
VERIFY `when HTTP_REQUEST { pool /Common/bnc_pp/ }` -> 01070151:3: Rule [/Common/bnc_rpr] error: Unable to find pool (/Common/bnc_pp/) referenced at line 1: [pool /Common/bnc_pp/] rc=1
VERIFY `when HTTP_REQUEST { pool bnc_p:colon }` -> rc=0
VERIFY `when HTTP_REQUEST { pool /Common/bnc_pp:80 }` -> 01070151:3: Rule [/Common/bnc_rpr] error: Unable to find pool (/Common/bnc_pp:80) referenced at line 1: [pool /Common/bnc_pp:80] rc=1
VERIFY `when HTTP_REQUEST { node 192.0.2.50 80 }` -> rc=0
VERIFY `when HTTP_REQUEST { node /Common/192.0.2.50 80 }` -> 01070151:3: Rule [/Common/bnc_rpr] error: /Common/bnc_rpr:1: error: ["invalid argument /Common/192.0.2.50; expected syntax spec: (IP_ADDR|IP_TUPLE) "][node /Common/192.0.2.50 80 ] rc=1
VERIFY `when CLIENT_ACCEPTED { SSL::profile /Common/clientssl }` -> rc=0
VERIFY `when CLIENT_ACCEPTED { SSL::profile clientssl }` -> rc=0
VERIFY `when CLIENT_ACCEPTED { SSL::profile nosuch_bnc }` -> rc=0
VERIFY `when CLIENT_ACCEPTED { SSL::profile /Common/nosuch_bnc }` -> rc=0
```

## What it shows

- An object name cannot contain `:` (`object name … is invalid`).
- tmsh normalises repeated slashes when it creates an object (`//Common//bnc_pp2` became `/Common/bnc_pp2`), but a rule's
  absolute reference is matched exactly at load: `//Common/bnc_pp`, `/Common//bnc_pp`, a trailing `/` and `:80` are refused
  with `Unable to find pool`.
- A reference without a leading slash (`Common/bnc_pp`) and a relative name with a colon pass load; relative names are only
  checked when the rule is attached ([partition evidence](../tcl/bigip-bq-object-path-runtime-partitions.md)).
- `node` takes an address (and port), not an object path: `node /Common/192.0.2.50 80` is refused by the argument checker.
- `SSL::profile` names are not checked at load at all, absolute or relative, existing or not.

## Certificate and key references

No iRules command in the registry takes a certificate-key object name; `SSL::cert` reads peer certificates and `SSL::c3d cert`
takes certificate data. The one object-name reference, `ACCESS::oauth sign -key` (a JWK object, APM), and `SSL::c3d cert`
were loaded with names that exist nowhere, checked the same way:

```text
VERIFY `when ACCESS_POLICY_AGENT_EVENT { ACCESS::oauth sign -payload x -key /Common/bnq_no_such_jwk }` -> rc=0
VERIFY `when ACCESS_POLICY_AGENT_EVENT { ACCESS::oauth sign -payload x -key bnq_no_such_jwk }` -> rc=0
VERIFY `when HTTP_REQUEST { SSL::c3d cert bnq_not_a_cert }` -> rc=0
```

Neither is checked at load: like `SSL::profile`, these names are only resolved, if at all, when the command runs.
