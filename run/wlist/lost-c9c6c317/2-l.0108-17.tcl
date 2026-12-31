# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7, 0b08274bca; not by c9c6c3174b
catch {if 0 {su a} else $xd}
catch {puts "R1 $a"} e; #1
switch $c [list 0 {incr d} default {list 3}]
