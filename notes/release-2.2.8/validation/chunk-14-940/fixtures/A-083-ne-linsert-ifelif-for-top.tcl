set ys {a b}
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {$i == 1} {
        set ys [linsert $ys end $i]
    } elseif {$i == 4} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
