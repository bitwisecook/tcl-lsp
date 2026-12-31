# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
if 1 [concat [list array set h [list k $c]] ]
puts "R1 [string length $b]"; #1
