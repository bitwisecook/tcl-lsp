# Two rules that call each other's procs cannot be deleted on 21.1

Observed on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26, while cleaning up after
an F5-N11 probe ([question](questions/f5-name-handling-request.md)). It bears on rename, delete and refactoring tools
that assume rule references can be removed one at a time.

## What was set up

Two rules, merged with `tmsh load sys config merge file`, each calling a proc in the other by its rule-qualified name:

```text
ltm rule /Common/bnc_ra {
proc p {} { return from-ra }
when HTTP_REQUEST { log local0. "BNCn11|ra-bare|[call p]|[call bnc_rb::p]" }
}
ltm rule /Common/bnc_rb {
proc p {} { return from-rb }
when HTTP_REQUEST { log local0. "BNCn11|rb-bare|[call p]|[call bnc_ra::p]"; HTTP::respond 200 content ok }
}
```

## What happened

Each step was a separate `tmsh` command as root; output as printed.

```text
$ tmsh -q delete ltm rule /Common/bnc_ra
01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
$ tmsh -q delete ltm rule /Common/bnc_rb
01070265:3: The rule (/Common/bnc_rb) cannot be deleted because it is in use by a rule (/Common/bnc_ra).
$ tmsh -q delete ltm rule /Common/bnc_ra /Common/bnc_rb
01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
$ printf "create cli transaction\ndelete ltm rule /Common/bnc_ra\ndelete ltm rule /Common/bnc_rb\nsubmit cli transaction\n" | tmsh -q
transaction failed: 01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
$ (merge) ltm rule /Common/bnc_rb { when RULE_INIT { } }          # bnc_rb no longer calls bnc_ra
$ tmsh -q delete ltm rule /Common/bnc_ra
01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
$ (merge) both rules redefined as `when RULE_INIT { }`             # neither calls the other
$ tmsh -q delete ltm rule /Common/bnc_ra
01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
$ tmsh -q delete ltm rule /Common/bnc_rb
01070265:3: The rule (/Common/bnc_rb) cannot be deleted because it is in use by a rule (/Common/bnc_ra).
$ bigstart restart mcpd                                            # mcpd reloads its binary database
$ tmsh -q list ltm rule /Common/bnc_ra
ltm rule bnc_ra {                                                  # still present
$ touch /service/mcpd/forceload; bigstart restart mcpd             # reload from the saved text configuration
$ tmsh -q list ltm rule /Common/bnc_ra
01020036:3: The requested iRule (bnc_ra) was not found.
```

The rules had never been saved, so the forced reload from `/config/bigip.conf` removed them; saved objects on the unit
(the `__tcl_lsp_evtflow_*` set) were present afterwards.

## What it shows

- mcpd records a rule-to-rule reference for a literal `call RULE::proc` and refuses to delete a referenced rule, in a
  single command, a multi-name delete or a `cli transaction`.
- A cycle of such references makes both rules undeletable.
- Redefining the rules so that neither calls the other does not remove the recorded references.
- A plain mcpd restart keeps them; only reloading from saved configuration cleared them here. With saved rules the same
  cycle would presumably need the saved text edited, which was not tried.

A one-directional reference behaves normally: the referencing rule can be deleted first
([provider lifetime](../tcl/bigip-bq-n11-call-provider-lifetime.md)).
