# Return emission revisits control-flow blocks

The shared bytecode emitter's procedure return path currently calls `cfg.blocks.values().any(...Branch...)` for every emitted return. It only consumes the result for the final return with a command boundary marker. Some calls stop at the first branch. A branch-free CFG exhausts the block map, and a graph with a late iteration-order branch does more work than the result needs. The matched branch name also uses a forward slice search to identify its dead-code skip target. These searches already exist independently of escaped word emission.

Quantify the cost on compiled procedures with many conditional arms and catch/script boundaries. If it matters, move the branch check inside its consumer condition and derive any repeated join lookup once from existing block layout. Assert byte-for-byte disassembly parity and preserve the body/inline and tail-return cases. No timing attribution yet.
