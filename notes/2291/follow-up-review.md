# Review of bytecode return escapes

Luna reviewed the two return emitter paths. The proposed branch reaches the existing bytecode escaped-word helper through the source-aligned one-text template. The helper handles surrogate byte forms and keeps escape-produced Tcl metacharacters as data. Braced, dynamic, generated and rejected source shapes retain their existing paths.

Check the existing word shape before searching for a backslash. A bare unescaped word is already classified as a literal by semantic word construction. Avoid scanning a known plain return value a second time. For either return path, preserve alignment with the compatibility value so transformed data cannot be decoded again. Compare the actual TclVM CLI with the five frozen interpreter outputs after the product rebuild. The prepared integration test exercises the compiler and real VM in-process. A fresh CLI check also proves driver wiring.

The updated test-first patch imports the IR word types locally so the unit regression compiles before the implementation import exists. Both refreshed patches apply in sequence.
