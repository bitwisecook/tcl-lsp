set ys {}
foreach i {1 2 3} {
    if {$i % 2} {
        lappend ys $i
    } elseif {$i == 2} {
        lappend ys two
    } else {
        lappend ys other
    }
}
puts [llength $ys]
