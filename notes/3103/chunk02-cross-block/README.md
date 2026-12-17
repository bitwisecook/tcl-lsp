# Test calls across CFG blocks

This extra control has an always-entered branch around the first test.
Five pinned Tcl shells print the value bound by that test. The fresh
CLI at #3113 head 5b9745b6d9 emits W210 for the read in the later test
on all five profiles. The steward reproduced the older warning at 4:1 on
pre-#3066 ec039233 and at 4:27 on 899dcbed. Whiteboard Q02.9 keeps the
same-basic-block regression in #3103 and defers cross-block transfer to
[post-RC issue #3118](https://github.com/bitwisecook/tcl-lsp/issues/3118).
