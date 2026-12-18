foreach i {1 2 3} {
    if {$i == 1} {set ys {}}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
