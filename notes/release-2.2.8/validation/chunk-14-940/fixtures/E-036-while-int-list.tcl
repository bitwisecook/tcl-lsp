set x 0
set k 0
while {$k < 3} {
    incr k
    incr x
    if {$k == 3} {set x [list 1 2]}
}
puts [llength $x]
