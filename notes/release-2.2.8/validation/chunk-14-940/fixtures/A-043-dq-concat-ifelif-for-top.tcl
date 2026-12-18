set ys ""
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {$i == 1} {
        set ys [concat $ys [list $i]]
    } elseif {$i == 4} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
