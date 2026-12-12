# BIG-IP management stack

[Language manuals](../README.md) · [Runnable SDK examples](../examples/README.md) · [Rust API](../rendered/rust.md) · [Offline protocol](../rendered/protocol/README.md)

Start at the highest layer whose output matches the task. Use application
rollout for a staged traffic change, estate for a dependency-ordered plan
across configuration authorities, and the managed appliance for one
writer's objects, commands and stats. Use the REST protocol or transport
directly when diagnosing a wire exchange or implementing an adapter.

```mermaid
flowchart TD
    Hosts["CLI · Python · other bindings · editor"]
    App["Application release · gates · stage recovery"]
    Traffic["Traffic allocation · listener and target weights"]
    Estate["Estate planning · virtual transaction · journal"]
    Lifecycle["Object lifecycle · checked change · inverse"]
    Managed["Managed adapter · identity · observations · commands · stats"]
    Rest["iControl REST · operation decoding and classification"]
    Transport["Origin-bound HTTPS · credentials · delivery"]
    Tmsh["tmsh read carrier · SSH · REST fixture"]
    Archive["SCF · UCS · QKView read driver"]
    Model["Typed BIG-IP model · graph · registry"]
    Profile["Timing · connection stats · captured trace and bytecode"]
    Hosts --> App --> Traffic --> Estate --> Lifecycle --> Managed --> Rest --> Transport
    Managed --> Tmsh
    Managed --> Archive
    Managed --> Model
    Archive --> Model
    Tmsh -. REST carrier .-> Rest
    Hosts --> Profile
    Profile --> Managed
    Profile --> Model
```

| Layer or integration | Entry points and what the guide covers |
| --- | --- |
| [Transport](transport.md) | Management origins, TLS, credentials, deadlines, delivery and recorded transports |
| [iControl REST protocol](rest-protocol.md) | Native requests, response classification, collections, transactions, range transfers and the [endpoint index](../icontrolrest/README.md) |
| [Managed appliance and drivers](managed-appliance.md) | REST and [tmsh](../tmsh/README.md) reads, normalised properties, connections, typed stats and job ownership |
| [Model, graph and archives](model-and-archives.md) | Registry, typed values, source references, snapshot coverage and consumption by query/report |
| [Object lifecycle](object-lifecycle.md) | Observations, forward and inverse mutations, checked attachment edits, fencing and recovery |
| [Estate orchestration](estate.md) | Authorities, plan validation, preflight, journalling, worker routing, compensation and retirement |
| [Traffic and application releases](application.md) | Blue/green and canary stages, baseline checks, decisions, telemetry and fixture rollback |
| [Profiling and diagnostics](profiling.md) | Timing, replay, line and branch attribution, disassembly, connection and packet evidence |
| [Hosts and execution](hosts-and-execution.md) | CLI, language coverage, editor workflows, worker and persistence boundaries |

## Which execution paths are available?

| Task | Current path |
| --- | --- |
| Inspect an authorised device | Native REST reads and qualified tmsh reads over SSH. Capability depends on endpoint, appliance build, role and partition. |
| Inspect a saved snapshot | SCF, UCS and supported QKView layouts. Coverage and provenance travel with observations. |
| Preview multi-device changes | Native Rust, the CLI or the versioned offline binding API. |
| Rehearse a release and rollback | In-process Rust coordinator using fixture workers, or Python's `FixtureRollout`. |
| Read or replay profiling data | Native timing and connection reads, plus offline log replay and bytecode import. |
| Apply mutations to a live estate | Live writes are disabled. The lab register records the remaining device and role qualification work. |

A single operation may cross several layers. For example, a release selects
the ingress and targets, estate validates the dependencies, lifecycle
defines the inverse, and the managed layer supplies qualified observations.
The lower layers retain diagnostics that explain why a higher-level step
was blocked. [Evidence register](../../../docs/design/f5/bigip-lab-evidence-register.md)
