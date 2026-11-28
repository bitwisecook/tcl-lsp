#!/bin/bash
# usage: cycle.sh  -> runs cargo check into err.txt
cd /home/user/tcl-lsp
SC=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04
CARGO_INCREMENTAL=0 timeout 1700 cargo check -p tcl-compiler-it --test it_5 --message-format short > $SC/err.txt 2>&1
grep -c "error\[" $SC/err.txt
