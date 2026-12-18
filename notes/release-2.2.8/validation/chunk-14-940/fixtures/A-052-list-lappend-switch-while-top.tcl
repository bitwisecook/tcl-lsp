set ys [list]
set k 0
while {$k < 5} {
    incr k
    set i $k
    switch -- $i {
        1 - 3 {
                lappend ys $i
        }
        default {}
    }
}
puts [llength $ys]
