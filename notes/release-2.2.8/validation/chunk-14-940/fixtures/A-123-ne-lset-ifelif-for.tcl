set ys {a b}
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {$i == 1} {
        lset ys 0 $i
    } elseif {$i == 4} {
        lset ys 0 $i
    }
}
puts $ys
