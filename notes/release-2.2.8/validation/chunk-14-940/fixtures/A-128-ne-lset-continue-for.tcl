set ys {a b}
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {$i == 2} continue
    if {$i % 2} {
        lset ys 0 $i
    }
}
puts $ys
