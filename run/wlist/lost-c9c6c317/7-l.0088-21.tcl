# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
dict for {i j} {1 2 3 4} [linsert [list upvar 0 w b] end]
puts "R3 [string length $d]"; #3
