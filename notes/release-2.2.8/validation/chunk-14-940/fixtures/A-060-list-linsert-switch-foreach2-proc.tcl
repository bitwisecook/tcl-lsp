proc run {} {
    set ys [list]
    foreach {i j} {1 2 3 4 5 6} {
        switch -- $i {
            1 - 3 {
                    set ys [linsert $ys end $i]
            }
            default {}
        }
    }
    return [llength $ys]
}
puts [run]
