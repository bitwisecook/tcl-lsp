proc cb {args} {}
proc p {} {
set k 1
set j 2
set n 0
set l {a b}
set l2 {c d}
set s xy
set d "\x01"
set v 1
if {![regexp {(.)} $s -> x]} {return}; puts [list $x [incr n]]
}
p
