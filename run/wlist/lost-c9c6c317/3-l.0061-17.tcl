# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
proc go {c} {
if {[catch {switch -glob -- $c * $xa} m]} {set w $m}
puts "R1 [string length $d]"; #1
}
go $c
