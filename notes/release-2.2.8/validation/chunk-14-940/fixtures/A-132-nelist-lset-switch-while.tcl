set ys [list a b]
set k 0
while {$k < 5} {
    incr k
    set i $k
    switch -- $i {
        1 - 3 {
                lset ys 0 $i
        }
        default {}
    }
}
puts $ys
