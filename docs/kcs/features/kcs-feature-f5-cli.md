# KCS: feature — `f5` CLI overview

> **Audience:** User
> **Type:** Functionality

## Summary

`f5` is the native CLI for working with BIG-IP configurations: pull a
config from a device, analyse and lint it, transform it (rename, redact,
split, emit `tmsh`, convert to AS3), share it safely, and push edits back.

## Applies to

tcl-lsp CLI

## Question

I have a BIG-IP — what can I do with `f5`?

## Example

```sh
f5 stats bigip.conf
f5 explain virtual /Common/vs_app bigip.conf
f5 grep --cidr 10.0.0.0/8 bigip.conf
f5 validate bigip.conf --format sarif > findings.sarif
```

## How to use

The verbs group by what you are doing.

### Acquire

| Verb | Purpose |
| --- | --- |
| `f5 fetch` | Pull SCF/UCS from a live device via iControl REST or SSH. |
| `f5 extract` (alias `ucs2scf`) | Unpack a local UCS file to SCF text. |

```sh
# REST, credentials via env / XDG / prompt
F5_HOST=bigip01 F5_USER=admin f5 fetch --transport rest

# SSH with an explicit host and user
f5 fetch --transport ssh --host bigip01 --user admin

# Convert a UCS that was scp'd off a device
f5 extract device.ucs > device.scf
```

`fetch` defaults to caching under `$XDG_CACHE_HOME/f5/<host>/<UTC-timestamp>/`
with a `latest` symlink alongside.  `--output -` streams the SCF to stdout.
`--format ucs|both` keeps the UCS bytes too. With `--transport auto`, an
initial REST connection failure can fall back to SSH when no request
bytes were sent, including a connect-phase timeout. REST archive
creation is disabled pending qualification of acknowledgement and cleanup.
An incomplete UCS transfer is reported as a fetch error.

### Find an iControl REST endpoint

Use the Rust driver's route catalogue to find a route template and see
which appliance profiles advertised it. The entries distinguish advertised
methods from exercised methods and record the capture context.
[v21 endpoint inventory](https://github.com/bitwisecook/bigip-control-rs/blob/main/rust/tcl-bigip-rest/data/v21-routes.json)

### Preview a BIG-IP estate deployment

Run `f5-query estate-plan path/to/estate.json`. The output orders the
changes from backend pools and listeners to DNS publication and reports
objects blocked by incomplete observations or unverified ownership. The
command works offline. The estate library provides an encrypted local
journal for coordinator recovery on Unix.
Rust integrations can execute fixture-backed plans with
`estate::VirtualTransaction`. The journal tracks compensation and reports
objects still pending rollback.
[Virtual transaction and recovery](../../design/f5/bigip-estate-operations.md#apply-roll-forward-and-roll-back)

The managed Rust API also previews adding, removing or replacing a
virtual server's iRule attachments. It saves their original order in the
plan so a compensating replacement can restore it. Lookup of native operation
evidence uses the target build and management interface. An operation
observed on another build does not qualify a write.
[Managed mutation planning](../../design/f5/bigip-managed-adapter.md#planning-object-and-relationship-mutations)

Use `--archive WRITER=FORMAT:PATH` to supply historical state from an
SCF, UCS or recognised QKView configuration archive. Bind each file to its
writer in the manifest.
[Archive preview](../../design/f5/bigip-estate-operations.md#preview-from-read-only-archives)

[Estate plan example](../../design/f5/examples/checkout-estate.json) ·
[Journal requirements](../../design/f5/bigip-estate-operations.md#journal-operation-and-recovery)

### Preview an application rollout

Run `f5-query application-plan path/to/release.json` to preview a blue/green
or canary rollout. The output shows the traffic weights before and after
each stage and the estate dependencies. Pool members and virtual
destinations accept IPv4 and IPv6, with optional route domains, ports and
qualified folders. The command operates on the local manifest and needs
no appliance connection.
[Application rollout example](../../design/f5/bigip-application-rollouts.md#preview-an-offline-rollout)

The Rust estate API can check a plan against its bound workers before a
transaction starts. A check reports denied forward or inverse operations
before the coordinator makes changes.
[Estate worker routing](../../design/f5/bigip-estate-operations.md#route-workers-and-check-a-plan)

### Use the offline API from another language

The native bindings and process clients use the same versioned operation
contracts for estate previews, application plans, monitor policies, and
captured profiling data.
[Binding guides](../../../bindings/bigip/README.md)

### Read an object through tmsh

Use SSH to read a pool's monitor policy or a virtual server's destination
and ordered rule paths.

```bash
f5-query tmsh-read pool /Common/checkout --via ssh --host bigip.example.net --field monitor_policy
f5-query tmsh-read virtual /Common/checkout --via ssh --host bigip.example.net --field destination --field rule_paths
```

Use `--ssh-port` for a nonstandard management port. The response is a
read-only observation suitable for an estate preview. The CLI also exposes
a REST carrier. It needs a Bash utility POST, which the current transport
rejects before transmission.
[Managed adapter](../../design/f5/bigip-managed-adapter.md#tmsh-over-ssh-or-icontrol-rest) ·
[tmsh topic reference](https://clouddocs.f5.com/cli/tmsh-reference/latest/)

### Inspect an archive graph from Python

Install the `f5orchestrator` binding with maturin. Use `Graph.from_scf`
to inspect virtual destinations and linked pools. IP hosts are Python
`ipaddress` values. Use `Graph.from_archive` to open an SCF, UCS or recognised
QKView on disk. Use `pool.monitor_policy` to inspect the configured monitor
paths and quorum. `FixtureRollout` rehearses blue/green and staged canary
promotions in memory. A failed stage returns to the preceding allocation.
[Python usage](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/python/README.md)

### Observe iRule performance

Use `f5-query profile timing /Common/example --host bigip.example.net` to
read event counters. Use `profile replay --file` with a virtual, rule and
event to inspect a completed capture. The desktop VS Code command
**Open BIG-IP Profiler** displays these observations using `f5-query`
on PATH. Select an event occurrence in **Open trace** to step through
nested frame entries, exits and recorded opcodes in replay order. **Read connections** shows each BIG-IP leg with its directional
packet and byte counters. [Profiler usage](../../design/f5/bigip-irule-profiler-v1.md#use-the-read-only-profiler)

To see handler-line counts and branch shares, choose **Replay with
deployed bytecode** in the editor or pass `--bytecode` with `profile replay
--file`. Pair a saved capture with its matching deployed-handler bytecode
record. [Offline instruction attribution](../../design/f5/bigip-irule-profiler-v1.md#attribute-a-saved-trace-to-handler-bytecode)

Use **Open bytecode** to disassemble a captured handler without a trace.
Select an opcode in the listing to jump to the mapped Tcl command range.
Select Tcl text to highlight the corresponding opcodes, including ranges
tracked through edits. Edited or lost ranges are marked in the listing.
Open **Control-flow graph** on a replay for a Tcl-style listing with clickable
jump targets and percentages on the branch arrows.
The CLI equivalent is `f5-query profile disassemble HANDLER.jsonl`.
[Disassembly and source navigation](../../design/f5/bigip-irule-profiler-v1.md#disassemble-bytecode-and-navigate-to-source)

### Analyse

| Verb | Purpose |
| --- | --- |
| `f5 stats` (alias `summary`) | Counts per object kind, partition breakdown, top-references, orphan count. |
| `f5 graph` (alias `deps`) | Emit the reference graph as DOT / JSON / Mermaid (with `--seed PATH` for subgraphs). |
| `f5 explain {virtual\|pool\|auto} <name>` | Resolve the profile chain, iRule chain, persistence, SNAT, and pool members for one object. |
| `f5 diff old.scf new.scf` | Object-aware diff (ignores property ordering and iRule whitespace). Accepts SCF or `tmsh create` / `tmsh modify` scripts on either side. |
| `f5 grep` | Find every object related to a name, regex, or CIDR. |
| `f5 query` (alias `q`) | jq-flavoured DSL for filtering and projecting object properties; see [`kcs-feature-bigip-query.md`](kcs-feature-bigip-query.md). |
| `f5 cleanup` | Generate `tmsh delete` commands for objects no virtual server references. |
| `f5 validate` (alias `lint`) | Best-practice / structural checks (orphan monitors, empty pools, deprecated iRule commands, unknown events, …). |
| `f5 explain-flow` | Trace each flow in a PCAP through the config. |

```sh
f5 stats bigip.conf
f5 explain virtual /Common/vs_app bigip.conf
f5 diff before.conf after.conf --json
f5 graph bigip.conf --seed /Common/vs_app --format mermaid
f5 validate bigip.conf --format sarif > findings.sarif
```

`f5 validate` exits 0 on no findings or info-only, 1 on warning, 2 on
error.  Multi-file inputs are merged before rules run, so cross-file
references do not trigger false-positive orphan findings.

Configuration-aware iRule findings point to the source of the rule definition.
Text prints the start position. JSON and SARIF preserve the full UTF-16 range.
A later input supplies the definition when the same rule appears in multiple
files. Release-specific findings require a known TMOS version and agreeing
version headers across the inputs that declare one. For UCS archives, the
message identifies the range in the extracted SCF.

Every config-producing verb accepts a shared `--format scf|tmsh|tmsh-delta`
flag.  `scf` (default) emits bigip.conf-style output; `tmsh` re-renders the
same objects as a `tmsh create` / `tmsh modify` script in dependency order,
suitable for pasting into a BIG-IP shell; `tmsh-delta` emits only the changed
objects.  Add `--transaction` to wrap a tmsh script in a `cli transaction`.
Extractive verbs emit `tmsh create`; in-place rewriters (`rename`, `redact`,
`unredact`) emit `tmsh modify`.  Both forms are accepted as input by
`f5 diff`, so a round-trip is lossless for the fields modelled.

### Transform

| Verb | Purpose |
| --- | --- |
| `f5 rename` (alias `mv`) | Rename a full-path and update every reference (dry-run by default). |
| `f5 query` (alias `q`) | DSL-driven property edits and identity renames; readdressing, bulk field rewrites, and iRule reference edits all land here.  See [`kcs-feature-bigip-query.md`](kcs-feature-bigip-query.md). |
| `f5 redact` (alias `sanitize`) | Strip secrets and remap public IPs into a configurable CIDR pool. |
| `f5 unredact` (alias `unmap`) | Reverse a `redact` using its sidecar map file. |
| `f5 encrypt-secrets` (alias `encrypt`) | Encrypt clear-text secrets under the `f5mku` master key.  See [`kcs-feature-f5-secret-crypto.md`](kcs-feature-f5-secret-crypto.md). |
| `f5 decrypt-secrets` (alias `decrypt`) | Decrypt `$M$...` secrets with the `f5mku` master key.  See [`kcs-feature-f5-secret-crypto.md`](kcs-feature-f5-secret-crypto.md). |
| `f5 pcap-remap` (alias `pcapmap`) | Apply a redaction map to a PCAP capture. |
| `f5 split` | Write one `.conf` per partition under a directory (suitable for git). |
| `f5 merge` | Concatenate per-partition `.conf`s back into one SCF. |
| `f5 convert` | UCS↔SCF and SCF→AS3 declaration. |
| `f5 tmsh` (alias `scf2tmsh`) | Emit `tmsh create` / `--modify` commands in dependency order. |

```sh
f5 rename /Common/old_pool /Common/new_pool bigip.conf --in-place

# Redact + reversible map
f5 redact bigip.conf -o bigip.redacted --map-file shared.redact.toml
# … later, recover an IP from a support reply
echo "saw 10.0.0.42 fail" | f5 unredact shared.redact.toml -

# Apply the same map to a packet capture
f5 pcap-remap shared.redact.toml capture.pcap capture.redacted.pcap

# Recreate a config on a fresh device
f5 tmsh bigip.conf > recreate.tmsh
```

#### Redaction model

- **CIDR-preserving**: every public IPv4 literal joins its enclosing
  `/24` (configurable via `--source-cidr`); each unique source CIDR
  gets a same-prefix-length target CIDR out of `--target-cidr` (default
  RFC1918 + `fd00::/8`).  Two real IPs sharing a `/24` always land in
  the same redacted `/24`.
- **Reversible**: a sidecar TOML map (`<output>.redact.toml` by
  default) records every assignment.  `f5 unredact` walks it in reverse
  over any text — config, support email, log line.
- **Stable across runs**: passing the same `--map-file` to a later
  `f5 redact` reuses every prior assignment, so an IP a customer saw
  in week-1 keeps mapping to the same redacted address in week-2.
- **--shuffle**: per-CIDR Fisher-Yates permutation of host bits hides
  patterns; shuffle keys are recorded in the map so reverse direction
  is exact.

`f5 pcap-remap` applies the same map to a libpcap file: rewrites IPv4/
IPv6 src/dst, recomputes IP header + TCP/UDP/ICMP/ICMPv6 checksums,
and **parses** the F5 Ethernet trailer (everything past
`IP total_length` — what `tcpdump -i 0.0:nnnp` adds), rewriting peer-IP
fields at schema-known offsets.  Both legacy (TMOS 9.4–13.x) and DPT
(TMOS 14+) trailer formats are handled; the schema is ported from
Wireshark's `packet-f5ethtrailer.c`.  When a TLV's `(type, version)`
pair has no registered schema, behaviour is controlled by
`--on-unknown`: `error` (default) refuses to write the output, `preserve`
leaves the TLV unchanged, `sweep` falls back to byte-replacement of
known IPs within just that TLV's data section.  Operators can extend
the schema for fleet-specific layouts via `--schema OVERLAY.toml`
(repeatable); `--list-schemas` prints the active registry.  L4 payload
bytes are *not* touched.

### Round-trip

| Verb | Purpose |
| --- | --- |
| `f5 pull` | GET one object from a device and emit its SCF stanza (or `--json` for raw iControl payload). |
| `f5 push` | PUT (replace) or `--create` POST one object via iControl REST. |
| `f5 irule extract` | Write each rule body to its own `.tcl` file for editing. |
| `f5 irule trace EVENT` | Static event-flow trace from a starting event. |

The rest of the `irule` group covers `event-order`, `event-info`, `lint`,
`format`, `minify`, and `context`.  `registry-dump` emits the F5 command
registry and the event / profile / object graphs as JSON, and
`enrich-pcapng` / `enrich-wireshark` build capture aids from a config.

```sh
f5 pull pool /Common/p1 --host bigip01 --user admin > p1.scf
f5 pull pool /Common/p1 --host bigip01 --user admin --json > p1.json
# … edit p1.json …
f5 push pool p1.json --host bigip01 --user admin
```

### Credentials

Resolution order (highest priority first) for every verb that talks
to a device:

1. CLI flag (`--host`, `--user`, `--password`, `--port`, `--ssh-port`)
2. Environment (`F5_HOST`, `F5_USER`, `F5_PASSWORD`, `F5_PORT`, `F5_SSH_PORT`)
3. XDG hosts file: `$XDG_CONFIG_HOME/f5/hosts.toml` (default
   `~/.config/f5/hosts.toml`).  Use a host alias on the CLI to look up
   that entry:

   ```toml
   [hosts.lab]
   host = "10.0.0.5"
   user = "labadmin"
   password = "labpw"
   port = 8443
   ```

   `f5 fetch --host lab` resolves to the alias.
4. Interactive prompt on the terminal; pass `--no-prompt` to make missing
   credentials fail instead.

### Shell completion

`f5 completion bash|fish|zsh` emits a ready-to-install completion
script.  See [`kcs-feature-bigip-cleanup.md`](kcs-feature-bigip-cleanup.md)
for installation paths.
