set ys [list]
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {$i > 2} {
        dict lappend ys k $i
    } else {
        set other $i
    }
}
puts [dict size $ys]
