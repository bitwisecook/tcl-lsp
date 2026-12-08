# Return escape validation

The product branch started on rust 210dfb2a6. Before editing the compiler, freshly built TclVM differed from pinned C Tcl on each of the four runtime fixtures under all five releases. Fresh CLI disassembly showed the raw octal source stored in the top-level and procedure literal tables on Tcl 8.6 and 9.0.

The compiler regression failed on the raw spelling and expected A. The staged product test originally lost its closing Rust brace because a patch hunk count was short. After correcting the fixture, the focused VM assertion failed on raw octal, hex, inserted delimiters, newline and escaped surrogate. All five pinned C Tcl interpreters independently return the expected test stdout. Both working edits were disjoint from the merged package changes so the branch fast-forwarded to rust 755641f7c before applying the emitter fix.

The compiler consumes the aligned source-backed single text part at both bytecode return paths. It uses the existing bytecode escape emitter and leaves the word metadata intact. Generic WASM evaluates the original command and the typed WASM/native selectors decline unsupported escape forms. BPF requires its own typed verdict and does not use this return word. Optimised bytecode with generated braced replacements retains its literal backslash. Fresh candidate replays and complete tests are underway.
