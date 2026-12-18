set x 0
for {set k 0} {$k < 3} {incr k} {
    incr x
    if {$k == 2} {set x [list 1 2]}
}
puts [llength $x]
