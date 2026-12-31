# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
proc go {c} {
if {[catch {set l "default {$xa}"
switch $c $l} m]} {set w $m}
catch {puts "R1 $b"} e; #1
}
go $c
