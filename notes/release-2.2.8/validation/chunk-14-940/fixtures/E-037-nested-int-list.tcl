set x 0
foreach a {1 2} {
    foreach i {1 2 3} {
        incr x
        if {$a == 2 && $i == 3} {set x [list 1 2]}
    }
}
puts [llength $x]
