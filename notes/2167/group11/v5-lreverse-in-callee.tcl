proc add {b c} {set t [lreverse [list $b]]; return [expr {$b + $c}]}
add 2 4
