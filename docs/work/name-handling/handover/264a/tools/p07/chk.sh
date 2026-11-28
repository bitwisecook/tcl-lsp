#!/bin/bash
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p07
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo check -p tcl-compiler-it --test p07_draft --message-format=json > $S/c.json 2> $S/c.err
echo done $? >> $S/c.err
