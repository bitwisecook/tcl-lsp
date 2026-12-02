# BIG-IP question probes

The driver behind the answers indexed in [`evidence/bigip/questions/`](../../../../evidence/bigip/questions/README.md).
Read [`evidence/bigip/README.md`](../../../../evidence/bigip/README.md) first: it says how questions are asked and
answered. Nothing here is a build input or runs in CI.

| File | What it is |
| --- | --- |
| `lab.py` | ssh helpers, `run_case` (merge rules, attach to `/Common/bnc_vs`, run client commands on the traffic host, collect tagged `/var/log/ltm` lines, reset causes and `TCL error` lines, delete and prove absent), `rest_rule`, and the context runners `run_cli`, `run_iapp`, `run_icall`, `run_tclsh`, `run_tmm_ri` |
| `run.py` | runs the `CASES` of a case module (`python3 run.py cases_hud [slug-substring or =exact-slug]`) and keeps the raw run JSON in `$BQ_RUNS` (default `/tmp/claude-501/bq/runs`); repeats a case when the server-side connection to the pool member failed in the infrastructure |
| `record.py`, `emit.py`, `link.py` | turn raw runs into `evidence/tcl/bigip-bq-*.md` files and validate them with the evidence checker; `link.py` then writes each file's `Filed under` link to the question files that cite it |
| `event_order.py`, `event_order_peers.py`, `event_order_report.py` | per-stack attach check of every event and run-time event order (one handler per attachable event), peers for the traffic host, fold and diff against the registry's order model ([order](../../../../evidence/bigip/irule-event-order-21.1.md), [graph](../../../../evidence/bigip/irule-event-profile-graph-21.1.md)) |
| `event_validity_reconcile.py`, `event_validity_spot.py` | checker tables vs loader matrix vs registry command/event validity, and the on-box spot checks ([validity](../../../../evidence/bigip/irule-command-event-validity-21.1.md)) |
| `cases_*.py` | the cases, each with the question it serves: `cases_hud` (handler order, return, respond, drop/discard/reject, event disable, lifetimes), `cases_rinit` (`RULE_INIT` values, loader acceptance, priorities), `cases_misc` (BIGIP-NAME-045/051/068, profile kinds, implicit tcp, error codes, event order, UTF-8), `cases_ctx` (one probe body in TMM, `cli script`, iApp, iCall, `tclsh`), `cases_tmsh` (transactions, return shapes, `mv`, iApp folders, APL shapes), `cases_ts` and `cases_flow` (test-scrub checks), `cases_f5q` (the `experiments/name-handling/f5/questions` sources), `cases_xc` (XC translation owners), `cases_shadow` and `cases_shadow_scriptd` (shadowing F5 commands) |

Environment: `BQ_BIGIP` (default `root@192.168.9.24`), `BQ_CLIENT` (default `root@192.168.9.80`, also the HTTP
backend on port 19913, started on demand), `BQ_SSH` (extra ssh options such as `-i` and `ControlPath`), `BQ_VIP`,
`BQ_PORT` (19912). Every object is named `bnc_*` (pools, rules, the virtual server, `/Common/bnc_cq` cli script,
`/Common/bnc_aq` iApp template, `/Common/bnc_iq` iCall script); a run stops if any of them already exists.

Things that cost a cycle:

- A merge's `RULE_INIT` lines are written while the merge runs; take the log mark before the merge.
- A `cli script` cannot nest `proc` inside `script::run`; iCall refuses a literal top-level `proc` and checks literal
  command names at load, so its emitter is created from a variable and called through one.
- Services created by merge land in `/Common`; `tmsh create sys application service` puts them in their `.app` folder,
  as GUI and REST do. Creating a service runs the implementation; a variable change alone does not re-run it.
- Pool members create nodes; delete them before their partition.
- Shadowing probes need `bigstart restart tmm` afterwards; `cases_shadow.py` does it at both ends.
