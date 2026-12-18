set ys {}
set i 0
while {$i < 5} {
    set j 0
    while {$j < 5} {
        if {$i == $j} {lappend ys $i}
        incr j
    }
    incr i
}
puts [llength $ys]
