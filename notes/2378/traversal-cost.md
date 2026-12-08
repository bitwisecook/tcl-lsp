# BPF cycle traversal costs

`back_edge_source` in the BPF IR lowers a CFG using owned display names in its stack and colour table. For each visited block it resolves the name back to the same dense `BlockId` that the incoming successor edge already supplied. Pushing exit events and hashing names creates extra work on normal acyclic handlers too.

The existing compiler CFG exposes stable creation-order identifiers, typed successors and direct block access. Compare a typed search and the current path on the same resolved graphs before changing it. Use acyclic branch-heavy controls and early or late back edges, and confirm the reported source-order and fallback diagnostic spans remain identical. The existing helper also checks exception edges through the shared successor API. Preserve that contract while comparing node visits, allocations and CPU. No timing evidence has been collected yet.
