# BIG-IP operations across language bindings

See the [runnable SDK examples by layer and language](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/examples/README.md)
for APIs available today.

The examples below show the proposed public APIs. The names and signatures are
illustrative. Each example uses a fixture runtime with the supplied
in-process executor, a fixture clock and telemetry, and a local checkpoint
store. No queue, worker service or hosted orchestration is needed. The
examples exercise the same Rust model and orchestration rules. Live writes
remain disabled. Actual QKView generation and live rollout require their
own device, operation and credential qualification.
The working Python binding covers SCF, UCS and supported QKView graph reads,
plus fixture-backed blue/green and canary rollouts.
[Buildable Python examples](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/python/README.md) ·
[Current Rust and wider proposed Python APIs](bigip-rust-python-examples.md) ·
[Execution contract](bigip-orchestration-execution.md)

The [version 1 offline bindings](../../../bindings/bigip/README.md)
implement the preview, monitor-policy and profiling operations in the
published operation table. The examples below describe the wider typed
interfaces where marked as proposed.

## The same checkout workflow in every binding

| Step | Operation | Expected result |
| --- | --- | --- |
| 1 | Read client-side virtual server stats on east. | A typed sample with current connections, counter values, units, identity and sample time. Use comparable samples to compute rates and detect counter resets. |
| 2 | Collect a QKView to a local destination, then open it. | The managed adapter owns the collection job, waits for completion and streams the artefact. The capture can be reopened as a read-only driver with coverage and provenance. The fixture supplies the archive and simulates the job. |
| 3 | Inspect the captured graph and check certificates expiring within 30 days. | The virtual's default pool and each inferred pool link resolve to typed objects. Certificate findings carry the certificate, expiry and where it is attached. Missing certificate or link coverage stays visible. Archive expiry assessment uses the caller's evaluation time and displays the capture time. |
| 4 | Preview a green deployment across east and west. | Estate shows the typed changes, intended writers, dependencies, inverse operations and blocked steps. The application preview shows expected traffic allocations and health gates. |
| 5 | Run a blue/green rollout with a 5% east canary. | Prepare green behind the existing ingress. Send 5% of east traffic to green, check realised traffic and health, then promote both sites. Recover or compensate if a stage fails. Retain blue until drain and the rollback window pass. |

Use the two-site checkout manifest as example input. The shorter estate
manifest illustrates the topology shape. The proposed fixture runtime
seeds the east virtual and the blue and green deployments.
Its QKView contains the east configuration and available certificate
metadata. The success fixture supplies observations that pass the release
gates. A second fixture supplies a failed promotion and allows the caller
to inspect the original failure and pending recovery work.
[Estate topology](examples/checkout-estate.json) ·
[Canary plan](examples/checkout-two-site-release.json) ·
[Typed graph](bigip-registry-architecture.md#typed-graph-navigation)

The example snippets assume the language's fixture runtime, analyse time
and QKView destination are provided by the host. Helpers such as `show`
print typed values. A fixture runtime never issues appliance requests.

## What runs in-process

```mermaid
flowchart LR
    SDK["Language binding"] --> APP["Application: release, timers, gates"]
    SDK --> ADAPTER["Managed adapter: typed reads and local jobs"]
    SDK --> GRAPH["Snapshot and typed graph"]
    APP --> ESTATE["Estate: preflight, ordering, compensation"]
    ESTATE --> WORKER["In-process executor"]
    WORKER --> ADAPTER
    ADAPTER --> DRIVER["Driver: fixture or separately qualified iControl REST"]
    DRIVER --> ARCHIVE["QKView artefact"]
    ARCHIVE --> GRAPH
    ESTATE <--> JOURNAL["Local checkpoints and claims"]
    APP <--> JOURNAL
    TELEMETRY["Stats, logs and synthetic probes"] --> APP
```

```mermaid
flowchart TD
    Start["Preview and preflight all required directions"] --> Prep["Prepare and verify green behind the existing ingress"]
    Prep --> Canary["Set east to 5% green"]
    Prep -->|Fails| Recover
    Canary --> Observe["Verify traffic and observe a qualified window"]
    Observe -->|Insufficient evidence| Hold["Hold the stage"]
    Hold -->|New qualified evidence| Observe
    Observe -->|Pass| Promote["Promote east and west to green"]
    Promote --> Verify["Read back allocation and verify service"]
    Verify -->|Pass| Drain["Keep blue while old traffic drains"]
    Drain --> Retire["Retire blue after retention and reference checks"]
    Observe -->|Fail| Recover["Reconcile the current estate stage"]
    Promote -->|Rejected or uncertain| Recover
    Verify -->|Fail| Recover
    Recover --> Restore["Restore the preceding verified allocation where safe"]
    Restore -->|Pending| Protected["Keep dependencies and return pending object IDs"]
    Restore -->|Verified| Safe["Report restored allocation and retain serving paths"]
```

A failed promotion after a verified canary restores that canary's
allocation. A policy that requires all-blue then reverses the canary as
a separate checked transition. Unknown native commit outcomes are
reconciled against the original writer. A receipt distinguishes verified
compensation from unresolved work. A certificate snapshot with missing
metadata is insufficient for a live promotion gate.
[Virtual transaction recovery](bigip-estate-operations.md#apply-roll-forward-and-roll-back) ·
[Application gates](bigip-application-rollouts.md#gate-and-recovery-policy)

## Rust

```rust
use f5orchestrator::{CertificateWindow, FixtureRuntime, ObjectPath, Stat};

fn walkthrough(lab: &mut FixtureRuntime) -> anyhow::Result<()> {
    let mut east = lab.appliance("east")?;
    let path = ObjectPath::parse_qualified("/Common/checkout")?;
    let sample = east.virtual_stats(&path, &[Stat::ClientConnections])?;
    println!("{sample:?}");

    let receipt = east.collect_qkview("checkout-east.qkview")?;
    let archive = lab.open_qkview(&receipt)?;
    let graph = archive.graph()?;
    let vs = graph.virtual_server("east", &path)?;
    for link in graph.pool_links(vs)? {
        println!("{:?} ← {:?}.{:?}", link.target(), link.parent(), link.parent_prop());
    }
    let expiry = graph.certificate_expiries(CertificateWindow::days(lab.now(), 30))?;
    println!("{expiry:?}");

    let plan = lab.plan_release("checkout-two-site-release.json")?;
    println!("{:?}", lab.preview(&plan)?);
    let run = lab.run_release_in_process(&plan)?;
    println!("{:?} {:?}", run.status(), run.pending());
    Ok(())
}
```

## Python

```python
from datetime import timedelta
from pathlib import Path
from f5orchestrator import FixtureRuntime, ObjectPath, Stat

with FixtureRuntime.checkout() as lab:
    east = lab.appliance("east")
    path = ObjectPath("/Common/checkout")
    print(east.virtual_stats(path, [Stat.CLIENT_CONNECTIONS]))

    receipt = east.collect_qkview(Path("checkout-east.qkview"))
    with lab.open_qkview(receipt) as archive:
        graph = archive.graph()
        vs = graph.virtual_server("east", path)
        for link in graph.pool_links(vs):
            print(link.target, link.parent, link.parent_prop)
        print(graph.certificate_expiries(as_of=lab.now(), within=timedelta(days=30)))

    plan = lab.plan_release(Path("checkout-two-site-release.json"))
    print(lab.preview(plan))
    run = lab.run_release_in_process(plan)
    print(run.status, run.pending)
```

## Go

```go
func walkthrough(ctx context.Context, lab *bigip.FixtureRuntime) error {
    east, err := lab.Appliance("east")
    if err != nil { return err }
    path, err := bigip.ParseObjectPath("/Common/checkout")
    if err != nil { return err }
    sample, err := east.VirtualStats(ctx, path, []bigip.Stat{bigip.ClientConnections})
    if err != nil { return err }
    fmt.Println(sample)

    receipt, err := east.CollectQKView(ctx, "checkout-east.qkview")
    if err != nil { return err }
    archive, err := lab.OpenQKView(receipt)
    if err != nil { return err }
    defer archive.Close()
    graph := archive.Graph()
    vs, err := graph.VirtualServer("east", path)
    if err != nil { return err }
    links, err := graph.PoolLinks(vs)
    if err != nil { return err }
    for _, link := range links.Entries { fmt.Println(link.Target, link.Parent, link.ParentProp) }
    fmt.Println(graph.CertificateExpiries(lab.Now(), 30*24*time.Hour))

    plan, err := lab.PlanRelease("checkout-two-site-release.json")
    if err != nil { return err }
    preview, err := lab.Preview(plan)
    if err != nil { return err }
    fmt.Println(preview)
    run, err := lab.RunReleaseInProcess(ctx, plan)
    if err != nil { return err }
    fmt.Println(run.Status, run.Pending)
    return nil
}
```

## C

`CHECK` describes the example's error handler. It reports a structured
error and jumps to cleanup. Release each successful opaque handle in
reverse order. Null handle release is part of the proposed ABI contract.

```c
bg_appliance *east = NULL;
bg_stat_sample *sample = NULL;
bg_artefact_receipt *qkview = NULL;
bg_archive *archive = NULL;
bg_graph *graph = NULL;
bg_pool_link_page *links = NULL;
bg_certificate_findings *findings = NULL;
bg_release_plan *plan = NULL;
bg_release_preview *preview = NULL;
bg_run *run = NULL;
bg_stat fields[] = {BG_STAT_CLIENT_CONNECTIONS};
bg_virtual *vs = NULL;
bg_object_path *path = NULL;

CHECK(bg_appliance_open(lab, "east", &east));
CHECK(bg_object_path_parse("/Common/checkout", &path));
CHECK(bg_virtual_stats(east, path, fields, 1, &sample));
show_sample(sample);
CHECK(bg_collect_qkview(east, "checkout-east.qkview", &qkview));
CHECK(bg_open_qkview(lab, qkview, &archive));
CHECK(bg_archive_graph(archive, &graph));
CHECK(bg_graph_virtual_server(graph, "east", path, &vs));
CHECK(bg_graph_pool_links(graph, vs, &links));
show_links(links);
CHECK(bg_certificate_expiries(graph, bg_now(lab), 30, &findings));
show_expiries(findings);
CHECK(bg_plan_release(lab, "checkout-two-site-release.json", &plan));
CHECK(bg_preview_release(lab, plan, &preview));
show_preview(preview);
CHECK(bg_run_release_in_process(lab, plan, &run));
show_run_status_and_pending(run);

cleanup:
bg_run_free(run);
bg_release_preview_free(preview);
bg_release_plan_free(plan);
bg_certificate_findings_free(findings);
bg_pool_link_page_free(links);
bg_virtual_free(vs);
bg_graph_free(graph);
bg_archive_free(archive);
bg_artefact_receipt_free(qkview);
bg_stat_sample_free(sample);
bg_object_path_free(path);
bg_appliance_free(east);
```

## C++

```cpp
void walkthrough(bigip::FixtureRuntime& lab) {
    auto east = lab.appliance("east");
    auto path = bigip::ObjectPath::parse("/Common/checkout");
    show(east.virtual_stats(path, {bigip::Stat::ClientConnections}));

    auto qkview = east.collect_qkview("checkout-east.qkview");
    auto archive = lab.open_qkview(qkview);
    auto graph = archive.graph();
    auto vs = graph.virtual_server("east", path);
    for (const auto& link : graph.pool_links(vs)) {
        show(link.target(), link.parent(), link.parent_prop());
    }
    show(graph.certificate_expiries(lab.now(), std::chrono::days{30}));

    auto plan = lab.plan_release("checkout-two-site-release.json");
    show(lab.preview(plan));
    auto run = lab.run_release_in_process(plan);
    show(run.status(), run.pending());
}
```

## Tcl

```tcl
package require bigip

set lab [bigip::fixture checkout]
set east [$lab appliance east]
set path [bigip::object_path /Common/checkout]
puts [$east virtual_stats $path {client_connections}]

set qkview [$east collect_qkview checkout-east.qkview]
set archive [$lab open_qkview $qkview]
set graph [$archive graph]
set vs [$graph virtual_server east $path]
foreach link [$graph pool_links $vs] {
    puts [list [$link target] [$link parent] [$link parent_prop]]
}
puts [$graph certificate_expiries -as_of [$lab now] -within_days 30]

set plan [$lab plan_release checkout-two-site-release.json]
puts [$lab preview $plan]
set run [$lab run_release_in_process $plan]
puts [list [$run status] [$run pending]]
$lab close
```

## Ruby

```ruby
require "bigip"

Bigip::FixtureRuntime.checkout do |lab|
  east = lab.appliance("east")
  path = Bigip::ObjectPath.parse("/Common/checkout")
  p east.virtual_stats(path, [Bigip::Stat::CLIENT_CONNECTIONS])

  receipt = east.collect_qkview("checkout-east.qkview")
  lab.open_qkview(receipt) do |archive|
    graph = archive.graph
    vs = graph.virtual_server("east", path)
    graph.pool_links(vs).each { |link| p [link.target, link.parent, link.parent_prop] }
    p graph.certificate_expiries(as_of: lab.now, within_days: 30)
  end

  plan = lab.plan_release("checkout-two-site-release.json")
  p lab.preview(plan)
  run = lab.run_release_in_process(plan)
  p [run.status, run.pending]
end
```

## Java

```java
try (var lab = FixtureRuntime.checkout()) {
    var east = lab.appliance("east");
    var path = ObjectPath.parse("/Common/checkout");
    show(east.virtualStats(path, List.of(Stat.CLIENT_CONNECTIONS)));

    var receipt = east.collectQkview(Path.of("checkout-east.qkview"));
    try (var archive = lab.openQkview(receipt)) {
        var graph = archive.graph();
        var vs = graph.virtualServer("east", path);
        graph.poolLinks(vs).forEach(link ->
            show(link.target(), link.parent(), link.parentProp()));
        show(graph.certificateExpiries(lab.now(), Duration.ofDays(30)));
    }

    var plan = lab.planRelease(Path.of("checkout-two-site-release.json"));
    show(lab.preview(plan));
    var run = lab.runReleaseInProcess(plan);
    show(run.status(), run.pending());
}
```

## Kotlin

```kotlin
FixtureRuntime.checkout().use { lab ->
    val east = lab.appliance("east")
    val path = ObjectPath.parse("/Common/checkout")
    println(east.virtualStats(path, listOf(Stat.CLIENT_CONNECTIONS)))

    val receipt = east.collectQkview("checkout-east.qkview")
    lab.openQkview(receipt).use { archive ->
        val graph = archive.graph()
        val vs = graph.virtualServer("east", path)
        graph.poolLinks(vs).forEach { println(Triple(it.target, it.parent, it.parentProp)) }
        println(graph.certificateExpiries(lab.now(), withinDays = 30u))
    }

    val plan = lab.planRelease("checkout-two-site-release.json")
    println(lab.preview(plan))
    val run = lab.runReleaseInProcess(plan)
    println(run.status to run.pending)
}
```

## Swift

```swift
func walkthrough(_ lab: FixtureRuntime) async throws {
    let east = try lab.appliance(authority: "east")
    let path = try ObjectPath.parse("/Common/checkout")
    print(try await east.virtualStats(path: path, fields: [.clientConnections]))

    let receipt = try await east.collectQkview(destination: "checkout-east.qkview")
    do {
        let archive = try lab.openQkview(receipt: receipt)
        let graph = try archive.graph()
        let vs = try graph.virtualServer(authority: "east", path: path)
        for link in try graph.poolLinks(virtual: vs) {
            print(link.target as Any, link.parent, link.parentProp)
        }
        print(try graph.certificateExpiries(asOf: lab.now(), withinDays: 30))
    }

    let plan = try lab.planRelease(path: "checkout-two-site-release.json")
    print(try lab.preview(plan: plan))
    let run = try await lab.runReleaseInProcess(plan: plan)
    print(run.status, run.pending)
}
```

## JavaScript and TypeScript

The JavaScript example uses the proposed Node-API package. TypeScript
uses the same implementation with generated declarations.

```javascript
import { FixtureRuntime, ObjectPath, Stat } from "@tcl-lsp/bigip";

const lab = await FixtureRuntime.checkout();
try {
  const east = lab.appliance("east");
  const path = ObjectPath.parse("/Common/checkout");
  console.log(await east.virtualStats(path, [Stat.ClientConnections]));

  const receipt = await east.collectQkview("checkout-east.qkview");
  const archive = lab.openQkview(receipt);
  try {
    const graph = archive.graph();
    const vs = graph.virtualServer("east", path);
    for (const { target, parent, parentProp } of graph.poolLinks(vs)) {
      console.log(target, parent, parentProp);
    }
    console.log(graph.certificateExpiries({ asOf: lab.now(), withinDays: 30 }));
  } finally {
    archive.close();
  }

  const plan = lab.planRelease("checkout-two-site-release.json");
  console.log(lab.preview(plan));
  const run = await lab.runReleaseInProcess(plan);
  console.log(run.status, run.pending);
} finally {
  lab.close();
}
```

The generated types let a TypeScript caller use the same flow with
checked inputs, return values and tagged outcomes.

```typescript
import {
  FixtureRuntime, ObjectPath, Stat,
  type PoolLink, type ReleaseRun, type VirtualStats,
} from "@tcl-lsp/bigip";

async function walkthrough(lab: FixtureRuntime): Promise<ReleaseRun> {
  const east = lab.appliance("east");
  const path = ObjectPath.parse("/Common/checkout");
  const stats: VirtualStats = await east.virtualStats(path, [Stat.ClientConnections]);
  console.log(stats);

  const receipt = await east.collectQkview("checkout-east.qkview");
  const archive = lab.openQkview(receipt);
  try {
    const graph = archive.graph();
    const vs = graph.virtualServer("east", path);
    const links: Iterable<PoolLink> = graph.poolLinks(vs);
    for (const link of links) {
      console.log(link.target, link.parent, link.parentProp);
    }
    console.log(graph.certificateExpiries({ asOf: lab.now(), withinDays: 30 }));
  } finally {
    archive.close();
  }

  const plan = lab.planRelease("checkout-two-site-release.json");
  console.log(lab.preview(plan));
  const run = await lab.runReleaseInProcess(plan);
  console.log(run.status, run.pending);
  return run;
}
```

## Browser Wasm and WIT components

The Wasm fixture host supplies captured stats, QKView bytes and replayed
telemetry. A caller may supply a browser file or download a fixture
over its own fetch interface. A component host supplies scoped input
capabilities. Both can parse, query, plan and exercise in-process
orchestration against fixtures. The live QKView collection shown
in native examples belongs to a qualified native driver.

```typescript
import init, { FixtureRuntime, ObjectPath, Stat } from "@tcl-lsp/bigip-wasm";

await init();
const lab = FixtureRuntime.checkout(statsBytes, qkviewBytes, telemetryBytes);
try {
  const east = lab.appliance("east");
  const path = ObjectPath.parse("/Common/checkout");
  console.log(east.virtualStats(path, [Stat.ClientConnections]));

  const receipt = east.collectFixtureQkview();
  const archive = lab.openQkview(receipt);
  try {
    const graph = archive.graph();
    for (const link of graph.poolLinks(graph.virtualServer("east", path))) {
      console.log(link.target, link.parent, link.parentProp);
    }
    console.log(graph.certificateExpiries({ asOf: lab.now(), withinDays: 30 }));
  } finally {
    archive.close();
  }

  const plan = lab.planRelease(releaseManifestBytes);
  console.log(lab.preview(plan));
  const run = lab.runReleaseInProcess(plan);
  console.log(run.status, run.pending);
} finally {
  lab.close();
}
```

A WIT component can expose the same operations through generated hosts.
The following is the host call sequence in language-neutral binding
notation. WIT resources hold the archive, graph, plan and run. Link
records carry a typed source property and optional typed target.

```text
lab = checkout-fixture(stats-bytes, qkview-bytes, telemetry-bytes)
east = lab.appliance("east")
path = parse-object-path("/Common/checkout")
show(east.virtual-stats(path, [client-connections]))
receipt = east.collect-fixture-qkview()
archive = lab.open-qkview(receipt)
graph = archive.graph()
virtual = graph.virtual-server("east", path)
for link in graph.pool-links(virtual):
    show(link.target, link.parent, link.parent-prop)
show(graph.certificate-expiries(lab.now(), 30))
plan = lab.plan-release(release-manifest-bytes)
show(lab.preview(plan))
run = lab.run-release-in-process(plan)
show(run.status, run.pending)
```

[Native binding contract](bigip-registry-architecture.md#native-binding-types) ·
[Worker and receipt contract](bigip-orchestration-execution.md#commands-checkpoints-and-receipts)
