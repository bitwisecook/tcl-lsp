# BIG-IP 21.1 iControl REST: minimum privilege for rule attach, timing, profiling and flow data

This is a sanitised, API-only transcript from BIG-IP VE 21.1.0.1 build 0.0.26. It covers four tasks an editor
integration needs, run as every relevant BIG-IP role, to find the least privilege for each. The raw transcript is
[`API-roles-20261208T130715Z.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/API-roles-20261208T130715Z.txt),
the driver is [`rest_api_roles.py`](../../../scripts/dev/bigip-probes/lib/fu21/rest_api_roles.py), and the objects it
loaded are in [`irules/bigip-21-follow-up/API-roles/`](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/API-roles/).

## Answer

| Task | Least role that can do it over REST | Notes |
| --- | --- | --- |
| Fetch a rule and a virtual server | `guest` | Every role except `no-access` reads both. |
| Attach a rule (PATCH the virtual's ordered `rules`), read back, restore | `manager` | `application-editor`, `irule-manager`, `operator`, `log-manager`, `auditor` and `guest` are refused. |
| Read legacy `timing on` counters (`…/rule/<name>/stats`) | `guest` | Every role except `no-access`. |
| Reset those counters (`reset-stats`) | `irule-manager` | Also `manager`, `resource-admin`, `admin`. |
| Create or delete a `ltm rule-profiler` | `manager` | `irule-manager` is denied create and delete. |
| Start and stop an existing profiler | `irule-manager` | Also `manager` and above. `application-editor` is refused. |
| Read profiler records from `/var/log/ltm` over REST | `irule-manager`, `log-manager` or `auditor` | `manager` is refused `show sys log ltm`; `resource-admin` and `admin` can. |
| Connection table for a virtual (`sys/connection`) | `guest` | Addresses, ports, byte and packet counts, idle time. No timestamps or TCP sequence numbers. |
| Per-packet timestamps and TCP sequence numbers (`util/bash` running `tcpdump`) | `admin` | `util/bash` runs as root. Every other role gets `400 "bash" unexpected argument`. |

No single role below `resource-admin` can do steps 1–3 entirely over REST. `manager` can attach and run the profiler
but cannot read the log that a local-syslog profiler writes to; `irule-manager` can read that log and start or stop
a profiler but cannot attach a rule or create a profiler. The options are:

- `resource-admin`, the smallest single role that does steps 1–3 through REST alone.
- `manager`, with profiler records published to a remote high-speed-log collector that the editor receives directly
  (as in [PERF-3](bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)). This is not an iControl
  REST read, so no log permission is needed.
- `manager` for attach and profiler lifecycle, plus a second account with `auditor` or `log-manager` for the log read.

Packet-level data (step 4) needs `admin`, because the only REST route to it is `util/bash`.

## Method

**Appliance.** BIG-IP VE 21.1.0.1 build 0.0.26 with LTM, APM and ASM provisioned and 4 TMMs, single NIC. Management
REST is at `https://192.168.9.24:8443` (`sys httpd ssl-port 8443`).

**Lab objects.** These were created by root over ssh with tmsh, collision-checked first, then deleted with absence
proofs. The configuration was never saved.
- Pool `__tcl_lsp_probe_fu21_api_pool`: one member, 192.168.9.80:19990, an HTTP/1.1 keep-alive echo on the client host.
- Rule `__tcl_lsp_probe_fu21_api_r0`: `when HTTP_REQUEST { HTTP::header insert X-Lab-R0 1 }`. This is the original
  attachment.
- Rule `__tcl_lsp_probe_fu21_api_rule`: `timing on` followed by `when HTTP_REQUEST { set p [HTTP::path] }`. This is
  the rule that gets attached.
- Virtual `__tcl_lsp_probe_fu21_api_vs`: 192.168.9.24:19960, `tcp` and `http`, SNAT automap, the pool above,
  `rules { …_api_r0 }`.

**Users.** Each role was tested with its own local user, `tclprobefu21_<code>`, with `partition-access all-partitions
role <role>` and `shell none`. Usernames must start with an alphanumeric character (`01070595:3`), so these do not
carry the `__tcl_lsp_probe_` prefix. They were collision-checked, deleted at the end and proven absent like the
other objects.

| Code | Role |
| --- | --- |
| `adm` | admin |
| `radm` | resource-admin |
| `mgr` | manager |
| `aped` | application-editor |
| `irm` | irule-manager |
| `opr` | operator |
| `logm` | log-manager |
| `aud` | auditor |
| `gst` | guest |
| `noac` | no-access |

**Root's part.** Root performs no step on a role's behalf. It does three things:
- Before step 2, it attaches the timed rule so that the role's counter reads have traffic to count.
- When a role is refused profiler create, it creates a profiler named `…_rp_<code>_root`, so start, stop and delete
  can still be tried as that role.
- After each role, it checks that the virtual's rule list is back to `[…_api_r0]`.

**Sanitisation.** Passwords and tokens were never written to the transcript.

| Placeholder | Stands for | How to obtain one |
| --- | --- | --- |
| `<password>` | The password an admin set when creating the user | `tmsh create auth user <name> password <pw> partition-access add { all-partitions { role <role> } } shell none`, or the GUI. BIG-IP marks this password expired. |
| `<password2>` | The password the user chose | `PATCH /mgmt/shared/authz/users/<name>` with `{"oldPassword": "<password>", "password": "<password2>"}`, sent with basic auth `<name>:<password>`. |
| `<token:CODE>` | That user's auth token, in headers, bodies and URLs | `POST /mgmt/shared/authn/login` with `{"username", "password": "<password2>", "loginProviderName": "tmos"}`. Send it as `X-F5-Auth-Token`. Revoke it with `DELETE /mgmt/shared/authz/tokens/<token>`. Lifetime is 1200 s. |

Field names, `restOperationId` values, `selfLink`s, the token object's other fields and every status code are kept.
The traffic is synthetic: lab addresses, `GET /fu21/api/<code>/…` paths and fixed echo bodies.

Every `>` line below is the request as sent; `<` is the status. Bodies are shortened with `…` only where noted.
Complete bodies are in the raw transcript.

## Authentication (every role)

The first request with an admin-set password fails:

```text
> GET /mgmt/tm/sys/version   [basic tclprobefu21_adm:<password>]
< 401 {"code":401,"message":"Authentication failed: Password expired. Update password via /mgmt/shared/authz/users.","restOperationId":7497867,"kind":":resterrorresponse"}
> PATCH /mgmt/shared/authz/users/tclprobefu21_adm   [basic tclprobefu21_adm:<password>]
  {"oldPassword":"<password>","password":"<password2>"}
< 200 {"name":"tclprobefu21_adm","displayName":"tclprobefu21_adm","shell":"/bin/false","generation":0,"lastUpdateMicros":0,"kind":"shared:authz:users:usersworkerstate","selfLink":"https://localhost/mgmt/shared/authz/users/tclprobefu21_adm"}
> POST /mgmt/shared/authn/login   [no auth]
  {"username":"tclprobefu21_adm","password":"<password2>","loginProviderName":"tmos"}
< 200 {"username":"tclprobefu21_adm","loginReference":{"link":"https://localhost/mgmt/cm/system/authn/providers/tmos/1f44a60e-11a7-3c51-a49f-82983026b41b/login"},"loginProviderName":"tmos","token":{"token":"<token:adm>","name":"<token:adm>","userName":"tclprobefu21_adm","authProviderName":"tmos","user":{"link":"https://localhost/mgmt/shared/authz/users/tclprobefu21_adm"},"timeout":1200,"startTime":"2026-12-08T05:07:20.111-0800","address":"192.168.9.80","partition":"[All]","generation":1,"lastUpdateMicros":1796735240102379,"expirationMicros":1796736440111000,"kind":"shared:authz:tokens:authtokenitemstate","selfLink":"https://localhost/mgmt/shared/authz/tokens/<token:adm>"},"generation":0,"lastUpdateMicros":0}
> GET /mgmt/tm/sys/version   [X-F5-Auth-Token <token:adm>]
< 200 {… "Build":{"description":"0.0.26"} … "Version":{"description":"21.1.0.1"} …}
```

Every role except `no-access` could change its own password, log in for a token, and use both basic and token auth.
`no-access` gets 401 on everything, including the password change, so it never gets a token:

```text
< 401 {"code":401,"message":"Authentication failed: Password expired. Update password via /mgmt/shared/authz/users.","referer":"192.168.9.80","restOperationId":7510050,"kind":":resterrorresponse"}
```

## Step 1: fetch and attach

Shown for `admin`. `resource-admin` and `manager` gave the same statuses and bodies.

```text
> GET /mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule
< 200 {"kind":"tm:ltm:rule:rulestate","name":"__tcl_lsp_probe_fu21_api_rule","partition":"Common","fullPath":"/Common/__tcl_lsp_probe_fu21_api_rule","generation":115507,"selfLink":"https://localhost/mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule?ver=21.1.0.1","apiAnonymous":"timing on\nwhen HTTP_REQUEST {\n    set p [HTTP::path]\n}"}
> GET /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs
< 200 (header X-F5-Api-Status: DEPRECATED_PROPERTY) {"kind":"tm:ltm:virtual:virtualstate", … "destination":"/Common/192.168.9.24:19960", … "pool":"/Common/__tcl_lsp_probe_fu21_api_pool", … "rules":["/Common/__tcl_lsp_probe_fu21_api_r0"], …}
> GET /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs?$select=rules,fullPath
< 200 {"fullPath":"/Common/__tcl_lsp_probe_fu21_api_vs","rules":["/Common/__tcl_lsp_probe_fu21_api_r0"],"rulesReference":[{"link":"https://localhost/mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_r0?ver=21.1.0.1"}]}
> PATCH /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs
  {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0","/Common/__tcl_lsp_probe_fu21_api_rule"]}
< 200 (header X-F5-Api-Status: DEPRECATED_PROPERTY) {… "generation":115511, … "lastModifiedTime":"2026-12-08T13:07:20Z", … "rules":["/Common/__tcl_lsp_probe_fu21_api_r0","/Common/__tcl_lsp_probe_fu21_api_rule"], …}
> GET /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs?$select=rules
< 200 {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0","/Common/__tcl_lsp_probe_fu21_api_rule"],"rulesReference":[…r0…, …rule…]}
> PATCH /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs
  {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0"]}
< 200 {… "generation":115512, … "rules":["/Common/__tcl_lsp_probe_fu21_api_r0"], …}
> GET /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs?$select=rules
< 200 {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0"],"rulesReference":[…r0…]}
```

`rules` is the ordered attachment list. The PATCH replaces it, and the read-back returns the order that was sent.
The `X-F5-Api-Status: DEPRECATED_PROPERTY` header appears on every full virtual-server response; the `$select`
responses do not carry it.

Roles below `manager` can do the GETs (200 with the same bodies), but the PATCH is refused and the list is
unchanged:

```text
> PATCH /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs   [irule-manager; same for application-editor, operator, log-manager, auditor, guest]
  {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0","/Common/__tcl_lsp_probe_fu21_api_rule"]}
< 400 {"code":400,"message":"\"virtual\" unexpected argument","errorStack":[],"apiError":26214401}
> GET /mgmt/tm/ltm/virtual/~Common~__tcl_lsp_probe_fu21_api_vs?$select=rules
< 200 {"rules":["/Common/__tcl_lsp_probe_fu21_api_r0"], …}
```

## Step 2: legacy timing counters

Root attached the timed rule after `…_r0`. The client then sent 10 requests, `GET /fu21/api/<code>/t0` to `t9`, each
on a new TCP connection, and all returned 200.

```text
> POST /mgmt/tm/ltm/rule
  {"command":"reset-stats","name":"/Common/__tcl_lsp_probe_fu21_api_rule"}
< 200 {"kind":"tm:ltm:rule:reset-statsstate","partition":"Common","command":"reset-stats","name":"/Common/__tcl_lsp_probe_fu21_api_rule"}
> GET /mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats          (before)
< 200 {"kind":"tm:ltm:rule:rulestats","generation":115507,"selfLink":"…/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats?ver=21.1.0.1","entries":{"…/~Common~__tcl_lsp_probe_fu21_api_rule:HTTP_REQUEST/stats":{"nestedStats":{"kind":"tm:ltm:rule:rulestats","selfLink":"…","entries":{"aborts":{"value":0},"avgCycles":{"value":0},"eventType":{"description":"HTTP_REQUEST"},"failures":{"value":0},"maxCycles":{"value":0},"minCycles":{"value":0},"tmName":{"description":"/Common/__tcl_lsp_probe_fu21_api_rule"},"priority":{"value":500},"totalExecutions":{"value":0}}}}}}
> GET /mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats          (after 10 requests)
< 200 {… "entries":{"aborts":{"value":0},"avgCycles":{"value":13404},"eventType":{"description":"HTTP_REQUEST"},"failures":{"value":0},"maxCycles":{"value":37503},"minCycles":{"value":3714},"tmName":{"description":"/Common/__tcl_lsp_probe_fu21_api_rule"},"priority":{"value":500},"totalExecutions":{"value":10}} …}
> GET /mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats?options=raw
< 200 (identical entries; the inner selfLink omits options=raw)
```

**What the API reports.**
- There is one nested entry per event (`<rule>:HTTP_REQUEST`).
- `totalExecutions` counts executions: 10 for 10 requests.
- `avgCycles`, `minCycles` and `maxCycles` carry no unit field; their names say CPU cycles.
- The response does not state a TMM or time scope. It is one set of values per rule and event, and counts from
  reset until read.
- `?options=raw` returned the same values.

Reading the counters works for every role except `no-access`. Resetting them is refused for `application-editor`,
`operator`, `log-manager`, `auditor` and `guest` with `400 "rule" unexpected argument`; for those roles the
before/after reads show a running total instead of starting from zero.

## Step 3: bounded profiler capture

Shown for `admin`. `resource-admin` gave identical results. `manager` did the same lifecycle but cannot read the log.

```text
> POST /mgmt/tm/ltm/rule-profiler                                   (configure)
  {"name":"__tcl_lsp_probe_fu21_api_rp_adm","partition":"Common","vsFilter":["/Common/__tcl_lsp_probe_fu21_api_vs"],"ruleFilter":["/Common/__tcl_lsp_probe_fu21_api_rule"],"eventFilter":["HTTP_REQUEST"],"occMask":["event","rule","rule-vm","cmd-vm","cmd","var-mod","bytecode"],"period":600000,"publisher":"/Common/local-syslog-publisher","state":"enabled"}
< 200 {"kind":"tm:ltm:rule-profiler:rule-profilerstate","name":"__tcl_lsp_probe_fu21_api_rp_adm", … "occMask":[…7 names…],"period":600000,"publisher":"/Common/local-syslog-publisher", … "state":"enabled","ruleFilter":[…],"vsFilter":[…],"eventFilter":[{"name":"HTTP_REQUEST"}]}
> GET /mgmt/tm/ltm/rule-profiler/~Common~__tcl_lsp_probe_fu21_api_rp_adm      (status: configuration)
< 200 (same object)
> GET /mgmt/tm/ltm/rule-profiler/~Common~__tcl_lsp_probe_fu21_api_rp_adm/stats  (status: stats)
< 403 {"code":403,"message":"Operation is not allowed on component /ltm/rule-profiler.","errorStack":[],"apiError":1}
> POST /mgmt/tm/ltm/rule-profiler   {"command":"start","name":"/Common/__tcl_lsp_probe_fu21_api_rp_adm"}
< 200 {"kind":"tm:ltm:rule-profiler:startstate","partition":"Common","command":"start","name":"/Common/__tcl_lsp_probe_fu21_api_rp_adm"}
   client: GET /fu21/api/adm/p0 and /p1, client ports 43130 and 43144, both 200
> GET /mgmt/tm/sys/log/ltm/stats?options=range,2026-12-08T13:07:36Z   (×7, every 5 s for 30 s while running)
< 400 {"code":400,"message":"No log message found that matches query. File may be empty\n","errorStack":[],"apiError":3}
     (0 records for these two requests at 0, 5, 10, 15, 20, 25 and 30 s)
> POST /mgmt/tm/ltm/rule-profiler   {"command":"stop","name":"/Common/__tcl_lsp_probe_fu21_api_rp_adm"}
< 200 {"kind":"tm:ltm:rule-profiler:stopstate", …}
> GET /mgmt/tm/sys/log/ltm/stats?options=range,2026-12-08T13:07:36Z   (2 s after stop)
< 200 {"kind":"tm:sys:log:logstats", … "apiRawValues":{"apiAnonymous":"…38 lines…"}}
     (36 records for these two requests)
> DELETE /mgmt/tm/ltm/rule-profiler/~Common~__tcl_lsp_probe_fu21_api_rp_adm
< 200
```

**Records are available only after stop.** While the profiler ran, the REST log returned none of these requests'
records for 30 s. Two seconds after `stop`, all 36 were there. The `irule-manager` run, on root's profiler, showed the
same: 0 records at 0–30 s and 36 records 2 s after stop. The earlier high-speed-log run showed the same:
records reach the publisher on stop
([PERF-3](bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)).

**Status.** The only status is the configuration object (`state`, filters and mask). There is no stats endpoint
(403), and nothing reports whether the profiler is running.

**The `range` option** takes a UTC timestamp ending in `Z`. `now-2m` and timestamps without `Z` are rejected with
`400 failed to parse date time in utc`. Each returned line is prefixed with `ltm <timestamp>Z <severity> <host>`.

Raw sample. The transcript keeps the newest 12 of the 36 records returned after stop, in the order the API
returned them (newest first). All 12 belong to the request from client port 60042 in the `irule-manager` run, which
started and stopped the root-created profiler. Each line has the prefix
`ltm 2026-12-08T13:09:58Z info bigip.bitwisecook.org tmm[7400]: `, removed here for width:

```text
1796735398111565,RP_EVENT_EXIT,/Common/__tcl_lsp_probe_fu21_api_vs,HTTP_REQUEST,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111561,RP_RULE_EXIT,/Common/__tcl_lsp_probe_fu21_api_vs,/Common/__tcl_lsp_probe_fu21_api_rule,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111558,RP_RULE_VM_EXIT,/Common/__tcl_lsp_probe_fu21_api_vs,/Common/__tcl_lsp_probe_fu21_api_rule,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111554,RP_CMD_BYTECODE,/Common/__tcl_lsp_probe_fu21_api_vs,done,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111550,RP_VAR_MOD,/Common/__tcl_lsp_probe_fu21_api_vs,p=/fu21/api/irm/p1,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111546,RP_CMD_BYTECODE,/Common/__tcl_lsp_probe_fu21_api_vs,storeScalarStk,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111541,RP_CMD_VM_EXIT,/Common/__tcl_lsp_probe_fu21_api_vs,HTTP::path,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111537,RP_CMD_EXIT,/Common/__tcl_lsp_probe_fu21_api_vs,HTTP::path,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111533,RP_CMD_ENTRY,/Common/__tcl_lsp_probe_fu21_api_vs,HTTP::path,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111529,RP_CMD_VM_ENTRY,/Common/__tcl_lsp_probe_fu21_api_vs,HTTP::path,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111525,RP_CMD_BYTECODE,/Common/__tcl_lsp_probe_fu21_api_vs,invokeStk1,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
1796735398111522,RP_CMD_BYTECODE,/Common/__tcl_lsp_probe_fu21_api_vs,push1,7505,0x70373954399232,192.168.9.80,60042,0,192.168.9.24,19960,0
```

The fields are `time_us,kind,virtual,subject,tmm_pid,flow_id,client_addr,client_port,0,vip_addr,vip_port,0`, as in
PERF-3. The client port ties each record to its request.

**Results by role.**

| Role | Configure (create) | Read config | Start / stop | Read log (`show sys log ltm`) | Delete |
| --- | --- | --- | --- | --- | --- |
| admin, resource-admin | 200 | 200 | 200 / 200 | 200 | 200 |
| manager | 200 | 200 | 200 / 200 | **401** `doesn't have access to show sys log ltm` | 200 |
| irule-manager | **400** `01070822:3: Access Denied: user (tclprobefu21_irm) does not have create access to object (rule_profiler)` | 200 | 200 / 200 on root's profiler; records retrieved after stop | 200 | **400** `01070822:3: … does not have delete access to object (rule_profiler)` |
| application-editor | 400 `"rule-profiler" unexpected argument` | 200 | **401** `user tclprobefu21_aped with role application-editor doesn't have access to start ltm rule-profiler` / 400 | 401 | 400 |
| operator, guest | 400 `"rule-profiler" unexpected argument` | 200 | 400 `unexpected argument "start"` / 400 | 401 | 401 `doesn't have access to delete ltm rule-profiler` |
| log-manager, auditor | 400 `"rule-profiler" unexpected argument` | 200 | 400 `unexpected argument "start"` / 400 `unexpected argument "stop"` | 200 (no records, because start was refused) | 401 |
| no-access | 401 | 401 | 401 | 401 | 401 |

Whenever a role could not delete a profiler, root deleted it and recorded an absence proof.

## Step 4: network observations

The client held one keep-alive connection open with a request served, so both legs existed.

```text
> GET /mgmt/tm/sys/connection?options=cs-server-port,19960,all-properties
< 200 {"kind":"tm:sys:connection:connectionstats","selfLink":"…","entries":{"https://localhost/mgmt/tm/sys/connection/0":{"nestedStats":{"entries":{
    "connectionId":0,"csBytesIn":2512,"csBytesOut":2840,"csClientAddr":"192.168.9.80","csClientPort":36194,
    "csPacketsIn":5,"csPacketsOut":4,"csServerAddr":"192.168.9.24","csServerPort":19960,
    "flowAccelType":"none","flowAccelerationClientPriority":"none","flowAccelerationServerPriority":"none",
    "idleTime":0,"idleTimeout":300,"lasthopInfo":"/Common/internal bc:24:11:47:03:83","protocol":6,"slot":"1",
    "ssBytesIn":2840,"ssBytesOut":2616,"ssClientAddr":"192.168.9.24","ssClientPort":15201,"ssPacketsIn":4,
    "ssPacketsOut":5,"ssServerAddr":"192.168.9.80","ssServerPort":19990,"tmm":0,"type":"any","unitId":0,
    "virtualPathAddr":"192.168.9.24","virtualPathPort":19960}}}}}
    (values shown flattened from {"value": …} / {"description": …})
```

The connection table identifies the client leg (`cs*`) and the server leg (`ss*`) of one flow. It gives byte and
packet counts, the TMM and `idleTime` in whole seconds. It has no timestamps and no TCP sequence or acknowledgement
numbers. Every role except `no-access` can read it.

The only REST route to per-packet data is `util/bash`:

```text
> POST /mgmt/tm/util/bash   [admin]
  {"command":"run","utilCmdArgs":"-c \"timeout -s KILL 8 tcpdump -l -nn -S -tt -c 12 -i 0.0:nnn '(port 19960 or port 19990)' 2>&1 | cut -c1-220\""}
< 200 {"kind":"tm:util:bash:runstate","command":"run","utilCmdArgs":"…","commandResult":"…"}
```

`commandResult` from that call. The client sent a second request on the held connection while the capture ran. Lines
are cut at 220 characters by the command:

```text
listening on 0.0:nnn, link-type EN10MB (Ethernet), capture size 65535 bytes
1796735279.952560 IP 192.168.9.80.36194 > 192.168.9.24.19960: Flags [P.], seq 2598729824:2598729871, ack 2243482173, win 63, options [nop,nop,TS val 1723327516 ecr 1438947702], length 47 in slot1/tmm0 lis=/Common/__tcl_l
1796735279.952638 IP 192.168.9.24.19960 > 192.168.9.80.36194: Flags [.], ack 2598729871, win 14693, options [nop,nop,TS val 1438950224 ecr 1723327516], length 0 out slot1/tmm0 lis=/Common/__tcl_lsp_probe_fu21_api_vs port
1796735279.952671 IP 192.168.9.24.15201 > 192.168.9.80.19990: Flags [P.], seq 3041980933:3041980993, ack 3300252415, win 14739, options [nop,nop,TS val 1438950224 ecr 1228480012], length 60 out slot1/tmm0 lis=/Common/__t
1796735279.953109 IP 192.168.9.80.19990 > 192.168.9.24.15201: Flags [P.], seq 3300252415:3300252527, ack 3041980993, win 64, options [nop,nop,TS val 1228482534 ecr 1438950224], length 112 in slot1/tmm0 lis=/Common/__tcl_
1796735279.953123 IP 192.168.9.24.19960 > 192.168.9.80.36194: Flags [P.], seq 2243482173:2243482285, ack 2598729871, win 14693, options [nop,nop,TS val 1438950224 ecr 1723327516], length 112 out slot1/tmm0 lis=/Common/__
…
```

Client leg: 192.168.9.80:36194 → 192.168.9.24:19960. Server leg: 192.168.9.24:15201 (SNAT) → 192.168.9.80:19990.
Each line carries:
- a microsecond epoch timestamp;
- absolute TCP sequence and acknowledgement numbers (`-S`) and TCP timestamp options;
- the direction (`in`/`out`), slot and TMM, and the listener (`lis=`).

The client and server legs match the `cs*` and `ss*` ports in the connection table. Packet payloads were not
captured: there is no `-X`/`-A`, and only header lines are printed.

Every other role gets:

```text
< 400 {"code":400,"message":"\"bash\" unexpected argument","errorStack":[],"apiError":26214401}
```

**Caution for an editor integration.**
- `util/bash` runs as root (`id` → `uid=0(root)`).
- Bound every capture with `timeout -s KILL`. Plain `timeout` sends SIGTERM, which tcpdump on the TMM interface
  ignored. Two such captures in exploration kept running and blocked later `util/bash` calls until they were killed.
- Use `-l` so that packets already captured are printed before the kill.

## Cleanup

Each role revoked its own token, `DELETE /mgmt/shared/authz/tokens/<token:CODE>`, which returned 200. Root then
deleted the following, and the transcript proves each absent:
- every `…_rp_*` profiler;
- the virtual, both rules and the pool;
- all ten users.

The restored state shows zero `__tcl_lsp_probe_fu21_` objects, and `save sys config` was not run. An earlier
exploration (temporary user `tclprobefu21_x` and objects `__tcl_lsp_probe_fu21_x*`) and three superseded matrix runs
were cleaned up the same way. Their transcripts were discarded because each run had a driver defect: a root-check
syntax error, and twice a wrong tmsh fallback syntax.

## Evidence record

| Context | Build | Observed fact | Provenance |
| --- | --- | --- | --- |
| iControl REST (`/mgmt/tm`, `/mgmt/shared`) on the management port, local users with one role each in all partitions. Traffic on an isolated probe virtual: `tcp`, `http`, SNAT, LTM | 21.1.0.1 build 0.0.26 | HTTP status and body for each request above, for each of 10 roles. Counters from `ltm rule … stats` (executions; cycles with no reported unit). Profiler records reach `/var/log/ltm` only after stop. | API-roles, this document; [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/API-roles-20261208T130715Z.txt), [driver](../../../scripts/dev/bigip-probes/lib/fu21/rest_api_roles.py), [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/API-roles/). E4: no. Traffic was sent through an attached probe virtual so the timed rule ran; usernames lack the probe prefix because of `01070595:3`. |
