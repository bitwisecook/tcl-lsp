set ys {}
foreach i {1 2 3 4} {
    if {[llength $ys] < 2} {lappend ys $i}
}
puts [llength $ys]
