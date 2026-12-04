# 316 · Shared diagnostics fixtures

## Survey

At `e3bdc0ba`, `tcl-lsp-core` exposes policy truth-table rows and
check-payload family examples under two Cargo features. The core test
host uses the truth table. The CLI, MCP and server test hosts use both
features. Their tests compare actual reports and transport data, with
an additional server test for the LSP code-action round trip. The truth
table implementation currently builds policy and reports from inside
the policy module. The transport fixtures build compiler-check evidence
for consumption through public diagnostic payload projections.

## Work packages

1. Move shared rows and transport examples to the dev-only
   `tcl-ide-diagnostics-fixtures` crate. Drive the rows through the
   real policy and reporting APIs. Keep any private policy construction
   behind production boundaries and use public producers or evidence
   constructors for payloads.
2. Replace feature toggles in the CLI, MCP, server and core integration
   manifests with dev dependencies on the fixture crate. Keep each
   host's own transport assertions and the server action round trip.
3. Remove both legacy feature names and regenerate the rank and lockfile
   artifacts. Inspect Cargo feature activation and record a build and
   test sequence that uses one diagnostics feature variant for item 259.
4. Run the policy and wire suites and compare behavior by test name.
   Check workspace clippy and xtask gates with item 289.

## State on 3 December 2026

The local integration branch moves the shared truth table and payload
constructors to `tcl-ide-diagnostics-fixtures`. Cargo metadata shows five
consumers, all dev dependencies, and neither legacy flag. The fixture
uses `tcl-ide-diagnostics` for wire payloads and the remaining core for
policy and reporting. Compilation and the feature-variant measurement
remain pending.

## State on 4 December 2026

The CLI, MCP and server tests share `tcl-ide-diagnostics-fixtures`. The
fixtures use the public diagnostics policy output and the test host
supplies standalone analysis. Locked Cargo metadata resolves an empty
feature list for diagnostics. The five consumers of the fixture crate
depend on it only through their dev dependencies. The native integration
run and CLI/MCP build each compiled diagnostics once under the same feature
set. Their transitive compilation units differ. [Item 259 measurement](../../../build-test-cost/current-state.md#diagnostics-fixtures-item-316)

The exact LSP integration comparison at `1a63110b` finished and the
server adds no failing name against `fe504447`. Both public server policy
integration tests passed. The migrated public
diagnostics-default fixture exposes the W155 catalogue mismatch
tracked in item 578. The full CLI and MCP golden comparison is in the item 289 handover.
[Full comparison](../289/README.md#completed-native-integration-comparison-on-4-december-2026)

A combined test-profile build selected the CLI, MCP and server fixtures at
`1a63110b`. Cargo built one `tcl-ide-diagnostics` unit with an empty
feature list. The ensuing `cargo build --profile test` reused the same
artifact as fresh. The CLI rewrite policy test passed. The CLI diagnostics
truth table reports missing W242 at the three explicit opt-ins tracked in
item 578. [Build and test receipt](https://github.com/bitwisecook/tcl-lsp/actions/runs/47296083130/job/144915862636)

## Completed host comparison on 4 December 2026

The same seven CLI, MCP and server fixture tests ran at `fe504447` and
`1a63110b`. Four passed and three failed on each revision. Both captures
report the same W242 omissions in the CLI and MCP, and the same S100,
O101 and W100 action-offer mismatches in the server unit test. Both
public LSP policy integration tests passed at `1a63110b`.

The combined selection includes the MCP binary, the CLI integration
harness and the server unit harness. At `1a63110b` it produces one
`tcl-ide-diagnostics` compiler artifact with an empty feature list. The
subsequent optimized `cargo build --profile test` reports the same
artifact as fresh. The separately measured LSP-only and CLI/MCP-only
selections still resolve different transitive dependency units.
[Base and candidate test receipts](https://github.com/bitwisecook/tcl-lsp/actions/runs/47301248726)
