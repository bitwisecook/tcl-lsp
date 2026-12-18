proc run {} {
    set ys [list]
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        if {$i % 2} {
            set ys [linsert $ys end $i]
        }
    }
    return [llength $ys]
}
puts [run]
