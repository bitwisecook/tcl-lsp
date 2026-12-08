# #2413 — `sharedvar` writes deleted as unused or dead stores

Owner: group 15 agent (session claude/determined-dijkstra-altm52).

## Reproduction (baseline rust 79857da2)

Binary: `target/debug/tcl`, built from rust 79857da2 at 2026-12-08T21:08:38Z (`cargo build -p tcl-cli -p tcl-lsp-server`
with `scripts/dev/agent-build-env.sh` sourced). The probe reports it fresh.

```
python3 .claude/skills/tcl-probe/tcl_probe.py diag exact.irul reversed.irul third.irul control.irul \
    --require-fresh --show-suppressed --dialect f5-irules
```

Positions are 1-based (CLI) / 0-based (LSP). Full output: [before-diag.txt](before-diag.txt).

| file | W211 (line1:col1) | W220 (line1:col1) |
|---|---|---|
| [exact.irul](exact.irul) (issue program) | 3:9 `set mode 1` | 8:9 `set mode 2` |
| [reversed.irul](reversed.irul) | 8:9 | 4:9 |
| [third.irul](third.irul) (HTTP_REQUEST also reads `mode`) | 3:9 | 8:9 |

```
target/debug/tcl opt --profile full --dialect f5-irules {exact,reversed,third}.irul
```

Every variant removes both `set mode …` writes, reporting `O126 Remove unused variable assignment` and
`O109 Eliminate dead store` ([before-opt.txt](before-opt.txt)).

[control.irul](control.irul) is the same program without `sharedvar`. It reports W211 2:9,
W210 5:8 and W220 6:9. Those are about ordinary event locals across handlers. They are not part of this issue and are
recorded separately below.

## Cause

`sharedvar`'s spec (`rust/tcl-registry/src/commands/irules/sharedvar.rs`) declares the
`scope-alias:connection` plan (`value_transfer::scope_alias::SHAREDVAR`, `AliasFrame::Connection`) but carries no
traits. Every liveness consumer recognises a binder through `var_scoping::is_scope_alias_call`, which reads
`Traits::CREATES_SCOPE_ALIAS` (or a subcommand's `creates_scope_alias`):

- `optimiser::elimination::scan_scope_aliases` → O126/O109 (`store_is_seen_elsewhere`), the optimiser manager and
  shimmer thunking;
- the analyser's `scope_aliases` set → W211 and W220 (`analyser/diagnostics/dataflow.rs`).

`global`, `variable`, `upvar`, `namespace upvar` and `my variable` carry that fact and keep their writes. `sharedvar`
is the one binder whose plan and trait disagree.

## Interpreter check

No TMM runtime is available here, and the question-answers branch has no behavioural `sharedvar` measurement
(only its presence in `info commands`, `evidence/tcl/bigip-bq-identity-tmm.md`). The fix rests on the registry's
existing declaration: `sharedvar` links a local to the cell the connection's two sides share, which code outside the
module reads.

## Separate finding: cross-event reads in a branch condition are missed

[control.irul](control.irul) has no `sharedvar`. `$mode` written in CLIENT_ACCEPTED is read in SERVER_CONNECTED only
inside `if {$mode == 1}`. The fresh baseline reports W211 2:9, W210 5:8 and W220 6:9, and
`tcl opt --profile full --dialect f5-irules` deletes `set mode 1` (O126) and `set mode 2` (O109).

[control-stmt.irul](control-stmt.irul) reads `$mode` in a `log` statement instead. It reports no W211/W210/W220
(only IRULE5001), and `tcl opt` keeps both writes.

`connection_scope::build_connection_scope` documents that it omits branch-condition reads ("rarely load-bearing").
Here it decides the result: a value one event writes and the next tests in an `if` is deleted. The event registry has
no `variable_scope_note` for CLIENT_ACCEPTED → SERVER_CONNECTED. This is recorded as a new finding because it does
not involve `sharedvar`. The `sharedvar` fix keeps #2413's writes whether or not this is fixed, because the alias
set protects the cell.
