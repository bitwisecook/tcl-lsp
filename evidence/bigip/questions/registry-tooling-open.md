# Registry tooling: row-level pack notices and ownership of the SourceStructure change

- **Status:** answered (owner decisions 2026-11-28)
- **Asked by:** `docs/work/name-handling/handover/irules-registry-tooling.md:94`
- **Waiting on it:** registry tooling
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Not a device question; listed so the backlog is complete.

## What is needed

Two owner decisions.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | n/a | n/a | Owner: (1) the loader issues a row subject for row-level pack notices (a row subject kind in `rust/tcl-lsp-core/src/code_actions/spec_notice.rs`, carried through `HookDecl`, `DormantHook` and `PackNotice`); (2) the two-levels-down `SourceStructure` change belongs to the LSP features area. | this file |

## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Implementation by those areas.
