# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
if {$c} [concat [list string length $c] {;} [list set w $c]] else {set w 1}
puts "R1 [string length $b]"; #1
