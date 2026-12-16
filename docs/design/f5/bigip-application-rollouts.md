# BIG-IP application rollouts

The application layer manages releases for one named application across one
or more serving deployments. It owns blue/green and progressive rollout
policy. It uses the estate coordinator to stage a complete serving path,
allocate traffic, verify convergence, drain and retire resources. The
estate operations also support direct operator use and other application
policies. [Estate operations](bigip-estate-operations.md#allocate-traffic-across-deployments)

## Preview an offline rollout

Run `f5-query application-plan docs/design/f5/examples/checkout-release.json`.
The manifest contains an estate topology, blue and green revisions, and
one existing LTM listener with separate downstream pools per selected
site. Each canary stage lists the new green weight in basis points for
the scopes it changes. Omitted scopes retain their prior weights. The
final stage sends all selected traffic to green. The blue/green strategy
plans one promotion from an all-blue baseline.
[Example input](examples/checkout-release.json)

Virtual destinations and pool members use typed BIG-IP endpoints. A member
can be an endpoint string or an object with a qualified `name` and an
`address` endpoint. For example, `192.0.2.21` omits both port and route
domain, while `/Common/2026/App/[2001:db8::21%7]:8443` supplies both under
a nested folder. IPv6 accepts the BIG-IP dot-port spelling as well as the
bracketed spelling. Explicit `%0` and port `0` remain distinct from
omission. Malformed names and endpoints block preview. The planner
compares canonical values while the fixture coordinator journals the
original observation for rollback.
[Managed object types](bigip-registry-architecture.md#managed-object-projections)

The output shows each stage's scope, expected and desired weights,
ordered estate steps, and promotion status. Each stage borrows its
downstream dependencies and changes only its selected listeners. The
fixture coordinator checks the expected serving baseline and verifies
dependencies before shifting traffic. Rollback restores the observed
allocation for that stage and keeps its downstream paths available
while traffic drains. Stage plans assume the previous stage has verified.
Native traffic allocation, telemetry-driven promotion and durable
application-layer release control are future work.

The Python `FixtureRollout` rehearses blue/green promotion and staged canary
releases from a validated manifest, starting with an all-blue baseline in
memory. Callers can apply one stage at a time, read weights, and request
rollback. They can inject a refusal or failed verification to exercise
automatic compensation.
[Python package and tests](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/python/README.md)

## Application and release model

| Entity | Meaning |
| --- | --- |
| Application | Stable identity, public entry points, serving scopes, ownership, origin readiness, and shared resources. |
| Deployment | Immutable release revision with its own serving endpoints and dependencies. Blue and green describe the current roles of two revisions. The model can keep several revisions serving at once. |
| Traffic policy | Selects the customer-facing point where the decision is made, the downstream deployment targets, eligible cohorts or scopes, the allocation unit and weights. |
| Stage | A desired allocation, minimum observation duration and sample, required health gates, any approval, and the restore allocation. |
| Release record | The contract for resuming a release. It records revisions and stage, baseline, approved allocation, estate plan IDs and receipts, observation windows, gate decisions, and retained deployments. |

Origin release tooling supplies verified origin identity, readiness and
compatibility. The application layer links each revision to those origins
and asks estate to prepare its BIG-IP path. Shared state such as data
schemas, session persistence and backward compatibility enters the
readiness check and determines whether rollback is feasible. Protection
holds cover the current serving revision, the new revision and any previous
revision still required for traffic drain or rollback.

## Progressive rollout

A rollout declares where traffic is allocated. A regional or global DNS
policy can influence which VIP a client resolves. A closer-to-customer
LTM listener or gateway can select a destination for a connection or
request, depending on the qualified capability. The destination can be a
deeper virtual server, deployment pool or origin set. Each downstream
target has a known release revision. The application can keep a stable
public FQDN and choose a split point independently of where deployments
run.

The release controller can request a regional shift while keeping the
public hostname and unaffected region in service.

```mermaid
flowchart LR
    Client[Client] --> DNS[Public FQDN and site selection]
    DNS --> East[East ingress]
    DNS --> West[West ingress]
    East -->|95%| EastBlue[East blue pool]
    East -->|5%| EastGreen[East green pool]
    West -->|100%| WestBlue[West blue pool]
```

For example, an application starts with blue serving all traffic. Estate
stages green from the origins towards the entry points and verifies the
green path without public allocation. The application then requests the
following allocations at the regional ingress.

| Stage | East | West | Advance when |
| --- | --- | --- | --- |
| Prepare | Blue 100% | Blue 100% | Green resolves to the correct downstream targets and passes direct probes in both sites. |
| Canary | Blue 95%, green 5% | Blue 100% | East has enough qualified green observations and passes its health gates. |
| Expand | Blue 75%, green 25% | Blue 95%, green 5% | Both serving scopes meet their configured gates. |
| Promote | Green 100% | Green 100% | The prior stage is verified and promotion approval is present where required. |
| Retain and retire | Green 100% | Green 100% | Old blue traffic has drained and the rollback retention window has elapsed. |

These are illustrative allocations. Stage policies select the actual
scopes, weights, denominators, observation windows and gates. A full
blue/green switch uses the same model with a single promotion stage.
The [Python fixture](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/python/README.md) applies one
stage at a time. It exercises both rejected writes and failed post-write
verification, with compensation back to the stage's verified baseline.
Release-wide unwind across earlier completed stages needs fresh checked
inverses because compensation itself changes resource revisions.

To limit initial exposure by identity, select a cohort only where the
split point supports a verified selector with the required privacy and
persistence properties. If more than one split point affects a cohort,
model the composed routing and verify that simultaneous or partially
applied changes respect the declared exposure ceiling.

## Gate and recovery policy

1. Submit one estate allocation plan for the current stage. Wait for
   verified readback, convergence and an end-to-end route to each intended
   deployment. Begin the observation window when the change is verified.
2. Evaluate health, errors, latency and observed share by deployment and
   scope when the available signals can identify them. Record the
   measurement unit, denominator, time window and coverage. Insufficient
   evidence holds the stage. Configured weights and observed share have
   separate values in the release record.
3. Advance under the declared approval policy. A failure pauses or requests
   restoration of the last verified safe allocation according to the
   policy. A partial or uncertain estate change first goes through estate
   recovery. Subsequent transitions use verified allocation receipts.
4. After restoration, keep the failed revision available for in-flight
   traffic and investigation. Drain DNS caches, persistence and active
   connections using the estate operation appropriate to the split point.
   Release protection holds once retention and safe retirement criteria pass.

On restart, reopen the release record and read the referenced estate
journal. Resume observation or request the next verified transition.
Duplicate reconciliation of the same stage reuses its estate intent and
receipts. Only one active release can change the same application allocation
within a scope. Overlapping operations that share a routing object also
use the estate coordinator's authority claims.

## Release execution and telemetry adapters

Application persists its own release transitions and references the
estate plan and receipt for each stage. It can run in one process with
estate, or the caller can dispatch estate work remotely. Queue
acknowledgement never advances a traffic gate. On restart, resume the
existing stage and observation window from the committed release record.
[Orchestration execution](bigip-orchestration-execution.md)

The in-process Rust `Rollout` controller consumes explicit hold, approve
and reject decisions. It revalidates a verified stage before opening the
next estate transaction. Rejection compensates the current stage and
reports pending objects if recovery must continue. The caller stores the
estate checkpoint through `JournalStore` and supplies it to `Rollout::resume`.
The controller matches the checkpoint to an exact stage plan. The caller
owns the release record, gate decisions and coordination rights. The
Python fixture uses the same Rust stage controller.

A telemetry adapter can read BIG-IP stats, application logs, metrics or
synthetic traffic checks. Evidence is scoped to a deployment, serving
scope and measurement unit. A gate records its policy revision, evidence
window and provenance, sample threshold, and resulting decision.
Compare observed traffic share with the intended allocation separately
from error and latency gates. Data measured before verified cutover, or
arriving after a decision's cutoff, cannot silently change that decision.
Missing or incompatible evidence holds the stage unless its configured
timeout requests rollback. A later transition records its own evidence.

## Qualification

Start with offline planning and a fixture-backed rollout covering a stable
front door, two downstream deployments and two sites. Exercise blue/green
promotion, canary expansion, a paused gate with insufficient samples,
partial allocation across authorities, crash recovery, a rollback to blue
while green still has established flows, and an unchanged repeat stage.
Qualify each native split primitive and measurement unit before relying on
it. REST remains the required driver for first live qualification. Live
writes remain disabled.
[Managed appliance adapter](bigip-managed-adapter.md)
