# Contract: iControl REST responses are interpreted before they are trusted

iControl REST status codes do not say whether an operation succeeded.
Errors arrive inside 200 responses, role denials arrive as 400, 401 or 403,
an empty result arrives as 400, and a 404 can come from something other than
the object store. This contract defines how `tcl-bigip-rest` turns each
exchange into a typed reading before any consumer acts on it. Read it before
adding an operation to the protocol adapter, changing error handling in the
appliance layer, or treating a response as proof of state. It prevents one
class of defect: a consumer acting on a status code that does not mean what
it appears to mean.
[Shared REST workspace sync](bigip-rest-workspace-sync.md) ·
[Estate operations](bigip-estate-operations.md) ·
[Profiler v1](bigip-irule-profiler-v1.md)

## Why the status is not the signal

Each row is an observed or documented behaviour. A row marked *capture* is
expected from F5 behaviour but has no transcript yet. It must be captured
before a rule depends on it.

| Behaviour | Status | Source |
| --- | --- | --- |
| A role without write access PATCHes a virtual | 400 `"virtual" unexpected argument`, `apiError` 26214401 | [21.1 roles](https://github.com/bitwisecook/tcl-lsp/blob/49c481ac2a117397bdbd9a8e0430da76e5aaec66/docs/design/f5/bigip-21-rest-api-roles.md#step-1-fetch-and-attach) |
| `irule-manager` creates a rule profiler | 400 `01070822:3: Access Denied` | [21.1 roles](https://github.com/bitwisecook/tcl-lsp/blob/49c481ac2a117397bdbd9a8e0430da76e5aaec66/docs/design/f5/bigip-21-rest-api-roles.md#step-3-bounded-profiler-capture) |
| `application-editor` starts a profiler | 401 `doesn't have access to start ltm rule-profiler` | 21.1 roles, step 3 |
| Any role reads profiler stats | 403 `Operation is not allowed on component` | 21.1 roles, step 3 |
| First use of an admin-set password | 401 `Password expired` | [21.1 roles](https://github.com/bitwisecook/tcl-lsp/blob/49c481ac2a117397bdbd9a8e0430da76e5aaec66/docs/design/f5/bigip-21-rest-api-roles.md#authentication-every-role) |
| A log range with no matching lines | 400 `No log message found`, `apiError` 3 | 21.1 roles, step 3 |
| `util/bash` runs a command | 200 with the command's output, including its errors, in `commandResult` | 21.1 roles, step 4 |
| A full virtual read | 200 with header `X-F5-Api-Status: DEPRECATED_PROPERTY` | 21.1 roles, step 1 |
| OPTIONS on `/mgmt/tm/transaction` | 403 or 429 while POST to it succeeds | [Discovery evidence](bigip-rest-workspace-sync.md#big-ip-211-rest-discovery-evidence) |
| A queued PATCH with a stale `generation` or a nonmatching `If-Match` | Transaction `COMPLETED`; the competing write is overwritten | [Transaction evidence](bigip-rest-workspace-sync.md#transaction-evidence-on-21101) |
| A file-transfer download larger than 1 MiB | 200 with a response `Content-Range` covering one chunk | [F5 file transfer](https://community.f5.com/t/demystifying-icontrol-rest-part-5-transferring-files/67977) |
| A missing object | 404 with an mcpd not-found message | *capture* the exact code on 21.1 |
| A 404 or 503 that does not come from iControl REST, for example while restjavad restarts | non-JSON body | *capture* |
| A list property with no members, such as a virtual with no rules | property omitted from the object | *capture*; the lab virtual always had a rule |
| A transaction command that fails at commit | 4xx on the commit, or `state` `FAILED` with `failureReason` | *capture*, with whether earlier commands roll back |
| A long operation that times out inside restjavad | error status while mcpd may still complete the change | *capture* |
| `$select` naming an unknown field, `$filter` with an unsupported clause | possibly 200 with fields missing or the filter ignored | *capture* |

## Layers

| Layer | Returns | Knows |
| --- | --- | --- |
| `transport::Client` | An exchange: status, headers, bytes and a delivery value. | HTTP and the delivery phase. Nothing about success. |
| `api::Api` | A reading: a class, the decoded value and the appliance error details. | Operation decoders and the classification table. |
| `appliance::Appliance` | An outcome: unchanged, applied, superseded, not applied or unknown. | Readback, reconciliation and write policy. |

Consumers above the appliance layer see outcomes. They never branch on HTTP
status.

## Delivery

Every exchange has one delivery value.

| Delivery | Meaning | Examples |
| --- | --- | --- |
| `NotSent` | The failure happened before any request bytes were written. | Name resolution, TCP connect, the TLS handshake, a connect-phase timeout. |
| `MaybeDelivered` | Request bytes may have reached the appliance and no complete response was read. | A timeout or reset after connect, a truncated body. |
| `Answered` | A complete response was read. | Any status. |

Configure the connect timeout separately from the overall deadline so a
connect-phase timeout can be identified. If the transport cannot show which
phase failed, the delivery is `MaybeDelivered`.

## Classes

An answered exchange gets one class from its operation decoder and the
classification table.

| Class | Meaning | A mutation definitely did not apply |
| --- | --- | --- |
| `Accepted` | The decoder accepted the body as this operation's result. | No. The appliance layer still verifies by readback. |
| `Empty` | A valid empty result, such as a log range with no lines. | Not a mutation. |
| `NotFound` | A verified mcpd not-found for the requested object. | Yes. |
| `Denied` | The identity lacks the role or partition access. | Yes. |
| `Unauthenticated` | Password expired, token invalid or expired, or bad credentials. | Yes. |
| `Rejected` | The appliance validated the request and refused it, for example an iRule compile error. Carries the message and mcpd code. | Yes for a direct write. For a transaction, only once rollback of earlier commands has evidence. |
| `Busy` | Rate limited or temporarily unavailable, with `Retry-After` if given. | No. |
| `Unrecognised` | Non-JSON body, unexpected `kind`, or no classification row matched. | No. |

A mutation's effect is `NotApplied` only for `NotSent` delivery or a class
marked yes above. Every other result is unknown until the appliance layer
reads the object back.

## Operation decoders

Each public operation in `api::Api` declares its decoder.

| Family | Accept only when |
| --- | --- |
| Object read | JSON, the expected `kind`, `fullPath` equal to the requested path, and every selected field present. A list field the kind declares as a list reads as empty when omitted. |
| Collection read | `items` and paging fields are present, links stay on the management origin and the item count equals `totalItems` across pages. Any failed page makes the listing partial. |
| Object write | The body names the expected `kind` and `fullPath`. This is a report, not proof; readback decides. |
| Command (`{"command": …}`, `util/*`) | The `kind` names the command state. Output in `commandResult` or `apiRawValues.apiAnonymous` goes through a command-specific decoder. A 200 alone never means the command succeeded. |
| Transaction | `transId` matches. `state` and `failureReason` are kept. An answered error on commit is `Rejected` with the appliance message, not a reason to poll. |
| Log query | `tm:sys:log:logstats` with `apiRawValues.apiAnonymous`. The no-match 400 is `Empty`. |
| File transfer | Request each chunk with a `Content-Range: start-end/total` request header, at most 1 MiB. Accept a chunk only when the response `Content-Range` matches the request. Assemble to the declared total within a size budget and stream to a writer. |

## Classification table

Rules that map an answered exchange to a class live as data in
`tcl-bigip-rest`, not as matches spread through operation code. A row holds
the endpoint pattern, method, build range, status, `apiError`, mcpd code or
message pattern, `kind` and the resulting class. Every row cites a
transcript line. The transcripts are replayed as fixtures in CI. When a new
build is qualified, rerun the probes and compare the classifications. An
exchange that matches no row is `Unrecognised`.

mcpd messages begin with a code and severity, such as `01070822:3:`. Parse
them into the error value. They are more stable than the HTTP status they
arrive with.

## Verified absence

A response proves an object absent only when all of these hold:

- the status is 404;
- the body is an iControl REST error envelope (`kind` `:resterrorresponse`
  and `code` 404);
- the message carries mcpd's not-found code for the requested object.

Any other 404 is `Unrecognised`. Absence feeds transaction discard, artefact
polling, profiler cleanup and estate sweep, and each needs this proof.

## Authentication outcomes

The transport owns the token lifecycle. It logs in with `loginProviderName`,
refreshes before the 1200-second lifetime ends and revokes the token with
`DELETE /mgmt/shared/authz/tokens/{token}` on close. A 401 is split by
message:

- `Password expired` stops and asks the user to change the password.
- A role message (`doesn't have access to`) is `Denied`. It never triggers a
  new login.
- An invalid or expired token triggers one new login and one resend. The
  request was refused, so a resend is safe even for a mutation.

## Retry and pacing

The transport never retries. The protocol adapter may retry a read after
`NotSent` or `Busy`, honours `Retry-After` and stops at a bounded attempt
count. It never retries a mutation; an unknown effect goes to appliance
reconciliation. Limit concurrent requests per appliance. Every polling
loop takes a deadline and a cancellation signal.

Surface `X-F5-Api-Status` values as warnings on the reading. Re-pin
`https://localhost` self-links to the management origin and keep their
`ver` query value as build evidence.

## Decision rules

1. No code above `transport` branches on HTTP status. It branches on class
   and delivery.
2. A 2xx response is not success until the operation's decoder accepts the
   body.
3. A mutation is reported not applied only for `NotSent` delivery or a class
   this contract marks as definite. Everything else is unknown until readback.
4. Absence is proven only as described in *Verified absence*.
5. A new classification row cites a transcript and ships with a replay
   fixture.
6. An answered error keeps the appliance message, `apiError` and mcpd code all
   the way to the consumer.
7. Only reads are retried automatically.

## Current conformance

At `095f6a85` the crate does not yet meet this contract.

- `Api::request` treats every 2xx as success and every other status as
  `Http`, with no class (`rust/tcl-bigip-rest/src/api.rs:204`).
- `exchange_error` maps timeouts and TLS failures to `Exchange`, and only
  the global timeout is configured
  (`rust/tcl-bigip-rest/src/transport.rs:175`).
- `wait_for_commit` replaces an answered commit error with a state read. The
  `Transaction` struct drops `failureReason`
  (`rust/tcl-bigip-rest/src/appliance.rs:300`,
  `rust/tcl-bigip-rest/src/api.rs:286`).
- `read` requires the selected field to be present and reads the whole
  virtual (`rust/tcl-bigip-rest/src/appliance.rs:187`).
- `discard` treats any 404 as done, and `download_ucs` polls on any 404 or
  503 (`rust/tcl-bigip-rest/src/api.rs:174`,
  `rust/tcl-bigip-rest/src/appliance/artefacts.rs:98`).
- `download_ucs` sends one GET without a `Content-Range` request header.

## File-path anchors

- `rust/tcl-bigip-rest/src/transport.rs` — exchange and delivery.
- `rust/tcl-bigip-rest/src/api.rs` — operation decoders, classes and
  transactions.
- `rust/tcl-bigip-rest/src/appliance.rs` — outcomes, readback and
  reconciliation.
- `rust/tcl-bigip-rest/src/appliance/artefacts.rs` — file transfer and
  artefact jobs.
- `rust/f5-cli/src/commands/remote/rest.rs` — CLI connection options.

## Failure modes

- An editor shows `"virtual" unexpected argument` as an iRule compile error.
- Capability probing records a role denial as an unsupported endpoint.
- A 404 from httpd during a restjavad restart is recorded as verified
  absence, and a sweep skips or misreports a live object.
- A compile error at commit is reported as an uncertain outcome, and the
  appliance's message is lost.
- An expired-token retry loops on a role denial.
- A UCS larger than one chunk fails as incomplete on every fetch.

## Test anchors

- `rust/tcl-bigip-rest/tests/appliance.rs` —
  `api_errors_preserve_the_big_ip_code_and_http_status`,
  `partial_ucs_is_rejected_and_retrieval_can_resume_without_a_save`,
  `missing_commit_acknowledgement_is_rechecked_without_resubmitting` and
  `raw_transport_rejects_absolute_and_network_relative_urls` guard parts of
  this contract today.

## Related docs

- [design docs index](../README.md)
- [bigip-rest-workspace-sync.md](bigip-rest-workspace-sync.md) — the three
  library layers, live saves, artefacts and logs that consume these readings.
- [bigip-estate-operations.md](bigip-estate-operations.md) — the coordinator
  that relies on unknown effects and verified absence.
