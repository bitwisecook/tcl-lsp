#!/bin/bash
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo check -p tcl-compiler-it --test p06_pend --message-format=json > $S/p.json 2> $S/p.err
echo done $? >> $S/p.err
