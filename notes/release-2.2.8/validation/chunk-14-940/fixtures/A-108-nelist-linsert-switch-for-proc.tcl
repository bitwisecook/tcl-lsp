proc run {} {
    set ys [list a b]
    for {set k 0} {$k < 5} {incr k} {
        set i $k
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
