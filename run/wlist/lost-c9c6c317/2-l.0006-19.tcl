# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
eval {
catch [list switch $c [list 5 {set a $c} 6 {return -level 0 $c}]]
}
catch {puts "R1 $a"} e; #1
