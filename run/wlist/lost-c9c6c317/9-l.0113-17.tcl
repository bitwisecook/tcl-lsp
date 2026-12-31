# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
lmap i {} [list set d 1]
puts "R1 [string length $d]"; #1
