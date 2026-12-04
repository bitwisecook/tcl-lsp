# 314 · Workspace crate ranks

## Survey

`rust/xtask/src/semantic_ownership/layering.rs` already scans the root
workspace and workspaces with tracked lockfiles using Cargo metadata. Its
registry-role rules and generated deny section came from item 265. Other
protected crates still use hand-maintained wrappers. The module-layer
gate also reads those wrappers for its dev-edge check.

The target rank order is in the [workspace overview](../../../../design/workspace/overview.md#the-gate).
The ledger must cover the actual packages, including the runtime and
excluded hosts. Item 288 changes the graph before the initial violations
are recorded.

## Work packages

1. Record each package's layer, rank and role. Keep the named sibling groups
   distinct. Include `tcl-source-store` and the formatter/loader test host.
2. Check direct normal, build and dev edges, missing rows, binary
   dependencies, generic-to-surface dependencies, the feature cone's
   domain dependencies, and features that are enabled only for tests.
   Preserve the existing registry-role and surface-cone checks. Check
   Salsa ownership with the source token rule in the design.
3. Record each current violation with its owning item. Reject new and stale
   rows so the list can only shrink. The deleted SpecTcl edge has no row.
4. Generate the representable deny rules with
   `cargo xtask crate-layer --write` and verify a repeat write is a no-op.
   Check the module-layer wrapper reader and keep dependency-kind and
   feature checks in xtask.
5. Verify the ledger on the integrated item 288 tree. Exercise an upward
   dev edge, an equal-rank edge, a missing crate row and a stale exception.
   Run the workspace gates and check host lockfiles.

## Verification

Pending at base `2e1941cd5480`. This handover precedes the gate changes.

## State on 3 December 2026

The rank and exception ledgers and gate implementation are in the shallow
`work` checkout. `module-layers` checks test dependency cycles directly.
The crate rank gate checks upward dev edges. The former `tcl-pkg` dev
dependency entry in the module ledger described a path to the lower-ranked
registry and has been removed.

The compiled gate passes with 336 crate rows, 297 generated deny entries
and 82 current exceptions, including 36 dependency exceptions. A second
`cargo xtask crate-layer --write` produced identical bytes. Using the CLI
on temporary ledger changes, the gate rejected a missing crate, an
equal-rank dependency, an unlisted upward dev edge and a stale exception.
The original ledgers were restored and the gate passed again.

The supply-chain audit passes. The batch exposed stale ownership and
contract-evidence paths, which were updated. The batch rerun and
integration comparisons are in progress. Items 289, 290, 293, 296 and 318 own exceptions in their areas.

## Verification on 4 December 2026

Workspace Clippy and all 50 xtask gates passed at `fe5044471947`.
The three integration suites were compared by failing test name against
`2e1941cd5480`. The four core, one database and two server failures
seen only at the verification revision have follow-ups 566–569 in the
[plan](../../plan.md).
