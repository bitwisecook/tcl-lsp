set ys {}
for {set i 0} {$i < 5} {incr i} {
    for {set j 0} {$j < 5} {incr j} {
        if {$i == $j} {lappend ys $i}
    }
}
puts [llength $ys]
