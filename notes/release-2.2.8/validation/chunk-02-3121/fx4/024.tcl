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
scan "1 2" "%d %d" x y; puts [list $x $y [incr n]]
}
p
