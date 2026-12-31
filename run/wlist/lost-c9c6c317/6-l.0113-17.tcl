# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
foreach x_ {a b d} {set x$x_ [list set $x_ 5]}
proc go {c} {
global xa xb xd
dict for {i j} {1 2 3 4} $xa
puts "R1 [string length $b]"; #1
}
go $c
