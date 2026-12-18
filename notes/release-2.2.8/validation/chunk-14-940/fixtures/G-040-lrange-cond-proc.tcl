proc p {} {
    set ys [lrange {a b} 0 -1]
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    return [llength $ys]
}
puts [p]
