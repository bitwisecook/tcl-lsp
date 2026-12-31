# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
if {$c} {
if {[catch $s m]} {set w $m}
}
catch {puts "R2 $b"} e; #2
