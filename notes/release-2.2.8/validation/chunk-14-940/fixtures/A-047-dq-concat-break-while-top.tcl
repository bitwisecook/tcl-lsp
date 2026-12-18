set ys ""
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {$i > 3} break
    if {$i % 2} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
