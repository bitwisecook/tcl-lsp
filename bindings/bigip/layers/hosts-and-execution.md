# Hosts and execution

[Stack manual](README.md) · [Language manuals](../README.md) · [Execution contract](../../../docs/design/f5/bigip-orchestration-execution.md)

The native Rust stack exposes the transport, REST protocol, managed readers,
configuration model, lifecycle, estate, application and profiler references.
The public surface depends on the host. Use the offline protocol when
portable clients need the same request and response shapes.

## Host capabilities

| Host | Current surface |
| --- | --- |
| Rust | Native APIs for every layer, with fixture-backed mutation orchestration. |
| `f5-query` | Native read commands, offline estate and application plans, saved trace replay, bytecode disassembly, and the `binding` JSON entry point. |
| Python | Versioned offline operations, typed archive and SCF graphs, and in-process fixture-based blue/green and canary execution. |
| Go, C, C++, Tcl, Ruby, Java, JavaScript and TypeScript | Clients for the versioned offline operations through the local `f5-query` process. Each manual describes result ownership and host diagnostics. |
| Browser WebAssembly | Versioned offline operations in memory through the generated module. The host provides files or captured data. |
| VS Code | Read-only profiler views and CLI integration for configured BIG-IP access. Source linking and edited-range indications refer to the captured revision. |
| CLI query and report | Analyse supplied configuration or report data using the shared model. Live collection and offline archive reading have distinct roles. |

The [wire protocol](../rendered/protocol/README.md) defines monitor policy,
estate preview, application plan, profile replay and disassembly. Native
device, graph and worker APIs use typed handles where available. Consult
the host's object references before copying an example intended for a
different binding.

## Run in process or provide a worker adapter

The supplied Rust router invokes in-process workers by authority. The
application chooses stage and gate decisions. The coordinator owns the
plan and checked transitions, while the worker owns the writer and scoped
appliance exchange. The host owns credentials, persistence configuration,
telemetry inputs and any external queue. The integration contract describes
how a caller can carry worker requests, persist checkpoints, and retain
attempt identity through retry and restart. Distributed queue and storage
implementations are caller extensions. A queue acknowledgement is separate
from an appliance readback or a verified stage.

An operator or host can read the error at the layer where the failure
originated and keep its meaning as it travels upward.

| Failure | Evidence to preserve |
| --- | --- |
| Transport or protocol | Origin, delivery, operation class and sanitised native diagnostic. |
| Managed object read | Writer, authority, device identity, qualified path, requested projection and coverage. |
| Checked write or compensation | Exact baseline, forward and inverse, attempt and transaction identity, outcome and readback. |
| Estate or application | Plan and stage revision, before/after weights, original failure, pending IDs and protected dependencies. |

[Native Rust and Python usage examples](../../../docs/design/f5/bigip-rust-python-examples.md) · [Binding design and proposed interfaces](../../../docs/design/f5/bigip-binding-operations.md)
