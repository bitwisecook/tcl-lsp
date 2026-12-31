# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
catch [list switch -exact $c [list 0 - 1 {return -level 0 $c}]]
puts "R3 [string length $d]"; #3
