# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
proc su {n args} {upvar 1 $n v; set v 1}
set c [lindex $argv 0]
eval {
if {$c} [concat [concat [list su b $c] ] ]
}
puts "R1 [string length $a]"; #1
