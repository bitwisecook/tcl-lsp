# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
foreach q {1 2} [linsert [list eval [list incr a]] end]
catch {puts "R1 $d"} e; #1
