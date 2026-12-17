Independent review found a mismatch between declaration keys and Tcl's command-resolution candidates for an empty-name command in namespace `::n`. Tcl resolves `::n::` as written. All five pinned Tcl shells pass the fixture, using an implementation supplied by the native harness outside the analysed document.

The compiler regression `29b26197` fails on the successful read. `6f0b9bf7` uses the shared `qualify` command-key canonicalisation when storing declarations, so the trailing namespace separator agrees with lookup. Both commits are retained as replayable patches here.
