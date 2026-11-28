#!/bin/bash
SC=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04
cd /home/user/tcl-lsp
$SC/cycle.sh
python3 $SC/fiximports.py
python3 $SC/badtests.py >/dev/null
python3 $SC/disable.py
python3 $SC/disable_helpers.py
