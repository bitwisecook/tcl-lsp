# BIG-IP 21.1 iControl REST: cooperative transaction fencing

This is a sanitised, API-only transcript from BIG-IP VE 21.1.0.1 build 0.0.26, captured on 2026-12-09 from 07:45 UTC.
It qualifies the cooperative fence selected for estate writes. A fence is a probe-owned
`ltm data-group internal` created in the same transaction as the protected write. The raw transcript is
[`FENCE-1-20261209T074515Z.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt),
the driver is [`fence_probe.py`](../../../scripts/dev/bigip-probes/lib/fu21/fence_probe.py), and the protected rule
it loaded is in [`irules/bigip-21-follow-up/FENCE-1/`](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/FENCE-1/).

## Answer

| Question | Result | Evidence |
| --- | --- | --- |
| Do two writers with the same baseline derive the same fence? | Yes | Five trials. Both writers read the same rule `generation`, and the derived names were equal. |
| Does the queue put the fence first? | Yes | Every queue listed the fence POST at `evalOrder` 1 and the protected write after it. |
| Is a duplicate fence rejected when both commit together? | Yes, 5 of 5 | Commits were released within 0.3–0.6 ms of each other. Each trial ended with one `COMPLETED` and one `409` / `FAILED` with `01020066:3: The requested value list (…) already exists`. The readback held the winner's source, and the loser's write was absent. The winner varied (A, B, A, A, B). |
| Does a later failing command roll back the fence and earlier changes? | Yes | Fence, valid rule PATCH, then a rule with an unbalanced brace. Result: `FAILED`, `can't parse TCL script`. The protected rule kept its source and `generation`, the fence returned 404, and the failing rule returned 404. Root tmsh confirmed both absent. |
| Is the fence retained on success? | Yes | The same transaction without the failing command completed. The rule changed and the fence was present at the same `generation`. |
| Is there a monotonic epoch across create, delete and recreate? | Yes, with a lifecycle marker | Object `generation` is the global mcpd counter, and a transaction stamps all its objects with one value. A per-object marker data-group is created or touched in every create and delete transaction. Its `generation` is the absence epoch: none → 115649 (create) → 115650 (delete) → 115651 (recreate). Absence was verified by REST 404 and tmsh before both creates. |
| Can a stale creator reuse an earlier absence baseline? | No, while its fence is retained | Writer B held `(absent, none)` from before the first create. After create and delete, its create failed `409` because that fence already existed. The object stayed absent and the marker stayed at 115650. |
| Do fresh creators from the current epoch collide? | Yes | Both read epoch 115650 and committed together. One completed and one failed. The object and marker moved to 115651. |
| When can an absence fence be retired? | Only after every holder of that baseline has gone | After a second delete, the probe retired the original `(absent, none)` fence. The stale creator then succeeded (`COMPLETED`, object present). Retirement therefore needs a bound on baseline age, enforced by the coordinator. The appliance supplies no such bound. |
| Can a disconnected commit be reconciled? | Yes | The commit request was sent, the socket was shut down unread, and the token was revoked. A new login read the transaction as `COMPLETED`, the rule with the new source, and the fence present at the same `generation`. Fence plus object readback is enough to classify the outcome. |
| Least role for the fence and a rule-source write in one transaction | `irule-manager` | `resource-admin`, `manager` and `irule-manager` completed. `application-editor` and `operator` could begin, queue and discard, but the commit failed `400` with `user … doesn't have access to`. Nothing was applied. |
| HA writer change and device-group sync of the fence | Not run | The lab is a standalone VE with no sync-failover device group or peer (section F of the transcript). |

## Method

**Appliance.** BIG-IP VE 21.1.0.1 build 0.0.26, 4 TMMs, standalone. Management REST at `https://192.168.9.24:8443`.

**Identities.** Disposable local users, one role each, with passwords self-changed over REST and token login. Two
`manager` users acted as independent writers. Passwords and tokens are replaced by placeholders in the transcript.

**Objects.** Root over ssh loaded one protected rule and checked every other name absent. Fences, markers and the
epoch-test rule were created only over REST. Teardown deleted every probe name by prefix and proved each absent.
The configuration was not saved.

**Fence names.** They follow `rust/tcl-bigip-rest/src/lifecycle/fence.rs`, with the probe prefix in place of
`tcl_lsp_fence_`. The name is the SHA-256 of `["tcl-lsp-cooperative-fence-v1", object, state, revision]`,
base64url-encoded without padding. The marker name is a hash of the object path alone.
