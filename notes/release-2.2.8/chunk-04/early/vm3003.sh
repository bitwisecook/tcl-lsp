cd /home/user/tcl-lsp; for r in 8.4 8.5 8.6 9.0 9.1; do T=$(ls -d tmp/tcl$r.*/unix/tclsh); for k in split-empty lrepeat string-repeat collect; do
( a=$($T tmp/c3003-$k.tcl 2>&1); b=$(timeout 50 tmp/tcl-new run --dialect tcl$r tmp/c3003-$k.tcl 2>&1); [ "$a" = "$b" ] && echo "ok $r $k" || { echo "DIFF $r $k"; diff <(echo "$a") <(echo "$b") | head -12; } ) & done; wait; done
