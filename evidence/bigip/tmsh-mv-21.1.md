# `tmsh mv ltm pool` on 21.1: availability and reference updates

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. This answers
[plan Q24](../../docs/work/name-handling/plan.md) for this release; the question file is
[questions/tmsh-mv-pool.md](questions/tmsh-mv-pool.md). The virtual servers used TEST-NET addresses and received no
traffic. `sys db mcpd.mvenabled` was `false` before each run and was set back to `false` afterwards; every object was
deleted and proved absent; the configuration was never saved.

## Results

- `mv` exists but is disabled by default: with `mcpd.mvenabled false` it fails with `0107189c:3: The ability to move
  configuration items is currently disabled`.
- With `mcpd.mvenabled true`, moving a pool that an iRule names is refused, whether the rule names it by absolute path
  (`pool /Common/bnc_q24`) or by a relative name in the same partition (`pool bnc_q24`): `01071773:3: Invalid Move:
  Cannot move object : pool (/Common/bnc_q24) as it is referenced in one or more rules.` Nothing changes.
- A pool referenced only as a virtual server's default pool moves, and the virtual server's `pool` is rewritten to the
  new name.
- A pool referenced from a published LTM policy action moves and the action is rewritten; a data-group value naming the
  pool is not changed (run 4).

## Transcripts

Run 1, absolute reference from a rule:

```text
SETUP $ tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }
rc=0
SETUP $ printf 'ltm rule /Common/bnc_q24r {\nwhen HTTP_REQUEST { pool /Common/bnc_q24 }\n}\n' > /var/tmp/bnc_q24r.conf && tmsh -q load sys config merge file /var/tmp/bnc_q24r.conf; rm -f /var/tmp/bnc_q24r.conf
Loading configuration...
  /var/tmp/bnc_q24r.conf
rc=0
SETUP $ tmsh -q create ltm virtual /Common/bnc_q24vs destination 192.0.2.200:80 ip-protocol tcp profiles add { tcp http } pool /Common/bnc_q24 rules { /Common/bnc_q24r }
rc=0
APPLIANCE $ tmsh -q list sys db mcpd.mvenabled value
sys db mcpd.mvenabled {
    value "false"
}
APPLIANCE $ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
0107189c:3: The ability to move configuration items is currently disabled. To enable and use this feature, please read the documentation for move by typing 'help mv'.
rc=1
APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value true
rc=0
APPLIANCE $ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
01071773:3: Invalid Move: Cannot move object : pool (/Common/bnc_q24) as it is referenced in one or more rules.
rc=1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_q24 /Common/bnc_q24b one-line
01020036:3: The requested Pool (/Common/bnc_q24b) was not found.
rc=1
APPLIANCE $ tmsh -q list ltm virtual /Common/bnc_q24vs pool rules
ltm virtual bnc_q24vs {
    pool bnc_q24
    rules {
        bnc_q24r
    }
}
rc=0
APPLIANCE $ tmsh -q list ltm rule /Common/bnc_q24r
ltm rule bnc_q24r {
when HTTP_REQUEST { pool /Common/bnc_q24 }
}
rc=0
APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value false
sys db mcpd.mvenabled {
    value "false"
}
```

Run 2, relative reference from a rule in the same partition:

```text
$ tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }
rc=0
$ printf 'ltm rule /Common/bnc_q24r {\nwhen HTTP_REQUEST { pool bnc_q24 }\n}\n' > /var/tmp/bnc_q24r.conf && tmsh -q load sys config merge file /var/tmp/bnc_q24r.conf >/dev/null; rm -f /var/tmp/bnc_q24r.conf
rc=0
$ tmsh -q create ltm virtual /Common/bnc_q24vs destination 192.0.2.200:80 ip-protocol tcp profiles add { tcp http } pool /Common/bnc_q24 rules { /Common/bnc_q24r }
rc=0
$ tmsh -q list sys db mcpd.mvenabled value
sys db mcpd.mvenabled {
    value "false"
}
rc=0
$ tmsh -q modify sys db mcpd.mvenabled value true
rc=0
$ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
01071773:3: Invalid Move: Cannot move object : pool (/Common/bnc_q24) as it is referenced in one or more rules.
rc=1
$ tmsh -q list ltm pool /Common/bnc_q24b one-line
01020036:3: The requested Pool (/Common/bnc_q24b) was not found.
rc=1
$ tmsh -q list ltm virtual /Common/bnc_q24vs pool
ltm virtual bnc_q24vs {
    pool bnc_q24
}
rc=0
$ tmsh -q list ltm rule /Common/bnc_q24r
ltm rule bnc_q24r {
when HTTP_REQUEST { pool bnc_q24 }
}
rc=0
$ tmsh -q modify sys db mcpd.mvenabled value false
sys db mcpd.mvenabled {
    value "false"
}
rc=0
```

Run 3 (the second half of this transcript; the first half is the partition reference check in [rule-partition-references-21.1.md](rule-partition-references-21.1.md)), virtual-server reference only:

```text
$ tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }
rc=0
$ tmsh -q create ltm virtual /Common/bnc_q24vs destination 192.0.2.200:80 ip-protocol tcp profiles add { tcp http } pool /Common/bnc_q24
rc=0
$ tmsh -q modify sys db mcpd.mvenabled value true
rc=0
$ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
rc=0
$ tmsh -q list ltm pool /Common/bnc_q24 /Common/bnc_q24b one-line
01020036:3: The requested Pool (/Common/bnc_q24) was not found.
rc=1
$ tmsh -q list ltm virtual /Common/bnc_q24vs pool
ltm virtual bnc_q24vs {
    pool bnc_q24b
}
rc=0
$ tmsh -q modify sys db mcpd.mvenabled value false
sys db mcpd.mvenabled {
    value "false"
}
rc=0
```

## Run 4: a data-group value and an LTM policy action naming the pool

Same conditions (`mcpd.mvenabled` set to `true` for the run and back to `false`). The pool was referenced only by a data-group
record value (`/Common/bnc_q24`) and by a published policy rule `forward select pool /Common/bnc_q24`.

```text
SETUP $ tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }
SETUP $ tmsh -q create ltm data-group internal /Common/bnc_q24dg type string records add { k { data /Common/bnc_q24 } }
SETUP $ tmsh -q create ltm policy /Common/Drafts/bnc_q24pol strategy first-match requires add { http } controls add { forwarding } rules add { r1 { actions add { 0 { forward select pool /Common/bnc_q24 } } } }
SETUP $ tmsh -q publish ltm policy /Common/Drafts/bnc_q24pol
SETUP $ tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }
rc=0
SETUP $ tmsh -q create ltm data-group internal /Common/bnc_q24dg type string records add { k { data /Common/bnc_q24 } }
rc=0
SETUP $ tmsh -q create ltm policy /Common/Drafts/bnc_q24pol strategy first-match requires add { http } controls add { forwarding } rules add { r1 { actions add { 0 { forward select pool /Common/bnc_q24 } } } }
rc=0
APPLIANCE $ tmsh -q list ltm policy /Common/bnc_q24pol rules
ltm policy bnc_q24pol {
                    forward
                    select
                    pool bnc_q24b
rc=0
SETUP $ tmsh -q publish ltm policy /Common/Drafts/bnc_q24pol
rc=0
APPLIANCE $ tmsh -q list sys db mcpd.mvenabled value
sys db mcpd.mvenabled {
    value "false"
}
rc=0
APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value true
rc=0
APPLIANCE $ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
rc=0
APPLIANCE $ tmsh -q delete ltm policy /Common/bnc_q24pol
rc=0
APPLIANCE $ tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b
01071773:3: Invalid Move: Cannot move non-existent object: pool (/Common/bnc_q24).
rc=1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_q24 /Common/bnc_q24b one-line
01020036:3: The requested Pool (/Common/bnc_q24) was not found.
rc=1
APPLIANCE $ tmsh -q list ltm data-group internal /Common/bnc_q24dg records
ltm data-group internal bnc_q24dg {
    records {
        k {
            data /Common/bnc_q24
        }
    }
}
rc=0
APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value false
sys db mcpd.mvenabled {
    value "false"
}
```

`mv` succeeded with the policy and the data group in place. The policy action now selects `pool bnc_q24b`; the data-group record
still holds the string `/Common/bnc_q24` (record values are data, not references). The second `mv` in the sequence failed only
because the pool had already moved. Cleanup: every object deleted and proved absent.
