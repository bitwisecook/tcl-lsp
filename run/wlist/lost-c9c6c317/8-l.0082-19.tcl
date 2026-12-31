# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
lmap i {1 2} [list time [list unset -nocomplain a]]
puts "R2 [string length $a]"; #2
