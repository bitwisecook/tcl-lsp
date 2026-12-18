set ys {}
foreach i {1 2 3 4} {
    if {$ys eq {} || [lindex $ys end] < $i} {lappend ys $i}
}
puts [llength $ys]
