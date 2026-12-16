# BIG-IP usage from Rust and Python

The examples follow a checkout service from appliance reads through an east-site
canary and promotion. Rust examples labelled **current** use public interfaces
from this branch. **Proposed** examples describe the PyO3 or driver contract.
The examples assume authorised lab data. Live REST writes remain disabled.

| Layer | Examples here |
| --- | --- |
| REST transport and driver | TLS, object reads, stats, response classification and transaction inspection |
| Managed appliance | Typed source and attachment reads, checked edits, UCS retrieval, capture and profiling |
| Estate | Authority topology, snapshots, preview, apply and rollback |
| Traffic and application | Before/after allocation, blue/green, canary, deployment and promotion |

[Managed adapter](bigip-managed-adapter.md) · [Estate operations](bigip-estate-operations.md) · [Application rollouts](bigip-application-rollouts.md) · [Cross-binding operations](bigip-binding-operations.md)

The first Python slice is available from the `f5orchestrator` package.
It reads SCF, UCS and recognised QKView snapshots into a typed graph and
runs blue/green and staged canary rehearsals through Rust estate transactions. The package README has buildable
examples. The wider APIs below remain proposed where indicated.
[Python package](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/python/README.md)

## 1. REST transport and driver

### Rust current

Use a management authority, an existing read-only token and TLS verification.
This example reads one virtual, one stats snapshot and a scoped LTM log query.

```rust
use tcl_bigip_rest::{
    api::{Api, ObjectRequest, object_path},
    http::Method,
    transport::{Authentication, Client, Options},
};

fn driver(authority: &str, token: &str) -> anyhow::Result<()> {
    let client = Client::new(authority, Authentication::Token(token), &Options::default())?;
    let api = Api::new(client);
    let listener = "/Common/checkout";
    let path = object_path("/mgmt/tm/ltm/virtual", listener);

    let virtual_server = api.object(ObjectRequest {
        method: Method::GET,
        path: &path,
        payload: None,
        kind: "tm:ltm:virtual:virtualstate",
        full_path: Some(listener),
        projected: false,
    })?;
    let connections = api.connections(443)?;
    let logs = api.ltm_log("?options=range,2026-12-10T12:00:00Z")?;
    println!("{}", virtual_server.body()["fullPath"]);
    println!("{} connection rows", connections.connections.len());
    println!("LTM logs matched: {}", logs.is_some());
    Ok(())
}
```

A transaction handle can be inspected with `api.transaction_state(id)`. On a
fixture or a qualified writable transport the sequence is `begin`, `enqueue`,
`commit` and terminal-state inspection. A successful submit and a terminal
`Completed` are separate observations. The managed layer owns the resulting
resource readback. On an error retain `error.class()`, `error.delivery()`
and the appliance diagnostic before handing it to the caller.

### Python proposed

```python
from f5orchestrator import drivers

with drivers.IControlRest.connect(
    "east-bigip.example.net:443", token=token, verify_tls=True
) as rest:
    virtual = rest.get_virtual("/Common/checkout")
    connections = rest.connections(client_port=443)
    logs = rest.ltm_log(since="2026-12-10T12:00:00Z")
    state = rest.transaction_state(known_transaction_id)
```

### Roles, credentials and read/write scope

The driver authenticates the connection, identifies the principal and
preserves permission denials. The managed layer resolves capabilities for
an operation, object kind, partition, build and designated writer. Estate
evaluates that capability against each step and required inverse. The
application can then see which scopes are eligible for a stage and why
the others are blocked. A successful GET proves that read for that scope.
A configured role name or possession of a token alone proves no write.

| Capability finding | Driver evidence | Effect on the plan |
| --- | --- | --- |
| Read available | A qualified read with a known scope | Preview the object or metric at its stated freshness. |
| Read-only source | Archive provenance or verified read-only scope | Allow observation. Block a change requiring this source to act as its writer. |
| Write qualified | Permissions plus target and operation qualification, including its inverse and readback | The step is eligible when the runtime write policy permits it. |
| Denied | Typed denial from the driver | Show the denied operation and affected scope. Reauthenticate only for an authentication failure. |
| Unknown | Missing evidence, ambiguous identity or failed capability lookup | Keep the write blocked. |
| Disabled | Runtime write policy | Keep the write blocked even when evidence qualifies it. |

Report the state per step before summarising a subtree. A read-only or
borrowed dependency can still satisfy a plan when its required observation
is verified. A planned mutation with a missing writer, unavailable inverse
or blocked dependency prevents that path from advancing. Keep both the
specific blocker and the aggregate state so operators can tell a fully
read-only tree from one with mixed capabilities.

The current Rust transport accepts Basic credentials, an existing token and
a managed login token. A future API-key provider should be driver-specific.
Its credential reference resolves through the caller's secret store, with
authority, audience, expiry and authenticated scope checked as applicable.
Keep secret values out of manifests, exceptions, logs and journals. Use the
principal and capability evidence in reports. A credential refresh or writer
change requires revalidation before a subsequent mutation.

#### Rust proposed preflight

```rust
let sessions = drivers.connect_all(&writer_credentials)?;
let capabilities = sessions.capabilities()?;
let prepared = plan.prepare(&observations, &capabilities)?;
// Only a fully qualified plan can be passed to apply.
let receipt = coordinator.apply_prepared(&prepared, &mut journal)?;
```

#### Python proposed preflight

```python
from f5orchestrator import drivers, estate

with drivers.connect_all(writer_credentials) as sessions:
    try:
        prepared = plan.prepare(observed, capabilities=sessions.capabilities())
    except estate.PlanBlocked as error:
        for blocker in error.blockers:
            print(blocker.object, blocker.operation, blocker.reason)
        raise
    receipt = coordinator.apply_prepared(prepared, journal)
```

### Fail planning before the first mutation

Structural planning can always produce a preview. An executable plan must
pass a separate, fail-closed preparation step while it is still in planning.
Check every intended create, update, delete and command, including
transaction permissions, verification reads, and the inverses needed for
compensation. Check every selected writer and scope. Return all known
blockers in one result and produce no executable plan if any required
permission, capability or write policy is denied, unknown or disabled.
A read-only subtree remains usable if it only contributes verified reads.

Bind the prepared plan to the verified authority, device, principal, build,
scope and capability evidence. Recheck the designated writer and permissions
before submission, since roles can change after planning. If a transaction is
rejected during apply, stop advancing, reconcile the failed step and
automatically compensate earlier verified steps. If access was revoked or
the reply was lost, rollback may itself be blocked. Record the precise
pending objects and retain their dependencies so recovery can resume with
an authorised writer after reconciling the original attempt.

An API-key credential would use the same caller-side secret reference only
with a driver that supports that authentication mechanism.

## 2. Managed objects, archives and commands

### Rust current

`Appliance::connect` verifies the device and stamps snapshots with its
identity. Archive files can already be parsed locally into BIG-IP config
models. The common archive-driver interface is proposed.

```rust
use tcl_bigip_io::{PassphraseOptions, load_paths};
use tcl_bigip_rest::{api::Api, appliance::Appliance, transport::Client};

fn inventory(api: Api<Client>) -> anyhow::Result<()> {
    let appliance = Appliance::connect(api)?;
    let rule = appliance.rule_source("/Common/checkout_rule")?;
    let ordered_rules = appliance.attachments("/Common/checkout")?;
    println!("{} {:?}", rule.full_path(), rule.identity());
    println!("{:?}", ordered_rules.value());

    let archives = load_paths(
        &["east.ucs".to_owned(), "dns.scf".to_owned()],
        &PassphraseOptions::default(),
    )?;
    for archive in archives {
        println!("{} from UCS: {}", archive.uri, archive.extracted_from_ucs);
        // Pass archive.config to consumers of the parsed BIG-IP object model.
    }
    Ok(())
}
```

For an already-created UCS, use `appliance.download_ucs(&name, &mut writer,
size_limit)`. It streams a bounded transfer without starting a new save.
`collect_ucs` combines save and retrieval, with separate failure phases.
The save requires a write-capable lab transport. QKView and SCF acquisition
and on-box packet capture have their own qualification requirements.

### Python proposed

```python
from pathlib import Path
from f5orchestrator import appliance, drivers

with drivers.IControlRest.connect("east-bigip.example.net:443", token=token) as rest:
    east = appliance.ManagedAppliance.connect(rest)
    rule = east.rule_source("/Common/checkout_rule")
    ordered_rules = east.attachments("/Common/checkout")
    with Path("checkout.ucs").open("xb") as output:
        east.download_ucs("checkout", output, max_bytes=256 * 1024 * 1024)

sources = {
    "east-writer": drivers.open_ucs("east.ucs"),
    "west-writer": drivers.open_qkview("west.qkview"),
    "dns-writer": drivers.open_scf("dns.scf"),
}
for name, source in sources.items():
    print(name, source.provenance, source.coverage)
```

A frozen file can report absence in a complete captured collection. It
cannot establish the current absence epoch required for a fenced create.
Incomplete or unsupported reads are unknown. QKView stats and logs carry
their section timestamps.

### Typed Python graph navigation

The proposed PyO3 surface makes the address a standard-library value and
keeps BIG-IP metadata on the endpoint. Navigation resolves links using a
graph snapshot built from the selected inventory.

```python
from ipaddress import IPv6Address
from f5orchestrator import Endpoint, ObjectPath, Port

my_vs = graph.virtual_server(authority="east-ltm", path=ObjectPath("/Common/shop"))
address = my_vs.destination.address           # IPv4Address or IPv6Address
default_pool = my_vs.pool                     # Pool or None
pools = list(graph.pools(my_vs))               # distinct resolved Pool objects
links = graph.pool_links(my_vs)
for link in links:
    print(link.target, link.parent, link.parent_prop)

desired = Endpoint(
    address=IPv6Address("2001:db8::21"),
    route_domain=7,
    port=Port.number(8443),
)
```

Use `graph.pool_link(my_vs)` to inspect an unresolved configured default.
Reading `my_vs.pool` in that state raises a structured resolution error.
Each link from `graph.pool_links(my_vs)` identifies the object and property
that actually contains the reference. An unresolved link still has its
source and resolution state. The link query reports its coverage.
[Native binding and graph contract](bigip-registry-architecture.md#native-binding-types)

### Checked rule edit through the managed API

Exercise this Rust call with the scripted transport. The managed appliance
compares the exact baseline and returns an outcome the caller can act on.

```rust
use tcl_bigip_rest::{
    appliance::{Appliance, Error, Outcome, TransactionWait},
    transport::Transport,
};

fn edit_rule_fixture<T: Transport>(
    appliance: &Appliance<T>,
    desired: &str,
) -> Result<Outcome, Error> {
    let before = appliance.rule_source("/Common/checkout_rule")?;
    let result = appliance.ensure_rule_source(&before, desired, &TransactionWait::default());
    match &result {
        Err(Error::Rejected { id, reason, .. }) => eprintln!("{id:?}: {reason}"),
        Err(Error::Uncertain { id, reason }) => eprintln!("Reconcile {id:?}: {reason}"),
        Ok(Outcome::Superseded(id)) => eprintln!("Readback changed after {id:?}"),
        _ => {}
    }
    result
}
```

```python
# Proposed binding. A fixture appliance supplies the scripted exchanges.
before = fixture_appliance.rule_source("/Common/checkout_rule")
try:
    outcome = fixture_appliance.ensure_rule_source(before, desired_source)
except appliance.TransactionRejected as error:
    print(error.transaction_id, error.diagnostic)
    raise
except appliance.UncertainCommit as error:
    print(error.transaction_id, error.reason)
    raise
```

Later reads can establish the deployed value. An uncertain submit stays
in reconciliation rather than becoming a second write attempt.

## 3. tcpdump and PCAP

### Current offline use

Import an authorised capture. `tcpdump` can display its packet times, and
the CLI can explain flows against the captured BIG-IP configuration.

```sh
tcpdump -nn -tt -r checkout.pcap
f5-query explain-flow checkout.pcap east.scf
```

### Rust current

```rust
use std::{fs, path::Path};
use tcl_bigip::flow::{extract_flows, pair_connections};

fn inspect_capture(path: &Path) -> anyhow::Result<()> {
    let flows = extract_flows(&fs::read(path)?)?;
    let connections = pair_connections(&flows);
    println!("{} flows, {} connections", flows.len(), connections.len());
    Ok(())
}
```

### Rust and Python proposed appliance capture

The request is a typed managed command. The driver chooses the qualified
native operation. It returns a job with a capture receipt, a deadline and
an owned artefact for bounded download. A Guest or archive driver reports
the operation unavailable with its reason. The lab root-shell tcpdump path
does not qualify a Guest or managed capture API.

```rust
// Proposed managed contracts. CaptureRequest names a registered capture point.
let request = CaptureRequest::new("checkout-ingress")
    .port(443)
    .packet_limit(200)
    .duration(std::time::Duration::from_secs(5));
let job = appliance.start_packet_capture(request)?;
let receipt = job.collect(&mut output, 8 * 1024 * 1024)?;
```

```python
from pathlib import Path
from f5orchestrator import capture

with Path("checkout.pcap").open("xb") as output:
    job = east.start_packet_capture(
        point="checkout-ingress", port=443, max_packets=200, duration_seconds=5
    )
    receipt = job.collect(output, max_bytes=8 * 1024 * 1024)

for flow in capture.read_pcap("checkout.pcap").flows:
    print(flow.client, flow.server, flow.packet_count)
```

For latency, record the clock domain, capture point and TCP leg. Compare
correlated packet timestamps where the capture supports it. A connection
table snapshot supplies tuples and counters.

[Acquisition and capture evidence](bigip-rest-workspace-sync.md#collect-scf-ucs-qkview-and-packet-captures)

## 4. iRule profiling

### Rust current

Read classic timing with `profile_timing`. For instruction profiling,
retrieve existing LTM trace records or read a saved trace. Match the
deployed bytecode capture to the same handler and build before attributing
opcodes to source. The records support execution counts, branch shares
and order.

```rust
use std::path::Path;
use tcl_bigip_rest::{
    appliance::Appliance,
    profile::{RecordOrder, ReplayScope, attribute, replay},
    transport::Transport,
};

fn timing<T: Transport>(appliance: &Appliance<T>) -> anyhow::Result<()> {
    let sample = appliance.profile_timing("/Common/checkout_rule")?;
    for event in &sample.timing.events {
        println!("{} {:?} {:?} avg cycles", event.event, event.executions, event.avg_cycles);
    }
    Ok(())
}

fn replay_saved(log: &Path, bytecode: &Path) -> anyhow::Result<()> {
    let scope = ReplayScope {
        virtual_path: "/Common/checkout",
        rule: "/Common/checkout_rule",
        event: "HTTP_REQUEST",
    };
    let records = std::fs::read_to_string(log)?;
    let trace = replay(&records, &scope, RecordOrder::OldestFirst);
    let attribution = attribute(&trace, &std::fs::read_to_string(bytecode)?)?;
    println!("{}", serde_json::to_string_pretty(&attribution)?);
    Ok(())
}
```

For records fetched from the BIG-IP log in newest-first order, pass
`RecordOrder::NewestFirst`. Compare two timing samples with
`after.execution_deltas(&before, elapsed)`. A device or generation change
starts a new baseline. Per-line durations require timing evidence beyond
the profiler's record emission times.

### Python proposed

```python
from f5orchestrator import profile

sample = east.profile_timing("/Common/checkout_rule")
for event in sample.timing.events:
    print(event.event, event.executions, event.avg_cycles)

trace = profile.replay(
    "checkout.trace",
    virtual_path="/Common/checkout",
    rule="/Common/checkout_rule",
    event="HTTP_REQUEST",
    order="oldest_first",
)
report = trace.attribute("checkout-handler.jsonl")
print(report.exact, report.branches)
```

A future managed `start_irule_capture` would own the one-active-profiler
queue per appliance, an expiry, stop before deletion, log collection and
recovery after disconnect. The offline replay and current live read path
can be used independently of that lifecycle.

Proposed capture calls on a qualified fixture session use an owned handle.

```rust
// Proposed wrapper. collect performs or verifies stop before fetching records.
let mut capture = fixture.start_irule_capture(
    "/Common/checkout", "/Common/checkout_rule", std::time::Duration::from_secs(5),
)?;
let bundle = capture.collect()?;
```

```python
# Proposed binding. The context owns stop and cleanup.
with fixture.start_irule_capture(
    virtual_path="/Common/checkout", rule="/Common/checkout_rule", duration_seconds=5
) as capture:
    bundle = capture.collect()
```

[Profiler entry points and evidence](bigip-irule-profiler-v1.md)

## 5. Estate deployment and transaction failures

The estate plan orders dependencies from the downstream serving path
towards publication. Each authority has its own transaction boundary.
The estate coordinator checkpoints intent, verifies readiness and uses
the journal to compensate across authorities in reverse dependency order.

### Rust current, using a fixture backend

```rust
use std::collections::BTreeMap;
use tcl_bigip_rest::{
    estate::{Backend, Error, Journal, JournalStore, Manifest, Plan, VirtualTransaction},
    lifecycle::{ObjectId, Observation},
};

fn deploy_fixture<B: Backend, S: JournalStore>(
    manifest: Manifest,
    observed: &BTreeMap<ObjectId, Observation>,
    backend: &mut B,
    store: &mut S,
) -> anyhow::Result<()> {
    let plan = Plan::build(manifest)?;
    for step in plan.preview(observed) {
        println!("{} {:?}", step.id.name, step.action);
    }

    let mut journal = Journal::new(&plan);
    let mut transaction = VirtualTransaction::new(&plan, backend, store);
    if let Err(error) = transaction.apply(&mut journal) {
        match &error {
            Error::ApplyFailed { cause, pending } => {
                eprintln!("Deployment failed: {cause}");
                eprintln!("Objects still pending rollback: {pending:?}");
            }
            Error::Storage(reason) => {
                eprintln!("Checkpoint failed. Writes stopped: {reason}");
            }
            other => eprintln!("{other}"),
        }
        return Err(error.into());
    }
    Ok(())
}
```

Pass a fixture implementation of `Backend` and a checkpoint store here.
On Unix, `DurableJournal::open(directory, &plan, &key)` can reopen the
same protected checkpoint. Resume with `rollback` when the journal is in
rollback mode. Retain unresolved steps and their dependencies until
readback can establish the actual state.

### Python proposed, using a fixture backend

```python
from f5orchestrator import estate

plan = estate.Plan.build(estate_input["manifest"])
preview = plan.preview(estate_input.get("observed", []))
backend = estate.FixtureBackend.from_observations(estate_input.get("observed", []))

with estate.DurableJournal.open(journal_directory, plan, key=journal_key) as run:
    try:
        run.apply(backend)
    except estate.ApplyFailed as error:
        print(error.cause)
        print(error.pending)
        raise
    except estate.StorageError:
        # Inspect the last durable checkpoint before recovery.
        raise
```

| What went wrong | What the higher layer does |
| --- | --- |
| A transaction is rejected with an iRule compile diagnostic | Preserve the appliance diagnostic and path. Check the affected resource and compensate earlier verified steps. Return the failure to the application. |
| The commit reply is lost | Treat the mutation as possibly submitted. Reconcile against the original device and resource evidence. A qualified fenced writer also checks its attempt receipt. Hold promotion while the outcome is unresolved. |
| A completed change is superseded | Surface the conflicting readback. Keep the affected object in recovery until a checked decision establishes what can safely be restored. |
| An authority disconnects during rollback | Return pending object IDs and hold their dependencies. A later run resumes from the same journal. |
| A journal checkpoint fails | Stop writes and recover the durable checkpoint before continuing. |

[Transaction classifications](bigip-rest-response-contract.md) · [Estate recovery](bigip-estate-operations.md#apply-roll-forward-and-roll-back)

## 6. Blue/green traffic and application release

### Rust current

`Release::plan` turns a release manifest into ordered stages. The checked-in
canary goes from all blue to 5% green in east, then to all green.
`Plan::allocate` is also available directly for a single allocation. It
takes explicit before and after weights per listener. Each stage assumes
the preceding one was verified.

```rust
use tcl_bigip_rest::application::Release;

fn preview_release() -> anyhow::Result<()> {
    let release: Release =
        serde_json::from_reader(std::fs::File::open(
            "docs/design/f5/examples/checkout-release.json",
        )?)?;
    for stage in release.plan()? {
        println!("stage {} promotion={}", stage.number, stage.promotion);
        println!("{}", serde_json::to_string_pretty(&stage.allocations)?);
        println!("estate plan {}", stage.estate.revision());
    }
    Ok(())
}
```

The fixture deployment loop runs the estate coordinator for each stage and
advances only after verification. Use the stage journal for rollback.
A failed promotion restores its verified prior allocation, which may
already include some green traffic. Returning all the way to blue is
a separate rollback across earlier stages, with their own checkpoints.

For direct allocation, construct the plan from an existing full topology
and use its verified blue and green pool IDs.

```rust
use tcl_bigip_rest::{
    estate::{Allocation, Plan, PlanError, WeightedTarget},
    lifecycle::ObjectId,
};

fn east_canary(
    topology: &Plan,
    listener: ObjectId,
    blue_pool: ObjectId,
    green_pool: ObjectId,
) -> Result<Plan, PlanError> {
    let weights = |green| vec![
        WeightedTarget { target: blue_pool.clone(), basis_points: 10_000 - green },
        WeightedTarget { target: green_pool.clone(), basis_points: green },
    ];
    topology.allocate(
        "checkout-east-canary".into(),
        &[Allocation { ingress: listener, before: weights(0), after: weights(500) }],
    )
}
```

### Python proposed

```python
from f5orchestrator import application, estate, traffic

topology = estate.Plan.build(release_input["topology"])
split = traffic.BlueGreen(listener=listener, blue=blue_pool, green=green_pool)
east_canary = topology.allocate(
    "checkout-east-canary", [split.allocation(from_green=0, to_green=500)]
)

stages = application.plan_release(release_input)
for stage in stages:
    print(stage.number, stage.promotion, stage.allocations)
```

Configure the release with `{"strategy": "blue_green"}` to plan one
promotion from all blue, or use the canary stages from the example.
Configured weights describe desired allocation. Observed traffic share
and promotion health gates require their own qualified telemetry.

### Use the CLI from Python today

This uses the existing binary and the two offline example files while
the PyO3 API is being designed.

```python
import json
import subprocess

release = json.loads(subprocess.check_output(
    ["f5-query", "application-plan", "docs/design/f5/examples/checkout-release.json"],
    text=True,
))
for stage in release["stages"]:
    print(stage["stage"], stage["promotion"])
```

[Checkout estate manifest](examples/checkout-estate.json) · [Checkout release manifest](examples/checkout-release.json)
