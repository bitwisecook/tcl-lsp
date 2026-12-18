proc run {} {
    set ys [list]
    for {set k 0} {$k < 5} {incr k} {
        set i $k
        if {$i > 3} break
        if {$i % 2} {
            set ys [linsert $ys end $i]
        }
    }
    return [llength $ys]
}
puts [run]
