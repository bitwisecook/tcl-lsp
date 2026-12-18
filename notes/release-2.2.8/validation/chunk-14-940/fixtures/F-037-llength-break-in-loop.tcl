set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    if {[llength $ys] > 1} {break}
}
puts [llength $ys]
