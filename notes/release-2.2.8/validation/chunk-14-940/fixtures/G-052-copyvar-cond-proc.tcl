proc p {} {
set e0 {}
    set ys $e0
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    return [llength $ys]
}
puts [p]
