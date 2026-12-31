# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
foreach j {1 2} {
catch {while 0 [list set d 1]}
}
catch {puts "R1 $d"} e; #1
set r [switch -exact -- $c [list 0 [list eval [list append w $c]] 1 [list lappend d $c] default {set a $c}]]
