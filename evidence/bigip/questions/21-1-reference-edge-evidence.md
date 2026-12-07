# Which remaining BIG-IP reference kinds and property sections can the 21.1 evidence confirm?

- **Status:** open
- **Asked by:** [name-handling plan](../../../docs/work/name-handling/plan.md#big-ip-and-irules-questions), item 119, following Q2 and Q4.
- **Waiting on it:** The historical rows in `rust/tcl-bigip-schema/src/bigip/references.rs`, `cargo xtask gen-bigip-reference-edges --check`, and the public schema, graph and document-link readers.
- **Releases wanted:** BIG-IP 21.1 only. Identify the exact build and relevant module set for every measured case.

## Why it is asked

The existing projection derives 247 rows. The other 421 rows still come
from the historical table. All 668 public rows retain their original order
and target order. Some remaining rows lack a clear descriptor path or
register a pseudo-target such as monitor `none`, whose lookup behaviour can
differ from that of a named object. The historical table is the compatibility
baseline while the relationship is investigated.

## What is needed

- For an ambiguous row, record its module, object kind, property spelling,
  complete section path, accepted target kind or kinds, and any explicit
  sentinel or alias handling. Include positive controls and a wrong-kind or
  wrong-section control where acceptance alone leaves the target ambiguous.
- Identify which facts are present in the capture, which need independent
  verification, and which remain historical compatibility facts. One
  configured instance establishes the observed use, with other accepted kinds
  and historical release coverage still open unless independently evidenced.

## Procedure

Start with the authored descriptors and the owner's private 21.1 material.
Where the capture leaves an ambiguity, use the approved lab workflow and a
minimal TMSH verify-only case. Report rows in a compact status table with
links to the observations. Give priority to monitor `none` and the LTM pool
monitor descriptors whose section selection is ambiguous. Leave changes to
the reference generator and public table to the consuming item 119 work.
[BIG-IP lab workflow](../README.md#answering-a-question)

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

The measured facts supply the descriptor evidence for the next cohorts.
The consuming changes still need the generated-edge check, ordered
comparison of all 668 historical public rows, and public reference tests.

## Still open

The unresolved historical rows that can be attributed to 21.1 and the
compatibility or unmeasured rows that need a separate disposition.
