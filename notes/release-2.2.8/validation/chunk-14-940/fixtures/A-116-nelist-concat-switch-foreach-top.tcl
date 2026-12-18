set ys [list a b]
foreach i {1 2 3 4 5} {
    switch -- $i {
        1 - 3 {
                set ys [concat $ys [list $i]]
        }
        default {}
    }
}
puts [llength $ys]
