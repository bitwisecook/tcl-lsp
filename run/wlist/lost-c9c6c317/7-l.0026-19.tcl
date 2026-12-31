# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
time [concat [list set b $c] ] 2
catch {puts "R2 $a"} e; #2
