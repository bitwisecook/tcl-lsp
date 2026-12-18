set ys {}
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {$i > 2} {
        lappend ys $i
    } else {
        set other $i
    }
}
puts [llength $ys]
