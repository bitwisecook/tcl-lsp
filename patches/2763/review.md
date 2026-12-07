# #2763 compiled lmap tail completion

The profile-independent reproduction must put lmap itself in compiled statement position. Placing lmap in a bracket substitution uses a runtime fallback that already collects values correctly. The direct script is:

    set opts {-nocase -nocase}
    lmap opt $opts {regexp $opt -- A a}

The fresh product also reproduces with this body inside eval or a precompiled proc. The pinned 8.6.18 and 9.0.4 C interpreters return 1 1 for the control; compiled TclVM returns {} {}. The issue's abbreviated-option witness requires Tcl 9.0.5. No upstream corpus row is staged here.

The CFG correctly retains the actual regexp call and a trailing typed CallerFrameOpaque widening barrier. The dynamic option leaves regexp variable-name roles unknown. The barrier preserves that analysis fact but has no runtime invocation. The common bytecode wrapper nevertheless emitted a START_CMD for the marker after the real call's POP. The inline lmap emitter checks the last emitted opcode, sees START_CMD, and supplies its empty-result default. In archived disassembly the ordinary generic-command cleanup leaves invokeStk1; pop; push1 ""; lmap_collect. The staged production change filters precisely CallerFrameOpaque at the statement boundary, using the same existing no-command flow for unseen call markers. The real call remains on the existing dispatcher and its POP becomes the tail the collecting code already knows how to retain. No opcode scan, arity rules, lowering, stack layout conventions, or analysis effect facts change. The same predicate protects the already-wrapped emitter's command index.

The test-first patch uses BytecodeCompileService's ordinary entry. It checks inline lmap body result, a generic procedure-tail control, dynamic break/continue, runtime regexp error, and both compiling callers. It extends an existing ordinary Barrier test to pin its START_CMD and invoke. Apply the test-first patch before fix-only and run the two VM tests by the 2763 name filter. Cargo tests were not run here. Patch applicability and off-tree rustfmt checks passed.
