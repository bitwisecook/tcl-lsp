set x 0
foreach i {1 2 3} {
    incr x
    if {$i == 3} {set x [list a b]}
}
puts [llength $x]
