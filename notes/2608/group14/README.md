# #2608 / C7 — group 14

Owner: group 14 agent. Fresh debug `tcl` built from rust 79857da2 (+ #2584 lens-only change).

## Oracle (cases.tcl; tclsh 9.0.5 and 9.1.0 identical)

```
Same: 1 bad property "-zz": must be -size      ;# configurable class with its own configure
Sub: 1 bad property "-zz": must be -size       ;# configurable subclass of a configurable base, own configure
Plain: 1 bad property "-zz": must be -size     ;# plain oo::class subclass of a configurable base, own configure
Mixed: 0 mixin                                 ;# configure supplied by `mixin M`
Replaced: 0 own                                ;# `mixin N` replaces the support mixin; own configure runs
Cleared: 0 own                                 ;# `oo::define T { mixin -clear }`; own configure runs
```

`info object call` lists `::oo::configuresupport::configurable` (the support mixin the definer installs) ahead
of every class's own `configure`, including a plain subclass's. A mixin slot write can replace or remove it.

## Analyser today (`tcl diag --dialect tcl9.0 --code W127`, cases/*.tcl, 1-based)

exact: W127 at 7:14. same, sub, plain: none (RUNTIME_ERROR_NO_DIAG). mixed, replaced, cleared: none (correct).
The checker abstains whenever `ClassHierarchy::method_target(class, "configure")` finds any user method.

## Fix (branch claude/group14-2608, commit d423ef57 on rust a44291bb)

Owner: the property-option checker (`diagnostics/var_command/properties.rs`). It abstained whenever any
written `configure` was reachable. Now a written `configure` only stops the check when it could actually run
before the generated accessor: the method provider is off the class's MRO spine, or no configurable class on
the MRO (or the class itself) still has its `mixin` slot as created. `ClassDef` gains `mixin_slot: MixinSlot`
(`AsCreated` | `Written`), set by `apply_relation_member` for instance-side `mixin` writes (`mixin N`,
`mixin -clear`, `oo::define T mixin …`); stored in the workspace index (`StoredMixinSlot`, traced).

Red first (test-first build from a44291bb + tests only):
- unit `a_written_configure_behind_the_support_mixin_is_still_judged`: FAILED (red-unit.log)
- e2e `a_configure_the_support_mixin_shadows_still_draws_w127_2608`: FAILED, no W127 on line 5 (red-e2e.log)
- fresh settled LSP (`tcl_probe.py lsp diagnostics --require-fresh --settle`, 1-based LINE1:COL1 and 0-based
  LINE0:COL0 columns): same/sub/plain 0 diagnostics (red-probe.txt)

Green (fix build): unit 8/8, e2e 5/5; fresh settled LSP gives W127 at 6:27 and 7:14 (1-based) for
same/sub/plain, matching tclsh 9.0.5/9.1.0 `bad property "-zz"`; mixed/replaced/cleared stay at 0
(green-probe.txt). KCS: kcs-diagnostic-w127 gains an `oo::configurable` section (kcs-example.tcl checked on
tclsh 9.0.5/9.1.0).

Gate fixes during the run: clippy `struct_excessive_bools` (a 4th bool on ClassDef; no new `#[allow]` per
AGENTS.md) → `MixinSlot` enum; workspace-index serde reflection needed
`trace_simple_type::<StoredMixinSlot>()`. Full suites and gates rerunning on d423ef57.

Gates on the final tree (945259d5): `cargo test -p tcl-compiler` exit 0, `cargo test -p tcl-lsp-core` exit 0,
`cargo test -p tcl-lsp-server` exit 0, `make rust-check` exit 0 (first run failed only on
`docs/generated/registry-axes.md` stale: three pinned schema.rs lines shifted; regenerated with
`cargo xtask registry-axes`), `make prep-pr` exit 0 (smoke 14/14). Contract doc
docs/design/contracts/tcloo-implementation.md `Relation` row records `mixin_slot`.
PR #2838: https://github.com/bitwisecook/tcl-lsp/pull/2838

## 2026-12-09 12:20Z — merge-train review (10:15Z): MERGE; nit recorded as C201

The `mixin -append` nit reproduces on tclsh 9.0.5/9.1.0 (train/oracle.txt): `-append` keeps the configurable support
mixin, so W127 should still fire, but apply_relation_member marks the slot written (conservative FN). Recorded as
C201 rather than pushed to #2838, so its CI and exact-head Codex review stay valid.
