set ys {a b}
set k 0
while {$k < 5} {
    incr k
    set i $k
    switch -- $i {
        1 - 3 {
                set ys [concat $ys [list $i]]
        }
        default {}
    }
}
puts [llength $ys]
