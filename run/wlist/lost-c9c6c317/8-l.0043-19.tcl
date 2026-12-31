# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
catch [list switch $c [list 0 {list 3} 1 [list pl $c] default [list append d x]]]
catch {puts "R2 $d"} e; #2
