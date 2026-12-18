proc run {} {
    set ys ""
    for {set k 0} {$k < 5} {incr k} {
        set i $k
        if {$i == 2} continue
        if {$i % 2} {
            set ys [concat $ys [list $i]]
        }
    }
    return [llength $ys]
}
puts [run]
