proc run {} {
    set ys ""
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        if {$i > 2} {
            set ys [concat $ys [list $i]]
        } else {
            set other $i
        }
    }
    return [llength $ys]
}
puts [run]
