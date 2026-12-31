# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
foreach x_ {a b d} {set x$x_ [list set $x_ 5]}
proc go {c} {
global xa xb xd
lmap i {1 2} $xb
puts "R1 [string length $a]"; #1
}
go $c
