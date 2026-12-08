# Return words with source escapes

The reporter's raw backslash result is reproduced in the bytecode VM. The rebased draft keeps source word provenance and calls the existing escaped-word emitter on a single aligned explicit return operand. The emitter can preserve Tcl byte forms that cannot be represented as Rust UTF-8, and it treats escape-produced substitution delimiters as data. The direct and wrapped return positions use the same codegen owner. Braced data, already lowered expressions, dynamic substitutions and generic option handling have controls. The standalone and WASM backends use their own emitters.

Pinned Tcl 8.4.20 through 9.1.0 agree on the provided fixture. The last row exercises a surrogate exposed as numeric Tcl character data, an expression returning 42 and an explicit return option with an octal-escaped value. Compare fresh bytecode VM stdout, stderr and exit under all five profiles. Both Rust patches apply in sequence off tree. Cargo has not run.
