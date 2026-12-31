# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
foreach j {1 2} {
foreach i {} [linsert [concat [list lappend a $c] {;} [list incr z]] end]
}
catch {puts "R1 $d"} e; #1
