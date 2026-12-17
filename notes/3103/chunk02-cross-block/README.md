# Test calls across CFG blocks

This extra control has an always-entered branch around the first test.
Five pinned Tcl shells print the value bound by that test. The fresh
CLI at #3113 head 5b9745b6d9 emits W210 for the read in the later test
on all five profiles. Chunk 02 asked the steward to decide the RC scope
in whiteboard Q02.9.
