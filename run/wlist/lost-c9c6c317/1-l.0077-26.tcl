# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
set s [list return $c]
if {$c} $s else {set w 1}
puts "R3 [string length $d]"; #3
