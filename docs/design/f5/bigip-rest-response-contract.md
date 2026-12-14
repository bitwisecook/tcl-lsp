# iControl REST client and response contract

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
| A role without write access PATCHes a virtual | 400 `"virtual" unexpected argument`, `apiError` 26214401 | [21.1 roles](bigip-21-rest-api-roles.md#step-1-fetch-and-attach) |
| `irule-manager` creates a rule profiler | 400 `01070822:3: Access Denied` | [21.1 roles](bigip-21-rest-api-roles.md#step-3-bounded-profiler-capture) |
| `application-editor` starts a profiler | 401 `doesn't have access to start ltm rule-profiler` | 21.1 roles, step 3 |
| Any role reads profiler stats | 403 `Operation is not allowed on component` | 21.1 roles, step 3 |
| First use of an admin-set password | 401 `Password expired` | [21.1 roles](bigip-21-rest-api-roles.md#authentication-every-role) |
| A log range with no matching lines | 400 `No log message found`, `apiError` 3 | 21.1 roles, step 3 |
| `util/bash` runs a command | 200 with the command's output, including its errors, in `commandResult` | 21.1 roles, step 4 |
| A full virtual read | 200 with header `X-F5-Api-Status: DEPRECATED_PROPERTY` | 21.1 roles, step 1 |
| OPTIONS on `/mgmt/tm/transaction` | 403 or 429 while POST to it succeeds | [Discovery evidence](bigip-rest-workspace-sync.md#big-ip-211-rest-discovery-evidence) |
| A queued PATCH with a stale `generation` or a nonmatching `If-Match` | Transaction `COMPLETED`; the competing write is overwritten | [Transaction evidence](bigip-rest-workspace-sync.md#transaction-evidence-on-21101) |
| A file-transfer download larger than 1 MiB | 200 with a response `Content-Range` covering one chunk | [F5 file transfer](https://community.f5.com/t/demystifying-icontrol-rest-part-5-transferring-files/67977) |
| A missing iRule or internal data group | 404 with `01020036:3` and `apiError` 3, with no `kind` in the recorded body | [Fencing transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt#L460-L465) |
| A 404 or 503 that does not come from iControl REST, for example while restjavad restarts | non-JSON body | *capture* |
| A list property with no members, such as a virtual with no rules | property omitted from the object | *capture*; the lab virtual always had a rule |
| A transaction command that fails at commit | Commit 400 with `apiError` 2 and `can't parse TCL script`. State `FAILED` and earlier changes rolled back. | [Fencing transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt#L450-L465) |
| A competing commit creates the same data-group fence | 409 with `01020066:3` and `apiError` 2 | [Fencing transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt#L149-L159) |
| An application editor commits a fenced write | 400 `doesn't have access to` with `apiError` 2 | [Fencing transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt#L1078-L1085) |
| A second enabled profiler is created | 400 `01071bdd:4` with `apiError` 3 | [Profiler transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.txt#L404-L407) |
| A long operation that times out inside restjavad | error status while mcpd may still complete the change | *capture* |
| `$select` naming an unknown field, `$filter` with an unsupported clause | possibly 200 with fields missing or the filter ignored | *capture* |

## Layers

| Boundary | Contract |
| --- | --- |
| One-to-one iControl REST client | Send one native method, origin-relative path, query, headers and body. Return one wire exchange or a transport failure with delivery evidence. |
| Managed adapter, REST driver | Interpret operation-specific results, page collections, acquire artefacts, qualify writes and map readback into common outcomes. |
| Estate coordinator | Consume managed operations and receipts across authorities. Coordinate readiness, publication, recovery and retirement. |

The REST client is bound to a management origin and credential session.
Verify TLS by default, reject redirects and refuse cross-origin resource
links. Preserve returned status, headers and raw bytes, including unknown
fields and error bodies. Where a helper uses a typed wire payload, its
shape and defaults follow the native endpoint. Keep an origin-relative
request method for any endpoint the client has no typed binding for.
A native command POST, a coordinated PATCH, a transaction state PATCH
and a range GET each remain separate calls. Preserve the coordination
header, transaction state, range headers and query spelling. Stream raw
native transfer bodies where needed. The client supplies credentials
and exposes explicit token operations. Read retries, repinning validated
links, pagination, semantic decoding and token renewal belong to driver
policy rather than an implicit second wire operation.

| Native family | One-to-one calls |
| --- | --- |
| Objects and collections | GET a collection, page or member, and POST, PATCH, PUT or DELETE by its native path. Pass query projections and filters as supplied. |
| Statistics | GET the native stats or status resource. Preserve nested fields and numeric representations. |
| Commands | POST the native command and payload to its endpoint. Preserve command output and asynchronous task references. |
| Transactions | POST the collection, send individual coordinated requests, PATCH the transaction state and GET or DELETE the native transaction. Preserve transaction and command IDs as returned. |
| Transfers | Send the supplied native range header and return the response header and stream for that exchange. |

Today the transport implements much of the exchange boundary and
the API module combines wire operations with decoding. Extract that
interface while keeping the following REST-specific interpretation in its
managed driver. [Managed appliance adapter](bigip-managed-adapter.md)

## Endpoint inventory and adapter conformance

The [F5 iControl REST reference](https://clouddocs.f5.com/api/icontrol-rest/)
publishes vendor URI declarations. The [adapter route catalogue](https://github.com/bitwisecook/bigip-control-rs/blob/main/rust/tcl-bigip-rest/data/v21-routes.json)
records paths, versioned discovery evidence and method observations separately. A new
resource enters the typed adapter when its response envelope and operation
semantics are known for the relevant build and role. Managed mutations also
need forward and inverse qualification. Use version-scoped data for
discovery and qualification. Keep operation-family decoding generic.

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

Each managed operation in the REST driver declares its decoder. Raw
client calls return the wire reply without requiring a decoder.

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
message pattern, `kind` and the resulting class. Every device-derived row cites a transcript line. The supplied
synthetic commit regression remains explicitly labelled as such. Scripted fixtures replay captured response signatures. When a new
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
- A transcript-qualified invalid or expired token triggers one new login
  and one resend at the managed REST boundary when the first request was
  definitely refused. This signature remains pending capture.

## Retry and pacing

The raw REST client never retries. The managed REST driver may retry a read after
`NotSent` or `Busy`, honours `Retry-After` and stops at a bounded attempt
count. It never retries a mutation; an unknown effect goes to appliance
reconciliation. Limit concurrent requests per appliance. Every polling
loop takes a deadline and a cancellation signal.

Surface `X-F5-Api-Status` values as warnings on the reading. Re-pin
`https://localhost` self-links to the management origin and keep their
`ver` query value as build evidence.

## Decision rules

1. The managed REST driver interprets HTTP status with the operation
   decoder and response table. Its callers use class and delivery.
2. A 2xx response is not success until the operation's decoder accepts the
   body.
3. A mutation is reported not applied only for `NotSent` delivery or a class
   this contract marks as definite. Everything else is unknown until readback.
4. Absence is proven only as described in *Verified absence*.
5. A new classification row cites a transcript and ships with a replay
   fixture.
6. An answered error keeps the appliance message, `apiError` and mcpd code all
   the way to the consumer.
7. Only reads are retried after delivery or pacing failures. The separately
   qualified token-refusal path requires definitive authentication rejection.

## Current conformance

- Managed tokens use the lab login and revocation shapes. The invalid or
  expired-token 401 signature is pending capture, so the single relogin
  and resend path has no enabled classification row. Remote authentication is untested.
- The configured request deadline bounds in-flight operations, while
  cancellation interrupts waits between transaction polls.
- Collection pagination requires explicit totals and bounded pages. The
  inventory projection and pagination shape on 21.1 are pending capture.
- Commands use operation-specific decoders. The UCS save command's success
  shape needs a transcript.
- Standalone probes identified the mcpd not-found code `01020036:3`.
  Their REST bodies omitted the required `kind`, so the strict verified-absence
  decoder still reports `Unrecognised` for those responses. Qualifying
  operation-scoped absence for that body shape is pending a contract decision.
- The classifier uses the new transcript for profiler contention, commit
  compile rejection, duplicate fence rejection and commit role denial.
- UCS range discovery and streaming use the documented file-transfer
  request form. The exact 21.1 UCS exchange and deletion remain captures.

## File-path anchors

The Rust paths below are relative to [bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs).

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
  `answered_compile_error_survives_without_polling_the_missing_transaction`,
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
