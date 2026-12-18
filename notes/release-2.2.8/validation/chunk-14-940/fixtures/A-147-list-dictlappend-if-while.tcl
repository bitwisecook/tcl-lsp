set ys [list]
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {$i % 2} {
        dict lappend ys k $i
    }
}
puts [dict size $ys]
