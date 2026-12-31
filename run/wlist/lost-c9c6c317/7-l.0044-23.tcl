# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
lmap i {1 2} [concat [concat [list lassign {1 2} a a] ] ]
puts "R4 [string length $d]"; #4
