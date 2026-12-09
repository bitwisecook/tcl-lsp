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

## Fix — PR https://github.com/bitwisecook/tcl-lsp/pull/2816 (commit c66aee4990 on rust 0f9271d8)

`sharedvar` gains `traits: Traits::CREATES_SCOPE_ALIAS`; its `("sharedvar", LINK)` row leaves `LEFT_POSSIBLY_UNSET`
(the trait is already a variable-write class). New registry contract
`a_declaration_that_links_a_local_declares_the_alias` (every plan with an `alias_frame` declares the alias) and CLI
regression `sharedvar_writes_survive_diag_and_opt`; `docs/design/compiler/value-transfers.md` states the rule.

Red (fix stashed): `cargo test -p tcl-cli --test value_transfers_cli sharedvar_writes_survive_diag_and_opt` →
FAILED at `value_transfers_cli.rs:2222`; `cargo test -p tcl-registry --test value_transfers
a_declaration_that_links_a_local_declares_the_alias` → FAILED at `value_transfers.rs:1944` ("sharedvar links its locals
into Connection but does not declare the alias"). Green: both pass.

After (fresh binary): [after-diag.txt](after-diag.txt) — no W211/W220 on exact/reversed/third (control unchanged);
[after-opt.txt](after-opt.txt) — `tcl opt` leaves all three unchanged; [after-lsp.txt](after-lsp.txt) — settled LSP: 0
diagnostics on exact/reversed, IRULE4003 + IRULE5001 hints only on third.

Suites (one command at a time, `scripts/dev/agent-build-env.sh`): `cargo test -p tcl-registry` 1470 passed / 0 failed;
`cargo test -p tcl-cli` 349 / 0; `cargo test -p tcl-compiler` 10522 / 0. `make rust-check` exit 0. `make prep-pr` exit 0,
tree unchanged. (A first run of the compiler suite died with `ld terminated with signal 7` when the session disk filled;
re-run after freeing space.)

## Base merge 7ec0e61ce3 (rust c15ee09e0a, includes #2821 serde fix)

`git merge origin/rust` (no conflicts), `cargo fmt --all --check` clean, `cargo check -p tcl-registry -p tcl-cli --all-targets` exit 0; pushed so the required cargo-deny re-runs.

User instruction (2026-12-09 ~10:04Z): when all group 15 PRs are ready, pause; do not merge and do not enable auto-merge. auto_merge is null on #2816, #2826, #2840, #2848.

Ready 2026-12-09T12:22Z: #2816 head 7ec0e61ce3 — 49/49 checks green (all eight required), mergeable_state clean, Codex no findings, no unresolved threads, auto_merge null. Awaiting user to merge.

## Merged

#2816 merged by bitwisecook at 2026-12-09T12:22:31Z (merge commit 950b006eba). `git merge-base --is-ancestor c66aee4990 origin/rust` and `... 7ec0e61ce3 origin/rust` both true; #2413 closed (completed) at 12:22:32Z. Verified complete.
