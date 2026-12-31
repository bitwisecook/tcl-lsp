# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
catch [list switch -- $c [list 5 {lappend b 1} 6 [list incr a]]]
puts "R2 [string length $a]"; #2
