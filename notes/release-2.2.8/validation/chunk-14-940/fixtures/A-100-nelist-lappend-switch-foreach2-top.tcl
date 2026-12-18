set ys [list a b]
foreach {i j} {1 2 3 4 5 6} {
    switch -- $i {
        1 - 3 {
                lappend ys $i
        }
        default {}
    }
}
puts [llength $ys]
