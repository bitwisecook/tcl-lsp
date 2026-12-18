set ys {}
foreach i {1 2 3} {
    switch -- $i {
        1 {lappend ys one}
        2 {}
        default {}
    }
}
puts [llength $ys]
