set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {eval lappend ys $i}
}
puts [llength $ys]
