# BIG-IP 21.1 `ltm rule-profiler`: managed lifecycle over iControl REST

This is a sanitised, API-only transcript from BIG-IP VE 21.1.0.1 build 0.0.26, captured on 2026-12-09 from 07:52 UTC.
It covers what an editor needs to manage a profiler session: setup failures, expiry, disconnect recovery, duplicate
commands, overlap and cleanup. The raw transcript is
[`PROF-2-lifecycle-20261209T075251Z.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.txt).
Every record received, with its arrival time on the collector host, is in
[`collector-a`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.collector-a.txt)
and [`collector-b`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.collector-b.txt).
The driver is [`prof_lifecycle.py`](../../../scripts/dev/bigip-probes/lib/fu21/prof_lifecycle.py).

## Answer

| Question | Result |
| --- | --- |
| Partial setup | A nonexistent publisher, a nonexistent virtual, period 0 and period 50 ms were each refused with `400`, and nothing was created (readback 404). Starting a nonexistent profiler returns `404`. |
| Runtime state | Not observable. `…/rule-profiler/<name>/stats` returns `403 Operation is not allowed`, the object GET shows only configuration, and tmsh has no `show`. Start and stop are visible only as records: each TMM emits `iRule profiler is started` through the profiler's own publisher. |
| Timer expiry | `period` is a separate timer per TMM. It starts at that TMM's first matching event, not at `start`. A start followed by 5 s of idle still captured the next requests. At expiry the TMM stops tracing and delivers its records without any stop command. Delivery came 3.01 s after the first match on each of the four TMMs. A later request on an expired TMM was not recorded. On one keep-alive connection (one TMM), requests at +0, +1, +2 and +2.8 s were recorded and those at +3.5 and +5 s were not. |
| After expiry | A `stop` returns `200`, and `start` re-arms the profiler. A request after the restart was recorded. |
| Delivery | Records reach the high-speed-log publisher only after `stop` or expiry. |
| Client disconnect and recovery | Session 1 created and started a capture, sent traffic, then revoked its token. Traffic continued. Session 2 logged in again, found the profiler by its probe prefix in the collection, stopped it, and received every record for all four requests: two before the disconnect, one during it and one after recovery. It then deleted the profiler and proved it absent. iControl REST holds no session state, so the profiler outlives its client. Cleanup is by name. |
| Duplicate start and stop | Both duplicates return `200`. The capture is unaffected. |
| Overlapping sessions | Only one profiler can be enabled per device. Creating a second enabled profiler fails `400 01071bdd:4: Cannot modify … (Another profiler is already enabled) - <first>`. Overlapping editor sessions must therefore serialise on a single profiler. |
| Delete while running | `DELETE` succeeds (`200`) without a stop, and the buffered records are lost. Neither the request before the delete nor the one after it produced records. Stop before deleting. |
| Record timestamps | The leading `time_us` field is the emission time on the appliance clock, not the event time. Across every request, `time_us` minus collector arrival was a constant −17.166 s, the measured clock offset. Send-to-arrival delays varied from 0.02 s to 3.01 s. Four requests sent a second apart on one connection carry `time_us` values within 60 µs of each other. |

## Method

**Appliance.** BIG-IP VE 21.1.0.1 build 0.0.26, 4 TMMs. Management REST at `https://192.168.9.24:8443`.

**Identity.** A disposable `resource-admin` user, the smallest single role that both controls a profiler and reads
`/var/log/ltm` ([REST minimum privilege](bigip-21-rest-api-roles.md)). Tokens and passwords are replaced by placeholders.

**Fixture.** One probe virtual with a responder rule, and two probe-owned high-speed-log publishers whose pools are
TCP collectors on the client host. Each profiler filtered on the virtual, the rule and `HTTP_REQUEST`, with
`event` and `rule` occurrences. Requests were matched to records by the client port in each record's flow tuple.
Each request's TMM came from its `X-TMM` response header. Teardown stopped and deleted every probe profiler, removed
the fixture and proved each object absent. The configuration was not saved.
