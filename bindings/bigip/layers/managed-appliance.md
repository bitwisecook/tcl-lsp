# Managed appliance and drivers

[Stack manual](README.md) · [tmsh reference](../tmsh/README.md) · [Managed API](../rendered/rust-api/tcl_bigip_rest/managed/index.md) · [Appliance API](../rendered/rust-api/tcl_bigip_rest/appliance/index.md)

Read one configuration authority through its designated writer. The managed
layer translates native names and result shapes into a common observation,
connection table or typed snapshot. Estate uses these results to compare
planned and observed state.

## Driver capabilities

| Driver | Usage | Coverage |
| --- | --- | --- |
| iControl REST | `Appliance::connect(Api::new(transport))` | Device-stamped iRule source and ordered attachments, log and profiling reads, connection stats, and qualified estate projections for rule source and virtual attachments. |
| tmsh | `TmshDriver::new(writer, carrier)` | Read a qualified rule, virtual or pool over the CLI's SSH carrier. The REST carrier is available to scripted tests. The decoder needs exactly one stanza matching the requested kind and path. |
| Archive | `ArchiveDriver::open(path, format, passphrase)` | Read captured projections, inventory and provenance. Archive observations are historical. |
| Fixture | A scripted transport or typed read driver | Replay exact responses and exercise error, recovery and change planning paths offline. |

`ReadDriver::observe` takes the writer, object identity and requested
projection. `ReadError` retains REST classification and delivery where they
exist. Use `Plan::inspect` when a caller needs individual read failures.
Missing fields, unsupported kinds and unqualified absence can yield an
unknown observation. These are blockers when the plan needs live evidence.

## Names and structured reads

The managed names `source` and `rule_paths` map to REST's `apiAnonymous`
and `rules`. Attachment order is preserved. An omitted declared rule list
is interpreted as empty when the operation decoder accepts the projected
read. Keep managed names consistent when switching between read drivers.

A pool's monitor expression becomes a tagged `MonitorPolicy`: inherited,
disabled, all-of, or at-least a threshold. Keep the threshold and specific
monitor paths rather than reducing an expression to a Boolean.
[Monitor policy example](../rendered/protocol/monitor-policy.md)

`ConnectionDriver` returns a `ConnectionTable` for a listener port.
Each row distinguishes client, listener, possible appliance address and
origin, and keeps receive/send counters on the proper leg. Absent endpoints
or counters remain optional. These fields describe connection state, and
latency analysis needs separately timed observations.
[Connection model](../rendered/rust-api/tcl_bigip_rest/managed/struct.Connection.md)

## Read an object or stats

On a configured authorised device, use SSH for tmsh projections and native
iControl REST for connection stats. See the CLI reference for credential
resolution and flags.

```sh
f5-query tmsh-read virtual /Common/checkout --via ssh --host bigip.example.net \
  --field destination --field rule_paths
f5-query profile connections 443 --host bigip.example.net
```

The REST tmsh carrier uses the Bash utility POST. The native transport
rejects that POST before sending it, even if the credential would otherwise
have permission. The typed carrier and decoder can be exercised with fixtures.

## Commands, artefacts and qualification

The appliance layer owns job intent, deadlines, readback and artefact
receipts. UCS collection has a range-download path and a cleanup status.
Native collection and deletion need operation-specific evidence and stay
guarded. Opening an existing SCF, UCS or QKView is a separate read-only
operation. Live PCAP collection and managed profiler start/stop have their
own device qualification boundaries. A credential, successful inventory
read or saved snapshot supplies no permission to create or update objects.

Callers that propose mutations use [checked lifecycle operations](object-lifecycle.md).
[Driver design](../../../docs/design/f5/bigip-managed-adapter.md) · [Artefact operations](../../../docs/design/f5/bigip-rest-workspace-sync.md#collect-scf-ucs-qkview-and-packet-captures)
