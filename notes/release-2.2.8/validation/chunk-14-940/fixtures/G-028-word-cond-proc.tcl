proc p {} {
    set ys abc
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    return [llength $ys]
}
puts [p]
