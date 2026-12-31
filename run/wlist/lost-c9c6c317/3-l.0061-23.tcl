# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
foreach j {1 2} {
if {[catch {switch -- $c 0 $xa 1 $xd} m]} {set w $m}
}
puts "R3 [string length $b]"; #3
