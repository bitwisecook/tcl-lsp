# Tcl 9.1; the read marked #n fails in tclsh; warned by 7, v2.2.7, 0b08274bca; not by c9c6c3174b
catch {if 0 $xd else {set a $c}}
catch {puts "R1 $d"} e; #1
switch $c [list default {list 3}]
