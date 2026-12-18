proc run {} {
    set ys ""
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        if {$i == 1} {
            lappend ys $i
        } elseif {$i == 4} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
