set ys {}
foreach i {1 2 3 4} {
    if {[lsearch $ys $i] < 0} {lappend ys $i}
}
puts [llength $ys]
